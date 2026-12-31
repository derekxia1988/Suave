//! A newer version, from the releases on GitHub. Only asked for when somebody wants it. It is fetched into a new folder of its
//! own, checked against the SHA-256 beside it and against the version it names, and only then started with `--install`, which
//! puts it in the place of this copy (setup.rs).
//!
//! What is trusted: GitHub, reached by https with a certificate that Windows accepts, at github.com and the hosts it sends a
//! download on to. The checksum catches a file that was damaged or cut short on the way. Suave is not signed, so nothing here can
//! tell who has built a file.
//!
//! Everything here takes its time and is for a thread of its own.
use crate::base::release::{self, Url, Version};
use crate::setup;
use std::ffi::c_void;
use std::io::Write;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::Security::Cryptography::{BCryptGenRandom, BCryptHash, BCRYPT_SHA256_ALG_HANDLE, BCRYPT_USE_SYSTEM_PREFERRED_RNG};
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, FILE_SHARE_READ, FILE_SHARE_WRITE, VS_FIXEDFILEINFO};
use windows::Win32::System::Threading::{CREATE_BREAKAWAY_FROM_JOB, CREATE_NO_WINDOW};

/// Far more than Suave will ever need, and little enough to do no harm.
const MOST_EXE: u64 = 32 << 20;
const MOST_TEXT: u64 = 256 << 10;
const FOR_A_QUESTION: Duration = Duration::from_secs(30);
const FOR_THE_PROGRAM: Duration = Duration::from_secs(300);
const FOR_THE_INSTALLER: Duration = Duration::from_secs(120);
const HOPS: usize = 5;
/// Folders of earlier downloads that are older than this belong to nobody any more.
const LEFT_OVER: Duration = Duration::from_secs(600);
const FOLDER: &str = "suave-update-";
const DAY: i64 = 86_400;

const UNREACHED: &str = "GitHub could not be reached.";
pub(crate) const SLOW: &str = "GitHub took too long to answer.";
pub(crate) const NONE: &str = "There is no finished release to fetch.";
const ODD: &str = "GitHub gave an answer that was not expected.";
const CUT: &str = "The download was cut short.";
const DAMAGED: &str = "The download is damaged and was thrown away.";
const WRONG: &str = "The download is not the version it says it is.";
const DISK: &str = "The download could not be saved.";

