//! Notifications, from the list Windows keeps (UserNotificationListener). Windows still shows its own banners unless told not to.
//!
//! Windows tells only packaged programs when that list changes. It keeps it in a small database though, and the time of the last
//! change to that file is quickly asked (the folder does not tell of changes to it, because the file stays open). Only when it is a
//! new one is the database read, and only for the numbers of the notifications and the apps they belong to: of about half of them the
//! listener does not know the app. What they say comes from the listener, and nothing at all is read unless the user allows it.
use super::picture::Picture;
use super::{now, reg, Post};
use std::collections::HashMap;
use std::ffi::{c_char, c_void, CStr, CString};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use windows::core::{s, w, Result, HSTRING, PCSTR};
use windows::Win32::Foundation::{FreeLibrary, HMODULE};
use windows::Win32::Storage::FileSystem::{GetFileAttributesExW, GetFileExInfoStandard, WIN32_FILE_ATTRIBUTE_DATA};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::Shell::SHLoadIndirectString;
use windows::UI::Notifications::Management::{UserNotificationListener, UserNotificationListenerAccessStatus as Access};
use windows::UI::Notifications::{NotificationKinds, ToastNotificationManager, ToastNotificationMode, UserNotification};

#[derive(Clone, Debug, PartialEq)]
pub struct Toast {
    pub id: u32,
    pub app: String,
    /// The app id, to open or find the program by; the path of the program for one that has none and shows balloons at its icon.
    pub source: String,
    pub title: String,
    pub body: String,
    /// The one of the app, shared by all it has sent.
    pub icon: Option<Arc<Picture>>,
    /// When it came, in seconds as `os::now` counts them.
    pub at: i64,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// All there are, newest first. The first one of these after the start is no news.
    All(Vec<Toast>),
    /// Just arrived, and to be shown by us: Windows does not show it, and the user has not turned such banners off.
    New(Toast),
    /// Windows or the user does not allow us to see them.
    Refused,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    Dismiss(u32),
    Clear,
    /// Ask Windows for the permission, which shows a question to the user. Never done without this.
    Ask,
    /// The session is locked or the screen is off: nobody would see a banner.
    Rest(bool),
}

/// How often to look whether something has changed: while we show the banners, somebody may wait for them, also without touching
/// anything, as in a film or a call; while Windows does, it is only for a list that nobody may be looking at; and with nobody at the
/// computer there is no hurry at all.
const SOON: Duration = Duration::from_secs(1);
const LATER: Duration = Duration::from_secs(5);
const AWAY: Duration = Duration::from_secs(20);
/// Nobody is there after this many ms without an input.
const ALONE: u32 = 180_000;
const ICON: i32 = 48;
/// How the app ids begin that Explorer makes up for programs with a balloon. The number of the icon in the settings follows.
const BALLOON: &str = "NotifyIconGeneratedAumid_";

