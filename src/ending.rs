//! The session screen, which the power button of quick settings opens: lock, sleep, sign out, hibernate, restart, shut down. It
//! grows out of the pill; arrows choose, Enter does, and what ends the session asks twice, as in quick settings. How it looks is in
//! `view/ending`.
use crate::base::unsaved::{unsaved, warning};
use crate::motion::Spring;
use crate::os::session;
use crate::shell::{Id, Panel, Shell};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

pub const TILE: (f32, f32) = (104.0, 112.0);
pub const GAP: f32 = 8.0;
pub const EDGE: f32 = 24.0;
/// The line that says what may be lost.
pub const NOTE: f32 = 30.0;

pub struct Ending {
    pub sel: usize,
    /// How far it has come in, for what is on it.
    pub coming: Spring,
    /// Where the light behind the chosen one is.
    pub light: Spring,
    /// Can this computer hibernate? Asked once, off the drawing thread.
    pub hibernate: Option<bool>,
    pub warning: Option<String>,
}
impl Default for Ending {
    fn default() -> Self {
        Self { sel: 0, coming: Spring::unit(0.0, 23.0), light: Spring::px(0.0, 30.0), hibernate: None, warning: None }
    }
}

impl Shell {
    pub fn choices(&self) -> Vec<Id> {
        let mut all = vec![Id::Lock, Id::Sleep, Id::SignOut, Id::Restart, Id::Off];
        if self.ending.hibernate == Some(true) {
            all.insert(3, Id::Hibernate);
        }
        all
    }
    pub fn session_w(&self) -> f32 {
        let n = self.choices().len() as f32;
        2.0 * EDGE + n * TILE.0 + (n - 1.0) * GAP
    }
    pub fn session_h(&self) -> f32 {
        8.0 + TILE.1 + if self.ending.warning.is_some() { NOTE } else { 0.0 } + 20.0
    }
    /// It opens on Lock, which loses nothing.
    pub fn session_open(&mut self) {
        self.ending.sel = 0;
        self.ending.light.set(0.0);
        self.ending.warning = self.may_lose();
        // The answer is there long before anything on the panel can be seen.
        if self.ending.hibernate.is_none() {
            self.sys.ask_hibernate();
        }
    }
    /// Who says that there is something unsaved, in the title or to Windows. On a tour only made-up windows are asked.
    pub(crate) fn may_lose(&self) -> Option<String> {
        if self.discreet && !self.staged {
            return None;
        }
        let mut names: Vec<String> = vec![];
        for w in &self.wins {
            if unsaved(&w.title) || session::holds_back(w.id) {
                let name = self.name(&self.apps.owner(&w.app, &w.exe));
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }
        warning(&names)
    }
    /// The one chosen, by hand or by key. Another one takes back a question that stood.
    pub fn session_choose(&mut self, i: usize) {
        if i == self.ending.sel {
            return;
        }
        self.ending.sel = i;
        self.armed = None;
        self.touch();
    }
    pub fn session_key(&mut self, k: VIRTUAL_KEY, shift: bool) {
        let n = self.choices().len();
        let at = self.ending.sel.min(n - 1);
        match k {
            VK_LEFT | VK_UP => self.session_choose((at + n - 1) % n),
            VK_RIGHT | VK_DOWN => self.session_choose((at + 1) % n),
            VK_TAB => self.session_choose((at + if shift { n - 1 } else { 1 }) % n),
            VK_HOME => self.session_choose(0),
            VK_END => self.session_choose(n - 1),
            VK_RETURN => {
                let id = self.choices()[at].clone();
                self.act(id);
            }
            _ => {}
        }
    }
    /// The pointer rests on one of them: that is the chosen one.
    pub fn session_point(&mut self, id: &Id) {
        if self.open == Some(Panel::Session) {
            if let Some(i) = self.choices().iter().position(|c| c == id) {
                self.session_choose(i);
            }
        }
    }
}
