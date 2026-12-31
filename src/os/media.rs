//! What is being played, in whichever program, from the media controls of Windows (GlobalSystemMediaTransportControls).
use super::picture::{self, Picture};
use super::sound::{lock, Nudge};
use super::Post;
use std::hash::{DefaultHasher, Hasher};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::GlobalSystemMediaTransportControlsSession as Session;
use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager as Manager;
use windows::Media::Control::GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status;
use windows::Storage::Streams::{Buffer, DataReader, IRandomAccessStreamReference, InputStreamOptions};

#[derive(Clone, Debug)]
pub struct Track {
    /// The app id of the program that plays.
    pub app: String,
    pub title: String,
    pub artist: String,
    pub cover: Option<Arc<Picture>>,
    pub playing: bool,
    /// Seconds into it at the moment `at`, and how long it is; 0 when unknown (live streams).
    pub position: f64,
    pub length: f64,
    pub at: Instant,
    /// How fast it goes while it plays: 1 as a rule, more for a talk that is heard quicker.
    pub speed: f64,
    pub next: bool,
    pub previous: bool,
    pub seek: bool,
}
impl Track {
    /// Where it is by now.
    pub fn now(&self) -> f64 {
        self.reading(Instant::now())
    }
    fn reading(&self, when: Instant) -> f64 {
        reading(self.playing, self.position, self.length, self.speed, self.at, when)
    }
}
fn reading(playing: bool, position: f64, length: f64, speed: f64, at: Instant, when: Instant) -> f64 {
    let gone = if playing { when.saturating_duration_since(at).as_secs_f64() * speed } else { 0.0 };
    let p = (position + gone).max(0.0);
    if length > 0.0 {
        p.min(length)
    } else {
        p
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cmd {
    Toggle,
    Next,
    Previous,
    /// Seconds from the start.
    Seek(f64),
}
/// Runs until the sender is dropped. Posts the current track or None, whenever something worth showing has changed: not for every
/// tick of the position, only when it jumps by more than about a second from where it should be. When several programs play, the one
/// that started last; a paused one stays until another plays or it is closed. The cover is at most 400 pixels wide, is
/// only decoded once for each song, and keeps the same Arc while it is the same picture. Browsers send title and
/// cover late and in pieces: never show the cover of the song before with the new title. Never blocks on a program that hangs.
pub fn start(post: Post<Option<Track>>) -> Sender<Cmd> {
    let (tx, rx) = channel();
    super::spawn("media", move || run(rx, post));
    tx
}

/// Is this worth telling, given what was told last?
fn news(old: &Option<Track>, new: &Option<Track>, when: Instant) -> bool {
    let (Some(a), Some(b)) = (old, new) else { return old.is_some() != new.is_some() };
    let same_cover = match (&a.cover, &b.cover) {
        (Some(x), Some(y)) => Arc::ptr_eq(x, y),
        (x, y) => x.is_none() && y.is_none(),
    };
    !same_cover
        || (&a.app, &a.title, &a.artist) != (&b.app, &b.title, &b.artist)
        || (a.playing, a.next, a.previous, a.seek) != (b.playing, b.next, b.previous, b.seek)
        || (a.speed - b.speed).abs() > 0.01
        || (a.length - b.length).abs() > 1.0
        || (a.reading(when) - b.reading(when)).abs() > 1.2
}

// ---- Position ----

/// What the timeline of a program says, in steps of 100 ns.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Raw {
    start: i64,
    end: i64,
    position: i64,
    /// When the position was true, as Windows counts time; 0 when the program does not say.
    stamp: i64,
}
#[derive(Clone, Copy, Debug)]
struct Clock {
    raw: Raw,
    playing: bool,
    position: f64,
    length: f64,
    speed: f64,
    at: Instant,
}
const SECOND: f64 = 1e7;
/// No program is heard faster than this, whatever it says.
const FASTEST: f64 = 32.0;

fn clock(before: Option<Clock>, raw: Raw, playing: bool, rate: f64, stamp_now: i64, when: Instant) -> Clock {
    // Saturating: these numbers come from other programs.
    let length = (raw.end.saturating_sub(raw.start) as f64 / SECOND).max(0.0);
    // A program may say any number; one that is no number would take the position with it.
    let rate = if rate.is_finite() { rate.clamp(-FASTEST, FASTEST) } else { 1.0 };
    // One that says it stands still while it plays does not know.
    let speed = if rate == 0.0 { 1.0 } else { rate };
    let position = match before {
        // Nothing new from the program, only perhaps a pause or a resume: carry on from what we had.
        Some(c) if c.raw == raw => reading(c.playing, c.position, length, c.speed, c.at, when),
        _ => {
            let mut age = if playing && raw.stamp > 0 { stamp_now.saturating_sub(raw.stamp) as f64 / SECOND } else { 0.0 };
            // A time from the future or from days ago is a program that does not keep it.
            if !(0.0..86_400.0).contains(&age) {
                age = 0.0;
            }
            raw.position.saturating_sub(raw.start) as f64 / SECOND + age * rate
        }
    };
    let position = position.max(0.0);
    Clock { raw, playing, position: if length > 0.0 { position.min(length) } else { position }, length, speed, at: when }
}
fn file_time() -> i64 {
    // Windows counts from 1601.
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| (d.as_nanos() / 100) as i64 + 11_644_473_600 * 10_000_000)
}

// ---- Covers ----

/// How long a picture that is still the one of the song before is not believed.
const DOUBT: Duration = Duration::from_millis(1500);
const WIDEST: u32 = 400;
const HEAVIEST: u64 = 16 << 20;

