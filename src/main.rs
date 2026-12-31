//! Suave: a liquid shell for Windows 11. The bar, the dock and every panel are one shape around the screen.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// Only for measuring how much the tests reach, which needs the nightly compiler: there, test code is left out of the count.
#![cfg_attr(all(test, coverage_nightly), feature(coverage_attribute))]
mod agenda;
mod base;
mod beads;
mod desk;
mod ear;
mod ending;
mod gfx;
mod glass;
mod liquid;
mod motion;
mod newer;
mod os;
mod planner;
mod prefs;
mod relay;
mod row;
mod settings;
mod setup;
mod sheet;
mod shell;
mod sys;
mod theme;
mod tile;
mod tiles;
#[cfg_attr(not(feature = "tour"), path = "notour.rs")]
mod tour;
mod view;
mod whole;
mod win;

use os::taskbar;
use shell::Shell;
use std::time::{Duration, Instant};
use tour::Tour;
use windows::core::{w, Result, HSTRING};
use windows::Win32::Foundation::E_ACCESSDENIED;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
use windows::Win32::System::LibraryLoader::{SetDefaultDllDirectories, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_SINGLETHREADED};
use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONWARNING, MB_SETFOREGROUND};

const HELP: &str = "suave [what]
  (nothing)       start; or open the search of the copy that runs already
  --install       take the place of the taskbar and the Start menu of Windows, for good
  --uninstall [--keep]
                  give them back and remove Suave, its settings, the to-do list and the calendar; --keep leaves those
  --update        fetch the newest version from GitHub and put it in the place of the installed one
  --restart       end the copy that runs, and start it again
  --quit          end the copy that runs, unless it is installed
  --pin <path>    pin a program, a shortcut, a folder or a file to the dock
  --over          start without making room for the bar
  --whole         take the place of the taskbar for as long as it runs
  --version";

const TOUR: &str = "
  --tour <folder> [round]
                  show everything, or one round of it (panels, pages, music, whole, motion, film, hands, sheet, overview,
                  settings, reach, update, dock, home, place, drop, looks, calendar, items, and when asked for: hum, idle), save pictures, time
                  every frame, and end
  --tour <folder> show <folder of wallpapers>
                  the pictures for the project page: nothing in them is from this computer";

/// After a pause the first picture is one small step on, not as many as the pause was long.
const FIRST: f32 = 1.0 / 240.0;
/// Longer than this and a movement would seem to jump; better a moment late.
const LONGEST: f32 = 0.034;
/// The longest wait for news of the music: the bars still have to fall when the ear has nothing more to say.
const UNHEARD: Duration = Duration::from_millis(25);
/// The shortest time between two pictures of which only the music is new.
const SOONEST: Duration = Duration::from_millis(12);
/// How often to look for another copy that is there but cannot be asked.
const PATIENCE: u32 = 60;
/// Still for so long, it is worth tidying up.
const LULL: Duration = Duration::from_secs(3);
/// Music after so long without any is a new time of it.
const SILENCE: Duration = Duration::from_secs(600);

