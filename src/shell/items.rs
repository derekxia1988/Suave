//! What a taskbar has beside the pictures at the end of the bar: the battery, the keyboard layout, who listens or looks, and do not
//! disturb. Each is asked for when Windows says that it has changed, and never on a clock. A tour makes them all up.
use super::*;
use crate::os::battery::{self, Battery, Warned};
use crate::os::consent;
use crate::os::toast;
use crate::os::tongue::{self, Tongue};

/// The source of our own word about the battery.
pub const RUNNING_LOW: &str = "suave:battery";

#[derive(Default)]
pub struct Items {
    pub battery: Option<Battery>,
    warned: Warned,
    /// The keyboard layouts there are, and the one the window in front types with.
    pub tongues: Vec<Tongue>,
    pub tongue: u32,
    /// Who listens, and who looks, by name.
    pub mic: Vec<String>,
    pub camera: Vec<String>,
    watch: Option<consent::Watch>,
    /// The minute in which the clock was last looked at, and what Windows was last told to be.
    pub minute: i64,
    pub windows_set: Option<bool>,
}

/// Each name once, in the order they come: one program may be written down in two ways.
fn once(names: impl Iterator<Item = String>) -> Vec<String> {
    let mut all: Vec<String> = vec![];
    for name in names {
        if !all.contains(&name) {
            all.push(name);
        }
    }
    all
}
impl Shell {
    pub fn items_begin(&mut self) {
        if self.discreet {
            return;
        }
        self.list_tongues();
        self.power_changed();
        self.watch_consent();
        // Where Windows still shows its own banners, being quiet means to have them shown by us: not at all.
        if self.prefs.quiet && !self.whole.on && self.leads() {
            toast::banners(false);
        }
    }
    pub fn items_end(&mut self) {
        win::also(None);
        self.items.watch = None;
        // Without the taskbar gone it was we who turned them off; with it gone `end_whole` turns them on again.
        if self.prefs.quiet && !self.whole.on && !self.discreet {
            toast::banners(true);
        }
    }
    /// Settings that are about these have changed.
    pub(crate) fn items_chosen(&mut self, was: &Prefs) {
        if self.prefs.mic != was.mic {
            self.watch_consent();
        }
        if self.prefs.language != was.language {
            self.ask_tongue();
            self.begin_whole();
        }
        if self.prefs.quiet != was.quiet {
            if self.prefs.quiet {
                (self.whole.now, self.whole.next) = (None, None);
            }
            if !self.whole.on && !self.discreet {
                toast::banners(!self.prefs.quiet);
            }
        }
    }

    // ---------------------------------------------------------------- the battery

    pub fn power_changed(&mut self) {
        if !self.discreet {
            self.on_battery(battery::read());
        }
    }
    pub fn on_battery(&mut self, b: Option<Battery>) {
        if self.items.battery != b {
            self.items.battery = b;
            self.dirty = true;
            self.settle();
        }
        if let Some(percent) = self.items.warned.warn(b).filter(|_| self.leads()) {
            let rest = b.and_then(|b| b.left).map_or_else(|| "Plug in soon".into(), |s| format!("About {} left", battery::lasting(s)));
            self.say("Battery", RUNNING_LOW, &format!("{percent} % left"), &rest, 8);
        }
    }

    // ---------------------------------------------------------------- the keyboard layout