/// What is known about the song of one program.
#[derive(Default)]
struct Song {
    title: String,
    artist: String,
    album: String,
    /// Stands for the picture that is shown with it.
    print: Option<u64>,
    cover: Option<Arc<Picture>>,
    /// The picture of the song before, and until when it is doubted.
    old: Option<(u64, Instant)>,
    /// The last one decoded, so that it is not done twice and the same picture stays the same Arc.
    decoded: Option<(u64, Option<Arc<Picture>>)>,
}
impl Song {
    /// When to ask again: after the wait that the last answer asks for; else when it was planned before, for as long as a picture is
    /// still doubted. An answer without a picture, as the artist alone is, does not settle that.
    fn ask_again(&self, wait: Option<Duration>, planned: Option<Instant>, now: Instant) -> Option<Instant> {
        wait.map(|w| now + w).or(planned.filter(|_| self.old.is_some()))
    }
}
struct Answer {
    title: String,
    artist: String,
    album: String,
    picture: Option<Vec<u8>>,
}
impl Song {
    /// Take in what a program has said. Gives back how long to wait before asking again, when the picture is doubted.
    fn learn(&mut self, a: Answer, when: Instant, decode: impl Fn(&[u8]) -> Option<Picture>) -> Option<Duration> {
        // Some add the artist a moment after the title; that is not another song.
        let same = a.title == self.title && (a.artist == self.artist || a.artist.is_empty() || self.artist.is_empty());
        if !same {
            // Two songs of one album rightly share their picture.
            let one_album = !a.album.is_empty() && a.album == self.album && a.artist == self.artist;
            let old = self.print.or(self.old.map(|(p, _)| p));
            self.old = if one_album { None } else { old.map(|p| (p, when + DOUBT)) };
            self.print = None;
            self.cover = None;
        }
        self.title = a.title;
        if !a.artist.is_empty() || !same {
            self.artist = a.artist;
        }
        self.album = a.album;
        // Without a picture what we have stays: they often come in a message of their own.
        let bytes = a.picture.filter(|b| !b.is_empty())?;
        let print = {
            let mut h = DefaultHasher::new();
            h.write(&bytes);
            h.finish()
        };
        if let Some((old, until)) = self.old {
            if old == print && when < until {
                return Some(until - when);
            }
        }
        self.old = None;
        if self.print != Some(print) {
            let cover = match &self.decoded {
                Some((p, cover)) if *p == print => cover.clone(),
                _ => decode(&bytes).map(Arc::new),
            };
            self.decoded = Some((print, cover.clone()));
            self.print = Some(print);
            self.cover = cover;
        }
        None
    }
}

// ---- Asking a program ----

/// The answer to one question, filled in as it comes. It is delivered when it is dropped, so that every way out of the chain
/// of calls delivers what there is by then. A program that hangs never drops it, and nothing waits for it.
struct Reply {
    inbox: Arc<Mutex<Vec<(u64, u32, Answer)>>>,
    nudge: Nudge,
    seat: u64,
    number: u32,
    answer: Option<Answer>,
}
impl Drop for Reply {
    fn drop(&mut self) {
        if let Some(a) = self.answer.take() {
            lock(&self.inbox).push((self.seat, self.number, a));
            self.nudge.now();
        }
    }
}
fn ask(session: &Session, mut reply: Reply) {
    let Ok(op) = session.TryGetMediaPropertiesAsync() else { return };
    let _ = op.when(move |properties| {
        let Ok(p) = properties else { return };
        let text = |t: windows::core::Result<windows::core::HSTRING>| t.map(|s| s.to_string_lossy()).unwrap_or_default();
        reply.answer = Some(Answer { title: text(p.Title()), artist: text(p.Artist()), album: text(p.AlbumTitle()), picture: None });
        if let Ok(thumbnail) = p.Thumbnail() {
            read(&thumbnail, reply);
        }
    });
}
fn read(from: &IRandomAccessStreamReference, mut reply: Reply) {
    let Ok(op) = from.OpenReadAsync() else { return };
    let _ = op.when(move |stream| {
        let Ok(stream) = stream else { return };
        let size = stream.Size().unwrap_or(0);
        if size == 0 || size > HEAVIEST {
            return;
        }
        let Ok(buffer) = Buffer::Create(size as u32) else { return };
        let Ok(op) = stream.ReadAsync(&buffer, size as u32, InputStreamOptions::None) else { return };
        let _ = op.when(move |filled| {
            let bytes = || -> windows::core::Result<Vec<u8>> {
                let filled = filled?;
                let mut bytes = vec![0; filled.Length()? as usize];
                DataReader::FromBuffer(&filled)?.ReadBytes(&mut bytes)?;
                Ok(bytes)
            };
            if let (Some(a), Ok(b)) = (reply.answer.as_mut(), bytes()) {
                a.picture = Some(b);
            }
        });
    });
}

// ---- One program ----