/// Where to ask, and how to tell what has come. A test puts its own in.
pub struct Source {
    releases: String,
    trusted: fn(&str) -> Option<Url>,
    version_of: fn(&Path) -> Option<Version>,
    /// Where a download gets its folder.
    downloads: PathBuf,
}
impl Source {
    pub fn github() -> Source {
        Source { releases: release::RELEASES.into(), trusted: release::trusted, version_of, downloads: std::env::temp_dir() }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: Version,
    /// What has changed since the version that is here, one line for each thing.
    pub notes: Vec<String>,
}

/// The version of this program.
pub fn own() -> Version {
    let n = |s: &str| s.parse().unwrap_or(0);
    Version([n(env!("CARGO_PKG_VERSION_MAJOR")), n(env!("CARGO_PKG_VERSION_MINOR")), n(env!("CARGO_PKG_VERSION_PATCH"))])
}

// ---- Asking --------------------------------------------------------------------------------------------------------------------

struct Handle(*mut c_void);
impl Handle {
    fn new(h: *mut c_void) -> Result<Handle, &'static str> {
        if h.is_null() {
            Err(UNREACHED)
        } else {
            Ok(Handle(h))
        }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}
/// One question and its answer. Closed in this order.
struct Answer {
    request: Handle,
    _connection: Handle,
    _session: Handle,
    status: u32,
}
fn why(e: windows::core::Error) -> &'static str {
    if e.code().0 as u32 & 0xFFFF == ERROR_WINHTTP_TIMEOUT {
        SLOW
    } else {
        UNREACHED
    }
}
/// Ask for one address, and do not go where the answer sends: that is looked at first.
fn ask(url: &Url, verb: PCWSTR) -> Result<Answer, &'static str> {
    let agent = HSTRING::from(format!("Suave/{}", env!("CARGO_PKG_VERSION")));
    let (host, path) = (HSTRING::from(url.host.as_str()), HSTRING::from(url.path.as_str()));
    let secure = if url.secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
    // The path is sent as it is: it has come from GitHub ready to be sent.
    let flags = secure | WINHTTP_FLAG_ESCAPE_DISABLE | WINHTTP_FLAG_ESCAPE_DISABLE_QUERY;
    unsafe {
        let session = Handle::new(WinHttpOpen(&agent, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0))?;
        WinHttpSetTimeouts(session.0, 10_000, 10_000, 15_000, 15_000).map_err(why)?;
        let connection = Handle::new(WinHttpConnect(session.0, &host, url.port, 0))?;
        let request = Handle::new(WinHttpOpenRequest(connection.0, verb, &path, PCWSTR::null(), PCWSTR::null(), std::ptr::null(), flags))?;
        let set = |option: u32, value: u32| WinHttpSetOption(Some(request.0), option, Some(&value.to_le_bytes())).map_err(why);
        set(WINHTTP_OPTION_REDIRECT_POLICY, WINHTTP_OPTION_REDIRECT_POLICY_NEVER)?;
        set(WINHTTP_OPTION_DISABLE_FEATURE, WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION)?;
        if url.secure {
            set(WINHTTP_OPTION_ENABLE_FEATURE, WINHTTP_ENABLE_SSL_REVOCATION)?;
        }
        WinHttpSendRequest(request.0, None, None, 0, 0, 0).map_err(why)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(why)?;
        let status = number(&request, WINHTTP_QUERY_STATUS_CODE).ok_or(ODD)?;
        Ok(Answer { request, _connection: connection, _session: session, status })
    }
}
fn number(request: &Handle, which: u32) -> Option<u32> {
    let (mut n, mut size) = (0u32, 4u32);
    let which = which | WINHTTP_QUERY_FLAG_NUMBER;
    unsafe { WinHttpQueryHeaders(request.0, which, PCWSTR::null(), Some(&mut n as *mut u32 as _), &mut size, std::ptr::null_mut()) }.ok()?;
    Some(n)
}
/// Where the answer sends to.
fn onward(request: &Handle) -> Option<String> {
    let mut text = vec![0u16; 8192];
    let mut size = (text.len() * 2) as u32;
    unsafe { WinHttpQueryHeaders(request.0, WINHTTP_QUERY_LOCATION, PCWSTR::null(), Some(text.as_mut_ptr() as _), &mut size, std::ptr::null_mut()) }.ok()?;
    String::from_utf16(text.get(..size as usize / 2)?).ok()
}
/// The address in full: a server may say only where on itself something is.
fn whole(from: &Url, to: String) -> String {
    let scheme = if from.secure { "https:" } else { "http:" };
    match to.as_bytes() {
        [b'/', b'/', ..] => format!("{scheme}{to}"),
        [b'/', ..] => format!("{scheme}//{}:{}{to}", from.host, from.port),
        _ => to,
    }
}
fn sends_on(status: u32) -> bool {
    matches!(status, 301 | 302 | 303 | 307 | 308)
}
/// Fetch an address into `out`, going on only to addresses that are trusted, and no more than `most` bytes within `patience`.
/// `progress`: how many of 100 have come. Also how calendars of others are fetched (feeds.rs).
pub(crate) fn get(trusted: fn(&str) -> Option<Url>, address: &str, most: u64, patience: Duration, out: &mut dyn Write, progress: &mut dyn FnMut(u8)) -> Result<(), &'static str> {
    let until = Instant::now() + patience;
    let mut url = trusted(address).ok_or(ODD)?;
    for _ in 0..=HOPS {
        let answer = ask(&url, w!("GET"))?;
        match answer.status {
            200 => {}
            404 => return Err(NONE),
            s if sends_on(s) => {
                url = onward(&answer.request).and_then(|to| trusted(&whole(&url, to))).ok_or(ODD)?;
                continue;
            }
            _ => return Err(ODD),
        }
        let length = number(&answer.request, WINHTTP_QUERY_CONTENT_LENGTH).map(u64::from);
        if length.is_some_and(|n| n > most) {
            return Err(ODD);
        }
        let (mut buffer, mut total) = (vec![0u8; 32 << 10], 0u64);
        loop {
            let mut n = 0;
            unsafe { WinHttpReadData(answer.request.0, buffer.as_mut_ptr() as _, buffer.len() as u32, &mut n) }.map_err(why)?;
            if n == 0 {
                break;
            }
            total += u64::from(n);
            if total > most {
                return Err(ODD);
            }
            if Instant::now() > until {
                return Err(SLOW);
            }
            out.write_all(&buffer[..n as usize]).map_err(|_| DISK)?;
            if let Some(all) = length.filter(|n| *n > 0) {
                progress((total * 100 / all).min(100) as u8);
            }
        }
        return if length.is_some_and(|n| n != total) { Err(CUT) } else { Ok(()) };
    }
    Err(ODD)
}
fn text(src: &Source, address: &str) -> Result<String, &'static str> {
    let mut all = vec![];
    get(src.trusted, address, MOST_TEXT, FOR_A_QUESTION, &mut all, &mut |_| {})?;
    Ok(String::from_utf8_lossy(&all).into_owned())
}
/// GitHub sends ".../latest" on to the tag of the newest release. That is all there is to read, and nothing is followed.
fn newest(src: &Source) -> Result<Version, &'static str> {
    let url = (src.trusted)(&format!("{}/latest", src.releases)).ok_or(ODD)?;
    let answer = ask(&url, w!("HEAD"))?;
    match answer.status {
        404 => Err(NONE),
        s if sends_on(s) => onward(&answer.request).and_then(|to| release::tag(&to, &src.releases)).ok_or(NONE),
        _ => Err(ODD),
    }
}
fn file(src: &Source, version: Version, name: &str) -> String {
    format!("{}/download/v{version}/{name}", src.releases)
}
/// Is there a newer release than `have`? What has changed comes with it, as far as the release says.
pub fn look(src: &Source, have: Version) -> Result<Option<Release>, &'static str> {
    sweep(&src.downloads, LEFT_OVER);
    let version = newest(src)?;
    if version <= have {
        return Ok(None);
    }
    let notes = text(src, &file(src, version, "CHANGELOG.md")).map(|all| release::notes(&all, have, version)).unwrap_or_default();
    Ok(Some(Release { version, notes }))
}
/// The look of the day, for those who have chosen it: at most one in 24 hours, also when Suave was started anew in between. What
/// was found is written down with the time, so that it is still known then. `now` is in seconds.
pub fn daily(src: &Source, noted: &Path, now: i64, have: Version) -> Option<Release> {
    let last = std::fs::read_to_string(noted).unwrap_or_default();
    let mut words = last.split_whitespace();
    // Two builds can share their settings but look for releases in different repositories.
    let here = words.next() == Some(src.releases.as_str());
    let when = words.next().and_then(|w| w.parse::<i64>().ok());
    // A time that is still to come was written by a clock that was wrong.
    if here && when.is_some_and(|t| (t..t.saturating_add(DAY)).contains(&now)) {
        let version = words.next().and_then(Version::read).filter(|v| *v > have)?;
        return Some(Release { version, notes: vec![] });
    }
    let found = look(src, have).ok()?;
    let version = found.as_ref().map_or(have, |r| r.version);
    if noted.parent().is_some_and(|d| std::fs::create_dir_all(d).is_ok()) {
        let _ = std::fs::write(noted, format!("{} {now} {version}", src.releases));
    }
    found
}

// ---- Fetching and checking -----------------------------------------------------------------------------------------------------