    /// Is it in the bar? Only where there is a choice.
    pub fn tongues_shown(&self) -> bool {
        self.prefs.language && self.items.tongues.len() > 1
    }
    /// Layouts may have been added or taken away.
    pub fn list_tongues(&mut self) {
        if self.discreet {
            return;
        }
        let ids = tongue::all();
        if !ids.iter().eq(self.items.tongues.iter().map(|t| &t.id)) {
            self.sys.name_tongues(ids);
        }
        self.ask_tongue();
    }
    pub fn on_tongues(&mut self, all: Vec<Tongue>) {
        self.items.tongues = all;
        // The hook says when the keys for them went by, or no longer.
        self.begin_whole();
        self.ask_tongue();
        self.settle();
    }
    /// What does the window in front type with?
    pub fn ask_tongue(&mut self) {
        if self.discreet || !self.tongues_shown() {
            return;
        }
        // Zero: Windows does not say, and what was last known stays.
        let id = tongue::of(self.before);
        if id != 0 && id != self.items.tongue {
            self.items.tongue = id;
            self.dirty = true;
        }
    }
    pub fn choose_tongue(&mut self, id: u32) {
        self.items.tongue = id;
        self.dirty = true;
        if !self.discreet {
            tongue::ask(self.before, id);
            // It may not take it, and then the bar says so.
            self.look_soon(250);
        }
    }
    pub fn next_tongue(&mut self) {
        if let Some(id) = tongue::next(&self.items.tongues, self.items.tongue) {
            self.choose_tongue(id);
        }
    }
    /// The one in use, or else the first.
    pub fn tongue_now(&self) -> Option<&Tongue> {
        self.items.tongues.iter().find(|t| t.id == self.items.tongue).or_else(|| self.items.tongues.first())
    }

    // ---------------------------------------------------------------- who listens

    /// Wait to be told by the registry, or no longer.
    fn watch_consent(&mut self) {
        if self.discreet {
            return;
        }
        self.items.watch = self.prefs.mic.then(|| consent::Watch::new(consent::LIST)).flatten();
        win::also(self.items.watch.as_ref().map(consent::Watch::handle));
        self.read_consent();
    }
    pub fn on_consent(&mut self) {
        // Asked for the next change before looking, so that none slips by.
        if self.items.watch.as_ref().is_some_and(consent::Watch::arm) {
            self.read_consent();
        }
    }
    fn read_consent(&mut self) {
        let [mic, camera] = [consent::MIC, consent::CAMERA].map(|what| {
            if self.items.watch.is_none() {
                return vec![];
            }
            once(consent::at_it(consent::LIST, what).iter().map(|key| self.called_by(key)))
        });
        if (&mic, &camera) != (&self.items.mic, &self.items.camera) {
            (self.items.mic, self.items.camera) = (mic, camera);
            self.dirty = true;
            self.settle();
        }
    }
    /// What a program or an app of the Store is called, from the way Windows writes it down.
    fn called_by(&mut self, key: &str) -> String {
        if key.contains('\\') {
            return self.called.entry(key.into()).or_insert_with(|| window::describe(key)).clone();
        }
        of_store(&self.apps.apps, key)
    }
}
/// An app of the Store by the name of its family: Windows writes down no more of it.
fn of_store(apps: &[crate::os::apps::App], family: &str) -> String {
    let app = apps.iter().find(|a| a.id.split_once('!').is_some_and(|(f, _)| f.eq_ignore_ascii_case(family)));
    app.map_or_else(|| consent::plain(family), |a| a.name.clone())
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    #[test]
    fn a_program_is_named_once() {
        let names = ["Camera", "Call", "Camera", "Call", "Recorder"].map(String::from);
        assert_eq!(once(names.into_iter()), ["Camera", "Call", "Recorder"]);
    }
    #[test]
    fn who_listens_is_called_as_the_search_calls_it_where_it_is_known() {
        let app = |id: &str, name: &str| crate::os::apps::App { id: id.into(), name: name.into(), exe: String::new() };
        let apps = [app("Microsoft.WindowsCamera_8wekyb3d8bbwe!App", "Camera"), app(r"C:\Tools\a!b.exe", "Odd")];
        assert_eq!(of_store(&apps, "microsoft.windowscamera_8WEKYB3D8BBWE"), "Camera");
        // One that is not in the list still gets a name one can read, and part of a family is not the family.
        let other = of_store(&apps, "Microsoft.Windows_8wekyb3d8bbwe");
        assert!(other != "Camera" && !other.is_empty() && !other.contains("8wekyb"), "{other}");
    }
}