/// Runs until the sender is dropped. Windows does not tell unpackaged programs about changes, so this looks, at a pace that costs
/// nothing noticeable. Focus assist ("do not disturb") counts: then nothing is `New`.
pub fn start(post: Post<Event>) -> Sender<Cmd> {
    let (tx, rx) = channel();
    super::spawn("toast", move || run(post, rx));
    tx
}
fn run(post: Post<Event>, rx: Receiver<Cmd>) {
    let Ok(listener) = UserNotificationListener::Current() else {
        // One of ours that ended badly may have left them turned off, and now nobody would show any.
        let turn = turn();
        Switch::real().give_back();
        drop(turn);
        post(Event::Refused);
        return;
    };
    let mut l = List {
        post,
        listener,
        allowed: None,
        begun: false,
        blind: true,
        stamp: None,
        unsure: 0,
        known: Known::default(),
        all: vec![],
        apps: HashMap::new(),
        banners: Banners::Unasked,
        trial: false,
    };
    let mut rest = false;
    loop {
        l.look();
        l.share();
        // Without the permission, or a file to look at, looking takes longer, and nobody waits for it.
        match rx.recv_timeout(if l.allowed == Some(true) && !l.blind && !rest { pace(l.banners == Banners::Ours) } else { AWAY }) {
            Ok(Cmd::Dismiss(id)) => {
                let _ = l.listener.RemoveNotification(id);
            }
            Ok(Cmd::Clear) => {
                let _ = l.listener.ClearNotifications();
            }
            Ok(Cmd::Rest(on)) => rest = on,
            Ok(Cmd::Ask) => {
                let _ = l.listener.RequestAccessAsync().and_then(|a| a.join());
                l.allowed = None;
            }
            Err(RecvTimeoutError::Timeout) => (),
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    let _turn = turn();
    Switch::real().give_back();
}
fn pace(ours: bool) -> Duration {
    if ours {
        return SOON;
    }
    let mut i = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    let known = unsafe { GetLastInputInfo(&mut i) }.as_bool();
    if known && unsafe { GetTickCount() }.wrapping_sub(i.dwTime) > ALONE {
        AWAY
    } else {
        LATER
    }
}

/// Is what was just read all there is for this stamp of the database? Not when the database did not answer: the listener may not have
/// the newest yet, so it is looked at again, a few times. A database that never answers is not asked about for ever.
fn settled(stamp: Option<(u64, u32)>, from_the_database: bool, unsure: &mut u8) -> Option<(u64, u32)> {
    *unsure = if from_the_database { 0 } else { *unsure + 1 };
    if *unsure == 0 || *unsure >= Known::TRIES {
        *unsure = 0;
        return stamp;
    }
    None
}

/// Which notifications have been read. A look may fall between the moment one is written into the database and the one where the
/// listener has it, and the listener keeps some to itself for good. Only asking a few times tells which it is.
#[derive(Default)]
struct Known {
    /// Done with, in order of their number.
    seen: Vec<u32>,
    /// Asked for in vain: the number, how often, and whether it was there before us and so is no news.
    owed: Vec<(u32, u8, bool)>,
}
impl Known {
    const TRIES: u8 = 3;
    /// Forget what is gone, and say what has to be read. `there` is in order.
    fn wanted(&mut self, there: &[u32]) -> Vec<u32> {
        self.seen.retain(|i| there.binary_search(i).is_ok());
        self.owed.retain(|o| there.binary_search(&o.0).is_ok());
        there.iter().copied().filter(|i| self.seen.binary_search(i).is_err()).collect()
    }
    /// What came of it. `first`: all of them were there before us.
    fn read(&mut self, wanted: &[u32], got: impl Fn(u32) -> bool, first: bool) {
        for i in wanted {
            let k = self.owed.iter().position(|o| o.0 == *i);
            // Of those that were there before us some are always held back, and asking for them costs as much as reading them all.
            let (tries, old) = k.map_or((first as u8, first), |k| (self.owed[k].1, self.owed[k].2));
            if let Some(k) = k {
                self.owed.swap_remove(k);
            }
            if got(*i) || tries + 1 >= Self::TRIES {
                self.seen.push(*i);
            } else {
                self.owed.push((*i, tries + 1, old));
            }
        }
        self.seen.sort_unstable();
    }
    fn old(&self, id: u32) -> bool {
        self.owed.iter().any(|o| o.0 == id && o.2)
    }
}
/// Put what a look has brought into the list. `ids`: the numbers there are now, in order; `wanted`: those of them that were asked for;
/// `fetched`: what came of asking, nothing if it failed. Gives back what is news, and whether the list is to be told again.
fn sift(known: &mut Known, all: &mut Vec<Toast>, ids: &[u32], wanted: &[u32], fetched: Option<Vec<Toast>>, first: bool) -> (Vec<Toast>, bool) {
    let had = all.len();
    all.retain(|t| ids.binary_search(&t.id).is_ok());
    let failed = fetched.is_none();
    let mut new = fetched.unwrap_or_default();
    new.sort_by_key(|t| (t.at, t.id));
    // Those that were there before us are no news, also when the listener was slow to give them.
    let news: Vec<Toast> = new.iter().filter(|t| !first && !known.old(t.id)).cloned().collect();
    if !failed {
        known.read(wanted, |i| new.iter().any(|t| t.id == i), first);
    }
    if !first && new.is_empty() && all.len() == had {
        return (news, false);
    }
    all.extend(new);
    all.sort_by_key(|t| std::cmp::Reverse((t.at, t.id)));
    (news, true)
}
/// What we know about an app.
struct App {
    name: String,
    icon: Option<Arc<Picture>>,
    /// To open it by.
    source: String,
}

struct List {
    post: Post<Event>,
    listener: UserNotificationListener,
    allowed: Option<bool>,
    /// The first list has been told.
    begun: bool,
    /// There is no file to look at, or the listener does not answer. Then we cannot be the one who shows the banners.
    blind: bool,
    /// Of the database, when it was last read.
    stamp: Option<(u64, u32)>,
    /// How often in a row the database did not answer, and the listener was asked in its place.
    unsure: u8,
    known: Known,
    all: Vec<Toast>,
    /// By app id.
    apps: HashMap<String, App>,
    banners: Banners,
    /// Turning them off has not been judged yet.
    trial: bool,
}
impl List {
    fn look(&mut self) {
        // Taken before reading, so that what changes meanwhile is found the next time.
        let stamp = stamp();
        self.blind = stamp.is_none();
        if self.allowed == Some(true) && stamp.is_some() && stamp == self.stamp && self.known.owed.is_empty() {
            return;
        }
        // The user may take the permission back at any time. Asking for it takes longer than all the rest.
        let allowed = self.listener.GetAccessStatus() == Ok(Access::Allowed);
        let before = self.allowed.replace(allowed);
        if !allowed {
            if before != Some(false) {
                (self.begun, self.stamp, self.known, self.all, self.apps) = (false, None, Known::default(), vec![], HashMap::new());
                (self.post)(Event::Refused);
            }
            // It may also be that the service behind it has started anew and does not know the old one any more.
            if let Ok(l) = UserNotificationListener::Current() {
                self.listener = l;
            }
            return;
        }
        let first = !self.begun;
        let asked = kept();
        let surely = asked.is_some();
        let Some(mut rows) = asked.or_else(|| self.numbers().ok()) else {
            self.blind = true;
            return;
        };
        self.stamp = settled(stamp, surely, &mut self.unsure);
        rows.sort_unstable();
        rows.dedup_by_key(|r| r.0);
        let ids: Vec<u32> = rows.iter().map(|r| r.0).collect();
        let wanted = self.known.wanted(&ids);
        rows.retain(|r| wanted.binary_search(&r.0).is_ok());
        let fetched = if rows.is_empty() { Ok(vec![]) } else { self.fetch(&rows) };
        let failed = fetched.is_err();
        if failed {
            // The next look asks again.
            (self.stamp, self.blind) = (None, true);
            if first {
                return;
            }
        }
        self.begun = true;
        let (news, tell) = sift(&mut self.known, &mut self.all, &ids, &wanted, fetched.ok(), first);
        if !news.is_empty() && self.ours_to_show() {
            for t in &news {
                let app = rows.iter().find(|r| r.0 == t.id).map_or("", |r| &r.1);
                // Where the database could not be read, the app is known by what the notification itself has said.
                let known = || self.apps.iter().find(|(_, a)| a.source == t.source && a.name == t.app).map_or("", |(id, _)| id);
                let app = if app.is_empty() { known() } else { app };
                if reg::number(reg::Root::User, &format!(r"{SETTINGS}\{app}"), "ShowBanner") != Some(0) {
                    (self.post)(Event::New(t.clone()));
                }
            }
        }
        if !tell {
            return;
        }
        let all = &self.all;
        self.apps.retain(|_, a| all.iter().any(|t| t.source == a.source));
        (self.post)(Event::All(self.all.clone()));
    }
    /// Some of them. A single one takes a third of the time of all together.
    fn fetch(&mut self, rows: &[(u32, String)]) -> Result<Vec<Toast>> {
        let few = || rows.iter().map(|r| self.listener.GetNotification(r.0)).collect::<Result<Vec<_>>>().ok();
        // The listener keeps some to itself. Only all together tell that from a failure.
        let found = match if rows.len() < 3 { few() } else { None } {
            Some(f) => f,
            None => self.listed()?,
        };
        let mut new = vec![];
        for n in found {
            let Some((id, app)) = n.Id().ok().and_then(|id| rows.iter().find(|r| r.0 == id)) else { continue };
            new.extend(self.read(&n, *id, app.clone()));
        }
        Ok(new)
    }
    fn listed(&self) -> Result<Vec<UserNotification>> {
        Ok(self.listener.GetNotificationsAsync(NotificationKinds::Toast)?.join()?.into_iter().collect())
    }
    /// Should the database not be what it was.
    fn numbers(&self) -> Result<Vec<(u32, String)>> {
        Ok(self.listed()?.iter().filter_map(|n| Some((n.Id().ok()?, String::new()))).collect())
    }
    fn read(&mut self, n: &UserNotification, id: u32, mut aumid: String) -> Result<Toast> {
        let mut lines = vec![];
        for b in n.Notification()?.Visual()?.Bindings()? {
            lines = b.GetTextElements()?.into_iter().filter_map(|t| Some(t.Text().ok()?.to_string())).filter(|t| !t.trim().is_empty()).collect();
            if !lines.is_empty() {
                break;
            }
        }
        // Asking takes some ms and often fails, so only once for each app.
        let info = if !aumid.is_empty() && self.apps.contains_key(&aumid) { None } else { n.AppInfo().ok() };
        if let (true, Some(i)) = (aumid.is_empty(), &info) {
            aumid = i.AppUserModelId()?.to_string();
        }
        let app = self.apps.entry(aumid.clone()).or_insert_with(|| {
            let name = info.and_then(|i| i.DisplayInfo().ok()?.DisplayName().ok()).map(|n| n.to_string()).filter(|n| !n.is_empty());
            let program = behind(&aumid);
            // A balloon is known by its program, not by the number Explorer made up for it.
            let known_by = program.as_deref().unwrap_or(&aumid);
            let name = name.or_else(|| registered(&aumid, "DisplayName").map(|n| spelled(&n))).unwrap_or_else(|| plain(known_by));
            App { name, icon: icon(known_by).map(Arc::new), source: program.unwrap_or(aumid) }
        });
        let mut lines = lines.into_iter();
        let title = lines.next().unwrap_or_default();
        let body = lines.collect::<Vec<_>>().join("\n");
        Ok(Toast { id, app: app.name.clone(), source: app.source.clone(), title, body, icon: app.icon.clone(), at: local(n.CreationTime()?.UniversalTime) })
    }

    /// Windows keeps its banners until we can show them: the user allows it, the list has been read, and the shell wishes it.
    fn share(&mut self) {
        let able = self.allowed == Some(true) && self.begun && !self.blind;
        share_by(&Switch::real(), &mut self.banners, &mut self.trial, able, || WISH.load(Relaxed), limited);
    }
    fn ours_to_show(&mut self) -> bool {
        ours_by(&Switch::real(), &mut self.banners, limited)
    }
}
/// Who shows the banners from here on. `able`: we see what comes in. `wish`: the shell wants to show them. `limited`: a rule of
/// Windows keeps them away just now.
fn share_by(s: &Switch, banners: &mut Banners, trial: &mut bool, able: bool, wish: impl Fn() -> bool, limited: impl Fn() -> bool) {
    if *banners == Banners::Unasked {
        let _turn = turn();
        s.give_back();
        *banners = Banners::Windows;
    }
    let able = able && wish();
    // Asked before anything is changed, and not while the shell may be waiting for its turn on its way out.
    let judge = able && if *banners == Banners::Ours { *trial } else { *banners == Banners::Windows && s.now() != Some(0) };
    let free = judge && !limited();
    let _turn = turn();
    // Given back by `banners` in the meantime, and wished away once more before we came to look.
    if *banners == Banners::Ours && s.was().is_none() {
        *banners = Banners::Windows;
    }
    if !able || !wish() {
        if *banners == Banners::Ours {
            s.bring_back();
        }
        // What the user has taken back stays theirs, also when we could not see for a while.
        if *banners != Banners::Given {
            *banners = Banners::Windows;
        }
    } else if *banners == Banners::Ours {
        // Somebody has turned them on in the settings, with or without a notification since: then they are theirs.
        // Nobody has written down all that the switch does. Should it count as a rule to be quiet as well, we would keep quiet too.
        if s.now() != Some(0) || std::mem::take(trial) && !free {
            s.bring_back();
            *banners = Banners::Given;
        }
    } else if *banners == Banners::Windows && s.now() != Some(0) && s.put_away() {
        (*banners, *trial) = (Banners::Ours, free);
    }
}
/// Is it for us to show one that has just come?
fn ours_by(s: &Switch, banners: &mut Banners, limited: impl Fn() -> bool) -> bool {
    if *banners != Banners::Ours || limited() {
        return false;
    }
    let _turn = turn();
    // Given back by `banners` in the meantime: Windows shows this one, and they are taken again at the next look.
    if s.was().is_none() {
        *banners = Banners::Windows;
    } else if s.now() != Some(0) {
        // Somebody has turned them on again in the settings. Then it is Windows that shows them, and we do not fight about it.
        s.bring_back();
        *banners = Banners::Given;
    }
    *banners == Banners::Ours
}
/// In steps of 100 ns since 1601 in Greenwich, as `os::now` counts.
fn local(at: i64) -> i64 {
    super::wall(at).unwrap_or_else(now)
}
/// Does a rule of Windows keep banners away just now: a presentation, a game, certain hours? Takes some ms.
fn limited() -> bool {
    let mode = ToastNotificationManager::GetDefault().and_then(|m| m.NotificationMode());
    mode.is_ok_and(|m| m != ToastNotificationMode::Unrestricted)
}
/// "Do not disturb", by such a rule or because the user has turned it on. Takes some ms.
pub fn quiet() -> bool {
    let s = Switch::real();
    // Not in the middle of a change of ours, or our own zero would pass for the user's.
    let theirs = {
        let _turn = turn();
        s.now() == Some(0) && s.was().is_none()
    };
    theirs || limited()
}

/// The program behind a balloon: Explorer names the app after the line in the settings of the icon.
fn behind(aumid: &str) -> Option<String> {
    let line = format!(r"Control Panel\NotifyIconSettings\{}", aumid.strip_prefix(BALLOON)?);
    reg::text(reg::Root::User, &line, "ExecutablePath").map(|p| super::tray::path(&p)).filter(|p| !p.is_empty())
}
/// What a program has written down about its app id: name or picture.
fn registered(source: &str, what: &str) -> Option<String> {
    let path = format!(r"Software\Classes\AppUserModelId\{source}");
    [reg::Root::User, reg::Root::Machine].into_iter().find_map(|r| reg::text(r, &path, what)).filter(|t| !t.is_empty())
}
/// A name may be a hint where to find it in the language of the user ("@some.dll,-12").
fn spelled(name: &str) -> String {
    let mut b = [0u16; 256];
    if name.starts_with('@') && unsafe { SHLoadIndirectString(&HSTRING::from(name), &mut b, None) }.is_ok() {
        return super::text(&b);
    }
    name.to_owned()
}
/// Something to call it by when nobody knows its name: "com.squirrel.Foo.Foo" is "Foo".
fn plain(source: &str) -> String {
    if source.contains(['\\', '/']) {
        return super::stem(source);
    }
    let family = source.split('!').next().unwrap_or(source);
    let name = family.rsplit_once('_').filter(|_| source.contains('!')).map_or(family, |(a, _)| a);
    name.rsplit('.').find(|p| !p.is_empty()).unwrap_or(name).to_owned()
}
fn icon(source: &str) -> Option<Picture> {
    let written = registered(source, "IconUri").and_then(|p| {
        let p = p.strip_prefix("file:///").unwrap_or(&p);
        super::picture::load(p, ICON as u32)
    });
    written.or_else(|| super::apps::icon(source, ICON))
}

fn database() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(r"Microsoft\Windows\Notifications\wpndatabase.db"))
}
/// The time and size of the file that every change goes into first. The system knows them without opening it.
fn stamp() -> Option<(u64, u32)> {
    let path = HSTRING::from(database()?.with_extension("db-wal").as_path());
    let mut a = WIN32_FILE_ATTRIBUTE_DATA::default();
    unsafe { GetFileAttributesExW(&path, GetFileExInfoStandard, &mut a as *mut _ as _) }.ok()?;
    Some(((a.ftLastWriteTime.dwHighDateTime as u64) << 32 | a.ftLastWriteTime.dwLowDateTime as u64, a.nFileSizeLow))
}
/// The numbers of all notifications and the ids of their apps, from the database.
fn kept() -> Option<Vec<(u32, String)>> {
    kept_at(&database()?)
}
/// Nothing where it cannot be read to its end: a list that is only half there would take notifications away.
fn kept_at(path: &std::path::Path) -> Option<Vec<(u32, String)>> {
    let path = CString::new(path.to_str()?).ok()?;
    let lib = Library(unsafe { LoadLibraryExW(w!("winsqlite3.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }.ok()?);
    type Db = *mut c_void;
    // SAFETY: the functions as sqlite.org describes them. They are only used while the library is loaded.
    unsafe {
        let open: unsafe extern "system" fn(*const c_char, *mut Db, i32, *const c_char) -> i32 = std::mem::transmute(lib.get(s!("sqlite3_open_v2"))?);
        let close: unsafe extern "system" fn(Db) -> i32 = std::mem::transmute(lib.get(s!("sqlite3_close"))?);
        let patience: unsafe extern "system" fn(Db, i32) -> i32 = std::mem::transmute(lib.get(s!("sqlite3_busy_timeout"))?);
        let prepare: unsafe extern "system" fn(Db, *const c_char, i32, *mut Db, *mut *const c_char) -> i32 = std::mem::transmute(lib.get(s!("sqlite3_prepare_v2"))?);
        let step: unsafe extern "system" fn(Db) -> i32 = std::mem::transmute(lib.get(s!("sqlite3_step"))?);
        let number: unsafe extern "system" fn(Db, i32) -> i64 = std::mem::transmute(lib.get(s!("sqlite3_column_int64"))?);
        let text: unsafe extern "system" fn(Db, i32) -> *const c_char = std::mem::transmute(lib.get(s!("sqlite3_column_text"))?);
        let finish: unsafe extern "system" fn(Db) -> i32 = std::mem::transmute(lib.get(s!("sqlite3_finalize"))?);
        const READ_ONLY: i32 = 1;
        const ROW: i32 = 100;
        const DONE: i32 = 101;
        const ASK: &CStr = c"SELECT n.Id, h.PrimaryId FROM Notification n JOIN NotificationHandler h ON h.RecordId = n.HandlerId WHERE n.Type = 'toast'";

        let (mut db, mut q, mut rows) = (std::ptr::null_mut(), std::ptr::null_mut(), vec![]);
        let mut end = 0;
        if open(path.as_ptr(), &mut db, READ_ONLY, std::ptr::null()) == 0 {
            patience(db, 250);
            if prepare(db, ASK.as_ptr(), -1, &mut q, std::ptr::null_mut()) == 0 {
                end = step(q);
                while end == ROW {
                    let app = text(q, 1);
                    let app = if app.is_null() { String::new() } else { CStr::from_ptr(app).to_string_lossy().into_owned() };
                    rows.push((number(q, 0) as u32, app));
                    end = step(q);
                }
            }
            finish(q);
        }
        // Also one that could not be opened has to be closed.
        close(db);
        (end == DONE).then_some(rows)
    }
}
struct Library(HMODULE);
impl Library {
    fn get(&self, name: PCSTR) -> Option<unsafe extern "system" fn() -> isize> {
        unsafe { GetProcAddress(self.0, name) }
    }
}
impl Drop for Library {
    fn drop(&mut self) {
        let _ = unsafe { FreeLibrary(self.0) };
    }
}

/// This is what "Do not disturb" in the settings of Windows writes (0: do not disturb). Windows asks for it anew each time, shows no
/// banner then, and everything goes on into the list. So 0 without a memory of ours is the user's own wish for quiet, and while it is
/// ours the settings show "Do not disturb" as turned on. The rules for being quiet by themselves are apart from it.
const SETTINGS: &str = r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings";
const BANNERS: &str = "NOC_GLOBAL_SETTING_TOASTS_ENABLED";

/// Does the shell want to show the banners?
static WISH: AtomicBool = AtomicBool::new(false);
/// Held while the setting is looked at and changed: by the thread here, or the one of the shell on its way out.
static TURN: Mutex<()> = Mutex::new(());
fn turn() -> MutexGuard<'static, ()> {
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
}
/// Who shows the banners.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Banners {
    /// Not looked at yet: one of ours that ended badly may have left them turned off.
    Unasked,
    Windows,
    Ours,
    /// Windows, because the user took them back, and until we start anew.
    Given,
}

/// Should Windows show its own banners? With `false` they are turned off, as soon as and only for as long as the user lets us see the
/// notifications, so that there is always somebody who shows them. `true` puts everything back as it was, at once and from any
/// process: the earlier value is on disk under `os::home()` before anything is changed, and never overwritten with our own.
///
/// Whoever cleans up after a Suave that did not end by itself has to call `banners(true)`, just as `taskbar::restore`: the
/// installer, before it removes `os::home()`.
pub fn banners(on: bool) {
    let _turn = turn();
    WISH.store(!on, Relaxed);
    if on {
        Switch::real().bring_back();
    }
}
/// Written down where there was no value.
const NOTHING: &str = "none";
/// And what stands in its place where the person has decided since.
const THEIRS: &str = "theirs";

/// The setting, and our memory of what it was before us: in a file, and a second time beside the value itself. What is in the registry
/// reaches the disk together, so after a power cut our 0 is never there without anything to tell that it is ours.
pub(super) struct Switch {
    memory: PathBuf,
    key: String,
    name: &'static str,
    /// What it is set to by us.
    ours: u32,
}
impl Switch {
    fn real() -> Switch {
        Switch::of("banners", SETTINGS, BANNERS)
    }
    /// `memory`: the file of ours that says what it was.
    pub(super) fn of(memory: &str, key: &str, name: &'static str) -> Switch {
        Switch { memory: super::home().join(memory), key: key.to_owned(), name, ours: 0 }
    }
    /// For one that is off with another number.
    pub(super) fn to(self, ours: u32) -> Switch {
        Switch { ours, ..self }
    }
    fn mark(&self) -> String {
        format!("{}.Suave", self.name)
    }
    pub(super) fn now(&self) -> Option<u32> {
        reg::number(reg::Root::User, &self.key, self.name)
    }
    /// What it was before us, if we have changed it.
    pub(super) fn was(&self) -> Option<Option<u32>> {
        let read = |s: String| if s.trim() == NOTHING { Some(None) } else { s.trim().parse().ok().map(Some) };
        let file = std::fs::read_to_string(&self.memory);
        // A file that cannot be read still says that it was us. Then there was most likely no value, as nearly everywhere.
        let some = (!matches!(&file, Err(e) if e.kind() == std::io::ErrorKind::NotFound)).then_some(None);
        file.ok().and_then(read).or_else(|| reg::text(reg::Root::User, &self.key, &self.mark()).and_then(read)).or(some)
    }
    /// Returns whether it is us who keep the banners away now. If the user does, it is not.
    pub(super) fn put_away(&self) -> bool {
        let now = self.now();
        if now == Some(self.ours) {
            return self.was().is_some();
        }
        let was = now.map_or(NOTHING.to_owned(), |v| v.to_string());
        // Under another name first, so that there is never half a memory, and on the disk before the value changes. Without a memory
        // nothing is changed.
        let half = self.memory.with_extension("new");
        let written = self.memory.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| {
            let mut f = std::fs::File::create(&half)?;
            f.write_all(was.as_bytes())?;
            f.sync_all()?;
            drop(f);
            std::fs::rename(&half, &self.memory)
        });
        let done = written.is_ok() && reg::set_text(&self.key, &self.mark(), &was).is_ok() && reg::set_number(&self.key, self.name, self.ours).is_ok();
        if !done {
            self.bring_back();
        }
        done
    }
    pub(super) fn bring_back(&self) {
        let Some(was) = self.was() else { return };
        // Somebody else may have turned them on meanwhile, and then that is what counts.
        if self.now() == Some(self.ours) {
            match was {
                Some(v) if reg::set_number(&self.key, self.name, v).is_err() => return,
                Some(_) => (),
                None => reg::remove(&self.key, self.name),
            }
        }
        reg::remove(&self.key, &self.mark());
        let _ = std::fs::remove_file(&self.memory);
    }
    /// Did we put it away, and has somebody taken it back in the settings of Windows since? Only with the mark in the registry, which reaches the
    /// disk together with the value: after a power cut a file alone says nothing.
    pub(super) fn retaken(&self) -> bool {
        self.now() != Some(self.ours) && reg::text(reg::Root::User, &self.key, &self.mark()).is_some_and(|m| m != THEIRS)
    }
    /// From now on it is the person's, whatever it is set to.
    pub(super) fn leave(&self) {
        if reg::set_text(&self.key, &self.mark(), THEIRS).is_ok() {
            let _ = std::fs::remove_file(&self.memory);
        }
    }
    pub(super) fn left(&self) -> bool {
        reg::text(reg::Root::User, &self.key, &self.mark()).is_some_and(|m| m == THEIRS)
    }
    pub(super) fn forget(&self) {
        if self.left() {
            reg::remove(&self.key, &self.mark());
        }
    }
    /// The same, but only for what was put away from this home: another Suave may run beside this one, for trying something out.
    fn give_back(&self) {
        if self.memory.exists() {
            self.bring_back();
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};
    use windows::Win32::System::Registry::{RegDeleteTreeW, HKEY_CURRENT_USER};

    /// A key and a file of our own, gone afterwards whatever happens.
    struct Place(Switch);
    impl Place {
        fn new(name: &str) -> Place {
            let own = format!("Suave.Test.{name}.{}", std::process::id());
            Place(Switch { key: format!(r"Software\{own}"), memory: std::env::temp_dir().join(own).join("banners"), name: "V", ours: 0 })
        }
        fn set(&self, v: u32) {
            reg::set_number(&self.0.key, "V", v).unwrap();
        }
        fn clean(&self) -> bool {
            !self.0.memory.exists() && reg::text(reg::Root::User, &self.0.key, "V.Suave").is_none()
        }
    }
    impl std::ops::Deref for Place {
        type Target = Switch;
        fn deref(&self) -> &Switch {
            &self.0
        }
    }
    impl Drop for Place {
        fn drop(&mut self) {
            let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(self.0.key.as_str())) };
            let _ = std::fs::remove_dir_all(self.0.memory.parent().unwrap());
        }
    }
    fn came(id: u32, at: i64) -> Toast {
        Toast { id, app: "Ana".into(), source: "ana".into(), title: id.to_string(), body: String::new(), icon: None, at }
    }
    fn ids(all: &[Toast]) -> Vec<u32> {
        all.iter().map(|t| t.id).collect()
    }
    #[test]
    fn only_what_came_after_the_first_look_is_news() {
        let (mut known, mut all) = (Known::default(), vec![]);
        // The first look: all of them were there before, and are told as the list.
        let wanted = known.wanted(&[1, 2]);
        let (news, tell) = sift(&mut known, &mut all, &[1, 2], &wanted, Some(vec![came(2, 20), came(1, 10)]), true);
        assert_eq!((ids(&news), tell, ids(&all)), (vec![], true, vec![2, 1]));
        // One more: that one is news, and the newest stands first.
        let wanted = known.wanted(&[1, 2, 3]);
        assert_eq!(wanted, [3]);
        let (news, tell) = sift(&mut known, &mut all, &[1, 2, 3], &wanted, Some(vec![came(3, 30)]), false);
        assert_eq!((ids(&news), tell, ids(&all)), (vec![3], true, vec![3, 2, 1]));
        // Nothing changed: nothing is told.
        let (news, tell) = sift(&mut known, &mut all, &[1, 2, 3], &[], Some(vec![]), false);
        assert_eq!((ids(&news), tell), (vec![], false));
        // One was put away elsewhere: the list is told, and there is no news.
        let (news, tell) = sift(&mut known, &mut all, &[1, 3], &[], Some(vec![]), false);
        assert_eq!((ids(&news), tell, ids(&all)), (vec![], true, vec![3, 1]));
    }
    #[test]
    fn one_that_the_listener_is_slow_with_is_asked_again_and_news_only_if_it_is_new() {
        let (mut known, mut all) = (Known::default(), vec![]);
        let wanted = known.wanted(&[1]);
        sift(&mut known, &mut all, &[1], &wanted, Some(vec![]), true);
        // It comes with one that is new.
        let wanted = known.wanted(&[1, 2]);
        assert_eq!(wanted, [1, 2]);
        let (news, tell) = sift(&mut known, &mut all, &[1, 2], &wanted, Some(vec![came(1, 1), came(2, 2)]), false);
        // The old one is listed but was there before us; the new one is news.
        assert_eq!((ids(&news), tell, ids(&all)), (vec![2], true, vec![2, 1]));
    }
    #[test]
    fn a_look_that_failed_takes_nothing_for_read() {
        let (mut known, mut all) = (Known::default(), vec![came(1, 1)]);
        known.seen.push(1);
        let wanted = known.wanted(&[1, 2]);
        let (news, tell) = sift(&mut known, &mut all, &[1, 2], &wanted, None, false);
        assert_eq!((ids(&news), tell), (vec![], false));
        // It is asked for again, as often as before.
        assert_eq!(known.wanted(&[1, 2]), [2]);
        assert!(known.owed.is_empty());
        // What has gone meanwhile is still taken away.
        assert!(sift(&mut known, &mut all, &[2], &[2], None, false).1 && all.is_empty());
    }
    /// Write a database with these words, as Windows keeps one.
    fn database_of(path: &std::path::Path, sql: &str) {
        let lib = Library(unsafe { LoadLibraryExW(w!("winsqlite3.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }.unwrap());
        type Db = *mut c_void;
        unsafe {
            let open: unsafe extern "system" fn(*const c_char, *mut Db) -> i32 = std::mem::transmute(lib.get(s!("sqlite3_open")).unwrap());
            let close: unsafe extern "system" fn(Db) -> i32 = std::mem::transmute(lib.get(s!("sqlite3_close")).unwrap());
            let exec: unsafe extern "system" fn(Db, *const c_char, *const c_void, *const c_void, *const c_void) -> i32 = std::mem::transmute(lib.get(s!("sqlite3_exec")).unwrap());
            let mut db = std::ptr::null_mut();
            let name = CString::new(path.to_str().unwrap()).unwrap();
            assert_eq!(open(name.as_ptr(), &mut db), 0);
            let sql = CString::new(sql).unwrap();
            assert_eq!(exec(db, sql.as_ptr(), std::ptr::null(), std::ptr::null(), std::ptr::null()), 0);
            assert_eq!(close(db), 0);
        }
    }
    #[test]
    fn the_notifications_are_read_from_the_database_or_not_at_all() {
        let dir = std::env::temp_dir().join(format!("Suave.Test.db.{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("wpndatabase.db");
        assert_eq!(kept_at(&file), None, "there is none");
        database_of(
            &file,
            "CREATE TABLE Notification(Id INTEGER, HandlerId INTEGER, Type TEXT);\
             CREATE TABLE NotificationHandler(RecordId INTEGER, PrimaryId TEXT);\
             INSERT INTO NotificationHandler VALUES (1, 'Ana.Mail'), (2, NULL);\
             INSERT INTO Notification VALUES (7, 1, 'toast'), (8, 2, 'toast'), (9, 1, 'tile'), (10, 3, 'toast');",
        );
        // Only the toasts, and of one that does not say which app it is the number all the same.
        let mut rows = kept_at(&file).unwrap();
        rows.sort();
        assert_eq!(rows, [(7, "Ana.Mail".into()), (8, String::new())]);
        // Something else than what was expected there: no answer, and not an empty one.
        let other = dir.join("other.db");
        database_of(&other, "CREATE TABLE Something(Id INTEGER);");
        assert_eq!(kept_at(&other), None);
        std::fs::write(&other, b"this is no database, though it has a name like one").unwrap();
        assert_eq!(kept_at(&other), None);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn banners_come_back_as_they_were() {
        for was in [None, Some(1), Some(7)] {
            let p = Place::new(&format!("{was:?}"));
            if let Some(v) = was {
                p.set(v);
            }
            p.bring_back();
            assert_eq!(p.now(), was, "nothing to bring back");
            assert!(p.put_away());
            assert_eq!(p.now(), Some(0));
            // Again, as after a crash: our own value must not take the place of theirs.
            assert!(p.put_away());
            assert_eq!(p.was(), Some(was));
            p.bring_back();
            assert_eq!(p.now(), was);
            assert!(p.clean());
            p.bring_back();
            assert_eq!(p.now(), was);
        }
    }
    #[test]
    fn do_not_disturb_of_the_user_is_not_ours() {
        let p = Place::new("quiet");
        p.set(0);
        assert!(!p.put_away());
        assert!(p.clean());
        p.bring_back();
        assert_eq!(p.now(), Some(0));
        // Once they turn it off, there is something to put away.
        p.set(1);
        assert!(p.put_away());
        p.bring_back();
        assert_eq!(p.now(), Some(1));
    }
    #[test]
    fn what_somebody_chose_meanwhile_counts() {
        let p = Place::new("meanwhile");
        assert!(p.put_away());
        p.set(1);
        p.bring_back();
        assert_eq!((p.now(), p.clean()), (Some(1), true));
        // Also when we ended badly in between: that is what comes back in the end.
        assert!(p.put_away());
        p.set(7);
        assert!(p.put_away());
        p.bring_back();
        assert_eq!((p.now(), p.clean()), (Some(7), true));
    }
    #[test]
    fn a_power_cut_does_not_make_us_forget() {
        for (name, harm) in [("gone", None), ("empty", Some("")), ("zeros", Some("\0\0\0\0"))] {
            let p = Place::new(name);
            p.set(3);
            assert!(p.put_away());
            match harm {
                None => std::fs::remove_file(&p.memory).unwrap(),
                Some(s) => std::fs::write(&p.memory, s).unwrap(),
            }
            assert!(p.put_away(), "{name}");
            p.bring_back();
            assert_eq!((p.now(), p.clean()), (Some(3), true), "{name}");
        }
        // A file that is no text says it as well.
        let p = Place::new("no text");
        assert!(p.put_away());
        reg::remove(&p.key, "V.Suave");
        std::fs::write(&p.memory, [0xFF, 0xFE, 0x80]).unwrap();
        p.bring_back();
        assert_eq!((p.now(), p.clean()), (None, true));
        // With nothing readable left it is still ours, and not a wish of the user.
        let p = Place::new("both");
        assert!(p.put_away());
        reg::remove(&p.key, "V.Suave");
        std::fs::write(&p.memory, "").unwrap();
        p.bring_back();
        assert_eq!((p.now(), p.clean()), (None, true));
    }
    #[test]
    fn without_a_memory_nothing_is_changed() {
        let p = Place::new("no memory");
        p.set(1);
        // The folder it should be in is a file.
        let folder = p.memory.parent().unwrap();
        std::fs::write(folder, "").unwrap();
        assert!(!p.put_away());
        assert_eq!((p.now(), p.clean()), (Some(1), true));
        std::fs::remove_file(folder).unwrap();
    }
    #[test]
    fn one_that_is_slow_to_come_is_asked_for_again() {
        let mut k = Known::default();
        // 2 was there before us and comes late, 3 never does.
        assert_eq!(k.wanted(&[1, 2, 3]), [1, 2, 3]);
        k.read(&[1, 2, 3], |i| i == 1, true);
        assert_eq!(k.wanted(&[1, 2, 3, 4]), [2, 3, 4]);
        assert!(k.old(2) && !k.old(4));
        k.read(&[2, 3, 4], |i| i == 2, false);
        assert_eq!(k.wanted(&[1, 2, 3, 4]), [4], "3 is held back");
        assert!(!k.old(4), "it came while we were there");
        k.read(&[4], |_| false, false);
        assert_eq!(k.wanted(&[1, 2, 3, 4]), [4]);
        k.read(&[4], |_| false, false);
        assert_eq!(k.wanted(&[1, 2, 3, 4]), [0u32; 0]);
        assert!(k.owed.is_empty());
        // What is gone is forgotten, and its number may come again.
        assert_eq!(k.wanted(&[4]), [0u32; 0]);
        assert_eq!(k.wanted(&[1, 4]), [1]);
    }
    #[test]
    fn an_app_id_becomes_a_name() {
        for (id, name) in [
            ("com.squirrel.Foo.Foo", "Foo"),
            ("Some.ToolApp_8wekyb3d8bbwe!App", "ToolApp"),
            ("Brave", "Brave"),
            (r"{7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E}\Some\tool.exe", "tool"),
            ("", ""),
        ] {
            assert_eq!(plain(id), name);
        }
    }
    /// Who shows the banners, on a setting of our own.
    struct Desk {
        place: Place,
        banners: Banners,
        trial: bool,
    }
    impl Desk {
        fn new(name: &str) -> Desk {
            Desk { place: Place::new(name), banners: Banners::Unasked, trial: false }
        }
        fn share(&mut self, able: bool, wish: bool, limited: bool) -> (Banners, Option<u32>) {
            share_by(&self.place, &mut self.banners, &mut self.trial, able, || wish, || limited);
            (self.banners, self.place.now())
        }
        fn ours(&mut self, limited: bool) -> bool {
            ours_by(&self.place, &mut self.banners, || limited)
        }
    }
    #[test]
    fn banners_are_ours_only_while_we_can_show_them() {
        let mut d = Desk::new("share");
        d.place.set(1);
        // Not before the list is there, and not unless the shell wants them.
        assert_eq!(d.share(false, true, false), (Banners::Windows, Some(1)));
        assert_eq!(d.share(true, false, false), (Banners::Windows, Some(1)));
        assert!(!d.ours(false));
        assert_eq!(d.share(true, true, false), (Banners::Ours, Some(0)));
        assert!(d.trial);
        assert_eq!(d.share(true, true, false), (Banners::Ours, Some(0)));
        assert!(!d.trial);
        assert!(d.ours(false));
        assert!(!d.ours(true), "a rule to be quiet counts for us too");
        assert_eq!(d.banners, Banners::Ours);
        // As soon as we do not see them any more, or the shell does not want them, they are Windows' again.
        for (able, wish) in [(false, true), (true, false)] {
            assert_eq!(d.share(able, wish, false), (Banners::Windows, Some(1)));
            assert!(d.place.clean());
            assert_eq!(d.share(true, true, false), (Banners::Ours, Some(0)));
        }
    }
    #[test]
    fn banners_the_user_takes_back_stay_theirs() {
        let mut d = Desk::new("taken");
        d.share(true, true, false);
        d.place.set(1);
        assert!(!d.ours(false));
        assert_eq!((d.banners, d.place.now()), (Banners::Given, Some(1)));
        assert!(d.place.clean());
        assert_eq!(d.share(true, true, false), (Banners::Given, Some(1)));
        // Also after we could not see for a while, or the shell did not want them.
        assert_eq!(d.share(false, true, false), (Banners::Given, Some(1)));
        assert_eq!(d.share(true, false, false), (Banners::Given, Some(1)));
        assert_eq!(d.share(true, true, false), (Banners::Given, Some(1)));
        // Turned on in the settings while nothing came in: theirs as well, also when they then choose to be quiet.
        let mut d = Desk::new("taken quietly");
        d.share(true, true, false);
        d.place.set(1);
        assert_eq!(d.share(true, true, false), (Banners::Given, Some(1)));
        d.place.set(0);
        assert_eq!(d.share(true, true, false), (Banners::Given, Some(0)));
        assert!(!d.ours(false) && d.place.clean());
    }
    #[test]
    fn given_back_from_outside_is_not_taken_for_the_user() {
        let mut d = Desk::new("outside and a note");
        d.place.set(1);
        d.share(true, true, false);
        // As `banners(true)` and then `banners(false)` leave it, before the thread has looked: a notification comes in first.
        d.place.bring_back();
        assert!(!d.ours(false), "Windows shows this one");
        assert_eq!(d.banners, Banners::Windows);
        assert_eq!(d.share(true, true, false), (Banners::Ours, Some(0)));
    }
    #[test]
    fn what_the_database_did_not_say_is_asked_again_a_few_times() {
        let (stamp, mut unsure) = (Some((5, 6)), 0);
        assert_eq!(settled(stamp, true, &mut unsure), stamp);
        assert_eq!(settled(stamp, false, &mut unsure), None);
        assert_eq!(settled(stamp, true, &mut unsure), stamp);
        assert_eq!([0; 4].map(|_| settled(stamp, false, &mut unsure).is_some()), [false, false, true, false]);
    }
    #[test]
    fn if_putting_them_away_keeps_us_quiet_too_they_go_back() {
        let mut d = Desk::new("trial");
        // Free before, and limited once they are away: that was our own doing.
        assert_eq!(d.share(true, true, false), (Banners::Ours, Some(0)));
        assert_eq!(d.share(true, true, true), (Banners::Given, None));
        assert!(d.place.clean());
        // Limited from the start says nothing about the switch.
        let mut d = Desk::new("trial limited");
        assert_eq!(d.share(true, true, true), (Banners::Ours, Some(0)));
        assert_eq!(d.share(true, true, true), (Banners::Ours, Some(0)));
    }
    #[test]
    fn a_start_gives_back_what_a_crash_left_and_quiet_of_the_user_stays() {
        let mut d = Desk::new("crash");
        d.place.set(5);
        assert!(d.place.put_away());
        assert_eq!(d.share(false, false, false), (Banners::Windows, Some(5)));
        assert!(d.place.clean());
        let mut d = Desk::new("theirs");
        d.place.set(0);
        assert_eq!(d.share(true, true, false), (Banners::Windows, Some(0)));
        assert_eq!(d.share(true, true, false), (Banners::Windows, Some(0)));
        assert!(!d.ours(false) && d.place.clean());
    }
    #[test]
    fn what_was_given_back_from_outside_is_taken_again() {
        let mut d = Desk::new("outside");
        d.place.set(1);
        d.share(true, true, false);
        // As `banners(true)` does it, from the shell on its way out, which then wishes them away once more.
        d.place.bring_back();
        assert_eq!(d.share(true, true, false), (Banners::Ours, Some(0)));
    }
    /// Names come from other programs.
    #[test]
    fn odd_app_ids_still_give_a_name() {
        for (id, name) in [("!", ""), ("a!b", "a"), ("...", "..."), ("x.y.", "y"), ("_8wekyb3d8bbwe!App", ""), ("A_b.C_d", "C_d"), ("é.ü", "ü")] {
            assert_eq!(plain(id), name, "{id:?}");
        }
        assert!(plain(&"a.".repeat(10_000)) == "a");
    }
    #[test]
    fn only_a_balloon_of_explorer_has_a_program_behind_it() {
        assert_eq!(behind("Some.App"), None);
        assert_eq!(behind(&format!("{BALLOON}Suave.Test.none")), None);
        assert_eq!(behind(""), None);
        assert_eq!(registered("Suave.Test.Nobody.Has.This", "DisplayName"), None);
    }
    #[test]
    fn a_name_that_points_into_a_library_is_read_from_it() {
        let said = spelled(r"@%SystemRoot%\system32\shell32.dll,-21769");
        assert!(!said.is_empty() && !said.starts_with('@'), "{said}");
        for plain in ["Mail", "", "@", "@no such thing,-1", "a@b"] {
            assert_eq!(spelled(plain), plain);
        }
    }
    #[test]
    fn whoever_shows_the_banners_themselves_looks_often() {
        assert_eq!(pace(true), SOON);
        assert!([LATER, AWAY].contains(&pace(false)));
    }
    #[test]
    fn a_moment_is_told_as_the_clock_on_the_wall() {
        let utc = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64;
        assert!((local((utc + 11_644_473_600) * 10_000_000) - now()).abs() <= 1);
    }
    #[test]
    fn whatever_a_program_calls_itself_gives_a_name_without_harm() {
        use crate::base::chaos::Dice;
        let parts = ["Microsoft", ".", "!", "_", "App", "{6D809377-6AF0-444B-8957-A3773F02200E}", "\\", "exe", "8wekyb3d8bbwe", "Ana", BALLOON, "@", ",", "-", "é", "9"];
        let mut d = Dice::new(20);
        for _ in 0..3000 {
            let id = d.words(&parts, 8);
            let name = plain(&id);
            assert!(name.chars().count() <= id.chars().count() + 1, "{id:?} is called {name:?}");
            let _ = (behind(&id), spelled(&id));
        }
    }
}
