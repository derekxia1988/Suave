//! The looks of the app icons: each in the dock, the search and the switcher, dark and light, on glass, and on the settings page.
use super::Do::*;
use super::*;
use crate::prefs::IconLook;

fn dressed(s: &mut Shell, look: IconLook) {
    let was = s.prefs.clone();
    s.prefs.icons_look = look;
    s.apply(&was);
}
macro_rules! look {
    ($name:literal, $look:expr) => {
        [
            Now(|s| dressed(s, $look)),
            Wait(1100),
            Shot(concat!("c-", $name, "-0-dock")),
            Now(|s| s.show(Some(Panel::Start))),
            Wait(1100),
            Shot(concat!("c-", $name, "-1-search")),
            Now(|s| s.show(None)),
            Wait(500),
            Now(|s| s.switch_made_up()),
            Wait(900),
            Shot(concat!("c-", $name, "-2-switcher")),
            Now(|s| s.on_key(Key::Cancel)),
            Wait(600),
        ]
    };
}

pub fn steps() -> Vec<Do> {
    let mut all = vec![
        Round("icons"),
        Until(|s| !s.apps.apps.is_empty()),
        Wait(1500),
        Now(|s| {
            as_made(s);
            docked(s);
            lit(s, true);
        }),
        Wait(2500),
        Part("icons"),
    ];
    all.extend(look!("dark-plain", IconLook::Plain));
    all.extend([
        Film("c-fade", |s| dressed(s, IconLook::Tinted), (660, 960, 600, 120)),
        Wait(600),
        Film("c-fade-clear", |s| dressed(s, IconLook::Clear), (660, 960, 600, 120)),
        Wait(600),
    ]);
    all.extend(look!("dark-dark", IconLook::Dark));
    all.extend(look!("dark-tinted", IconLook::Tinted));
    all.extend(look!("dark-clear", IconLook::Clear));
    all.extend([Now(|s| {
        lit(s, false);
    })]);
    all.extend(look!("light-plain", IconLook::Plain));
    all.extend(look!("light-dark", IconLook::Dark));
    all.extend(look!("light-tinted", IconLook::Tinted));
    all.extend(look!("light-clear", IconLook::Clear));
    all.extend([Now(|s| set_glass(s, true))]);
    all.extend(look!("glass-light-clear", IconLook::Clear));
    all.extend([Now(|s| lit(s, true))]);
    all.extend(look!("glass-dark-clear", IconLook::Clear));
    all.extend(look!("glass-dark-tinted", IconLook::Tinted));
    all.extend([
        Now(|s| {
            set_glass(s, false);
            dressed(s, IconLook::Plain);
        }),
        Wait(600),
        Now(|s| s.quick(Page::Look)),
        Wait(1500),
        Shot("c-settings"),
        Check("the settings are as deep as they say", roomy),
        Check("a look of the icons is one click", |s| set(s, Opt::IconsLook, 2) && s.prefs.icons_look == IconLook::Tinted),
        Wait(120),
        Shot("c-settings-turning"),
        Wait(900),
        Shot("c-settings-tinted"),
        Check("and so is the look called Crystal", |s| s.poke(&Id::Preset(6)) && s.prefs.icons_look == IconLook::Clear),
        Wait(1500),
        Shot("c-settings-crystal"),
        Now(|s| {
            lit(s, false);
        }),
        Wait(1500),
        Shot("c-settings-light"),
        Now(|s| {
            as_made(s);
            s.show(None);
        }),
        Wait(600),
    ]);
    all
}