fn main() {
    #[cfg(feature = "tour")]
    tour::last_words();
    // Before anything else: this program may lie among downloads, and what lies beside it there is not to be loaded in place of Windows' own.
    let _ = unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) };
    let args: Vec<String> = std::env::args().skip(1).collect();
    let said = |a: &str| args.iter().any(|b| b == a);
    os::trace("main");
    // On a tour what it has to say goes to whoever watches.
    if !args.iter().any(|a| a == "--tour") {
        os::falls::listen();
    }
    if args.first().is_some_and(|a| a == taskbar::GUARD) {
        return taskbar::guard(&args[1..]);
    }
    if args.first().is_some_and(|a| a == taskbar::APART) {
        std::process::exit(taskbar::apart(&args[1..]));
    }
    #[cfg(feature = "tour")]
    if let Some(file) = args.iter().position(|a| a == "--stand-in").and_then(|i| args.get(i + 1)) {
        taskbar::stand_in(file);
    }
    if args.first().is_some_and(|a| a == "--relay") {
        // Before it would belong to a console, for it has to outlive that.
        return relay::helper(&args[1..], setup::runs);
    }
    // Started from a console, we want to be heard there. Access is denied to those who have one already.
    let heard = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) }.map_or_else(|e| e.code() == E_ACCESSDENIED, |_| true);
    let done = |r: std::result::Result<(), String>| {
        if let Err(e) = r {
            eprintln!("{e}");
            // A double-click. Not the installed copy, nor one with a guard: with a box open they would pass for one that runs.
            if !heard && args.is_empty() && !setup::installed() {
                let why = if setup::too_old() { "\n\nSuave needs Windows 11." } else { "" };
                unsafe { MessageBoxW(None, &HSTRING::from(format!("{e}{why}")), w!("Suave"), MB_ICONWARNING | MB_SETFOREGROUND) };
            }
            if setup::installed() {
                os::falls::note(&e);
                taskbar::wait_for_guard();
            }
            std::process::exit(taskbar::FAILED);
        }
    };
    match args.first().map(String::as_str) {
        Some("--version") => return println!("Suave {}", env!("CARGO_PKG_VERSION")),
        Some("--help" | "-h" | "/?") => return println!("{HELP}{}", if cfg!(feature = "tour") { TOUR } else { "" }),
        Some("--update") => std::process::exit(os::update::command()),
        #[cfg(feature = "tour")]
        Some("--relay-look") => return relay::look(&args[1..]),
        #[cfg(feature = "tour")]
        Some("--tile") => return tiles::trial(&args[1..]),
        #[cfg(feature = "tour")]
        Some("--tray") => return os::tray::trial(&args[1..]),
        #[cfg(feature = "tour")]
        Some("--fly") => return tiles::fly(&args[1..]),
        #[cfg(feature = "tour")]
        Some("--beads") => return beads::trial(&args[1..]),
        // Before anything that starts a shell: whatever this is given, nothing is started by it.
        Some("--pin") => std::process::exit(os::asked::command(args.get(1).map(String::as_str), || win::other().is_some_and(win::tell_pin))),
        _ => {}
    }
    if let Some(code) = setup::answer(&std::env::args().collect::<Vec<_>>()) {
        std::process::exit(code);
    }
    let tour = args.iter().position(|a| a == "--tour").and_then(|i| Some(Tour::new(args.get(i + 1)?, args.get(i + 2).map(String::as_str), args.get(i + 3).map(String::as_str))));
    // A tour takes nothing away from the copy that runs.
    if tour.is_none() {
        for _ in 0..PATIENCE {
            let other = win::other();
            match turn(said, other.is_some(), || other.is_some_and(setup::is_installed_one)) {
                Turn::Leave(code) => std::process::exit(code),
                Turn::Restart => {
                    if !other.is_some_and(win::restart_other) {
                        eprintln!("Suave cannot be reached.");
                        std::process::exit(1);
                    }
                    return;
                }
                Turn::Stays => {
                    eprintln!("To quit installed Suave, click the cross at the end of the bar. To start it anew: suave.exe --restart . To remove it: suave.exe --uninstall");
                    std::process::exit(1);
                }
                Turn::Ask(quit) => return other.map_or((), |other| win::ask_other(other, quit)),
                Turn::Dismiss => {
                    // One that has fallen is not there for a moment, but its guard is.
                    if let (false, Ok(exe)) = (setup::installed(), std::env::current_exe()) {
                        taskbar::dismiss(&exe);
                    }
                    return;
                }
                Turn::Try => {}
            }
            if win::only_one() {
                break;
            }
            // Another was started in the same moment and has no window yet, or is just on its way out.
            std::thread::sleep(Duration::from_millis(50));
        }
        if !win::only_one() {
            std::process::exit(if said(taskbar::WATCHED) { taskbar::SURPLUS } else { 0 });
        }
    }
    done(run(tour, said("--over"), said("--whole") || setup::installed()).map_err(|e| format!("Suave could not start: {e}")));
}

/// When measuring what the tests reach, what was counted is written down now: the process is ended so abruptly that it would be lost.
#[cfg(coverage_nightly)]
fn counted() {
    extern "C" {
        fn __llvm_profile_write_file() -> std::ffi::c_int;
    }
    unsafe { __llvm_profile_write_file() };
}
#[cfg(not(coverage_nightly))]
fn counted() {}

/// What a start does about the copy that may run already.
#[derive(Debug, PartialEq)]
enum Turn {
    /// End with this number.
    Leave(i32),
    /// The one that runs is to end and start again.
    Restart,
    /// It was asked to quit, and is the installed shell, which does not.
    Stays,
    /// The one that runs is asked: to quit, or else to open its search.
    Ask(bool),
    /// None runs and it was to quit: what is left of one, its guard, is sent away.
    Dismiss,
    /// None runs: be the one.
    Try,
}
/// `there`: another copy runs; `installed_one`: it is the installed one, which is only looked at when somebody wants it gone.
fn turn(said: impl Fn(&str) -> bool, there: bool, installed_one: impl FnOnce() -> bool) -> Turn {
    match there {
        // Started by a guard that is not needed: whatever else was said, it only goes.
        true if said(taskbar::WATCHED) => Turn::Leave(taskbar::SURPLUS),
        true if said("--restart") => Turn::Restart,
        true if said("--quit") && installed_one() => Turn::Stays,
        true => Turn::Ask(said("--quit")),
        false if said("--quit") => Turn::Dismiss,
        false => Turn::Try,
    }
}

