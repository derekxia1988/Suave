//! Files and folders by name, from the index Windows keeps anyway.
use super::picture::Com;
use std::mem::offset_of;
use windows::core::{w, Interface, Result, GUID, HSTRING, PCWSTR};
use windows::Win32::Foundation::E_FAIL;
use windows::Win32::System::Com::{CLSIDFromProgID, CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::System::Search::*;
use windows::Win32::UI::Shell::{SHEmptyRecycleBinW, SHERB_NOCONFIRMATION};

#[derive(Clone, Debug, PartialEq)]
pub struct File {
    pub name: String,
    pub path: String,
    pub folder: bool,
}

/// What a query is taken apart into; more than this is not a file name.
fn words(query: &str) -> Vec<String> {
    let clean = |w: &str| w.chars().filter(|c| !c.is_control()).take(128).collect::<String>();
    query.split_whitespace().map(clean).filter(|w| !w.is_empty()).take(8).collect()
}
/// Characters that mean something to LIKE.
const WILD: [char; 3] = ['%', '_', '['];
/// Text to be looked for by LIKE, ready to stand between quotes. One of the wildcards can be asked for by name, but the index
/// then takes a second or two; so the longest plain stretch is asked for instead, and the whole word checked here afterwards.
/// Only a word made of nothing else has to be asked for by name.
fn pattern(word: &str) -> String {
    let plain = word.split(WILD).max_by_key(|p| p.len()).unwrap_or_default();
    if plain.is_empty() {
        word.chars().flat_map(|c| ['[', c, ']']).collect()
    } else {
        plain.replace('\'', "''")
    }
}
/// What to ask for, the best first; a later one is only asked if the earlier ones have not found enough.
///
/// A LIKE that matches many names takes a second or two on its own, but hardly anything once the full-text index has narrowed
/// down where to look. That index answers at once, knows only how words begin, and has its own idea of punctuation.
fn conditions(words: &[String]) -> Vec<String> {
    let inside = |w: &String| format!("System.FileName LIKE '%{}%'", pattern(w));
    let starts: Vec<String> =
        words.iter().map(|w| w.split(|c: char| !c.is_alphanumeric()).next().unwrap_or_default()).filter(|s| !s.is_empty()).map(|s| format!("\"{s}*\"")).collect();
    let mut known = Vec::new();
    if !starts.is_empty() {
        known.push(format!("CONTAINS(System.FileName, '{}')", starts.join(" AND ")));
    }
    // What the full-text index was not told of a word.
    known.extend(words.iter().filter(|w| !w.chars().all(char::is_alphanumeric)).map(inside));
    let known = known.join(" AND ");
    let mut all = Vec::new();
    // What the first word has before any wildcard is how the name has to start.
    let head = words.first().and_then(|w| w.split(WILD).next()).unwrap_or_default().replace('\'', "''");
    if !head.is_empty() && !known.is_empty() {
        all.push(format!("{known} AND System.FileName LIKE '{head}%'"));
    }
    if !starts.is_empty() {
        all.push(known);
    }
    // Looking inside words reads every name. With one or two letters that is slow and the earlier answers are plenty; with a
    // wildcard it is slow and hardly ever finds more.
    let long = words.iter().any(|w| w.chars().count() > 2) && !words.iter().any(|w| w.contains(WILD));
    if starts.is_empty() || long {
        all.push(words.iter().map(inside).collect::<Vec<_>>().join(" AND "));
    }
    all
}
/// Folders whose insides are never wanted, so that they do not use up the few places. Asked for by folder, which costs nothing;
/// by the look of the address it would cost half a second.
fn skipped() -> String {
    let at = |name: &str, below: &str| std::env::var(name).ok().map(|d| format!("{d}{below}"));
    let folders = [at("USERPROFILE", "/AppData"), at("SystemRoot", ""), at("ProgramFiles", ""), at("ProgramFiles(x86)", ""), at("ProgramData", "")];
    folders.into_iter().flatten().map(|f| format!(" AND NOT SCOPE='file:{}'", f.replace('\\', "/").replace('\'', "''"))).collect()
}
fn sql(condition: &str, skip: &str, most: usize) -> String {
    format!("SELECT TOP {most} System.ItemUrl, System.ItemType FROM SystemIndex WHERE SCOPE='file:'{skip} AND {condition} ORDER BY System.DateAccessed DESC")
}
/// "file:C:/a/b" as a path.
fn path(url: &str) -> Option<String> {
    let rest = url.get(..5).filter(|s| s.eq_ignore_ascii_case("file:")).map(|_| &url[5..])?;
    Some(rest.replace('/', "\\"))
}
/// Not the insides of programs, of Windows, of the bin or of the stores of packages.
fn wanted(path: &str) -> bool {
    const ANYWHERE: [&str; 13] =
        ["appdata", "$recycle.bin", "node_modules", "__pycache__", "site-packages", ".git", ".cargo", ".rustup", ".nuget", ".m2", ".gradle", ".npm", ".cache"];
    const AT_THE_TOP: [&str; 4] = ["windows", "program files", "program files (x86)", "programdata"];
    let parts: Vec<&str> = path.split('\\').collect();
    let is = |part: &str, list: &[&str]| list.iter().any(|l| part.eq_ignore_ascii_case(l));
    let name = parts.last().copied().unwrap_or_default();
    let top = parts.first().is_some_and(|d| d.ends_with(':')) && parts.get(1).is_some_and(|p| is(p, &AT_THE_TOP));
    !top && !parts.iter().any(|p| is(p, &ANYWHERE)) && !name.is_empty() && !name.starts_with("~$") && !name.eq_ignore_ascii_case("desktop.ini")
}

/// A connection to the index. It fails at once when the search service is switched off.
fn session() -> Result<IDBCreateCommand> {
    unsafe {
        let provider = CLSIDFromProgID(w!("Search.CollatorDSO.1"))?;
        let source: IDBInitialize = CoCreateInstance(&provider, None, CLSCTX_INPROC_SERVER)?;
        source.Initialize()?;
        source.cast::<IDBCreateSession>()?.CreateSession(None, &IDBCreateCommand::IID)?.cast()
    }
}
/// One text of a row, as the provider is told to lay it down.
#[repr(C)]
struct Text<const N: usize> {
    status: u32,
    length: usize,
    value: [u16; N],
}
impl<const N: usize> Text<N> {
    fn new() -> Self {
        Text { status: 0, length: 0, value: [0; N] }
    }
    fn binding(column: usize, at: usize) -> DBBINDING {
        DBBINDING {
            iOrdinal: column,
            obValue: at + offset_of!(Self, value),
            obLength: at + offset_of!(Self, length),
            obStatus: at + offset_of!(Self, status),
            dwPart: (DBPART_VALUE.0 | DBPART_LENGTH.0 | DBPART_STATUS.0) as u32,
            cbMaxLen: N * 2,
            wType: DBTYPE_WSTR.0 as u16,
            ..Default::default()
        }
    }
    /// None for nothing, and for what did not fit: half a path is worse than none.
    fn get(&self) -> Option<String> {
        (self.status == 0).then(|| String::from_utf16_lossy(&self.value[..(self.length / 2).min(N)]))
    }
}
#[repr(C)]
struct Row {
    url: Text<1024>,
    kind: Text<32>,
}
fn ask(session: &IDBCreateCommand, query: &str) -> Result<Vec<File>> {
    unsafe {
        let command: ICommandText = session.CreateCommand(None, &ICommandText::IID)?.cast()?;
        // The dialect of the provider itself (DBGUID_DEFAULT).
        let dialect = GUID::from_u128(0xc8b521fb_5cf3_11ce_ade5_00aa0044773d);
        command.SetCommandText(&dialect, &HSTRING::from(query))?;
        let mut answer = None;
        command.Execute(None, &IRowset::IID, None, None, Some(&mut answer))?;
        let rows: IRowset = answer.ok_or(E_FAIL)?.cast()?;
        let accessor: IAccessor = rows.cast()?;
        let bindings = [Text::<1024>::binding(1, offset_of!(Row, url)), Text::<32>::binding(2, offset_of!(Row, kind))];
        let mut shape = HACCESSOR::default();
        accessor.CreateAccessor(DBACCESSOR_ROWDATA.0 as u32, bindings.len(), bindings.as_ptr(), 0, &mut shape, None)?;
        let found = fetch(&rows, shape);
        let _ = accessor.ReleaseAccessor(shape, None);
        found
    }
}
fn fetch(rows: &IRowset, shape: HACCESSOR) -> Result<Vec<File>> {
    let mut found = Vec::new();
    let mut row = Box::new(Row { url: Text::new(), kind: Text::new() });
    loop {
        let mut handles = [0usize; 16];
        let (mut got, mut into) = (0, handles.as_mut_ptr());
        // Called past the wrapper, which cannot be given an array of our own for the handles of the rows.
        unsafe { (rows.vtable().GetNextRows)(rows.as_raw(), 0, 0, handles.len() as isize, &mut got, &mut into) }.ok()?;
        let got = got.min(handles.len());
        if got == 0 {
            return Ok(found);
        }
        for h in &handles[..got] {
            if unsafe { rows.GetData(*h, shape, &mut *row as *mut Row as *mut _) }.is_err() {
                continue;
            }
            let Some(path) = row.url.get().and_then(|u| path(&u)) else { continue };
            let name = path.rsplit('\\').next().unwrap_or(&path).to_owned();
            found.push(File { name, folder: row.kind.get().is_some_and(|k| k == "Directory"), path });
        }
        unsafe { rows.ReleaseRows(got, handles.as_ptr(), std::ptr::null(), std::ptr::null_mut(), std::ptr::null_mut()) }?;
    }
}
fn find(words: &[String], most: usize) -> Result<Vec<File>> {
    let session = session()?;
    let mut found: Vec<File> = Vec::new();
    // Some of what comes back is thrown away here, so ask for more than is wanted.
    let (pool, skip) = (most * 8 + 32, skipped());
    // The words of which the index was only told a part.
    let wild: Vec<String> = words.iter().filter(|w| w.contains(WILD)).map(|w| w.to_lowercase()).collect();
    for condition in conditions(words) {
        if found.len() >= most {
            break;
        }
        // One way of asking that the index cannot answer must not lose what the others found.
        let Ok(more) = ask(&session, &sql(&condition, &skip, pool)) else { continue };
        for f in more {
            let name = f.name.to_lowercase();
            if wild.iter().all(|w| name.contains(w.as_str())) && wanted(&f.path) && !found.iter().any(|g| g.path == f.path) {
                found.push(f);
            }
        }
    }
    // Those that begin with all that was typed go first; each group keeps its order, the latest used on top.
    let typed = words.join(" ").to_lowercase();
    found.sort_by_cached_key(|f| !f.name.to_lowercase().starts_with(&typed));
    found.truncate(most);
    Ok(found)
}
/// The best few for these letters: every word has to be in the name; names that start with it first, then the ones used most
/// recently. Nothing from AppData, Program Files, the Windows folder, recycle bin or package caches. Must be safe against quotes and
/// wildcards in the query. Empty when the index is off. Typically below 60 ms.
pub fn search(query: &str, most: usize) -> Vec<File> {
    let words = words(query);
    if words.is_empty() || most == 0 {
        return Vec::new();
    }
    let _com = Com::new();
    find(&words, most.min(200)).unwrap_or_default()
}

/// Empty the Recycle Bins of every drive. It has been asked twice by then, so Windows does not ask again; how far it has
/// come it shows by itself where that takes a while.
pub fn empty_bin() {
    super::spawn("bin", empty_bin_here);
}
/// The same on this thread, which must not be the one that draws.
pub fn empty_bin_here() {
    // An empty one answers with an error, which is no news.
    let _ = unsafe { SHEmptyRecycleBinW(None, PCWSTR::null(), SHERB_NOCONFIRMATION) };
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[test]
    fn quotes_and_wildcards_stay_letters() {
        assert_eq!(pattern("o'brien"), "o''brien");
        assert_eq!(pattern("100%"), "100");
        assert_eq!(pattern("a_bcd[e]"), "bcd");
        assert_eq!(pattern("%_["), "[%][_][[]");
        let c = conditions(&words("o'brien  100%"));
        let known = "CONTAINS(System.FileName, '\"o*\" AND \"100*\"') AND System.FileName LIKE '%o''brien%' AND System.FileName LIKE '%100%'";
        assert_eq!(c, [format!("{known} AND System.FileName LIKE 'o''brien%'"), known.to_owned()]);
        let c = conditions(&words("tax 2026"));
        assert_eq!(c[0], "CONTAINS(System.FileName, '\"tax*\" AND \"2026*\"') AND System.FileName LIKE 'tax%'");
        assert_eq!(c[1], "CONTAINS(System.FileName, '\"tax*\" AND \"2026*\"')");
        assert_eq!(c[2], "System.FileName LIKE '%tax%' AND System.FileName LIKE '%2026%'");
        assert_eq!(conditions(&words("ab")).len(), 2);
        assert_eq!(conditions(&words("_x")), ["System.FileName LIKE '%x%'"]);
        for q in ["o'brien 100%", "'' a_b ['", "x' OR '1'='1"] {
            assert!(conditions(&words(q)).iter().all(|c| c.matches('\'').count() % 2 == 0), "{q}");
        }
        assert!(words(" \t\u{0} ").is_empty());
        assert_eq!(words(&"a ".repeat(100)).len(), 8);
    }
    #[test]
    fn addresses_become_paths() {
        assert_eq!(path("file:C:/A b/c.txt").as_deref(), Some(r"C:\A b\c.txt"));
        assert_eq!(path("FILE://server/share/x").as_deref(), Some(r"\\server\share\x"));
        assert_eq!(path("mapi://x"), None);
        assert_eq!(path("\u{e9}\u{e9}\u{e9}"), None);
    }
    #[test]
    fn what_belongs_to_programs_is_left_out() {
        for p in [
            r"C:\Users\a\AppData\x.txt",
            r"C:\Windows\notepad.exe",
            r"D:\Program Files (x86)\a",
            r"C:\$Recycle.Bin\S-1\a",
            r"C:\p\node_modules\a.js",
            r"C:\u\.cargo\x",
            r"C:\u\~$a.docx",
            r"C:\u\Desktop.ini",
            "",
        ] {
            assert!(!wanted(p), "{p}");
        }
        for p in [r"C:\Users\a\Documents\Windows\notes.txt", r"C:\Users\a\windows.png", r"D:\games\program files.zip", r"\\server\windows\x"] {
            assert!(wanted(p), "{p}");
        }
    }
    #[test]
    fn the_index_answers() {
        for q in ["", "   ", "'", "%", "_", "[", "]", "*?", "\"", "a'; DROP", "it's 100%", "((", "AND OR NOT", "x*\" OR \"y", &"z".repeat(5000)] {
            let found = search(q, 5);
            assert!(found.len() <= 5, "{q}");
        }
        for f in search("e", 8) {
            assert!(wanted(&f.path) && f.path.ends_with(&f.name), "{}", f.path);
        }
        assert!(search("e", 0).is_empty());
    }
}
