//! What has been copied lately, from the history that Windows itself keeps (the one of Win+V). Nothing of it is kept here, written to
//! a disk or said into any log: it is asked for when somebody wants to see it, and forgotten when the panel closes. Every call takes
//! its time, so none is made on the thread that draws. Windows hands it only to a program that is in front.
use super::picture::{self, Picture};
use windows::ApplicationModel::DataTransfer::{
    Clipboard, ClipboardHistoryItem, ClipboardHistoryItemsResultStatus as Answered, DataPackageView, SetHistoryItemAsContentStatus, StandardDataFormats,
};
use windows::Storage::Streams::{Buffer, DataReader, InputStreamOptions};

/// One thing that was copied.
#[derive(Clone)]
pub struct Clip {
    /// The name Windows has for it, to put it back or to take it away.
    pub id: String,
    /// The words of it, or what there is to say about something else.
    pub text: String,
    /// A small picture, of one that was copied as a picture.
    pub picture: Option<Picture>,
}
#[derive(Clone)]
pub enum History {
    /// Newest first.
    Listed(Vec<Clip>),
    /// It is turned off in Windows.
    Off,
    /// Windows gave none of it: the panel was not in front, most likely.
    Refused,
    /// Anything else.
    Failed,
}

/// So much of a text is taken for showing and searching.
const MOST_TEXT: usize = 2000;
/// And of a picture, so many bytes and this width.
const HEAVIEST: u64 = 64 << 20;
const WIDEST: u32 = 160;

/// No more of a text than is shown or searched, without what cannot be shown.
fn kept(text: &str) -> String {
    text.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).take(MOST_TEXT).collect()
}

fn answered(status: Answered) -> Option<History> {
    match status {
        Answered::Success => None,
        Answered::ClipboardHistoryDisabled => Some(History::Off),
        Answered::AccessDenied => Some(History::Refused),
        _ => Some(History::Failed),
    }
}
/// All there is, as Windows has it.
fn items() -> Result<Vec<ClipboardHistoryItem>, History> {
    let failed = |_| History::Failed;
    if !Clipboard::IsHistoryEnabled().map_err(failed)? {
        return Err(History::Off);
    }
    let result = Clipboard::GetHistoryItemsAsync().and_then(|op| op.join()).map_err(failed)?;
    if let Some(trouble) = answered(result.Status().map_err(failed)?) {
        return Err(trouble);
    }
    Ok(result.Items().map_err(failed)?.into_iter().collect())
}
fn small_picture(of: &DataPackageView) -> Option<Picture> {
    let stream = of.GetBitmapAsync().and_then(|op| op.join()).ok()?.OpenReadAsync().and_then(|op| op.join()).ok()?;
    let size = stream.Size().ok().filter(|s| *s > 0 && *s <= HEAVIEST)? as u32;
    let buffer = Buffer::Create(size).ok()?;
    let filled = stream.ReadAsync(&buffer, size, InputStreamOptions::None).and_then(|op| op.join()).ok()?;
    let mut bytes = vec![0; filled.Length().ok()? as usize];
    DataReader::FromBuffer(&filled).and_then(|r| r.ReadBytes(&mut bytes)).ok()?;
    picture::decode(&bytes, WIDEST)
}
fn read(item: &ClipboardHistoryItem) -> Option<Clip> {
    let id = item.Id().ok()?.to_string_lossy();
    let of = item.Content().ok()?;
    let has = |format: windows::core::Result<windows::core::HSTRING>| format.and_then(|f| of.Contains(&f)).unwrap_or(false);
    if has(StandardDataFormats::Text()) {
        let text = of.GetTextAsync().and_then(|op| op.join()).ok()?.to_string_lossy();
        return Some(Clip { id, text: kept(&text), picture: None });
    }
    if has(StandardDataFormats::Bitmap()) {
        return Some(Clip { id, text: "Picture".into(), picture: small_picture(&of) });
    }
    // Something that only its own program can show.
    Some(Clip { id, text: "Something copied".into(), picture: None })
}

pub fn list() -> History {
    match items() {
        Ok(all) => History::Listed(all.iter().filter_map(read).collect()),
        Err(trouble) => trouble,
    }
}
/// The one of this name, while it is still there.
fn find(id: &str) -> Option<ClipboardHistoryItem> {
    items().ok()?.into_iter().find(|i| i.Id().is_ok_and(|n| n.to_string_lossy() == id))
}
/// Put it back on the clipboard, as it was copied.
pub fn put_back(id: &str) -> bool {
    find(id).is_some_and(|item| Clipboard::SetHistoryItemAsContent(&item).is_ok_and(|s| s == SetHistoryItemAsContentStatus::Success))
}
pub fn remove(id: &str) {
    if let Some(item) = find(id) {
        let _ = Clipboard::DeleteItemFromHistory(&item);
    }
}
/// All but what was pinned in Windows.
pub fn clear() {
    let _ = Clipboard::ClearHistory();
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    // The history of whoever runs the tests is never read: only what is made of answers is tried.
    #[test]
    fn what_is_shown_of_a_text_is_bounded_and_can_be_shown() {
        assert_eq!(kept("a\tb\r\nc\u{0}\u{7}"), "a\tb\nc");
        assert_eq!(kept(&"é".repeat(5000)).chars().count(), MOST_TEXT);
        assert_eq!(kept(""), "");
    }
    #[test]
    fn what_windows_answers_is_told_apart() {
        assert!(answered(Answered::Success).is_none());
        assert!(matches!(answered(Answered::ClipboardHistoryDisabled), Some(History::Off)));
        assert!(matches!(answered(Answered::AccessDenied), Some(History::Refused)));
        assert!(matches!(answered(Answered(77)), Some(History::Failed)));
    }
}