/// One program that offers its controls, and what we have heard of it.
struct Seat {
    id: u64,
    app: String,
    session: Session,
    tokens: [Option<i64>; 3],
    /// Set by the program's own event: what it plays has to be asked for again.
    stale: Arc<AtomicBool>,
    asked: u32,
    answered: u32,
    song: Option<Song>,
    again: Option<Instant>,
    playing: bool,
    /// Counts up each time one of them starts to play.
    started: u64,
    closed: bool,
    clock: Option<Clock>,
}
impl Seat {
    fn listen(&mut self, nudge: &Nudge) {
        let (stale, n) = (self.stale.clone(), nudge.clone());
        let media = TypedEventHandler::new(move |_, _| {
            stale.store(true, SeqCst);
            n.now();
            Ok(())
        });
        let n = nudge.clone();
        let playback = TypedEventHandler::new(move |_, _| {
            n.now();
            Ok(())
        });
        let n = nudge.clone();
        let timeline = TypedEventHandler::new(move |_, _| {
            n.now();
            Ok(())
        });
        self.tokens = [self.session.MediaPropertiesChanged(&media).ok(), self.session.PlaybackInfoChanged(&playback).ok(), self.session.TimelinePropertiesChanged(&timeline).ok()];
        self.stale.store(true, SeqCst);
    }
    fn deafen(&mut self) {
        let [media, playback, timeline] = std::mem::take(&mut self.tokens);
        if let Some(t) = media {
            let _ = self.session.RemoveMediaPropertiesChanged(t);
        }
        if let Some(t) = playback {
            let _ = self.session.RemovePlaybackInfoChanged(t);
        }
        if let Some(t) = timeline {
            let _ = self.session.RemoveTimelinePropertiesChanged(t);
        }
    }
}
impl Drop for Seat {
    fn drop(&mut self) {
        self.deafen();
    }
}
/// Which to show: the one that started last among those that play, else the one already shown, else what Windows thinks. One that
/// has nothing to show, as some offer their controls with nothing to play, comes after all that have.
fn choose(seats: &[(u64, bool, u64, bool, bool)], shown: Option<u64>, windows: Option<u64>) -> Option<u64> {
    // (id, playing, started, closed, bare)
    let open = |id: Option<u64>, bare: bool| id.filter(|id| seats.iter().any(|s| s.0 == *id && !s.3 && (bare || !s.4)));
    let latest = seats.iter().filter(|s| s.1 && !s.3).max_by_key(|s| s.2).map(|s| s.0);
    let of = |bare| open(shown, bare).or_else(|| open(windows, bare)).or_else(|| seats.iter().find(|s| !s.3 && (bare || !s.4)).map(|s| s.0));
    latest.or_else(|| of(false)).or_else(|| of(true))
}
/// The one that was chosen has said what it plays, or not yet; `before`: the one that is shown, while it is still open. Who is shown
/// now, and who is asked: until a new one has answered the one before stays, which is better than a gap, and goes on being asked, for
/// the new one may never answer.
fn turns(chosen: Option<u64>, answered: bool, before: Option<u64>) -> (Option<u64>, [Option<u64>; 2]) {
    match before.filter(|b| !answered && chosen.is_some_and(|c| c != *b)) {
        Some(b) => (Some(b), [chosen, Some(b)]),
        None => (chosen, [chosen, None]),
    }
}
/// Which of those that were here before is each of those that are here now: the very same object first, for each of them, and only then
/// one of the same program, for Windows may hand out a new object for one we know.
fn matched<S: PartialEq>(before: &[(&S, &str)], now: &[(&S, &str)]) -> Vec<Option<usize>> {
    let mut all: Vec<Option<usize>> = now.iter().map(|n| before.iter().position(|b| b.0 == n.0)).collect();
    for (k, n) in now.iter().enumerate() {
        if all[k].is_none() {
            all[k] = (0..before.len()).find(|i| before[*i].1 == n.1 && !all.contains(&Some(*i)));
        }
    }
    all
}

/// How long a player that agreed has to follow. The shell shows what a button does before the player has done it, so after
/// that it is told again what is true. A new position comes with the timeline, which many send only every five seconds.
fn patience(c: Cmd) -> Option<Duration> {
    match c {
        Cmd::Toggle => Some(Duration::from_secs(2)),
        Cmd::Seek(_) => Some(Duration::from_secs(6)),
        Cmd::Next | Cmd::Previous => None,
    }
}
/// Is it time to tell? Whatever is told is the truth of that moment, so it settles the doubt as well.
fn due(news: bool, doubt: &mut Option<Instant>, when: Instant) -> bool {
    let tell = news || doubt.is_some_and(|t| when >= t);
    if tell {
        *doubt = None;
    }
    tell
}

// ---- The thread ----

/// The program the buttons speak to, and where its timeline begins.
type Target = Arc<Mutex<Option<(Session, i64)>>>;