/// The program of a release, fetched and checked. There is no other way to get one, and nothing else is ever started. It stays
/// open for reading only until then, so that nobody can change it in between.
#[derive(Debug)]
pub struct Checked {
    exe: PathBuf,
    held: Option<std::fs::File>,
    started: bool,
}
impl Checked {
    #[cfg(test)]
    #[cfg_attr(coverage_nightly, coverage(off))]
    pub fn exe(&self) -> &Path {
        &self.exe
    }
}
impl Drop for Checked {
    fn drop(&mut self) {
        self.held = None;
        if !self.started {
            let _ = std::fs::remove_file(&self.exe);
            let _ = self.exe.parent().map(std::fs::remove_dir);
        }
    }
}
fn random() -> Result<u64, &'static str> {
    let mut b = [0; 8];
    unsafe { BCryptGenRandom(None, &mut b, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.ok().map_err(|_| DISK)?;
    Ok(u64::from_le_bytes(b))
}
fn sha256(data: &[u8]) -> Option<[u8; 32]> {
    let mut out = [0; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut out) }.is_ok().then_some(out)
}
/// What earlier downloads have left behind: only our file in a folder of our name, and the folder if that was all of it.
fn sweep(downloads: &Path, older: Duration) {
    let Ok(all) = std::fs::read_dir(downloads) else { return };
    for e in all.flatten() {
        let ours = e.file_name().to_string_lossy().starts_with(FOLDER) && e.file_type().is_ok_and(|t| t.is_dir());
        if ours && e.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|age| age >= older)) {
            let _ = std::fs::remove_file(e.path().join("suave.exe"));
            let _ = std::fs::remove_dir(e.path());
        }
    }
}
/// Fetch the program of this release, which has to be newer than `have`: never back to an older one.
pub fn fetch(src: &Source, version: Version, have: Version, progress: &mut dyn FnMut(u8)) -> Result<Checked, &'static str> {
    if version <= have {
        return Err("That is not newer than what you have.");
    }
    sweep(&src.downloads, LEFT_OVER);
    let right = release::checksum(&text(src, &file(src, version, "suave.exe.sha256"))?).ok_or(DAMAGED)?;
    // New every time, so that nothing that lies there already is taken for ours, and nothing lies beside it that it could load.
    let folder = src.downloads.join(format!("{FOLDER}{:016x}", random()?));
    std::fs::create_dir(&folder).map_err(|_| DISK)?;
    // From here on it is thrown away unless it turns out well.
    let mut checked = Checked { exe: folder.join("suave.exe"), held: None, started: false };
    let mut out = std::fs::File::create_new(&checked.exe).map_err(|_| DISK)?;
    // From here to the start there is always a handle on the file, so that neither it nor its folder can be moved away and
    // another put in its place.
    let open = |share: u32| std::fs::OpenOptions::new().read(true).share_mode(share).open(&checked.exe).map_err(|_| DISK);
    let pinned = open(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0)?;
    get(src.trusted, &file(src, version, "suave.exe"), MOST_EXE, FOR_THE_PROGRAM, &mut out, progress)?;
    out.sync_all().map_err(|_| DISK)?;
    drop(out);
    let held = open(FILE_SHARE_READ.0)?;
    drop(pinned);
    // Before the file was in it, somebody could have made the folder a way to another place, and turn that way elsewhere later.
    let real = std::fs::canonicalize(&src.downloads).ok().zip(folder.file_name()).map(|(all, ours)| all.join(ours).join("suave.exe"));
    if std::fs::canonicalize(&checked.exe).ok() != real {
        return Err(DISK);
    }
    // Read through the handle that stays open: these are the bytes that will be started.
    let mut all = vec![];
    std::io::Read::read_to_end(&mut &held, &mut all).map_err(|_| DISK)?;
    if sha256(&all) != Some(right) {
        return Err(DAMAGED);
    }
    if (src.version_of)(&checked.exe) != Some(version) {
        return Err(WRONG);
    }
    checked.held = Some(held);
    Ok(checked)
}
/// The version a program names in its own resources.
pub fn version_of(exe: &Path) -> Option<Version> {
    let path = HSTRING::from(exe);
    unsafe {
        let size = GetFileVersionInfoSizeW(&path, None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(&path, None, size, data.as_mut_ptr() as _).ok()?;
        let (mut at, mut n) = (std::ptr::null_mut(), 0);
        if !VerQueryValueW(data.as_ptr() as _, w!("\\"), &mut at, &mut n).as_bool() || (n as usize) < size_of::<VS_FIXEDFILEINFO>() {
            return None;
        }
        let v = std::ptr::read_unaligned(at as *const VS_FIXEDFILEINFO);
        Some(Version([v.dwProductVersionMS >> 16, v.dwProductVersionMS & 0xFFFF, v.dwProductVersionLS >> 16]))
    }
}
const MOMENT: Duration = Duration::from_millis(1500);
const TRIES: usize = 8;
/// Will it be the same however often one asks? That is so where somebody has decided it. Anything else may be gone in a moment: the file
/// is only just written, and whoever guards this computer looks into it first and holds it until then.
pub(crate) fn for_good(error: i32) -> bool {
    matches!(error, 225 | 226 | 740 | 1260 | 4550..=4580 | 4582 | 4583)
}
pub(crate) fn patiently<T>(mut start: impl FnMut() -> Result<T, i32>, mut wait: impl FnMut()) -> Result<T, i32> {
    let mut last = start();
    for _ in 1..TRIES {
        if !last.as_ref().is_err_and(|n| !for_good(*n)) {
            break;
        }
        wait();
        last = start();
    }
    last
}
/// Why Windows does not start a program, in words, and with the number, for that is what one can look for.
fn refused(error: i32) -> &'static str {
    match error {
        // The file is not signed, and Windows knows too little of it: that is what these say.
        4551 | 4556..=4559 | 4580..=4583 => format!("Smart App Control of Windows blocks the new one ({error}).").leak(),
        1260 => "A rule of your organisation blocks the new one.",
        225 | 226 => "Your virus scanner blocks the new one.",
        5 => "Windows or your virus scanner does not let the new one start (5).",
        0 => "Windows did not start the new one.",
        n => format!("Windows did not start the new one (error {n}).").leak(),
    }
}
/// Start it with `--install`, which ends the copies that run, puts this one in their place and starts it. `waits`: we stay to hear
/// how it went and must not be ended with the others.
pub fn install(mut checked: Checked, waits: bool) -> Result<Child, &'static str> {
    let start = |flags: u32| {
        let mut how = Command::new(&checked.exe);
        how.arg("--install").creation_flags(flags);
        if !waits {
            // Nobody reads along, and there is nothing to hand on: what a console has left behind in us when it was closed is no longer
            // valid, and Windows would refuse to start anything with it (error 6).
            how.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        }
        if let Some(home) = std::env::var_os("USERPROFILE") {
            how.current_dir(home);
        }
        if waits {
            how.env(setup::WAITS, std::process::id().to_string());
        }
        how.spawn()
    };
    // Out of the job of the task that started us, where there is one, so that it outlives us.
    let once = || start(CREATE_NO_WINDOW.0 | CREATE_BREAKAWAY_FROM_JOB.0).or_else(|_| start(CREATE_NO_WINDOW.0)).map_err(|e| e.raw_os_error().unwrap_or(0));
    let child = patiently(once, || std::thread::sleep(MOMENT));
    let child = child.map_err(refused)?;
    checked.started = true;
    Ok(child)
}