/// Wait for so many beats of the screen. Now and then there are none, when the compositor starts anew or the screen changes, and then
/// nobody else would slow us down.
fn beat(n: u32) {
    let begun = Instant::now();
    let fine = (0..n).all(|_| unsafe { DwmFlush() }.is_ok());
    if !fine || begun.elapsed() < Duration::from_millis(1) {
        std::thread::sleep(Duration::from_millis(8));
    }
}

/// Everything that happens to a shell, one picture after the other, until it is to end. Each head has one of these.
fn draw(s: &mut Shell, post: &std::sync::mpsc::Receiver<sys::Msg>, tour: &mut Option<Tour>) {
    let mut last: Option<Instant> = None;
    // So many pictures in a row have not come out.
    let mut failed = 0;
    let mut begun = false;
    // The first time when the icons have come.
    let mut tidy = Some(Instant::now() + 2 * LULL);
    // When there last was music.
    let mut sang: Option<Instant> = None;
    loop {
        let woke = Instant::now();
        win::pump();
        while let Some(e) = win::next() {
            s.event(e);
        }
        for m in post.try_iter() {
            s.message(m);
        }
        if let Some(t) = tour {
            t.step(s);
        }
        s.arrive();
        let heard = woke.elapsed();
        if s.quit {
            break;
        }
        // While music plays and nothing else moves, there is no need to ask all the rest every time.
        let swaying = s.swaying();
        let asleep = !swaying && !s.restless();
        // Music brings back much of what was let go, and can go on for hours: once it has begun it is tidied up again. Not after
        // every pause between two songs.
        if (swaying || s.levels.iter().any(|l| l.moving())) && sang.replace(woke).is_none_or(|t| woke - t > SILENCE) {
            tidy = Some(woke + LULL);
        }
        // The meters in the bar move now and then, and music or a dock that just stands there is no reason either: in all of that,
        // which can go on for hours, it is tidied up once, a while after the last thing that was more.
        // What could not be tidied while it was up is, a while after it has closed, however it closed.
        let owed = s.rest_owed && s.open.is_none() && !s.near && s.over.is_none() && std::mem::take(&mut s.rest_owed);
        if !asleep && (owed || s.open.is_some() || s.near || s.over.is_some() || [&s.pill_d, &s.quick_d, &s.start_d, &s.dock_d, &s.switch_in].iter().any(|d| d.moving())) {
            tidy = Some(woke + LULL);
        } else if tidy.is_some_and(|t| woke >= t) && (asleep || !s.busy()) {
            tidy = None;
            s.tidy();
        }
        if asleep {
            last = None;
            let tidying = tidy.map_or(u32::MAX, |t| (t - woke).as_millis() as u32 + 1);
            win::doze(s.patience().min(tour.as_ref().map_or(u32::MAX, Tour::patience)).min(tidying));
            continue;
        }
        // While the ear is the clock, whatever else wakes us, as a pointer that moves over the bar does, is no reason to be quicker.
        if let Some(early) = last.filter(|_| s.paced() && !s.busy()).and_then(|l| SOONEST.checked_sub(l.elapsed())) {
            win::nap(early);
            continue;
        }
        if swaying && !s.due() {
            // The ear is the only clock needed here: it speaks as often as there is something new to show.
            let now = Instant::now();
            s.hum(last.map_or(FIRST, |l| (now - l).as_secs_f32().min(LONGEST)));
            if let Some(t) = tour {
                t.frame(last.map(|l| now - l), [heard.as_secs_f32() * 1000.0, now.elapsed().as_secs_f32() * 1000.0, 0.0, 0.0]);
            }
            last = Some(now);
            win::nap(tour.as_ref().map_or(UNHEARD, |t| t.nap(UNHEARD)));
            continue;
        }
        if s.beats > 1 && last.is_some() && !s.busy() && !s.paced() {
            // Rings that go on for hours look the same at half the rate of a fast screen, for half the work. The
            // wait below is over at once then: the screen has long taken the picture before.
            beat(s.beats);
        }
        // One wait for every picture and no more: the screen hands out one permission at a time.
        s.g.wait();
        let now = Instant::now();
        s.advance(last.map_or(FIRST, |l| (now - l).as_secs_f32().min(LONGEST)));
        let drawn = s.draw();
        let painted = now.elapsed();
        // What was begun has to be ended, also when something went wrong on the way.
        let shown = s.g.end();
        match drawn.and(shown) {
            Ok(sent) => {
                failed = 0;
                if let Some(t) = tour {
                    t.frame(last.map(|l| now - l), [heard.as_secs_f32() * 1000.0, painted.as_secs_f32() * 1000.0, sent[0], sent[1]]);
                }
                last = Some(now);
                if !std::mem::replace(&mut begun, true) {
                    os::trace("first picture");
                }
                // While only the music goes on, the next picture can wait for what the ear says next.
                if s.paced() && !s.busy() {
                    win::nap(tour.as_ref().map_or(UNHEARD, |t| t.nap(UNHEARD)));
                }
            }
            Err(e) => {
                if let Some(t) = tour {
                    t.spoilt(&e);
                }
                if s.g.lost() || gfx::gone(&e) {
                    last = None;
                    s.rebuild_soon(100);
                } else {
                    // Time goes on: what moves is past the place where it could not be drawn, and does not creep through it.
                    last = Some(now);
                    failed += 1;
                    // What was to be shown has not been: all of it once more.
                    s.touch();
                    s.g.spoilt();
                    // Not again at once for ever, or a fault that stays would keep the processor busy.
                    std::thread::sleep(Duration::from_millis(if failed > 3 { 50 } else { 4 }));
                }
            }
        }
    }
}