struct Player {
    post: Post<Option<Track>>,
    manager: Manager,
    nudge: Nudge,
    inbox: Arc<Mutex<Vec<(u64, u32, Answer)>>>,
    /// The list of programs has changed.
    moved: Arc<AtomicBool>,
    seats: Vec<Seat>,
    count: u64,
    shown: Option<u64>,
    target: Target,
    told: Option<Option<Track>>,
    /// From when on the shell has to be told again although nothing is new: a button was pressed and the player may not follow.
    doubt: Arc<Mutex<Option<Instant>>>,
    tokens: [Option<i64>; 2],
}
impl Player {
    fn listen(&mut self) {
        let (moved, n) = (self.moved.clone(), self.nudge.clone());
        let list = TypedEventHandler::new(move |_, _| {
            moved.store(true, SeqCst);
            n.now();
            Ok(())
        });
        let n = self.nudge.clone();
        let current = TypedEventHandler::new(move |_, _| {
            n.now();
            Ok(())
        });
        self.tokens = [self.manager.SessionsChanged(&list).ok(), self.manager.CurrentSessionChanged(&current).ok()];
    }
    /// Make the seats match the programs that are there, keeping what is known of those that stayed.
    fn seat(&mut self) {
        let Ok(sessions) = self.manager.GetSessions() else { return };
        let now: Vec<(Session, String)> = sessions.into_iter().map(|s| (s.clone(), s.SourceAppUserModelId().map(|a| a.to_string_lossy()).unwrap_or_default())).collect();
        let known = {
            let pair = |s: &Seat| (s.session.clone(), s.app.clone());
            let before: Vec<(Session, String)> = self.seats.iter().map(pair).collect();
            matched(&before.iter().map(|b| (&b.0, b.1.as_str())).collect::<Vec<_>>(), &now.iter().map(|n| (&n.0, n.1.as_str())).collect::<Vec<_>>())
        };
        let mut before: Vec<Option<Seat>> = std::mem::take(&mut self.seats).into_iter().map(Some).collect();
        for ((session, app), known) in now.into_iter().zip(known) {
            let seat = match known.and_then(|i| before[i].take()) {
                Some(mut seat) => {
                    if seat.session != session {
                        seat.deafen();
                        seat.session = session;
                        seat.listen(&self.nudge);
                    }
                    seat
                }
                None => {
                    self.count += 1;
                    let mut seat = Seat {
                        id: self.count,
                        app,
                        session,
                        tokens: [None; 3],
                        stale: Arc::default(),
                        asked: 0,
                        answered: 0,
                        song: None,
                        again: None,
                        playing: false,
                        started: 0,
                        closed: false,
                        clock: None,
                    };
                    seat.listen(&self.nudge);
                    seat
                }
            };
            self.seats.push(seat);
        }
    }
    fn refresh(&mut self) {
        if self.moved.swap(false, SeqCst) {
            self.seat();
        }
        let current = self.manager.GetCurrentSession().ok().and_then(|c| {
            let app = c.SourceAppUserModelId().map(|s| s.to_string_lossy()).unwrap_or_default();
            let seat = self.seats.iter().find(|s| s.session == c).or_else(|| self.seats.iter().find(|s| s.app == app));
            seat.map(|s| s.id)
        });
        // Who has started to play? Windows' own choice last, so that it wins when several are found playing at once.
        let mut order: Vec<usize> = (0..self.seats.len()).collect();
        order.sort_by_key(|&i| Some(self.seats[i].id) == current);
        for i in order {
            let seat = &mut self.seats[i];
            let status = seat.session.GetPlaybackInfo().and_then(|p| p.PlaybackStatus()).unwrap_or(Status::Closed);
            // Between two songs a program says it is changing, which is neither a stop nor a new start.
            let playing = status == Status::Playing || (status == Status::Changing && seat.playing);
            if playing && !seat.playing {
                self.count += 1;
                seat.started = self.count;
            }
            (seat.playing, seat.closed) = (playing, status == Status::Closed);
        }
        let bare = |s: &Seat| !s.playing && s.song.as_ref().is_some_and(|song| song.title.is_empty());
        let facts: Vec<_> = self.seats.iter().map(|s| (s.id, s.playing, s.started, s.closed, bare(s))).collect();
        let chosen = choose(&facts, self.shown, current);

        let now = Instant::now();
        let answers = std::mem::take(&mut *lock(&self.inbox));
        for (id, number, answer) in answers {
            let Some(seat) = self.seats.iter_mut().find(|s| s.id == id) else { continue };
            // A late answer to an early question must not undo a newer one.
            if number < seat.answered {
                continue;
            }
            seat.answered = number;
            let song = seat.song.get_or_insert_with(Song::default);
            let title = song.title.clone();
            let wait = song.learn(answer, now, |b| picture::decode(b, WIDEST));
            if song.title != title {
                seat.clock = None;
            }
            seat.again = song.ask_again(wait, seat.again, now);
            if let Some(w) = wait {
                self.nudge.after(w + Duration::from_millis(50));
            }
        }

        // Only the one to be shown is asked what it plays, so covers that nobody sees are never read or decoded. And one that had
        // nothing, which would not be chosen again before it is heard that it has something now.
        let answered = self.seats.iter().any(|s| Some(s.id) == chosen && s.song.is_some());
        let before = self.shown.filter(|id| self.seats.iter().any(|s| s.id == *id && !s.closed));
        let (chosen, asked) = turns(chosen, answered, before);
        for seat in self.seats.iter_mut().filter(|s| asked.contains(&Some(s.id)) || s.song.as_ref().is_some_and(|song| song.title.is_empty())) {
            let due = seat.again.is_some_and(|t| now >= t);
            if due {
                seat.again = None;
            }
            if seat.stale.swap(false, SeqCst) || due {
                seat.asked += 1;
                let reply = Reply { inbox: self.inbox.clone(), nudge: self.nudge.clone(), seat: seat.id, number: seat.asked, answer: None };
                ask(&seat.session, reply);
            }
        }
        self.shown = chosen;
        let (track, target) = match self.seats.iter_mut().find(|s| Some(s.id) == chosen) {
            Some(seat) => track(seat, now),
            None => (None, None),
        };
        *lock(&self.target) = target;
        let news = self.told.as_ref().is_none_or(|told| news(told, &track, now));
        // Settled before it is posted: a button pressed after that is a doubt of its own.
        let tell = due(news, &mut lock(&self.doubt), now);
        if tell {
            self.told = Some(track.clone());
            (self.post)(track);
        }
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        let [list, current] = self.tokens;
        if let Some(t) = list {
            let _ = self.manager.RemoveSessionsChanged(t);
        }
        if let Some(t) = current {
            let _ = self.manager.RemoveCurrentSessionChanged(t);
        }
    }
}
/// The state of one program as the track to show.
fn track(seat: &mut Seat, now: Instant) -> (Option<Track>, Option<(Session, i64)>) {
    let Some(song) = &seat.song else { return (None, None) };
    // Some programs offer controls with nothing to play.
    if seat.closed || (song.title.is_empty() && !seat.playing) {
        return (None, None);
    }
    let info = seat.session.GetPlaybackInfo().ok();
    let rate = info.as_ref().and_then(|i| i.PlaybackRate().and_then(|r| r.Value()).ok()).unwrap_or(1.0);
    let controls = info.and_then(|i| i.Controls().ok());
    let allows = |ask: fn(&windows::Media::Control::GlobalSystemMediaTransportControlsSessionPlaybackControls) -> windows::core::Result<bool>| {
        controls.as_ref().is_some_and(|c| ask(c).unwrap_or(false))
    };
    let line = seat.session.GetTimelineProperties().ok();
    let raw = line.map_or_else(Raw::default, |t| Raw {
        start: t.StartTime().map_or(0, |v| v.Duration),
        end: t.EndTime().map_or(0, |v| v.Duration),
        position: t.Position().map_or(0, |v| v.Duration),
        stamp: t.LastUpdatedTime().map_or(0, |v| v.UniversalTime),
    });
    let c = clock(seat.clock, raw, seat.playing, rate, file_time(), now);
    seat.clock = Some(c);
    let track = Track {
        app: seat.app.clone(),
        title: song.title.clone(),
        artist: song.artist.clone(),
        cover: song.cover.clone(),
        playing: seat.playing,
        position: c.position,
        length: c.length,
        at: c.at,
        speed: c.speed,
        next: allows(|c| c.IsNextEnabled()),
        previous: allows(|c| c.IsPreviousEnabled()),
        seek: allows(|c| c.IsPlaybackPositionEnabled()) && c.length > 0.0,
    };
    (Some(track), Some((seat.session.clone(), raw.start)))
}
/// Ask and do not wait: what comes of it is told by the events, and a program that hangs holds nobody up. `refused` runs, on
/// any thread, when the program says no or cannot be asked.
fn command((session, start): &(Session, i64), c: Cmd, refused: impl FnOnce() + Send + 'static) {
    let asked = match c {
        Cmd::Toggle => session.TryTogglePlayPauseAsync(),
        Cmd::Next => session.TrySkipNextAsync(),
        Cmd::Previous => session.TrySkipPreviousAsync(),
        Cmd::Seek(s) => session.TryChangePlaybackPositionAsync(start.saturating_add((s.max(0.0) * SECOND) as i64)),
    };
    let Ok(op) = asked else { return refused() };
    let _ = op.when(move |followed| {
        if !followed.unwrap_or(false) {
            refused();
        }
    });
}