// ---- suave --update ------------------------------------------------------------------------------------------------------------

/// The lines of the console; `installed`: the version of the installed copy. `put` installs what was fetched and says which
/// version is there afterwards.
fn command_with(src: &Source, installed: Option<Version>, say: &mut dyn FnMut(&str), put: &mut dyn FnMut(Checked) -> Result<Version, &'static str>) -> Result<(), &'static str> {
    let Some(have) = installed else {
        say("  Suave is not installed, so there is nothing to update. \"suave --install\" installs this one.");
        return Err("");
    };
    say("  Looking for a new version ...");
    let Some(new) = look(src, have)? else {
        say(&format!("  You have the newest: Suave {have}."));
        return Ok(());
    };
    say(&format!("  Suave {have} is installed, {} is out.", new.version));
    const SHOWN: usize = 6;
    new.notes.iter().take(SHOWN).for_each(|n| say(&format!("    - {n}")));
    if new.notes.len() > SHOWN {
        say(&format!("    and {} more, on {}", new.notes.len() - SHOWN, src.releases));
    }
    say(&format!("  Fetching Suave {} ...", new.version));
    let checked = fetch(src, new.version, have, &mut |_| {})?;
    let now = put(checked)?;
    say(&format!("  Suave {now} runs now. Your settings are as they were."));
    Ok(())
}
/// Wait for the installer, but not for ever.
pub fn ended(mut child: Child) -> Result<ExitStatus, &'static str> {
    let until = Instant::now() + FOR_THE_INSTALLER;
    while Instant::now() < until {
        if let Some(how) = child.try_wait().map_err(|_| "The installer did not come back.")? {
            return Ok(how);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err("The installer does not answer.")
}
/// `suave --update`: the same as the About page, on the console. Says with what code to end.
pub fn command() -> i32 {
    let place = setup::place();
    let installed = version_of(&place);
    if installed.is_none() && place.exists() {
        // Guessing a version could put an older one in its place.
        setup::say("  The installed Suave does not say which version it is, so nothing is changed. The install line repairs it.");
        return 1;
    }
    let mut put = |checked| {
        let done = ended(install(checked, true)?)?;
        if !done.success() {
            return Err("That did not work; the lines above say why.");
        }
        version_of(&place).ok_or("The installed program cannot be read.")
    };
    match command_with(&Source::github(), installed, &mut |line| setup::say(line), &mut put) {
        Ok(()) => 0,
        Err(e) => {
            if !e.is_empty() {
                setup::say(&format!("  {e}"));
            }
            1
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use std::io::Read;
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    /// A web server of a few lines on this computer: what to answer for which path, and which paths were asked.
    struct Web {
        base: String,
        asked: Arc<Mutex<Vec<String>>>,
        answers: Arc<Mutex<Vec<(String, u32, String, Vec<u8>)>>>,
    }
    impl Web {
        fn new() -> Web {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
            let asked: Arc<Mutex<Vec<String>>> = Default::default();
            let answers: Arc<Mutex<Vec<(String, u32, String, Vec<u8>)>>> = Default::default();
            let (log, table) = (asked.clone(), answers.clone());
            std::thread::spawn(move || {
                for mut c in listener.incoming().flatten() {
                    let (mut head, mut b) = (vec![], [0; 1024]);
                    while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                        match c.read(&mut b) {
                            Ok(0) | Err(_) => break,
                            Ok(n) => head.extend_from_slice(&b[..n]),
                        }
                    }
                    let head = String::from_utf8_lossy(&head).into_owned();
                    let mut words = head.split_whitespace();
                    let (verb, path) = (words.next().unwrap_or_default(), words.next().unwrap_or_default());
                    log.lock().unwrap().push(path.to_owned());
                    let found = table.lock().unwrap().iter().rev().find(|a| a.0 == path).cloned();
                    let (_, status, header, body) = found.unwrap_or((String::new(), 404, String::new(), b"no".to_vec()));
                    let mut out = format!("HTTP/1.1 {status} X\r\nConnection: close\r\n{header}");
                    // An answer may claim more than it sends.
                    if !header.contains("Content-Length") {
                        out += &format!("Content-Length: {}\r\n", body.len());
                    }
                    let mut out = (out + "\r\n").into_bytes();
                    if verb != "HEAD" {
                        out.extend(body);
                    }
                    let _ = c.write_all(&out);
                }
            });
            Web { base, asked, answers }
        }
        fn on(&self, path: &str, status: u32, header: &str, body: &[u8]) {
            self.answers.lock().unwrap().push((path.into(), status, header.into(), body.into()));
        }
        fn send_on(&self, path: &str, to: &str) {
            let to = if to.starts_with('/') { format!("{}{to}", self.base) } else { to.into() };
            self.on(path, 302, &format!("Location: {to}\r\n"), b"");
        }
        /// A release of `version` whose program is `exe`, sent on from one address to another as GitHub does it.
        fn release(&self, version: &str, exe: &[u8], sum: &str) {
            self.send_on("/r/latest", &format!("/r/tag/v{version}"));
            for (name, body) in [("suave.exe", exe), ("suave.exe.sha256", sum.as_bytes()), ("CHANGELOG.md", b"## 9.0.0\n- Later\n## 0.2.0\n- Lighter\n## 0.1.0\n- First\n")] {
                self.send_on(&format!("/r/download/v{version}/{name}"), &format!("/cdn/{version}/{name}?sig=a%3Db&se=1"));
                self.on(&format!("/cdn/{version}/{name}?sig=a%3Db&se=1"), 200, "", body);
            }
        }
        fn source(&self, downloads: &Path) -> Source {
            fn local(s: &str) -> Option<Url> {
                let rest = s.strip_prefix("http://127.0.0.1:")?;
                let (port, path) = rest.split_at(rest.find('/')?);
                Some(Url { secure: false, host: "127.0.0.1".into(), port: port.parse().ok()?, path: path.into() })
            }
            /// The pretend program says its version in its first words.
            fn pretend(exe: &Path) -> Option<Version> {
                std::fs::read_to_string(exe).ok()?.split_whitespace().nth(1).and_then(Version::read)
            }
            Source { releases: format!("{}/r", self.base), trusted: local, version_of: pretend, downloads: downloads.into() }
        }
    }
    /// A folder that vanishes with it.
    struct Folder(PathBuf);
    impl Folder {
        fn new() -> Folder {
            let f = std::env::temp_dir().join(format!("suave-test-update-{:016x}", random().unwrap()));
            std::fs::create_dir_all(&f).unwrap();
            Folder(f)
        }
        fn count(&self) -> usize {
            std::fs::read_dir(&self.0).unwrap().count()
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    const EXE: &[u8] = b"suave 0.2.0 and the rest of a program";
    fn sum(data: &[u8]) -> String {
        sha256(data).unwrap().iter().map(|b| format!("{b:02x}")).collect::<String>() + "  suave.exe\n"
    }
    fn v(s: &str) -> Version {
        Version::read(s).unwrap()
    }

    #[test]
    fn windows_counts_the_sha256_right() {
        assert_eq!(sum(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  suave.exe\n");
    }
    #[test]
    fn a_program_says_its_version() {
        // Every Windows has this one, and it names a version.
        let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join(r"System32\kernel32.dll");
        assert!(version_of(&system).is_some_and(|v| v.0[0] >= 10));
        assert_eq!(version_of(Path::new(r"C:\no\such\file.exe")), None);
    }
    #[test]
    fn a_newer_one_is_found_and_an_older_one_is_not() {
        let (web, f) = (Web::new(), Folder::new());
        web.release("0.2.0", EXE, &sum(EXE));
        let src = web.source(&f.0);
        let new = look(&src, v("0.1.0")).unwrap().unwrap();
        assert_eq!((new.version, new.notes), (v("0.2.0"), vec!["Lighter".to_owned()]));
        // The newest itself, and one from the future: never back.
        for have in ["0.2.0", "0.10.0", "1.0.0"] {
            assert_eq!(look(&src, v(have)), Ok(None), "{have}");
        }
        assert_eq!(fetch(&src, v("0.2.0"), v("0.2.0"), &mut |_| {}).unwrap_err(), "That is not newer than what you have.");
    }
    #[test]
    fn a_checked_program_is_the_one_that_was_served_and_cannot_be_changed() {
        let (web, f) = (Web::new(), Folder::new());
        web.release("0.2.0", EXE, &sum(EXE));
        let mut seen = vec![];
        let checked = fetch(&web.source(&f.0), v("0.2.0"), v("0.1.0"), &mut |p| seen.push(p)).unwrap();
        assert_eq!((std::fs::read(checked.exe()).unwrap().as_slice(), seen.last(), f.count()), (EXE, Some(&100), 1));
        assert!(std::fs::write(checked.exe(), "other").is_err() && std::fs::remove_file(checked.exe()).is_err());
        // Nor can its folder be moved away to make room for another.
        assert!(std::fs::rename(checked.exe().parent().unwrap(), f.0.join("moved")).is_err());
        // What is never started is thrown away.
        drop(checked);
        assert_eq!(f.count(), 0);
    }
    #[test]
    fn nothing_that_is_wrong_is_kept() {
        let fails = |web: &Web, f: &Folder| {
            let e = fetch(&web.source(&f.0), v("0.2.0"), v("0.1.0"), &mut |_| {}).unwrap_err();
            assert_eq!(f.count(), 0, "{e}");
            e
        };
        let f = Folder::new();
        // Another file than the checksum was made of.
        let web = Web::new();
        web.release("0.2.0", b"suave 0.2.0 tampered with", &sum(EXE));
        assert_eq!(fails(&web, &f), DAMAGED);
        // No checksum in it.
        let web = Web::new();
        web.release("0.2.0", EXE, "<html>sorry</html>");
        assert_eq!(fails(&web, &f), DAMAGED);
        // An old program under a new tag.
        let web = Web::new();
        web.release("0.2.0", b"suave 0.1.0 and the rest", &sum(b"suave 0.1.0 and the rest"));
        assert_eq!(fails(&web, &f), WRONG);
        // Cut short.
        let web = Web::new();
        web.release("0.2.0", EXE, &sum(EXE));
        web.on("/cdn/0.2.0/suave.exe?sig=a%3Db&se=1", 200, "Content-Length: 5000\r\n", EXE);
        assert!([CUT, UNREACHED].contains(&fails(&web, &f)));
        // Too large, as it says itself.
        let web = Web::new();
        web.release("0.2.0", EXE, &sum(EXE));
        web.on("/cdn/0.2.0/suave.exe?sig=a%3Db&se=1", 200, &format!("Content-Length: {}\r\n", MOST_EXE + 1), EXE);
        assert_eq!(fails(&web, &f), ODD);
        // Sent somewhere else.
        for to in ["https://evil.example/suave.exe", "http://github.com/suave.exe", "file:///C:/Windows/System32/cmd.exe", "/r/download/v0.2.0/suave.exe"] {
            let web = Web::new();
            web.release("0.2.0", EXE, &sum(EXE));
            web.send_on("/r/download/v0.2.0/suave.exe", to);
            assert_eq!(fails(&web, &f), ODD, "{to}");
        }
    }
    #[test]
    fn answers_that_say_nothing_are_errors() {
        let (web, f) = (Web::new(), Folder::new());
        assert_eq!(look(&web.source(&f.0), v("0.1.0")), Err(NONE));
        // Where there is no release, GitHub sends on to the list of them.
        web.send_on("/r/latest", "/r");
        assert_eq!(look(&web.source(&f.0), v("0.1.0")), Err(NONE));
        web.on("/r/latest", 500, "", b"");
        assert_eq!(look(&web.source(&f.0), v("0.1.0")), Err(ODD));
        // A newer one without notes is still a newer one.
        web.send_on("/r/latest", "/r/tag/v0.2.0");
        assert_eq!(look(&web.source(&f.0), v("0.1.0")), Ok(Some(Release { version: v("0.2.0"), notes: vec![] })));
        // Nobody there.
        let gone = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let mut src = web.source(&f.0);
        src.releases = format!("http://127.0.0.1:{gone}/r");
        assert!(look(&src, v("0.1.0")).is_err());
    }
    #[test]
    fn a_daily_check_from_another_build_is_not_an_update() {
        let (web, f) = (Web::new(), Folder::new());
        web.release("0.2.0", EXE, &sum(EXE));
        let (src, noted) = (web.source(&f.0), f.0.join("looked"));
        for other in ["100 9.9.9", "https://github.com/Other/Suave/releases 100 9.9.9"] {
            std::fs::write(&noted, other).unwrap();
            assert_eq!(daily(&src, &noted, 101, v("0.1.0")).unwrap().version, v("0.2.0"));
        }
    }
    #[test]
    fn the_look_of_the_day_is_one_a_day() {
        let (web, f) = (Web::new(), Folder::new());
        web.release("0.2.0", EXE, &sum(EXE));
        let (src, noted) = (web.source(&f.0), f.0.join("home").join("looked"));
        let asks = || web.asked.lock().unwrap().iter().filter(|p| *p == "/r/latest").count();
        assert_eq!(daily(&src, &noted, 1_000_000, v("0.1.0")).unwrap().version, v("0.2.0"));
        assert_eq!(asks(), 1);
        // Later that day, as after a restart: known without asking.
        assert_eq!(daily(&src, &noted, 1_000_000 + DAY - 1, v("0.1.0")), Some(Release { version: v("0.2.0"), notes: vec![] }));
        // Once it is here there is nothing to say.
        assert_eq!(daily(&src, &noted, 1_000_100, v("0.2.0")), None);
        assert_eq!(asks(), 1);
        // The next day, and after a clock that was wrong.
        assert!(daily(&src, &noted, 1_000_000 + DAY, v("0.1.0")).is_some());
        assert!(daily(&src, &noted, 5, v("0.1.0")).is_some());
        assert_eq!(asks(), 3);
        // What could not be asked is asked again, and not written down.
        std::fs::remove_file(&noted).unwrap();
        web.on("/r/latest", 500, "", b"");
        assert_eq!(daily(&src, &noted, 2_000_000, v("0.1.0")), None);
        assert!(!noted.exists());
    }
    #[test]
    fn old_downloads_are_swept_and_nothing_else() {
        let f = Folder::new();
        for d in [format!("{FOLDER}one"), format!("{FOLDER}two"), "theirs".into()] {
            std::fs::create_dir(f.0.join(&d)).unwrap();
            std::fs::write(f.0.join(&d).join("suave.exe"), "x").unwrap();
        }
        std::fs::write(f.0.join(format!("{FOLDER}two")).join("kept.txt"), "x").unwrap();
        sweep(&f.0, Duration::from_secs(60));
        assert_eq!(f.count(), 3);
        sweep(&f.0, Duration::ZERO);
        assert!(!f.0.join(format!("{FOLDER}one")).exists() && f.0.join("theirs").join("suave.exe").exists());
        assert!(f.0.join(format!("{FOLDER}two")).join("kept.txt").exists() && !f.0.join(format!("{FOLDER}two")).join("suave.exe").exists());
    }
    #[test]
    fn the_console_says_what_happens() {
        let (web, f) = (Web::new(), Folder::new());
        web.release("0.2.0", EXE, &sum(EXE));
        let src = web.source(&f.0);
        let run = |installed: Option<&str>| {
            let (mut lines, mut put) = (vec![], 0);
            let done = command_with(&src, installed.map(v), &mut |l| lines.push(l.trim().to_owned()), &mut |c| {
                assert_eq!(std::fs::read(c.exe()).unwrap(), EXE);
                put += 1;
                Ok(v("0.2.0"))
            });
            (done.is_ok(), lines.join("\n"), put)
        };
        let (ok, said, put) = run(None);
        assert!(!ok && put == 0 && said.contains("not installed"), "{said}");
        let (ok, said, put) = run(Some("0.2.0"));
        assert!(ok && put == 0 && said.contains("You have the newest: Suave 0.2.0."), "{said}");
        let (ok, said, put) = run(Some("0.1.0"));
        assert!(ok && put == 1, "{said}");
        for line in ["Suave 0.1.0 is installed, 0.2.0 is out.", "- Lighter", "Suave 0.2.0 runs now."] {
            assert!(said.contains(line), "{said}");
        }
    }
    /// The whole way with a program that only writes down what it was asked, given by SUAVE_PRETEND: fetched from this computer,
    /// checked, started with --install and waited for. It must do nothing but that.
    #[test]
    #[ignore]
    fn a_pretend_program_is_fetched_and_started() {
        let exe = std::fs::read(std::env::var_os("SUAVE_PRETEND").expect("SUAVE_PRETEND")).unwrap();
        let (web, f) = (Web::new(), Folder::new());
        web.release("0.2.0", &exe, &sum(&exe));
        let mut src = web.source(&f.0);
        src.version_of = version_of;
        let checked = fetch(&src, v("0.2.0"), v("0.1.0"), &mut |_| {}).unwrap();
        assert!(install(checked, true).unwrap().wait().unwrap().success());
    }
    #[test]
    fn why_windows_does_not_start_it_is_said() {
        for n in [4551, 4556, 4580, 4581, 4582] {
            assert!(refused(n).starts_with("Smart App Control") && refused(n).contains(&n.to_string()), "{n}");
        }
        assert!(refused(225).contains("virus scanner") && refused(1260).contains("organisation") && refused(740).contains("740"));
        // All of it fits in the one line there is.
        assert!([0, 5, 32, 225, 740, 1260, 4580].into_iter().all(|n| refused(n).len() <= 70));
    }
    /// The two scripts stop with the same clear words at the same numbers.
    #[test]
    fn the_scripts_know_every_number_of_smart_app_control() {
        for script in [include_str!("../../install.ps1"), include_str!("../../uninstall.ps1")] {
            for n in (4540..4600).chain([225, 226, 1260]) {
                let smart = refused(n).starts_with("Smart App Control");
                let known = script.lines().any(|l| l.contains("$_ -in") && l.contains(&n.to_string())) || script.contains(&format!("{n} {{ 'A rule"));
                assert!(known || !smart, "{n}");
            }
        }
    }
    #[test]
    fn a_file_that_is_still_looked_at_is_started_when_it_is_free() {
        // Held for three tries, by the scanner or by anybody else.
        for n in [5, 32, 1224, 4581] {
            let (mut tries, mut waits) = (0, 0);
            let how = patiently(
                || {
                    tries += 1;
                    if tries > 3 {
                        Ok(tries)
                    } else {
                        Err(n)
                    }
                },
                || waits += 1,
            );
            assert_eq!((how, waits), (Ok(4), 3));
        }
        // What was decided is not asked again, and nothing is asked for ever.
        for (n, most) in [(225, 1), (1260, 1), (4551, 1), (4580, 1), (32, TRIES)] {
            let mut tries = 0;
            assert_eq!(
                patiently(
                    || {
                        tries += 1;
                        Err::<(), _>(n)
                    },
                    || ()
                ),
                Err(n)
            );
            assert_eq!(tries, most);
        }
    }
    /// Whoever was started from a console, as the install line does it, and has let go of it. Only a process of its own can be that, so
    /// this starts itself once more, with a console that is not seen.
    #[test]
    fn it_also_starts_from_a_copy_that_has_let_go_of_its_console() {
        use windows::Win32::System::Console::{
            AttachConsole, FreeConsole, GetStdHandle, SetStdHandle, ATTACH_PARENT_PROCESS, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
        };
        const SAY: &str = "SUAVE_TEST_LET_GO";
        let harmless = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join(r"System32\where.exe");
        if let Some(said) = std::env::var_os(SAY).map(PathBuf::from) {
            let trial = |full: bool| {
                // Into the console of the shell that started us, as Suave does it, with nothing from before.
                unsafe {
                    let _ = FreeConsole();
                    for which in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
                        SetStdHandle(which, Default::default()).unwrap();
                    }
                    AttachConsole(ATTACH_PARENT_PROCESS).unwrap();
                    assert!(GetStdHandle(STD_OUTPUT_HANDLE).is_ok_and(|h| !h.is_invalid()));
                }
                if full {
                    crate::os::leave_console();
                } else {
                    // As it was: the console goes, and its handles stay behind.
                    let _ = unsafe { FreeConsole() };
                }
                let plain = Command::new(&harmless).creation_flags(CREATE_NO_WINDOW.0).spawn().map(|mut c| c.wait().is_ok()).map_err(|e| e.raw_os_error());
                let folder = said.with_extension(format!("{full}"));
                std::fs::create_dir_all(&folder).unwrap();
                let exe = folder.join("suave.exe");
                std::fs::copy(&harmless, &exe).unwrap();
                let ours = install(Checked { exe, held: None, started: false }, false).map(|c| ended(c).is_ok());
                let _ = std::fs::remove_dir_all(&folder);
                format!("{plain:?} {ours:?}\n")
            };
            // A file to write into is not of the console, and stays.
            let log = std::fs::File::create(said.with_extension("log")).unwrap();
            let own = windows::Win32::Foundation::HANDLE(std::os::windows::io::AsRawHandle::as_raw_handle(&log));
            let mut all = trial(false) + &trial(true);
            unsafe { SetStdHandle(STD_ERROR_HANDLE, own) }.unwrap();
            crate::os::leave_console();
            all += &format!("{}\n", unsafe { GetStdHandle(STD_ERROR_HANDLE) } == Ok(own));
            drop(log);
            let _ = std::fs::remove_file(said.with_extension("log"));
            std::fs::write(&said, all).unwrap();
            return;
        }
        let said = std::env::temp_dir().join(format!("suave-let-go-{}", std::process::id()));
        std::env::set_var(SAY, &said);
        let me = std::env::current_exe().unwrap();
        let shell = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join(r"System32\cmd.exe");
        let line = format!("/c \"\"{}\" --exact os::update::tests::it_also_starts_from_a_copy_that_has_let_go_of_its_console\"", me.display());
        let child = crate::os::taskbar::start(&shell, &line).unwrap();
        std::env::remove_var(SAY);
        unsafe { windows::Win32::System::Threading::WaitForSingleObject(*child, 60_000) };
        let how = std::fs::read_to_string(&said).unwrap_or_default();
        let _ = std::fs::remove_file(&said);
        // First the trap itself, without which this would prove nothing, and the updater that does not fall into it. Then with nothing
        // left behind, where anything starts.
        assert_eq!(how, "Err(Some(6)) Ok(true)\nOk(true) Ok(true)\ntrue\n");
    }
    /// Asks the real GitHub for the newest version, as a click on "Look for a new version" does, from a thread as small as ours.
    #[test]
    #[ignore]
    fn github_says_which_version_is_the_newest() {
        let t = std::thread::Builder::new().stack_size(256 << 10).spawn(|| look(&Source::github(), v("0.0.1")));
        let new = t.unwrap().join().unwrap().unwrap().unwrap();
        println!("{new:?}");
        assert!(new.version >= v("0.1.0"));
    }
    #[test]
    fn it_asks_github_for_what_is_newer_than_itself() {
        let src = Source::github();
        assert_eq!((src.releases.as_str(), src.downloads), (release::RELEASES, std::env::temp_dir()));
        assert_eq!((src.trusted)("http://127.0.0.1:1/r"), None);
        assert_eq!(own().to_string(), env!("CARGO_PKG_VERSION"));
    }
    #[test]
    fn taking_too_long_is_not_the_same_as_nobody_there() {
        let said = |code: u32| why(windows::core::Error::from_hresult(windows::core::HRESULT(code as i32)));
        assert_eq!((said(0x8007_2EE2), said(0x8007_2EE7), said(0x8000_4005)), (SLOW, UNREACHED, UNREACHED));
    }
    #[test]
    fn a_download_is_held_to_its_size_and_its_time() {
        /// A place with no room left.
        struct Full;
        impl Write for Full {
            fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
                Err(std::io::ErrorKind::StorageFull.into())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let web = Web::new();
        let trusted = web.source(Path::new("")).trusted;
        let body = vec![7u8; 100_000];
        web.on("/said", 200, "", &body);
        // The header only keeps the server from saying how long it is.
        web.on("/unsaid", 200, "X-No: Content-Length\r\n", &body);
        web.on("/gone", 410, "", b"");
        web.send_on("/round", "/round");
        let fetch = |path: &str, most: u64, patience: Duration, out: &mut dyn Write| {
            let mut steps = vec![];
            let done = get(trusted, &format!("{}{path}", web.base), most, patience, out, &mut |p| steps.push(p));
            (done, steps)
        };
        let mut all = vec![];
        let (done, steps) = fetch("/said", 100_000, FOR_A_QUESTION, &mut all);
        assert_eq!((done, all.len(), steps.last()), (Ok(()), 100_000, Some(&100)));
        assert!(steps.windows(2).all(|w| w[0] <= w[1]));
        // Without a length there is nothing to say about how far it is.
        all.clear();
        assert_eq!((fetch("/unsaid", 100_000, FOR_A_QUESTION, &mut all), all.len()), ((Ok(()), vec![]), 100_000));
        for path in ["/said", "/unsaid"] {
            let mut all = vec![];
            assert_eq!(fetch(path, 99_999, FOR_A_QUESTION, &mut all).0, Err(ODD), "{path}");
            assert!(all.len() < 100_000);
        }
        assert_eq!(fetch("/said", 100_000, Duration::ZERO, &mut vec![]).0, Err(SLOW));
        assert_eq!(fetch("/said", 100_000, FOR_A_QUESTION, &mut Full).0, Err(DISK));
        assert_eq!(fetch("/gone", 100, FOR_A_QUESTION, &mut vec![]).0, Err(ODD));
        assert_eq!(fetch("/none", 100, FOR_A_QUESTION, &mut vec![]).0, Err(NONE));
        // Sent round in a circle, it gives up.
        let before = web.asked.lock().unwrap().len();
        assert_eq!(fetch("/round", 100, FOR_A_QUESTION, &mut vec![]).0, Err(ODD));
        assert_eq!(web.asked.lock().unwrap().len() - before, HOPS + 1);
    }
    #[test]
    fn what_was_found_is_told_also_when_it_cannot_be_written_down() {
        let (web, f) = (Web::new(), Folder::new());
        web.release("0.2.0", EXE, &sum(EXE));
        // A file where the folder of the note should be.
        std::fs::write(f.0.join("home"), "x").unwrap();
        let found = daily(&web.source(&f.0), &f.0.join("home").join("looked"), 100, v("0.1.0"));
        assert_eq!(found.map(|r| r.version), Some(v("0.2.0")));
        // A note that says no version says nothing is newer.
        let noted = f.0.join("looked");
        std::fs::write(&noted, format!("{} 100 soon", web.source(&f.0).releases)).unwrap();
        assert_eq!(daily(&web.source(&f.0), &noted, 101, v("0.1.0")), None);
    }
    #[test]
    fn a_checked_program_that_was_started_is_left_where_it_is() {
        let f = Folder::new();
        let folder = f.0.join("one");
        std::fs::create_dir(&folder).unwrap();
        // A program of Windows that does not know "--install" and ends.
        let exe = folder.join("suave.exe");
        std::fs::copy(crate::os::tool("where.exe"), &exe).unwrap();
        let child = install(Checked { exe: exe.clone(), held: None, started: false }, true).unwrap();
        assert!(!ended(child).unwrap().success());
        assert!(exe.exists());
    }
}
