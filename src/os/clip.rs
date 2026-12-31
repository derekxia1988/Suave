//! Text on the clipboard. Another program may hold it for a moment; a few tries within 50 ms are worth it, more are not.
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Ole::{CF_HDROP, CF_UNICODETEXT};
use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, IsHungAppWindow, HWND_MESSAGE, WINDOW_EX_STYLE, WINDOW_STYLE};

/// Longer than this, in 16 bit units, is not something to be handled as a line of text.
const MOST: usize = 16 << 20;

/// The clipboard while it is ours.
struct Open;
impl Open {
    fn new(owner: Option<HWND>) -> Option<Open> {
        let begun = Instant::now();
        loop {
            if unsafe { OpenClipboard(owner) }.is_ok() {
                return Some(Open);
            }
            if begun.elapsed() > Duration::from_millis(45) {
                return None;
            }
            std::thread::sleep(Duration::from_millis(3));
        }
    }
}
impl Drop for Open {
    fn drop(&mut self) {
        let _ = unsafe { CloseClipboard() };
    }
}
/// A window that only exists to own what is put on the clipboard: without an owner Windows refuses the data.
struct Owner(HWND);
impl Owner {
    fn new() -> Option<Owner> {
        let w = unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), None, WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None) };
        w.ok().map(Owner)
    }
}
impl Drop for Owner {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

pub fn read() -> Option<String> {
    let _open = Open::new(None)?;
    unsafe {
        // A program may only promise the text and be asked for it now; one that hangs would make us hang with it.
        if GetClipboardOwner().is_ok_and(|w| IsHungAppWindow(w).as_bool()) {
            return None;
        }
        let memory = HGLOBAL(GetClipboardData(CF_UNICODETEXT.0 as u32).ok()?.0);
        let units = GlobalSize(memory) / 2;
        let p = GlobalLock(memory) as *const u16;
        if p.is_null() {
            return None;
        }
        // Whoever put it there may have left out the zero at the end.
        let wide = std::slice::from_raw_parts(p, units.min(MOST + 1));
        let text = (wide.len() <= MOST || wide.contains(&0)).then(|| super::text(wide));
        let _ = GlobalUnlock(memory);
        text
    }
}
/// A block of memory with these bytes, in the form the clipboard takes over.
fn block(bytes: &[u8]) -> Option<HGLOBAL> {
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).ok()?;
        let p = GlobalLock(memory) as *mut u8;
        if p.is_null() {
            let _ = GlobalFree(Some(memory));
            return None;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
        let _ = GlobalUnlock(memory);
        Some(memory)
    }
}
/// Hand a block to the clipboard. It is Windows' from then on, unless it says no.
fn give(format: u32, memory: HGLOBAL) -> bool {
    let taken = unsafe { SetClipboardData(format, Some(HANDLE(memory.0))) }.is_ok();
    if !taken {
        let _ = unsafe { GlobalFree(Some(memory)) };
    }
    taken
}
/// `also`: further forms of the same, by number of format.
fn put(s: &str, also: &[(u32, &[u8])]) -> bool {
    let wide: Vec<u8> = s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
    // Everything that can fail for us happens before what is there is thrown away.
    let Some(owner) = Owner::new() else { return false };
    let Some(memory) = block(&wide) else { return false };
    let open = Open::new(Some(owner.0));
    if open.is_none() || unsafe { EmptyClipboard() }.is_err() {
        let _ = unsafe { GlobalFree(Some(memory)) };
        return false;
    }
    for (format, bytes) in also {
        if let Some(memory) = block(bytes) {
            give(*format, memory);
        }
    }
    give(CF_UNICODETEXT.0 as u32, memory)
}
pub fn write(s: &str) -> bool {
    put(s, &[])
}

/// The list of these files as the clipboard holds one (`DROPFILES`): where the names begin, a point that is not used, two notes,
/// and then the names, each ended by a zero and all of them by one more.
fn file_list(paths: &[String]) -> Vec<u8> {
    let head: [u32; 5] = [20, 0, 0, 0, 1];
    let names = paths.iter().flat_map(|p| p.encode_utf16().chain([0])).chain([0]);
    head.into_iter().flat_map(u32::to_le_bytes).chain(names.flat_map(u16::to_le_bytes)).collect()
}
/// Put files on the clipboard, to be pasted where files are taken. Says whether that worked. Not on the thread that draws.
pub fn write_files(paths: &[String]) -> bool {
    if paths.is_empty() {
        return false;
    }
    let Some(owner) = Owner::new() else { return false };
    let Some(memory) = block(&file_list(paths)) else { return false };
    let open = Open::new(Some(owner.0));
    if open.is_none() || unsafe { EmptyClipboard() }.is_err() {
        let _ = unsafe { GlobalFree(Some(memory)) };
        return false;
    }
    give(CF_HDROP.0 as u32, memory)
}

/// The clipboard of Windows, for the keys of text fields.
pub struct Shared;
impl crate::base::field::Clipboard for Shared {
    fn read(&mut self) -> Option<String> {
        read()
    }
    fn write(&mut self, text: &str) -> bool {
        write(text)
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    /// Text in any of its shapes: what can be put back from the text alone.
    fn only_text() -> Option<bool> {
        let _open = Open::new(None)?;
        let (mut format, mut any) = (0, false);
        loop {
            format = unsafe { EnumClipboardFormats(format) };
            match format {
                0 => return Some(any),
                // Text, OEM text, Unicode text and the note of which language it is in.
                1 | 7 | 13 | 16 => any = true,
                _ => return None,
            }
        }
    }
    /// Puts back what was there, unless somebody has copied something else in the meantime.
    struct Back {
        was: Option<String>,
        left_at: u32,
        quiet: u32,
    }
    impl Drop for Back {
        fn drop(&mut self) {
            if unsafe { GetClipboardSequenceNumber() } != self.left_at {
                return;
            }
            match &self.was {
                Some(s) => assert!(put(s, &[(self.quiet, &[0; 4])]), "the clipboard could not be put back"),
                None => {
                    if let Some(owner) = Owner::new() {
                        if let Some(_open) = Open::new(Some(owner.0)) {
                            let _ = unsafe { EmptyClipboard() };
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_list_of_files_is_laid_out_as_the_clipboard_wants_it() {
        let list = file_list(&["C:\\a".into(), "D:\\b c".into()]);
        assert_eq!(&list[..4], &20u32.to_le_bytes());
        assert_eq!(&list[16..20], &1u32.to_le_bytes());
        let wide: Vec<u16> = list[20..].chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
        assert_eq!(String::from_utf16_lossy(&wide), "C:\\a\0D:\\b c\0\0");
    }

    #[test]
    #[ignore = "uses the clipboard of whoever is at the computer"]
    fn what_is_written_is_read_back() {
        let Some(any) = only_text() else { return println!("skipped: the clipboard holds something that is not text, or is in use") };
        let was = read();
        if any && was.is_none() {
            return println!("skipped: the text there cannot be read");
        }
        // Keeps what the test writes out of the history of the clipboard.
        let quiet = unsafe { RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing")) };
        let mut back = Back { was, left_at: unsafe { GetClipboardSequenceNumber() }, quiet };
        for s in ["Suave: caf\u{e9} \u{1F600} a\r\nb", ""] {
            let began = Instant::now();
            assert!(put(s, &[(quiet, &[0; 4])]));
            let wrote = began.elapsed();
            back.left_at = unsafe { GetClipboardSequenceNumber() };
            let began = Instant::now();
            assert_eq!(read().as_deref(), Some(s));
            println!("write {wrote:?}, read {:?}", began.elapsed());
        }
    }
}