/// What is waiting to be done: of a pulled position only the last counts; every press of a button does.
fn gathered(first: Cmd, rest: impl Iterator<Item = Cmd>) -> Vec<Cmd> {
    let mut waiting = vec![first];
    for c in rest {
        if matches!(c, Cmd::Seek(_)) {
            waiting.retain(|w| !matches!(w, Cmd::Seek(_)));
        }
        waiting.push(c);
    }
    waiting
}

fn run(commands: Receiver<Cmd>, post: Post<Option<Track>>) {
    let Ok(manager) = Manager::RequestAsync().and_then(|op| op.join()) else {
        // A Windows without media features: there is never anything to show.
        post(None);
        return commands.iter().for_each(drop);
    };
    let player: Arc<Mutex<Option<Player>>> = Arc::default();
    let weak = Arc::downgrade(&player);
    let nudge = Nudge::new(move || {
        let Some(player) = weak.upgrade() else { return };
        if let Some(p) = lock(&player).as_mut() {
            p.refresh();
        };
    });
    let (target, doubt) = (Target::default(), Arc::<Mutex<Option<Instant>>>::default());
    {
        let mut slot = lock(&player);
        let mut p = Player {
            post,
            manager,
            nudge: nudge.clone(),
            inbox: Arc::default(),
            moved: Arc::new(AtomicBool::new(true)),
            seats: vec![],
            count: 0,
            shown: None,
            target: target.clone(),
            told: None,
            doubt: doubt.clone(),
            tokens: [None; 2],
        };
        p.listen();
        p.refresh();
        *slot = Some(p);
    }
    // The commands do not go through the player, so that a slow look never delays a button.
    while let Ok(first) = commands.recv() {
        let waiting = gathered(first, commands.try_iter().take(64));
        let Some(to) = lock(&target).clone() else { continue };
        for c in waiting {
            if let Some(wait) = patience(c) {
                let until = Some(Instant::now() + wait);
                {
                    let mut doubt = lock(&doubt);
                    *doubt = until.max(*doubt);
                }
                nudge.after(wait + Duration::from_millis(50));
            }
            let (doubt, nudge) = (doubt.clone(), nudge.clone());
            command(&to, c, move || {
                *lock(&doubt) = Some(Instant::now());
                nudge.now();
            });
        }
    }
    let last = lock(&player).take();
    drop(last);
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    /// Once for the whole run: test threads come and go, and Windows lets go of COM with the last of them.
    fn com() {
        static KEPT: std::sync::Once = std::sync::Once::new();
        KEPT.call_once(|| {
            unsafe { windows::Win32::System::Com::CoIncrementMTAUsage() }.expect("COM");
        });
    }
    use windows::core::Interface;

    fn track(position: f64, playing: bool, at: Instant) -> Option<Track> {
        let (app, title, artist) = ("a".into(), "t".into(), "r".into());
        Some(Track { app, title, artist, cover: None, playing, position, length: 100.0, at, speed: 1.0, next: true, previous: true, seek: true })
    }
    #[test]
    fn a_track_moves_on_while_it_plays_and_not_past_its_end() {
        let t = Instant::now();
        let at = |s| t + Duration::from_secs(s);
        assert_eq!(track(10.0, true, t).map(|x| x.reading(at(5))), Some(15.0));
        assert_eq!(track(10.0, false, t).map(|x| x.reading(at(5))), Some(10.0));
        assert_eq!(track(10.0, true, t).map(|x| x.reading(at(500))), Some(100.0));
        assert!(track(10.0, true, t).is_some_and(|x| x.now() >= 10.0));
    }
    #[test]
    fn only_a_jump_is_news_not_the_passing_of_time() {
        let t = Instant::now();
        let later = t + Duration::from_secs(5);
        assert!(!news(&track(10.0, true, t), &track(15.0, true, later), later));
        assert!(!news(&track(10.0, true, t), &track(15.9, true, later), later));
        assert!(news(&track(10.0, true, t), &track(40.0, true, later), later));
        assert!(news(&track(10.0, true, t), &track(15.0, false, later), later));
        assert!(news(&None, &track(1.0, true, t), t));
        assert!(!news(&None, &None, t));
    }
    #[test]
    fn a_player_that_does_not_follow_is_told_of_once() {
        let t = Instant::now();
        let at = |s| t + Duration::from_secs(s);
        // Nothing pressed: only news is told.
        assert!(!due(false, &mut None, t));
        assert!(due(true, &mut None, t));
        // Pressed, and the player does nothing: once the time is up it is told again, and then no more.
        let mut doubt = Some(at(2));
        assert!(!due(false, &mut doubt, at(1)));
        assert!(due(false, &mut doubt, at(2)));
        assert!(!due(false, &mut doubt, at(60)));
        // The player followed: that was news, and there is nothing left to say.
        let mut doubt = Some(at(2));
        assert!(due(true, &mut doubt, at(1)));
        assert!(!due(false, &mut doubt, at(3)));
        // Only what the shell shows ahead of the player can be wrong.
        assert!(patience(Cmd::Toggle).is_some() && patience(Cmd::Seek(1.0)).is_some());
        assert!(patience(Cmd::Next).is_none() && patience(Cmd::Previous).is_none());
    }
    #[test]
    fn a_pause_without_a_new_timeline_stops_where_it_is() {
        let t = Instant::now();
        let at = |s| t + Duration::from_secs(s);
        let second = 10_000_000;
        let raw = Raw { start: 0, end: 100 * second, position: 10 * second, stamp: 1000 * second };
        let a = clock(None, raw, true, 1.0, 1002 * second, t);
        assert_eq!((a.position, a.length), (12.0, 100.0));
        // Paused five seconds later, and resumed a minute after that.
        let b = clock(Some(a), raw, false, 1.0, 1007 * second, at(5));
        assert_eq!(b.position, 17.0);
        let c = clock(Some(b), raw, true, 1.0, 1067 * second, at(65));
        assert_eq!(c.position, 17.0);
        assert_eq!(clock(Some(c), raw, true, 1.0, 0, at(75)).position, 27.0);
        // A program that keeps no time, and one that is new while paused.
        assert_eq!(clock(None, Raw { stamp: 0, ..raw }, true, 1.0, 5000 * second, t).position, 10.0);
        assert_eq!(clock(None, raw, false, 1.0, 5000 * second, t).position, 10.0);
        assert_eq!(clock(None, raw, true, 2.0, 1005 * second, t).position, 20.0);
    }
    #[test]
    fn the_latest_to_play_is_shown_and_a_paused_one_stays() {
        let s = |id, playing, started| (id, playing, started, false, false);
        assert_eq!(choose(&[s(1, true, 5), s(2, true, 9)], Some(1), Some(1)), Some(2));
        assert_eq!(choose(&[s(1, false, 5), s(2, false, 9)], Some(1), Some(2)), Some(1));
        assert_eq!(choose(&[s(1, false, 5), s(2, true, 9)], Some(1), Some(1)), Some(2));
        assert_eq!(choose(&[(1, false, 5, true, false), s(2, false, 9)], Some(1), None), Some(2));
        assert_eq!(choose(&[s(1, false, 0), s(2, false, 0)], None, Some(2)), Some(2));
        assert_eq!(choose(&[], Some(1), None), None);
    }
    #[test]
    fn a_new_title_never_gets_the_old_picture() {
        let t = Instant::now();
        let decoded = std::cell::Cell::new(0);
        let decode = |b: &[u8]| {
            decoded.set(decoded.get() + 1);
            Some(Picture { w: 1, h: 1, bgra: b.to_vec() })
        };
        let said = |title: &str, album: &str, picture: Option<u8>| Answer { title: title.into(), artist: "who".into(), album: album.into(), picture: picture.map(|p| vec![p; 4]) };
        let mut song = Song::default();
        assert_eq!(song.learn(said("one", "", Some(1)), t, decode), None);
        let first = song.cover.clone().expect("a cover");
        // The same again: the same Arc, nothing decoded.
        song.learn(said("one", "", Some(1)), t, decode);
        assert!(song.cover.as_ref().is_some_and(|c| Arc::ptr_eq(c, &first)));
        assert_eq!(decoded.get(), 1);
        // The new title still with the old picture, then with its own.
        assert!(song.learn(said("two", "", Some(1)), t, decode).is_some());
        assert!(song.cover.is_none());
        song.learn(said("two", "", None), t, decode);
        assert!(song.cover.is_none());
        song.learn(said("two", "", Some(2)), t, decode);
        assert_eq!(song.cover.as_ref().map(|c| c.bgra[0]), Some(2));
        // A picture that stays the same was right after all.
        song.learn(said("three", "", Some(2)), t, decode);
        assert!(song.cover.is_none());
        song.learn(said("three", "", Some(2)), t + DOUBT, decode);
        assert_eq!(song.cover.as_ref().map(|c| c.bgra[0]), Some(2));
        assert_eq!(decoded.get(), 2);
        // Within one album there is nothing to doubt.
        song.learn(said("four", "lp", Some(3)), t, decode);
        assert_eq!(song.learn(said("five", "lp", Some(3)), t, decode), None);
        assert!(song.cover.is_some());
        // A picture that comes later does not get lost when an update has none.
        song.learn(said("five", "lp", None), t, decode);
        assert!(song.cover.is_some());
    }

    /// Every number here comes from another program.
    #[test]
    fn a_timeline_with_wild_numbers_stays_within_bounds() {
        let t = Instant::now();
        let second = 10_000_000;
        let raw = Raw { start: 0, end: 100 * second, position: 10 * second, stamp: 1000 * second };
        // A speed that is no number, or without end, leaves the position where the program says it is.
        for rate in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(clock(None, raw, true, rate, 1000 * second, t).position, 10.0, "{rate}");
            assert_eq!(clock(None, raw, true, rate, 1002 * second, t).position, 12.0, "{rate}");
        }
        // Rewinding goes back, but not before the start.
        assert_eq!(clock(None, raw, true, -2.0, 1002 * second, t).position, 6.0);
        assert_eq!(clock(None, raw, true, -20.0, 1002 * second, t).position, 0.0);
        // A time from the future, or from a day ago, is not believed.
        assert_eq!(clock(None, raw, true, 1.0, 999 * second, t).position, 10.0);
        assert_eq!(clock(None, raw, true, 1.0, (1000 + 86_400) * second, t).position, 10.0);
        // A timeline that begins later is counted from there.
        let late = Raw { start: 50 * second, end: 150 * second, position: 60 * second, stamp: 0 };
        let c = clock(None, late, false, 1.0, 0, t);
        assert_eq!((c.position, c.length), (10.0, 100.0));
        // Past the end, before the start, and an end before the start.
        assert_eq!(clock(None, Raw { position: 500 * second, ..late }, false, 1.0, 0, t).position, 100.0);
        assert_eq!(clock(None, Raw { position: 0, ..late }, false, 1.0, 0, t).position, 0.0);
        let back = clock(None, Raw { start: 90 * second, end: 10 * second, position: 95 * second, stamp: 0 }, false, 1.0, 0, t);
        assert_eq!((back.position, back.length), (5.0, 0.0));
        // The ends of what a number can be.
        for (start, end, position, stamp) in [(i64::MIN, i64::MAX, i64::MAX, i64::MIN), (i64::MAX, i64::MIN, i64::MIN, i64::MAX)] {
            let c = clock(None, Raw { start, end, position, stamp }, true, f64::MAX, i64::MAX, t);
            assert!(c.position >= 0.0 && c.length >= 0.0, "{c:?}");
        }
    }
    #[test]
    fn whatever_shows_is_news_when_it_changes() {
        let t = Instant::now();
        let base = track(10.0, true, t);
        let changed = |f: &dyn Fn(&mut Track)| {
            let mut new = base.clone();
            f(new.as_mut().expect("a track"));
            news(&base, &new, t)
        };
        assert!(!changed(&|_| {}));
        assert!(changed(&|x| x.app.push('b')));
        assert!(changed(&|x| x.title.push('b')));
        assert!(changed(&|x| x.artist.push('b')));
        assert!(changed(&|x| x.next = false));
        assert!(changed(&|x| x.previous = false));
        assert!(changed(&|x| x.seek = false));
        assert!(!changed(&|x| x.length = 100.9));
        assert!(changed(&|x| x.length = 101.1));
        // A picture counts by being that very one, not by looking like it.
        let picture = || Arc::new(Picture { w: 1, h: 1, bgra: vec![0; 4] });
        let cover = picture();
        assert!(changed(&|x| x.cover = Some(cover.clone())));
        let with = |c: Arc<Picture>| {
            let mut x = base.clone();
            x.as_mut().expect("a track").cover = Some(c);
            x
        };
        assert!(!news(&with(cover.clone()), &with(cover.clone()), t));
        assert!(news(&with(cover.clone()), &with(picture()), t));
        assert!(news(&with(cover), &base, t));
        assert!(news(&base, &None, t));
    }
    #[test]
    fn a_program_with_nothing_to_play_hides_none_that_has() {
        let has = |id| (id, false, 0, false, false);
        let bare = |id| (id, false, 0, false, true);
        assert_eq!(choose(&[bare(1), has(2)], None, Some(1)), Some(2));
        assert_eq!(choose(&[bare(1), has(2)], Some(1), None), Some(2));
        assert_eq!(choose(&[bare(1), has(2), has(3)], Some(1), Some(3)), Some(3));
        // With nobody else it is taken, and shows nothing.
        assert_eq!(choose(&[bare(1)], None, None), Some(1));
        // One that plays is taken whatever it says.
        assert_eq!(choose(&[(1, true, 4, false, false), has(2)], Some(2), None), Some(1));
    }
    #[test]
    fn a_second_of_one_program_does_not_take_the_seat_of_the_first() {
        let pairs = |all: &[(u8, &'static str)]| all.iter().map(|(s, a)| (*s, *a)).collect::<Vec<_>>();
        let of = |before: &[(u8, &'static str)], now: &[(u8, &'static str)]| {
            let (before, now) = (pairs(before), pairs(now));
            matched(&before.iter().map(|b| (&b.0, b.1)).collect::<Vec<_>>(), &now.iter().map(|n| (&n.0, n.1)).collect::<Vec<_>>())
        };
        // The new one of the same program comes first in the list.
        assert_eq!(of(&[(1, "web")], &[(2, "web"), (1, "web")]), [None, Some(0)]);
        // A new object for a program that is known, and each old seat is given once.
        assert_eq!(of(&[(1, "web"), (3, "tunes")], &[(4, "tunes"), (5, "web"), (6, "web")]), [Some(1), Some(0), None]);
        assert_eq!(of(&[], &[(1, "web")]), [None]);
    }
    #[test]
    fn the_one_that_is_shown_is_asked_until_the_new_one_answers() {
        // The new one has not said anything yet: the old one stays, and both are asked.
        assert_eq!(turns(Some(2), false, Some(1)), (Some(1), [Some(2), Some(1)]));
        assert_eq!(turns(Some(2), true, Some(1)), (Some(2), [Some(2), None]));
        assert_eq!(turns(Some(1), false, Some(1)), (Some(1), [Some(1), None]));
        assert_eq!(turns(Some(2), false, None), (Some(2), [Some(2), None]));
        assert_eq!(turns(None, false, Some(1)), (None, [None, None]));
    }
    #[test]
    fn an_answer_without_a_picture_does_not_call_off_the_asking_again() {
        let t = Instant::now();
        let decode = |b: &[u8]| Some(Picture { w: 1, h: 1, bgra: b.to_vec() });
        let said =
            |title: &str, artist: &str, picture: Option<u8>| Answer { title: title.into(), artist: artist.into(), album: String::new(), picture: picture.map(|p| vec![p; 4]) };
        let mut song = Song::default();
        song.learn(said("one", "x", Some(1)), t, decode);
        // The new title with the old picture, then the artist alone, as a browser sends it.
        let wait = song.learn(said("two", "", Some(1)), t, decode);
        let planned = song.ask_again(wait, None, t);
        assert_eq!(planned, Some(t + DOUBT));
        let later = t + Duration::from_millis(200);
        let wait = song.learn(said("two", "y", None), later, decode);
        assert_eq!(song.ask_again(wait, planned, later), planned);
        // Once the picture has come nothing is left to ask.
        let wait = song.learn(said("two", "y", Some(2)), later, decode);
        assert_eq!(song.ask_again(wait, planned, later), None);
    }
    #[test]
    fn a_talk_that_is_heard_faster_moves_faster() {
        let t = Instant::now();
        let at = |s| t + Duration::from_secs(s);
        let second = 10_000_000;
        let raw = Raw { start: 0, end: 600 * second, position: 0, stamp: 1000 * second };
        let a = clock(None, raw, true, 2.0, 1000 * second, t);
        assert_eq!(reading(true, a.position, a.length, a.speed, a.at, at(10)), 20.0);
        // Paused without a new timeline it stops where it has got to.
        assert_eq!(clock(Some(a), raw, false, 2.0, 1010 * second, at(10)).position, 20.0);
        assert_eq!(clock(None, raw, true, 0.0, 1000 * second, t).speed, 1.0);
        let mut quick = track(0.0, true, t);
        assert!(!news(&quick, &quick.clone(), t));
        let slow = quick.clone();
        quick.as_mut().expect("a track").speed = 1.5;
        assert!(news(&slow, &quick, t));
    }
    #[test]
    fn a_closed_program_is_never_shown() {
        let closed = |id, playing| (id, playing, 9, true, false);
        assert_eq!(choose(&[closed(1, true), closed(2, false)], Some(1), Some(2)), None);
        assert_eq!(choose(&[closed(1, true), (2, false, 0, false, false), (3, false, 0, false, false)], Some(1), Some(1)), Some(2));
        // One that is gone altogether does not count either.
        assert_eq!(choose(&[(2, false, 0, false, false), (3, false, 0, false, false)], Some(7), Some(3)), Some(3));
    }
    #[test]
    fn of_a_pulled_position_the_last_counts_and_every_press_does() {
        use Cmd::*;
        let of = |c: &[Cmd]| gathered(c[0], c[1..].iter().copied());
        assert_eq!(of(&[Seek(1.0), Toggle, Seek(2.0), Toggle, Seek(3.0)]), [Toggle, Toggle, Seek(3.0)]);
        assert_eq!(of(&[Next, Next, Previous]), [Next, Next, Previous]);
    }
    fn answer(picture: Option<Vec<u8>>) -> Answer {
        Answer { title: "t".into(), artist: "a".into(), album: String::new(), picture }
    }
    type Inbox = Arc<Mutex<Vec<(u64, u32, Answer)>>>;
    fn reply(inbox: &Inbox, answer: Option<Answer>) -> Reply {
        Reply { inbox: inbox.clone(), nudge: Nudge::new(|| {}), seat: 3, number: 4, answer }
    }
    #[test]
    fn an_answer_is_delivered_when_the_questions_end() {
        let inbox = Arc::default();
        drop(reply(&inbox, None));
        assert!(lock(&inbox).is_empty(), "nothing was said");
        drop(reply(&inbox, Some(answer(None))));
        let got: Vec<_> = lock(&inbox).iter().map(|(s, n, a)| (*s, *n, a.title.clone())).collect();
        assert_eq!(got, [(3, 4, "t".to_string())]);
    }
    /// The picture a program hands over, read as it comes from it: here from memory of our own.
    #[test]
    fn a_picture_is_read_whole_and_one_too_heavy_is_not() {
        use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream, RandomAccessStreamReference};
        com();
        let got = |bytes: &[u8], size: Option<u64>| {
            let stream = InMemoryRandomAccessStream::new().expect("stream");
            if !bytes.is_empty() {
                let w = DataWriter::new().expect("writer");
                w.WriteBytes(bytes).expect("bytes");
                stream.WriteAsync(&w.DetachBuffer().expect("buffer")).and_then(|op| op.join()).expect("written");
            }
            if let Some(size) = size {
                stream.SetSize(size).expect("size");
            }
            let from = RandomAccessStreamReference::CreateFromStream(&stream).expect("reference");
            let inbox = Arc::default();
            read(&from.cast().expect("a reference"), reply(&inbox, Some(answer(None))));
            let begun = Instant::now();
            while lock(&inbox).is_empty() && begun.elapsed() < Duration::from_secs(5) {
                std::thread::sleep(Duration::from_millis(2));
            }
            let picture = lock(&inbox).pop().expect("delivered either way").2.picture;
            picture
        };
        assert_eq!(got(&[1, 2, 3, 0, 255], None), Some(vec![1, 2, 3, 0, 255]));
        assert_eq!(got(&[], None), None);
        assert_eq!(got(&[1], Some(HEAVIEST + 1)), None);
    }
    /// Reads only: no button is pressed.
    #[test]
    fn what_plays_is_told_once_at_the_start_and_a_dropped_sender_ends_it() {
        let (told, heard) = channel();
        let kept = Arc::new(());
        let held = kept.clone();
        let tx = start(Arc::new(move |t: Option<Track>| {
            let _ = &held;
            let _ = told.send(t.map(|t| t.position));
        }));
        let first = heard.recv_timeout(Duration::from_secs(10)).expect("told");
        assert!(first.is_none_or(|p| p >= 0.0));
        drop(tx);
        let begun = Instant::now();
        while Arc::strong_count(&kept) > 1 && begun.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(Arc::strong_count(&kept), 1);
    }

    /// Reads who is there, and nothing more.
    #[test]
    fn the_media_controls_of_this_computer_can_be_read() {
        com();
        let Ok(manager) = Manager::RequestAsync().and_then(|op| op.join()) else { return };
        for s in manager.GetSessions().expect("sessions") {
            assert!(!s.SourceAppUserModelId().expect("app").is_empty());
            s.GetPlaybackInfo().and_then(|p| p.PlaybackStatus()).expect("status");
        }
    }
}