fn run(mut tour: Option<Tour>, over: bool, whole: bool) -> Result<()> {
    let real = tour.is_none();
    win::go_first();
    gfx::wake();
    unsafe { RoInitialize(RO_INIT_SINGLETHREADED)? };
    let ears = win::begin()?;
    let (link, post) = sys::Link::new(ears);
    let whole = whole && tour.is_none();
    // Before anything is taken there has to be somebody who sees it if we fall, and who gives it back. But starting a program can take
    // seconds, when it is looked at for viruses first, and the bar need not wait for that.
    let guard = whole.then(|| {
        std::thread::spawn(|| {
            taskbar::watch_over();
            win::end_late();
            os::trace("guard");
            taskbar::hide();
            os::trace("taskbar told to go");
        })
    });
    let mut s = Shell::new(link, whole, !over && tour.is_none(), tour.is_some(), None)?;
    if tour.is_none() {
        s.load_shortcuts();
        // Whatever there was to say to whom started us has been said. Windows ends everybody who still belongs to a console when its
        // window is closed, and that is what people do with the one they have just installed Suave from.
        os::leave_console();
    }
    os::trace("shell");
    draw(&mut s, &post, &mut tour);
    if let Some(t) = tour {
        t.report();
    }
    if let Some(g) = guard {
        // Or it would take away what is just being given back.
        let _ = g.join();
    }
    // First the others, and what they still have to say: it is to be written down.
    s.heads_gone();
    post.try_iter().for_each(|m| s.message(m));
    s.close();
    // The next one goes on with it, unless there is none: then the screens are as they were.
    // Not while another version takes over, which has them in its hand already.
    if real && taskbar::stays() != Some(taskbar::AGAIN) && !relay::under_way() {
        os::night::put_back();
    }
    counted();
    if let Some(code) = taskbar::stays() {
        // By which our guard knows how to go on.
        unsafe {
            let _ = TerminateProcess(GetCurrentProcess(), code as u32);
        }
    }
    taskbar::goodbye();
    // All is written down and given back. Taking everything apart in order can keep a busy graphics driver occupied for seconds, and
    // whoever updates us is waiting for this file.
    unsafe {
        let _ = TerminateProcess(GetCurrentProcess(), 0);
    }
    Ok(())
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    fn with(words: &[&str], there: bool, installed: bool) -> Turn {
        turn(|a| words.contains(&a), there, || installed)
    }
    #[test]
    fn a_start_beside_one_that_runs_asks_it_and_the_installed_shell_does_not_quit() {
        assert_eq!(with(&[], false, false), Turn::Try);
        assert_eq!(with(&[], true, false), Turn::Ask(false));
        // A start of the installed one by hand opens its search, and nothing more.
        assert_eq!(with(&[], true, true), Turn::Ask(false));
        assert_eq!(with(&["--quit"], true, false), Turn::Ask(true));
        assert_eq!(with(&["--quit"], true, true), Turn::Stays);
        assert_eq!(with(&["--restart"], true, true), Turn::Restart);
        assert_eq!(with(&["--quit"], false, true), Turn::Dismiss);
        assert_eq!(with(&["--restart"], false, false), Turn::Try);
        // What a guard starts when it is not needed goes, whatever it was started with before.
        assert_eq!(with(&[taskbar::WATCHED, "--quit"], true, true), Turn::Leave(taskbar::SURPLUS));
        assert_eq!(with(&[taskbar::WATCHED], false, false), Turn::Try);
    }
    #[test]
    fn whether_it_is_the_installed_one_is_only_asked_when_that_counts() {
        for words in [&[][..], &["--restart"]] {
            assert_ne!(turn(|a| words.contains(&a), true, || panic!("not asked")), Turn::Stays);
        }
    }
}
