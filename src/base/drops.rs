//! What is dragged onto the dock or out of it: what each thing is, where it lands, what is told to whoever drags, and what
//! `suave --pin` may be asked. No Windows here.

/// What is in the hand, as far as the dock cares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// An entry of shell:AppsFolder.
    App,
    Program,
    Shortcut,
    Folder,
    File,
    /// An address of the web.
    Link,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thing {
    /// The path, the app id or the address.
    pub id: String,
    pub kind: Kind,
    pub name: String,
}
/// Documents and folders can be opened with an app; the others are only pinned.
pub fn openable(all: &[Thing]) -> bool {
    !all.is_empty() && all.iter().all(|t| matches!(t.kind, Kind::File | Kind::Folder))
}

/// So many at once can be pinned; a dock has no room for more.
pub const PINS_AT_ONCE: usize = 24;

/// Programs that run what they are handed rather than show it: a file dropped on one would be started, not opened.
pub fn runs_what_it_gets(program: &str) -> bool {
    let name = program.rsplit('\\').next().unwrap_or(program).to_ascii_lowercase();
    let name = name.strip_suffix(".exe").unwrap_or(&name);
    // As in "python3.12", "rundll32" or "AutoHotkey64".
    let name = name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
    const HOSTS: [&str; 27] = [
        "cmd",
        "powershell",
        "pwsh",
        "python",
        "pythonw",
        "py",
        "pyw",
        "wscript",
        "cscript",
        "mshta",
        "rundll",
        "regsvr",
        "regedit",
        "reg",
        "msiexec",
        "java",
        "javaw",
        "node",
        "ruby",
        "rubyw",
        "perl",
        "php",
        "lua",
        "bash",
        "git-bash",
        "git-cmd",
        "wsl",
    ];
    HOSTS.contains(&name) || name.starts_with("autohotkey")
}

/// A folder of the shell that is no folder on a disk, as "This PC" is.
fn virtual_folder(parsing: &str) -> bool {
    parsing.len() == 40 && parsing.starts_with("::{") && parsing.ends_with('}') && parsing[3..39].chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}
/// What a file or folder of the disk is, by how its name ends.
pub fn kind_of(path: &str, folder: bool) -> Kind {
    let ending = path.rsplit_once('.').filter(|(_, e)| !e.contains('\\')).map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    match ending.as_str() {
        _ if folder => Kind::Folder,
        "exe" => Kind::Program,
        "lnk" | "url" | "appref-ms" => Kind::Shortcut,
        _ => Kind::File,
    }
}
/// What a thing of the shell is, from the name it is parsed by (`parsing`) and, if it lies on a disk, its path. `app`: it is in
/// the folder of all apps, where that name is its app id.
pub fn thing(parsing: &str, path: &str, folder: bool, app: bool, name: &str) -> Option<Thing> {
    let (id, kind) = if app {
        (parsing, Kind::App)
    } else if is_path(path) {
        (path, kind_of(path, folder))
    } else if folder && virtual_folder(parsing) {
        (parsing, Kind::Folder)
    } else {
        return None;
    };
    // A line of the list of pins is one line.
    let fits = id.len() <= LONGEST && !id.chars().any(char::is_control) && id.trim() == id;
    (fits && !id.is_empty()).then(|| Thing { id: id.to_owned(), kind, name: name.to_owned() })
}

