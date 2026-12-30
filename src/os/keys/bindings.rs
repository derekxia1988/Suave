//! Only the shortcuts changed in keys.toml. Nothing to look up for the usual keyboard.
use super::*;
use crate::base::flat::{self, Value};

const ACTIONS: &[(&str, Key, &str)] = &[
    ("search", Key::Search, "Win S | Win Q"),
    ("quick", Key::Quick, "Win A"),
    ("notifications", Key::News, "Win N"),
    ("menu", Key::Menu, "Win X"),
    ("shortcuts", Key::Sheet, "Win /"),
    ("overview", Key::Overview, "Win Tab"),
    ("tiling", Key::Tiling, "Win T"),
    ("float", Key::Tile(Do::Float), "Win F"),
    ("fill", Key::Tile(Do::Fill), "Win M"),
    ("close", Key::Tile(Do::Close), "Win W"),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binding {
    pub key: Key,
    pub usual: &'static str,
    pub caps: String,
    pub vk: u16,
    pub mods: HOT_KEY_MODIFIERS,
}
impl Binding {
    /// The hook knows which Windows keys are ours and whether windows tile.
    pub fn hooked(&self) -> bool {
        self.mods.contains(MOD_WIN) || matches!(self.key, Key::Tile(_) | Key::Tiling)
    }
    pub(super) fn pressed(&self, held: &dyn Fn(u16) -> bool) -> bool {
        self.mods.contains(MOD_WIN) == (held(LWIN) || held(RWIN))
            && self.mods.contains(MOD_CONTROL) == held(CTRL)
            && self.mods.contains(MOD_ALT) == held(ALT)
            && self.mods.contains(MOD_SHIFT) == held(SHIFT)
    }
}

fn chord(text: &str) -> Option<(u16, HOT_KEY_MODIFIERS, String)> {
    let mut parts = text.split('+').map(str::trim);
    let last = parts.next_back()?.to_ascii_uppercase();
    let mut mods = HOT_KEY_MODIFIERS(0);
    for p in parts {
        let m = match p.to_ascii_lowercase().as_str() {
            "win" => MOD_WIN,
            "ctrl" => MOD_CONTROL,
            "alt" => MOD_ALT,
            "shift" => MOD_SHIFT,
            _ => return None,
        };
        if mods.contains(m) {
            return None;
        }
        mods |= m;
    }
    if !mods.contains(MOD_WIN) && !mods.contains(MOD_CONTROL) && !mods.contains(MOD_ALT) {
        return None;
    }
    let vk = match last.as_str() {
        "SPACE" => VK_SPACE.0,
        _ if last.len() == 1 && last.as_bytes()[0].is_ascii_alphanumeric() => u16::from(last.as_bytes()[0]),
        _ => VK_F1.0 + (1..=11).find(|n| last == format!("F{n}"))? - 1,
    };
    // Leave locking, the layout switcher, dock positions and closing a window to their usual owners.
    if mods.contains(MOD_WIN) && (vk == VK_L.0 || vk == VK_SPACE.0 || (0x31..=0x39).contains(&vk) && (mods == MOD_WIN || mods == MOD_WIN | MOD_SHIFT))
        || mods == MOD_ALT && vk == VK_F4.0
    {
        return None;
    }
    let mut caps = String::new();
    for (m, word) in [(MOD_WIN, "Win "), (MOD_CONTROL, "Ctrl "), (MOD_ALT, "Alt "), (MOD_SHIFT, "Shift ")] {
        if mods.contains(m) {
            caps += word;
        }
    }
    caps += if vk == VK_SPACE.0 { "Space" } else { &last };
    Some((vk, mods, caps))
}

pub fn read(text: &str) -> Result<Vec<Binding>, String> {
    let mut changes = Vec::<Binding>::new();
    for (name, value) in flat::read(text).ok_or("Check the TOML in keys.toml")? {
        let &(_, key, usual) = ACTIONS.iter().find(|a| a.0 == name).ok_or_else(|| format!("Unknown shortcut: {name}"))?;
        let invalid = || format!("Check the shortcut for {name}");
        let Value::Words(words) = value else { return Err(invalid()) };
        let (vk, mods, caps) = if words.trim().eq_ignore_ascii_case("off") { (0, HOT_KEY_MODIFIERS(0), "Off".into()) } else { chord(&words).ok_or_else(invalid)? };
        if vk != 0 && changes.iter().any(|b| b.vk == vk && b.mods == mods) {
            return Err(format!("{caps} is set twice"));
        }
        changes.push(Binding { key, usual, caps, vk, mods });
    }
    for b in &changes {
        let taken = |key| !changes.iter().any(|c| c.key == key);
        if ACTIONS.iter().any(|(_, key, keys)| taken(*key) && keys.split(" | ").any(|k| k == b.caps))
            || taken(Key::Search) && matches!(b.caps.as_str(), "Alt Space" | "Ctrl Alt Space")
        {
            return Err(format!("Suave already uses {}", b.caps));
        }
    }
    Ok(changes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_examples_are_optional_and_work_together() {
        let file = include_str!("../../../keys.toml");
        assert!(read(file).unwrap().is_empty());
        let examples = file.lines().filter(|l| l.contains(" = ")).map(|l| l.trim_start_matches("# ")).collect::<Vec<_>>().join("\n");
        let all = read(&examples).unwrap();
        assert_eq!(all.len(), ACTIONS.len());
        for b in all {
            assert!(crate::base::shortcuts::SUAVE.iter().any(|g| g.lines.iter().any(|l| l.0 == b.usual)));
            assert!(b.caps.split(' ').all(|s| crate::base::shortcuts::caps(s).is_some()));
        }
    }

    #[test]
    fn a_mistake_cannot_take_a_letter_or_another_shortcut() {
        for wrong in ["K", "Shift+7", "Ctrl", "Ctrl++A", "Win+1", "Win+L", "Alt+F4", "Alt+Space", "Ctrl+CTRL+K", "Win+N", "Alt+F12"] {
            assert!(read(&format!("quick = '{wrong}'")).is_err(), "{wrong}");
        }
        assert!(read("quick = 'Ctrl+Alt+K'\nmenu = 'alt + CTRL + k'").is_err());
        assert!(read("quick = 'Win+N'\nnotifications = 'Win+A'").is_ok());
        assert!(read("search = false").is_err());
        assert!(read("quick = 'Ctrl + f11'\nmenu = 'off'").unwrap().iter().any(|b| b.caps == "Ctrl F11" && b.vk == VK_F11.0 && !b.hooked()));
    }
}
