//! Windows that have gone down so that the desktop is seen, and will come back. They are only minimised, which loses nothing: Windows keeps
//! where each stood, and whether it was maximised. Each carries a note on it that says who has put it down, so that they also come back when
//! we fall: whoever cleans up after us, or starts after us, brings them up.
//!
//! Going down and coming up take as long as the program likes. So the note is only taken off when Windows says that a window is coming up
//! (`came_up`), never because of what we have asked of it: one that is slow would be down without a note, and nobody would know it again.
//! The note also says where it lay among the others: minimised windows of several programs lie in the order in which they got there.
use super::dress;
use super::place::answers;
use super::window::{cloaked, every};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HANDLE, HWND};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::{IShellDispatch4, Shell};
use windows::Win32::UI::WindowsAndMessaging::*;

const MARK: PCWSTR = w!("Suave.Away");
/// Beside the number of the process: it was snapped to a side, and it has been asked to come up.
const ARRANGED: u64 = 1 << 32;
const COMING: u64 = 1 << 33;
/// Above these: how many lay over it when it went down.
const RANK: u32 = 40;

fn note(h: HWND) -> u64 {
    unsafe { GetPropW(h, MARK) }.0 as usize as u64
}
fn write(h: HWND, v: u64) -> bool {
    unsafe { SetPropW(h, MARK, Some(HANDLE(v as usize as _))) }.is_ok()
}
fn wipe(h: HWND) {
    let _ = unsafe { RemovePropW(h, MARK) };
}
/// Which process has put it down; 0 for nobody.
fn marked(h: HWND) -> u32 {
    note(h) as u32
}
fn rank(h: HWND) -> u64 {
    note(h) >> RANK
}
fn small(h: HWND) -> bool {
    unsafe { IsIconic(h) }.as_bool()
}
/// Has it been put down, and is it still?
pub fn is(h: isize) -> bool {
    let h = super::hwnd(h);
    marked(h) != 0 && small(h)
}
/// Has it a note: put down, on its way there, or on its way back?
pub fn noted(h: isize) -> bool {
    marked(super::hwnd(h)) != 0
}
/// Has it been asked to come up, and has not said yet that it does?
pub fn coming(h: isize) -> bool {
    note(super::hwnd(h)) & COMING != 0
}
/// Put it down, without giving anything else the keyboard. `over`: how many of those that go down lie over it. False: it takes no orders
/// from us, and stays where it is.
pub fn put(h: isize, over: usize) -> bool {
    let h = super::hwnd(h);
    unsafe {
        // One that hangs would go down whenever it wakes, also long after everybody has come back.
        if IsIconic(h).as_bool() || IsHungAppWindow(h).as_bool() {
            return false;
        }
        let arranged = if IsWindowArranged(h).as_bool() { ARRANGED } else { 0 };
        // Without the note it would be forgotten if we fell: then it is not touched.
        if !write(h, std::process::id() as u64 | arranged | (over.min(0xFFFF) as u64) << RANK) {
            return false;
        }
        // Not waited for: one that hangs would keep us.
        if ShowWindowAsync(h, SW_SHOWMINNOACTIVE).as_bool() {
            true
        } else {
            wipe(h);
            false
        }
    }
}
/// How one comes back: as large as it was, and at the side it was snapped to.
fn how(large: bool, arranged: bool) -> SHOW_WINDOW_CMD {
    // Windows has no way to maximise, or to snap again, without giving the keyboard.
    if large {
        SW_SHOWMAXIMIZED
    } else if arranged {
        SW_RESTORE
    } else {
        SW_SHOWNOACTIVATE
    }
}
/// Bring it up again, as it was. One that has not gone down yet is told all the same: it hears the one after the other.
pub fn back(h: isize) {
    let h = super::hwnd(h);
    let said = note(h);
    if said as u32 == 0 {
        return;
    }
    unsafe {
        let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        let large = if small(h) { GetWindowPlacement(h, &mut p).is_ok() && p.flags.contains(WPF_RESTORETOMAXIMIZED) } else { IsZoomed(h).as_bool() };
        write(h, said | COMING);
        let _ = ShowWindowAsync(h, how(large, said & ARRANGED != 0));
    }
}
/// Windows says that it is coming up, whoever has brought it: the note has done its work.
pub fn came_up(h: isize) {
    let h = super::hwnd(h);
    if marked(h) != 0 {
        wipe(h);
    }
}
fn among(all: Vec<HWND>, whose: impl Fn(u32) -> bool) -> Vec<isize> {
    all.into_iter().filter(|h| Some(marked(*h)).is_some_and(|m| m != 0 && whose(m))).map(super::id).collect()
}
/// From the one that lay over all the others to the one below them all, as they were before they went down.
fn as_they_lay(mut all: Vec<isize>) -> Vec<isize> {
    all.sort_by_key(|h| rank(super::hwnd(*h)));
    all
}
fn ours() -> Vec<isize> {
    let us = std::process::id();
    as_they_lay(among(every(), |who| who == us))
}
/// Those that are down on the desktop that is shown, from the front to the back. One that hangs cannot be brought up, and is not counted
/// until it wakes: else every Win+D would be taken to bring it back.
pub fn here() -> Vec<isize> {
    let can = |h: HWND| small(h) && !cloaked(h) && !unsafe { IsHungAppWindow(h) }.as_bool();
    ours().into_iter().filter(|h| can(super::hwnd(*h))).collect()
}
/// Bring up what a Suave that is gone has put down, and with `ours` what this one has. From the back, so that the front one comes last and
/// lies above the others.
pub fn sweep(with_ours: bool) {
    let us = std::process::id();
    let all = as_they_lay(among(every(), |who| dress::mine(who, us, dress::lives, with_ours)));
    for h in all.into_iter().rev() {
        let w = super::hwnd(h);
        // Somebody else who is gone has nothing on its way: what is up is up, and only the note is left.
        if marked(w) != us && !small(w) {
            wipe(w);
        } else {
            back(h);
        }
    }
}
/// Before we go: everything of ours comes up, and for a moment we wait to see it there, for nobody will hear it later.
pub fn all_back() {
    sweep(true);
    let begun = std::time::Instant::now();
    while ours().into_iter().any(|h| is(h) && answers(super::hwnd(h))) && begun.elapsed() < std::time::Duration::from_millis(500) {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    ours().into_iter().filter(|h| !is(*h)).for_each(|h| wipe(super::hwnd(h)));
}
/// Put these over each other again as they are listed, from the front to the back: those of several programs come up in whatever order
/// they are ready. On a thread of its own, for each has to answer.
pub fn restack(order: Vec<isize>) {
    super::spawn("stack", move || stack(&order));
}
fn stack(order: &[isize]) {
    if every().into_iter().map(super::id).filter(|h| order.contains(h)).eq(order.iter().copied()) {
        return;
    }
    let mut above: Option<HWND> = None;
    for h in order.iter().map(|h| super::hwnd(*h)) {
        // One that is always on top has a place of its own, and would lose it behind another.
        let top = unsafe { GetWindowLongW(h, GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST.0 != 0;
        // One that is only slow is waited for, one that hangs is not.
        if top || unsafe { IsHungAppWindow(h) }.as_bool() {
            continue;
        }
        if let Some(above) = above {
            let how = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
            let _ = unsafe { SetWindowPos(h, Some(above), 0, 0, 0, 0, how) };
        }
        above = Some(h);
    }
}
/// Windows' own showing of the desktop, and back: for the windows we cannot touch, such as those of an administrator. It minimises what is
/// up and brings back only what it has minimised itself, so ours, which are down already, are none of its business. Everything of the
/// shell is asked on a thread of its own.
pub fn by_windows() {
    super::spawn("toggle desktop", || unsafe {
        // The thread was begun for the other kind of COM.
        CoUninitialize();
        if CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_err() {
            return;
        }
        if let Ok(shell) = CoCreateInstance::<_, IShellDispatch4>(&Shell, None, CLSCTX_INPROC_SERVER) {
            let _ = shell.ToggleDesktop();
        }
    });
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use crate::desk::over::tests::{pump, unseen};
    use crate::os::{hwnd, id};

    unsafe extern "system" fn plain(h: HWND, m: u32, w: windows::Win32::Foundation::WPARAM, l: windows::Win32::Foundation::LPARAM) -> windows::Win32::Foundation::LRESULT {
        unsafe { DefWindowProcW(h, m, w, l) }
    }
    fn window(x: i32) -> isize {
        unsafe {
            let class = w!("Suave.Test.Away");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(plain), lpszClassName: class, ..Default::default() });
            id(CreateWindowExW(Default::default(), class, w!("test"), WS_OVERLAPPEDWINDOW | WS_VISIBLE, x, 60, 500, 400, None, None, None, None).unwrap())
        }
    }
    fn at(h: isize) -> (i32, i32, i32, i32, bool) {
        let mut r = Default::default();
        let _ = unsafe { GetWindowRect(hwnd(h), &mut r) };
        (r.left, r.top, r.right, r.bottom, unsafe { IsZoomed(hwnd(h)) }.as_bool())
    }
    fn order(of: &[isize]) -> Vec<isize> {
        every().into_iter().map(id).filter(|h| of.contains(h)).collect()
    }

    /// With the real Windows, on a desktop of its own that nobody sees.
    #[test]
    #[ignore = "speaks to the desktop"]
    fn windows_that_were_put_down_come_back_as_they_were() {
        unseen(w!("SuaveAwayTest"), on);
    }
    fn on(_: windows::Win32::Graphics::Direct3D11::ID3D11Device) {
        let all = [window(20), window(120), window(220)];
        let _ = unsafe { ShowWindow(hwnd(all[1]), SW_MAXIMIZE) };
        pump(100);
        for h in all {
            let _ = unsafe { SetWindowPos(hwnd(h), Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE) };
        }
        pump(100);
        let (stood, lay) = (all.map(at), order(&all));
        assert!(stood[1].4, "maximised");
        for (n, h) in lay.clone().into_iter().enumerate() {
            assert!(put(h, n));
            // Asked to go down, it has its note before it is there.
            assert!(noted(h));
        }
        pump(200);
        assert!(all.iter().all(|h| is(*h)));
        assert!(!put(all[0], 0), "it is down already");
        assert_eq!(here(), lay, "from the front to the back");
        // Those of a Suave that lives are left in peace by one that cleans up after another.
        sweep(false);
        pump(100);
        assert!(all.iter().all(|h| is(*h) && !coming(*h)));
        sweep(true);
        assert!(all.iter().all(|h| coming(*h)), "the note stays until Windows says they are up");
        pump(300);
        assert!(all.iter().all(|h| !is(*h) && noted(*h)));
        all.iter().for_each(|h| came_up(*h));
        assert!(all.iter().all(|h| !noted(*h)));
        assert_eq!(all.map(at), stood, "where and how large they were");
        assert_eq!(order(&all), lay, "and which lies over which");
        // Asked for before it has gone down, it hears the one after the other and ends up where it was.
        for (n, h) in all.into_iter().enumerate() {
            assert!(put(h, 0));
            back(h);
            pump(300);
            assert_eq!((is(h), at(h)), (false, stood[n]), "{n}");
            came_up(h);
        }
        // Nobody is there: a note of a process that is gone, on one that is down and on one that somebody has brought up since.
        let gone = |h: isize| {
            write(hwnd(h), (u32::MAX - 3) as u64);
        };
        assert!(put(all[2], 0));
        pump(100);
        gone(all[2]);
        gone(all[0]);
        sweep(false);
        pump(200);
        assert_eq!((is(all[2]), at(all[2]), coming(all[2])), (false, stood[2], true));
        assert_eq!((noted(all[0]), at(all[0])), (false, stood[0]), "only its note was left");
        // Before we go they all come up, and no note is left behind.
        assert!(put(all[0], 1) && put(all[1], 0));
        pump(100);
        all_back_while_they_answer(&all);
        assert!(all.iter().take(2).all(|h| !noted(*h)));
        assert_eq!(at(all[1]), stood[1]);
        for h in all {
            let _ = unsafe { DestroyWindow(hwnd(h)) };
        }
    }
    /// `all_back` waits for windows to answer, and these are of this very thread: they are asked from here, and then it is told.
    fn all_back_while_they_answer(all: &[isize]) {
        sweep(true);
        pump(200);
        assert!(all.iter().take(2).all(|h| !is(*h)));
        all_back();
    }

    windows_core::link!("user32.dll" "system" fn GetThreadDesktop(thread: u32) -> isize);
    windows_core::link!("user32.dll" "system" fn SetThreadDesktop(desktop: isize) -> windows::core::BOOL);
    /// A window on a thread of its own, as that of another program would be: it comes up when it is ready. `slow`: how long it takes to hear
    /// anything.
    fn elsewhere(x: i32, slow: u64) -> (isize, std::sync::mpsc::Sender<u64>, std::thread::JoinHandle<()>) {
        let (made, got) = std::sync::mpsc::channel();
        // To its thread: hear nothing for so many milliseconds. It ends when nobody is left to say anything.
        let (end, ends) = std::sync::mpsc::channel::<u64>();
        let desktop = unsafe { GetThreadDesktop(windows::Win32::System::Threading::GetCurrentThreadId()) };
        let thread = std::thread::spawn(move || {
            assert!(unsafe { SetThreadDesktop(desktop) }.as_bool());
            let h = window(x);
            made.send(h).unwrap();
            loop {
                match ends.try_recv() {
                    Ok(deaf) => std::thread::sleep(std::time::Duration::from_millis(deaf)),
                    Err(std::sync::mpsc::TryRecvError::Empty) => {}
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => break,
                }
                std::thread::sleep(std::time::Duration::from_millis(slow));
                pump(5);
            }
            let _ = unsafe { DestroyWindow(hwnd(h)) };
        });
        (got.recv().unwrap(), end, thread)
    }

    #[test]
    #[ignore = "speaks to the desktop"]
    fn windows_of_several_programs_keep_their_order_and_slow_ones_their_note() {
        unseen(w!("SuaveAwaySeveral"), several);
    }
    fn several(_: windows::Win32::Graphics::Direct3D11::ID3D11Device) {
        // The second is slow, so it comes up last and would end up on top of those it lay under.
        let made = [elsewhere(20, 1), elsewhere(120, 250), elsewhere(220, 1), elsewhere(320, 60)];
        let all = [made[0].0, made[1].0, made[2].0, made[3].0];
        for h in all {
            let _ = unsafe { SetWindowPos(hwnd(h), Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE) };
        }
        pump(600);
        let lay = order(&all);
        for (n, h) in lay.iter().enumerate().rev() {
            assert!(put(*h, n));
        }
        // The slow one is not down yet, and has its note: whoever asks for those that are down does not get it, and once it is down does.
        assert!(noted(all[1]) && !is(all[1]));
        pump(800);
        assert!(all.iter().all(|h| is(*h)));
        assert_eq!(here(), lay, "as they lay, and not as they happened to get there: {:?}", order(&all));
        for h in lay.iter().rev() {
            back(*h);
        }
        pump(800);
        assert!(all.iter().all(|h| !is(*h)));
        // As they are ready they may lie in another order, and are put over each other again.
        println!("came up as {:?}, lay as {lay:?}", order(&all));
        stack(&lay);
        pump(600);
        assert_eq!(order(&all), lay);
        // Also when they have been shuffled on purpose: the front one behind the last.
        let _ = unsafe { SetWindowPos(hwnd(lay[0]), Some(hwnd(lay[3])), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
        pump(400);
        assert_ne!(order(&all), lay);
        stack(&lay);
        pump(600);
        assert_eq!(order(&all), lay);
        all.iter().for_each(|h| came_up(*h));

        // One that hangs while it is down keeps its note, but it is not one of those a Win+D would bring back.
        let (hung, fine) = (all[2], all[0]);
        assert!(put(hung, 0) && put(fine, 1));
        pump(600);
        assert_eq!(here().len(), 2);
        made[2].1.send(9000).unwrap();
        let begun = std::time::Instant::now();
        while !unsafe { IsHungAppWindow(hwnd(hung)) }.as_bool() && begun.elapsed() < std::time::Duration::from_secs(8) {
            // Somebody has to want something of it for Windows to notice that it does not answer.
            let _ = unsafe { PostMessageW(Some(hwnd(hung)), WM_NULL, Default::default(), Default::default()) };
            pump(200);
        }
        assert!(unsafe { IsHungAppWindow(hwnd(hung)) }.as_bool(), "it did not hang");
        assert_eq!(here(), [fine]);
        assert!(noted(hung));
        // Once it wakes it counts again.
        let begun = std::time::Instant::now();
        while here().len() < 2 && begun.elapsed() < std::time::Duration::from_secs(8) {
            pump(200);
        }
        assert_eq!(here().len(), 2);
        back(hung);
        back(fine);
        pump(900);
        all.iter().for_each(|h| came_up(*h));
        for (_, end, thread) in made {
            drop(end);
            thread.join().unwrap();
        }
    }

    #[test]
    #[ignore = "speaks to the desktop"]
    fn one_that_is_down_goes_home_from_its_tile_and_is_not_put_down_again() {
        unseen(w!("SuaveAwayTiles"), tiles);
    }
    fn tiles(_: windows::Win32::Graphics::Direct3D11::ID3D11Device) {
        use crate::os::place;
        let h = window(40);
        pump(100);
        let home = at(h);
        let tile = crate::tile::Place { x: 300, y: 200, w: 400, h: 300 };
        // As the tiles stop while it is plainly down: it stays down, and comes up where it stood before them.
        for wanted_first in [false, true] {
            assert!(place::put(hwnd(h), tile));
            pump(100);
            assert!(put(h, 0));
            pump(200);
            if wanted_first {
                // Asked up, and before it has heard that, the tiles give it back.
                back(h);
                place::back(hwnd(h));
            } else {
                place::back(hwnd(h));
                pump(200);
                assert!(is(h), "it stays down");
                back(h);
            }
            pump(400);
            assert_eq!((is(h), at(h)), (false, home), "{wanted_first}");
            came_up(h);
        }
        let _ = unsafe { DestroyWindow(hwnd(h)) };
    }
}