/// The longest path that is taken.
pub const LONGEST: usize = 2048;
/// A full path on a drive or on a server. No device, no path that depends on where one stands.
pub fn is_path(p: &str) -> bool {
    let b = p.as_bytes();
    let drive = matches!(b, [l, b':', b'\\', ..] if l.is_ascii_alphabetic());
    let server = p.strip_prefix(r"\\").is_some_and(|rest| {
        let mut parts = rest.split('\\');
        let (server, share) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
        !matches!(server, "" | "." | "?") && !share.is_empty()
    });
    // None of these can stand in the name of a file; past the drive there is no colon either.
    let odd = p.chars().any(|c| c.is_control() || matches!(c, '"' | '<' | '>' | '|' | '*' | '?'));
    (drive && !p[2..].contains(':') || server && !p.contains(':')) && !odd && p.len() <= LONGEST
}
/// What `suave --pin` was given, as a path that may be pinned.
pub fn asked(argument: &str) -> Option<String> {
    // "C:\" in quotes comes through as C:" by the old rule of command lines.
    let path = argument.strip_suffix('"').map_or_else(|| argument.to_owned(), |rest| format!("{rest}\\"));
    is_path(&path).then_some(path)
}

/// An address of the web that can be kept as a shortcut.
pub fn web_link(url: &str) -> bool {
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"));
    // A line break in it could add lines of its own to the file of the shortcut.
    let plain = !url.chars().any(|c| c.is_control() || c.is_whitespace() || c == '"');
    plain && url.len() <= LONGEST && rest.is_some_and(|r| !r.is_empty() && !r.starts_with(['/', '?', '#']))
}
/// The name of the file for such a shortcut, without its ending: the title of the page, or the server.
pub fn file_name(title: &str, url: &str) -> String {
    let clean = |s: &str| -> String {
        let kept: String = s.chars().map(|c| if c.is_control() || r#"\/:*?"<>|"#.contains(c) { ' ' } else { c }).collect();
        let kept = kept.split_whitespace().collect::<Vec<_>>().join(" ");
        kept.chars().take(60).collect::<String>().trim_matches(['.', ' ']).to_owned()
    };
    let title = clean(title.strip_suffix(".url").unwrap_or(title));
    let server = || url.split("://").nth(1).and_then(|r| r.split(['/', '?', '#']).next()).unwrap_or_default();
    let name = if title.is_empty() { clean(server()) } else { title };
    // The name of a device is one also with something behind a dot.
    let first = name.split('.').next().unwrap_or_default().trim_end();
    let reserved = ["con", "prn", "aux", "nul"].iter().any(|r| first.eq_ignore_ascii_case(r))
        || first.len() == 4 && first.is_char_boundary(3) && ["com", "lpt"].iter().any(|r| first[..3].eq_ignore_ascii_case(r)) && first.ends_with(|c: char| c.is_ascii_digit());
    match name {
        n if n.is_empty() => "Link".into(),
        n if reserved => format!("{} link", n.replace('.', " ")),
        n => n,
    }
}
pub fn url_file(url: &str) -> String {
    format!("[InternetShortcut]\r\nURL={url}\r\n")
}

/// Files as the words of a command line. No name of a file has a quotation mark in it.
pub fn arguments(files: &[String]) -> String {
    let mut all = String::new();
    for f in files.iter().filter(|f| !f.contains('"')) {
        // A backslash before the closing mark would be taken for a mark of its own.
        let tail = f.len() - f.trim_end_matches('\\').len();
        let word = format!("\"{f}{}\"", "\\".repeat(tail));
        // Windows takes no more than this in one line.
        if all.len() + word.len() > 30_000 {
            break;
        }
        if !all.is_empty() {
            all.push(' ');
        }
        all.push_str(&word);
    }
    all
}

/// What the pointer is over, as it is told to whoever drags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Allow {
    Pin,
    Open,
    Nothing,
}
/// The numbers Windows has for what a drop does.
pub const NONE: u32 = 0;
pub const COPY: u32 = 1;
#[cfg(test)]
pub const MOVE: u32 = 2;
pub const LINK: u32 = 4;
/// Of what the source offers: a link for pinning, a copy for opening, and never a move, for the source would then throw its file away.
pub fn effect(allow: Allow, offered: u32) -> u32 {
    let first = |wishes: [u32; 2]| wishes.into_iter().find(|w| offered & w != 0).unwrap_or(NONE);
    match allow {
        Allow::Pin => first([LINK, COPY]),
        Allow::Open => first([COPY, LINK]),
        Allow::Nothing => NONE,
    }
}

/// Where along the dock something is: the gap that is open for it, before which of the pins, and the icon it is on. On an icon
/// the gap stays where it was, so that nothing moves under the hand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Land {
    pub gap: Option<usize>,
    pub on: Option<usize>,
}
/// The dock as it rests without a gap in it. Lengths along the dock only, so that it can stand at any edge.
pub struct Along<'a> {
    /// The middle of every icon.
    pub middles: &'a [f32],
    /// So many of the first are pinned; only between those can something be pinned.
    pub pinned: usize,
    pub icon: f32,
    /// From one icon to the next, and how wide a gap for one more is.
    pub step: f32,
}
/// How near the middle of an icon the pointer has to come to be on it, in parts of an icon, and how far it may go from there and
/// still be on it, in parts of a step.
const ON: f32 = 0.3;
const STILL_ON: f32 = 0.4;
/// `was`: where it was a moment ago. `onto`: it can be put onto an icon at all.
pub fn land(d: &Along, was: Land, along: f32, onto: bool) -> Land {
    let now = |i: usize| match was.gap {
        Some(k) => d.middles[i] + if i < k { -0.5 } else { 0.5 } * d.step,
        None => d.middles[i],
    };
    if onto {
        let near = |i: usize, far: f32| i < d.middles.len() && (along - now(i)).abs() <= far;
        let on = was.on.filter(|i| near(*i, d.step * STILL_ON)).or_else(|| (0..d.middles.len()).find(|i| near(*i, d.icon * ON)));
        if on.is_some() {
            return Land { gap: was.gap, on };
        }
    }
    Land { gap: Some((0..d.middles.len()).filter(|i| now(*i) < along).count().min(d.pinned)), on: None }
}

/// Has an icon been pulled well away from the dock? `side`: from the middle of the dock along it; `off`: beyond its inner edge, away
/// from the screen's.
pub fn away(side: f32, off: f32, half: f32, icon: f32) -> bool {
    off > icon * 1.25 || side.abs() > half + icon * 1.5
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    #[test]
    fn a_thing_is_known_by_its_name() {
        let is = |parsing: &str, path: &str, folder| thing(parsing, path, folder, false, "n").map(|t| (t.id, t.kind));
        let some = |id: &str, kind| Some((id.to_owned(), kind));
        let app = "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App";
        assert_eq!(thing(app, "", false, true, "Terminal").map(|t| (t.id, t.kind)), some(app, Kind::App));
        assert_eq!(thing("", "", false, true, "n"), None);
        assert_eq!(is(r"C:\a\b.EXE", r"C:\a\b.EXE", false), some(r"C:\a\b.EXE", Kind::Program));
        for end in ["lnk", "url", "appref-ms"] {
            let p = format!(r"C:\Users\x\Desktop\A thing.{end}");
            assert_eq!(is(&p, &p, false), some(&p, Kind::Shortcut));
        }
        assert_eq!(is(r"D:\Photos.2024", r"D:\Photos.2024", true), some(r"D:\Photos.2024", Kind::Folder));
        assert_eq!(is(r"D:\a.exe\readme", r"D:\a.exe\readme", false), some(r"D:\a.exe\readme", Kind::File));
        assert_eq!(is(r"\\server\share\x.txt", r"\\server\share\x.txt", false), some(r"\\server\share\x.txt", Kind::File));
        let pc = "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}";
        assert_eq!(is(pc, "", true), some(pc, Kind::Folder));
        // A thing on a phone, a line of the control panel, nothing at all.
        for no in [r"::{20D04FE0-3AEA-1069-A2D8-08002B30309D}\\?\usb#vid", "::{26EE0668-A00A-44D7-9371-BEB064C98683}\\0", ""] {
            assert_eq!(is(no, "", true), None, "{no}");
        }
        assert_eq!(thing("x", "C:\\a\nb", false, false, ""), None);
        let all = |k: &[Kind]| openable(&k.iter().map(|k| Thing { id: "i".into(), kind: *k, name: String::new() }).collect::<Vec<_>>());
        assert!(all(&[Kind::File, Kind::Folder]) && !all(&[Kind::File, Kind::Program]) && !all(&[]));
    }
    #[test]
    fn only_a_full_path_can_be_asked_for() {
        for good in [r"C:\", r"c:\Program Files\A & B\x.exe", r"\\server\share\folder", r"Z:\ü\ä (1).lnk"] {
            assert_eq!(asked(good).as_deref(), Some(good), "{good}");
        }
        // As the old rule of command lines leaves "D:\".
        assert_eq!(asked("D:\"").as_deref(), Some(r"D:\"));
        let long = format!(r"C:\{}", "a".repeat(LONGEST));
        for bad in [
            "",
            "x.exe",
            r".\x.exe",
            r"C:x.exe",
            r"\x.exe",
            "https://example.org",
            r"\\.\pipe\x",
            r"\\?\C:\x",
            r"\\server",
            r"\\",
            "C:\\a\r\nb",
            "C:\\a\0",
            r"C:\a*.txt",
            "C:\\a\" --install",
            r"C:\file.txt:stream",
            long.as_str(),
        ] {
            assert_eq!(asked(bad), None, "{bad:?}");
        }
    }
    #[test]
    fn a_link_cannot_say_more_than_an_address() {
        assert!(web_link("https://example.org/a?b=c#d") && web_link("http://localhost:8080/"));
        for bad in ["", "https://", "https:///x", "file:///c:/x", "javascript:alert(1)", "https://a b", "https://a\r\nIconFile=\\\\x\\y", "ftp://a"] {
            assert!(!web_link(bad), "{bad:?}");
        }
        assert_eq!(url_file("https://a.example/"), "[InternetShortcut]\r\nURL=https://a.example/\r\n");
        assert_eq!(file_name("A page: the \"best\" | ever.url", "https://a.example/"), "A page the best ever");
        assert_eq!(file_name("..\\..\\evil.", "https://a.example/"), "evil");
        assert_eq!(file_name("", "https://docs.example.org:81/x"), "docs.example.org 81");
        assert_eq!((file_name("CON", ""), file_name("com1", ""), file_name("...", "")), ("CON link".into(), "com1 link".into(), "Link".into()));
        assert_eq!(file_name("Nul. A story", ""), "Nul  A story link");
        assert!(file_name(&"ü".repeat(300), "").chars().count() <= 60);
        assert_eq!(file_name("äbcd", ""), "äbcd");
    }
    #[test]
    fn files_are_handed_over_whole() {
        let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(arguments(&v(&[r"C:\a b.txt", r"D:\", r"\\s\h\x"])), r#""C:\a b.txt" "D:\\" "\\s\h\x""#);
        assert_eq!(arguments(&v(&["a\"b"])), "");
        let many = vec![format!(r"C:\{}", "x".repeat(2000)); 40];
        assert!(arguments(&many).len() <= 30_000);
    }
    #[test]
    fn what_would_run_a_file_is_not_handed_one() {
        for p in [
            r"C:\Windows\System32\cmd.exe",
            r"C:\Windows\SysWOW64\WindowsPowerShell\v1.0\PowerShell.exe",
            r"C:\Python\pythonw.exe",
            r"C:\Python\python3.12.exe",
            r"C:\Ruby33-x64\bin\ruby.exe",
            r"C:\Program Files\Git\git-bash.exe",
            r"C:\Program Files\AutoHotkey\AutoHotkey64.exe",
            r"C:\Windows\regedit.exe",
        ] {
            assert!(runs_what_it_gets(p), "{p}");
        }
        for p in [r"C:\Windows\notepad.exe", r"C:\Program Files\VideoLAN\VLC\vlc.exe", r"C:\x\code.exe", r"C:\x\Photoshop.exe", r"C:\x\7zFM.exe", ""] {
            assert!(!runs_what_it_gets(p), "{p}");
        }
    }
    #[test]
    fn nothing_is_ever_moved() {
        for offered in 0..8 {
            for allow in [Allow::Pin, Allow::Open, Allow::Nothing] {
                let e = effect(allow, offered);
                assert!(e != MOVE && (e == NONE || offered & e != 0), "{allow:?} {offered} {e}");
            }
        }
        assert_eq!((effect(Allow::Pin, COPY | MOVE | LINK), effect(Allow::Open, COPY | MOVE | LINK)), (LINK, COPY));
        assert_eq!((effect(Allow::Pin, COPY), effect(Allow::Open, LINK), effect(Allow::Pin, MOVE)), (COPY, LINK, NONE));
    }
    #[test]
    fn a_drop_lands_where_the_gap_is() {
        // Icons of 40 with 10 between them, three of them pinned.
        let d = Along { middles: &[100.0, 150.0, 200.0, 250.0], pinned: 3, icon: 40.0, step: 50.0 };
        let gap = |x| land(&d, Land::default(), x, false).gap;
        assert_eq!([0.0, 99.0, 101.0, 175.0, 230.0, 999.0].map(gap), [0, 0, 1, 2, 3, 3].map(Some));
        // With the gap open the icons beside it have made way, and the same place means the same gap.
        for k in 0..4 {
            let open = |i: usize| d.middles[i] + if i < k { -25.0 } else { 25.0 };
            let middle = if k == 0 { open(0) - 45.0 } else { open(k - 1) + 45.0 };
            let was = Land { gap: Some(k), on: None };
            assert_eq!(land(&d, was, middle, false), was, "{k}");
        }
    }
    #[test]
    fn on_the_middle_of_an_icon_it_is_opened_with_it() {
        let d = Along { middles: &[100.0, 150.0, 200.0], pinned: 3, icon: 40.0, step: 50.0 };
        let on = |i, gap| Land { gap, on: Some(i) };
        let gap = |k| Land { gap: Some(k), on: None };
        let none = Land::default();
        assert_eq!(land(&d, none, 150.0, true), on(1, None));
        assert_eq!(land(&d, none, 161.0, true), on(1, None));
        // Beside the middle it is between two icons.
        assert_eq!(land(&d, none, 126.0, true), gap(1));
        // What is only pinned never goes onto one.
        assert_eq!(land(&d, none, 150.0, false), gap(1));
        // Once on an icon it takes a little more to leave it, and halfway to the next it is between them again.
        assert_eq!(land(&d, on(1, None), 168.0, true), on(1, None));
        assert_eq!(land(&d, on(1, None), 175.0, true), gap(2));
        assert_eq!(land(&d, on(1, None), 200.0, true), on(2, None));
        // With the gap open the icons stand aside, and the gap stays while the hand is on one of them: nothing moves under it.
        assert_eq!(land(&d, gap(1), 175.0, true), on(1, Some(1)));
        assert_eq!(land(&d, on(1, Some(1)), 180.0, true), on(1, Some(1)));
        assert_eq!(land(&d, on(1, Some(1)), 150.0, true), gap(1));
        // Nothing flickers: what comes out of a place is the same when it is asked again from there.
        for x in 40..270 {
            for start in [none, gap(0), gap(2), on(1, None), on(1, Some(3))] {
                let mut at = land(&d, start, x as f32, true);
                for _ in 0..3 {
                    at = land(&d, at, x as f32, true);
                }
                assert_eq!(land(&d, at, x as f32, true), at, "{x} {start:?}");
            }
        }
    }
    #[test]
    fn well_away_is_well_away() {
        assert!(!away(0.0, -30.0, 200.0, 44.0) && !away(210.0, 20.0, 200.0, 44.0));
        assert!(away(0.0, 60.0, 200.0, 44.0) && away(-270.0, -30.0, 200.0, 44.0));
    }
}
