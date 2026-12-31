# Settings

[Index](README.md) · Previous: [Guide](guide.md) · Next: [Shortcuts](shortcuts.md)

Open them with the gear in [quick settings](guide.md#quick-settings). A choice counts at once and is written down a moment later.
Each setting has a line in [`suave.toml`](#suavetoml), given here as *key*.

- [Look](#look), [Bar](#bar), [Dock](#dock), [App windows](#app-windows), [Calendar](#calendar), [Search](#search), [Notifications](#notifications), [Desktops](#desktops),
  [About](#about)
- [The files](#the-files): [suave.toml](#suavetoml), [keys.toml](#keystoml), [look.toml](#looktoml), [dock.txt](#docktxt), [todo.txt](#todotxt), [agenda.txt](#agendatxt),
  [the rest](#the-rest)

The list of pages also has *Windows settings*, which opens those of Windows.

## Look

![The Look page of the settings](images/set-look.webp)

| Setting | Key | What it does | Values | As made |
|---|---|---|---|---|
| Material | `material` | What the frame is made of | Solid, Glass, Liquid Glass | Solid |
| Transparency | `clear` | How much of the background shows through the glass. Available with Glass and Liquid Glass | 0 to 100 % | 50 % |
| Light tint | `light-tint` | Minimum light overlay on Liquid Glass in light mode | 0 to 100 % | 6 % |
| Dark tint | `dark-tint` | Minimum dark overlay on Liquid Glass in dark mode | 0 to 100 % | 10 % |
| Auto contrast | `auto-contrast` | Adjust the background under text on Liquid Glass | on, off | on |
| Looks | | Eight looks, one click each | Suave, Glass, Ink, Bloom, Line, Isles, Crystal, Mono | Suave |
| Save this look | | Writes the look to `look.toml` | | |
| Load saved look | | Takes the look from that file | | |
| Colour | `hue` | Every colour comes from one. From the wallpaper, or your own from the line | 0 to 359 degrees | From the wallpaper |
| Strength | `vivid` | How strong the colour is | 20 to 170 % | 100 % |
| Dark or light | `mode` | *Auto*: [light by day, dark by evening](guide.md#light-by-day-dark-by-evening) | As Windows, Dark, Light, Auto | As Windows |
| Night light | `night-light-by-itself`, `night-light-by-the-sun` | Whether the [night light](guide.md#night-light) comes and goes by itself: from 20:00 to 7:00, or from sunset to sunrise in the town of the weather | Off, At 20:00, At sunset (with a town) | Off |
| Icons | `icons-look` | What the app icons look like, in the dock, the search, the switcher and wherever else they stand. See below | As they are, Dark, Tinted, Clear (`plain`, `dark`, `tinted`, `clear`) | As they are |
| Round corners | `round` | How round the corners are | 55 to 145 % | 100 % |
| Shadow | `shadow` | How deep the shadow is | 0 to 200 % | 100 % |
| Frame | `frame` | How wide the frame is beside and below the windows | 0 to 20 | 10 |
| Speed | `pace` | How fast things move | Calm to Instant | Quick |

The night light itself is a tile in [quick settings](guide.md#quick-settings); here it is told to come on by itself.

With *Liquid Glass*, move *Transparency* to the left for an opaque surface or to the right to let more colour through.
At 100 % the tint for the active mode sets the remaining coverage. Both tints are saved separately, including when following Windows.
*Auto contrast* lightens dark areas in light mode and dims bright areas in dark mode. For the least tint, set *Transparency* to 100 %,
set the tint to 0 % and turn off *Auto contrast*. Text may be harder to read on some wallpapers.
Windows still blurs the background and a reflection follows the pointer along the rim of the bar, dock and panels.
With *Glass*, the background gets brighter above 80 % and small grey words can be harder to read.
Both kinds of glass turn solid when Windows transparency effects are off, when energy saver is on or in a remote session.

**The eight looks** change colour, dark or light, material, shape, speed and the icons, and leave the bar, the dock and the search
as you arranged them. *Suave* is as made. *Glass* is frosted liquid glass with round corners. *Ink* is dark, muted and tight. *Bloom* is light,
vivid and very round. *Line* and *Isles* show the straight bar and the three islands. *Crystal* is clear glass with clear icons, and *Mono*
tints the icons in the colour of everything else.

**Icons** may stay as their makers drew them, or be made to fit. *Dark* turns white tiles dark and keeps the colours. *Tinted* draws
every icon in shades of the one colour of Suave, keeping its shapes. *Clear* makes them pale and see-through, which suits glass.
Pictures of files and the icons of the notification area stay as they are, for they say something.

## Bar

![The Bar page of the settings](images/set-bar.webp)

| Setting | Key | What it does | Values | As made |
|---|---|---|---|---|
| Its shape | `bar-shape` | On the *Look* page. The bar as part of the frame, a strip, a piece that floats, or three of them | Frame, Straight, Floating, Islands | Frame |
| Side | `bar-side` | Where the bar stands | Top, Bottom, Left, Right | Top |
| Screens | `screens` | Which screens have a bar and a dock. Shown while there is more than one screen | All of them, The main one (`every`, `main`) | All of them |
| Height | `bar-height` | How high the bar is, or how wide at a side | 36 to 56 | 44 |
| Mark | `mark` | The mark at the left, which opens the search | on, off | on |
| Desktops | `desktops` | The dots and the button for a new desktop | on, off | off |
| Window title | `title` | The title of the window in front | on, off | on |
| Processor | `meters` | The ring for the processor | on, off | on |
| Memory | `memory` | The ring for the memory | on, off | on |
| Graphics | `graphics` | A ring for the graphics card | on, off | off |
| Network speed | `network-speed` | What comes in and goes out, each second | on, off | off |
| Weather | `weather` | The sky and the warmth in a town of your choice, `weather-town`. Turning it on without a town asks for one. See [the weather](guide.md#the-weather) | on, off | off |
| Degrees | `degrees` | On the page of the weather | `country`, `celsius`, `fahrenheit` | As in the country Windows is set to |
| Network | `network` | Network and Bluetooth | on, off | on |
| Sound | `sound` | The speaker | on, off | on |
| Notifications | `bell` | The bell | on, off | on |
| Battery | `battery` | The battery, on a computer that has one | on, off | on |
| Usage percent | `load-percent` | How busy the processor and the graphics card are and how full the memory, in figures beside their rings | on, off | off |
| Percent | `percent` | Its percent beside it | on, off | off |
| Keyboard layout | `language` | The layout in use, where there are two or more. Click for the next, right click for the list | on, off | on |
| Who listens | `mic` | A dot while a program uses the microphone or the camera, and its name when you point at it | on, off | on |
| Do not disturb | `do-not-disturb` | Nothing hangs from the bar; it all waits in the list. Also in the menu of an empty place on the bar | on, off | off |
| Date | `date` | The date beside the clock | on, off | on |
| Clock | `clock` | | Windows, 12 h, 24 h | Windows |
| Seconds | `seconds` | Seconds in the clock | on, off | off |
| How the date is written | `dated` | Today, written six ways. Choosing one also shows the date | `Sat 26 Dec`, `26 Dec`, `Saturday 26`, `26/12`, `12/26`, `2026-12-26` | `Sat 26 Dec` |
| While it plays | `music` | What the bar does while music plays | Off, Bars, Liquid, Silk, Aurora, Beads, Tide, Dots, Blocks | Bars |
| Colour | `music-colour` | The accent, fading into another colour, or the colour of the song's picture | Accent, Fading, Song | Accent |
| Reach | `music-reach` | Beside the clock or along the whole bar; for the silk, the aurora and the tide | By the clock, Whole bar | By the clock |
| Size | `music-size` | How thick its pieces are | Thin, Normal, Wide | Normal |
| Liveliness | `lively` | How high the music moves | 40 to 180 % | 100 % |
| Listens to | `music-listens-to` | The output whose sound moves the music, where there are two or more. *Automatic* takes the one in use, and if that plays but gives nothing to listen to, as the surround sound of some headsets, the one where its sound comes out | Automatic, or an output | Automatic |

Names of days and months are in English.

## Dock

![The Dock page of the settings](images/set-dock.webp)

| Setting | Key | What it does | Values | As made |
|---|---|---|---|---|
| Its shape | `dock-shape` | As the bar, out of the edge, along it, or floating | As the bar, Attached, Straight, Floating | As the bar |
| Round, Air, Space | `dock-round`, `dock-air`, `dock-space` | How round it is, and the room around and between the icons | 0 to 1; 6 to 20; 2 to 22 | 0.6; 11; 10 |
| Stands at the | `dock-place` | Where along its side a floating dock stands | Start, Middle, End | Middle |
| Length, Gap, Background, Line | `dock-long`, `dock-gap`, `dock-body`, `dock-line` | More about a floating dock: as long as its side, how far from the edge, how much of a body, a thin line | on, off; 0 to 24; 0 to 1; on, off | off; 10; 1; off |
| Side | `dock-side` | Across from the bar, or a side of its own, which may be the bar's | Across, Bottom, Left, Right, Top | Across |
| Shown | `dock` | *On touch*: when the pointer asks. *When free*: also while no window covers its place. *Always*: all the time | On touch, When free, Always | When free |
| Windows end at the dock | `dock-room` | With *Always*: windows that fill the screen stop at the dock and do not go behind it | on, off | on |
| Size | `icons` | The size of the icons; they shrink when there is no room for all | 32 to 64 | 44 |
| Grow under the pointer | `magnify` | | on, off | on |
| How much | `swell` | How much larger the icon under the pointer gets | 10 to 80 % | 42 % |
| Names under the pointer | `labels` | The name of the app | on, off | on |
| Open apps | `marks` | What marks an open app. Dots show up to three windows | Lines, Dots | Lines |
| Downloads folder | `dock-downloads` | Your newest downloads as a stack at the end of the dock; at the foot of the page, under *At its end* | on, off | off |
| Its files come out as | `stack-view` | A fan, or a grid; a grid also where there is no room for a fan | Fan, Grid | Fan |
| Recycle Bin | `dock-bin` | The Recycle Bin at the end of the dock | on, off | off |

At the bar's side the dock stands on the inner side of the bar and floats there, whatever *Its shape* says, with *Gap to the
bar* of air between the two. The other settings of a floating dock hold for it. It goes away while a panel of the bar would
lie over it, and comes back after. With *On touch*, rest the pointer for a moment at the inner edge of the bar, where the dock
stands.

With *Always*, windows that fill the screen or snap to a side end at the dock, as they do at the bar. The room is that of the size you
chose for the icons, so windows do not move while icons shrink in a full dock. Turn off *Windows end at the dock* and it lies over them.

## App windows

![The App windows page of the settings](images/set-titles.webp)

What the windows of other programs look like. All of it is off as made, and only there while Suave is installed. It is taken back when you
turn it off, and when Suave ends, is removed or falls over.

| Setting | Key | What it does | Values | As made |
|---|---|---|---|---|
| Tile windows | `tile` | Windows share the screen instead of lying over each other, each screen and each desktop for itself. Where an app cannot be as small as its place, the others make room. While you drag one by its title, a pane in Suave's colour shows where it will stand. Those that are turned off again go back to where they were. Also <kbd>Win</kbd>+<kbd>T</kbd>; the keys for the tiles are under [Shortcuts](shortcuts.md#windows-as-tiles) | on, off | off |
| Layout | `tile-layout` | How they share it. *Spiral*: a new one takes half of the one in front. *Main*: one is large, and the others stand in a column beside it, or in several where one is too short. *Ribbon*: they stand side by side, as many as there is room for, and what has none waits beside the screen until you go there | Spiral, Main, Ribbon | Spiral |
| Air between them | `tile-gap` | Between two tiles and around them | 0 to 30 | 10 |
| Buttons | `window-buttons` | Three beads for minimise, maximise and close, on File Explorer and on every program that leaves its buttons to Windows. A small window that can only be closed has one. They open when the pointer comes, and the lit one closes. Choosing them also turns on the two below that they were made with: *Title bars* as Suave, and the line | Windows, Beads | Windows |
| Title bars | `title-bars` | As Suave: of frosted glass while Suave is of glass, or in its colour while it is solid. File Explorer only has the glass, and browsers keep their own | Windows, As Suave | Windows |
| Corners | `window-corners` | How round the corners of windows with a title bar are. Windows offers these three and no others | Windows, Small, Square | Windows |
| Line in Suave's colour | `window-line` | A thin line around windows with a title bar, lit on the one in front. In the tone of the light along Suave's edge while it is of glass, or in its colour while it is solid | on, off | off |

What keeps its buttons: programs that paint their own, as browsers, Windows Terminal, the settings of Windows and many new apps do, dialogs
of another window, windows that cannot be closed just now, and programs that run as administrator. Their corners and their line change all the same, except for those that run as administrator.

Some of the programs that paint their own can be told to use the title bar of Windows instead, and get beads then: VS Code with
`"window.titleBarStyle": "native"` in its settings, for example.

What goes with the buttons: where Windows paints them, it also paints the icon at the left and the menu that a right click on the title bar or
<kbd>Alt</kbd>+<kbd>Space</kbd> brings, and with beads these are gone. Resting on the middle bead shows no snap layouts, but
<kbd>Win</kbd>+<kbd>Z</kbd> does. Screen readers do not see the beads. <kbd>Alt</kbd>+<kbd>F4</kbd>, the arrows with <kbd>Win</kbd>, pulling
the bar and pressing it twice work as always.

## Calendar

![The Calendar page of the settings](images/set-calendar.webp)

| Setting | Key | What it does | Values | As made |
|---|---|---|---|---|
| Week starts | `first-day` | The first day of a week | Windows, Mon, Sun, Sat | Windows |
| Size | `month-size` | How large the month is | Compact, Large | Compact |
| Week numbers | `week-numbers` | The number of each week beside it | on, off | off |
| Weekend set apart | `weekend-apart` | Saturday and Sunday look different | on, off | off |
| Days of the months beside | `days-around` | The last days of the month before and the first of the next | on, off | on |
| Reminders | `reminders` | How long before an event it is said, where the event says nothing else | Off, At time, 5 min to 1 day | At time |
| With a sound | `reminder-sound` | A sound with a reminder | on, off | on |
| Next event in the bar | `next-in-bar` | What begins soon, beside the date | on, off | off |
| Second time zone | `second-zone` | A clock of another city under the clock: type its name | | none |
| Other calendars | `calendars.txt` | An address (https, webcal) or an `.ics` file. Only read | | none |

## Search

![The Search page of the settings](images/set-search.webp)

| Setting | Key | What it does | Values | As made |
|---|---|---|---|---|
| Apps in a row | `columns` | The width of the grid of apps | 4, 5, 6, 7 | 5 |
| Find files | `files` | Files and folders among the answers | on, off | on |
| Offer the web | `web` | A search of the web, and opening addresses that are typed | on, off | on |
| Search engine | `engine` | Who is asked | Google, DuckDuckGo, Bing, Kagi, Own address | Google |
| The address | `own` | For *Own address*: it starts with `https://` or `http://`, has `%s` where the words go and no spaces, and is at most 300 bytes | | empty |

While an own address does not fit, Google is used.

## Notifications

![The Notifications page of the settings](images/set-notes.webp)

| Setting | Key | What it does | Values | As made |
|---|---|---|---|---|
| Show them as they arrive | `banners` | A new one hangs from the bar. Off, they wait in the list | on, off | on |
| Each stays for | `stays` | | 3, 5, 10, 20 seconds | 5 |
| Group by app | `notification-groups` | The notifications of one app lie as one stack in the list. A click spreads it out | on, off | on |

"Do not disturb" and which apps may say something are chosen in Windows; the button on the page leads there.

## Desktops

![The Desktops page of the settings](images/set-desks.webp)

| Setting | Key | What it does | Values | As made |
|---|---|---|---|---|
| Changing desktops | `glide`, `at-once` | *Glide*: the windows glide, the wallpaper and bar stay. *At once*: no movement. *Windows*: left to Windows | Glide, At once, Windows | Glide |
| Names in all desktops | `names` | The names under the desktops | on, off | on |
| Corners of the screen | `corner-top-left`, `corner-top-right`, `corner-bottom-left`, `corner-bottom-right` | What happens when the pointer rests in that corner for a moment | Nothing, All desktops, [Desktop](guide.md#the-desktop-and-the-corners), Search, Quick settings, Notifications, Lock; in the file `nothing`, `desks`, `desktop`, `search`, `quick`, `news`, `lock` | Nothing |
| Show all desktops | | Opens [all desktops](guide.md#all-desktops-at-once) | | |
| Snap bar of Windows at the top | `snap-bar` | Windows lets a bar of layouts down from the upper edge while you drag a window there. Under a bar at the top only its lip would be seen, so Suave turns it off. While windows tile it is always off. Explorer only looks at this when it starts, so a change counts from the next sign-in on | on, off | off |

## About

![The About page of the settings](images/set-about.webp)

| Setting | Key | What it does | As made |
|---|---|---|---|
| Look for a new version | | Asks github.com. When a newer one is out, the button updates the installed copy. With several screens, all show the same | |
| Look by itself once a day | `update-daily` | The same, at most once a day | off |
| Project page | | Opens the project on GitHub | |
| Back to how it was made | | Every setting as at first, after a second click. `look.toml` stays | |

## The animations of Windows

Where the animation effects are turned off in Windows, Suave shows no animations either.

## The files

They are in `%LOCALAPPDATA%\Suave`, or in the folder that `SUAVE_HOME` names. To open it, press <kbd>Win</kbd>+<kbd>R</kbd> and
type the path.

### suave.toml

One setting on a line, as `key = value`. It is TOML.

```toml
material = "glass"
hue = 200
round = 1.2
dock = "always"
seconds = true
```

Suave reads the file when it starts, and writes the whole file again when a setting changes, without your comments. So change nothing in
its settings while you edit, and start it anew right after:

```powershell
# edit the file, then
& "$env:LOCALAPPDATA\Programs\Suave\suave.exe" --restart
```

**What happens to wrong lines**

- A name Suave does not know is skipped.
- A value of the wrong kind, or a word that is not one of the choices, is skipped: that setting is as made. The words are lower
  case.
- A number outside its limits is brought to the nearest limit. `hue` goes round the circle, so 725 is 5.
- A whole number that does not fit at all, such as `columns = -1` or `columns = 900`, is skipped.
- A file that is not TOML, because a quote is not closed or a name stands twice, says nothing at all: **everything is
  as made**, and the next change in the settings writes over it. What was in it is kept beside it, as `suave.toml.bad`.
- Lines below a `[table]` heading are not read.

| Key | Type | Values or limits | As made |
|---|---|---|---|
| `material` | word | `"solid"`, `"glass"`, `"liquid-glass"` | `"solid"` |
| `mode` | word | `"system"`, `"dark"`, `"light"`, `"auto"` | `"system"` |
| `hue` | whole number | degrees, taken round 360; no line: from the wallpaper | no line |
| `vivid` | number | 0.2 to 1.7 | 1.0 |
| `clear` | number | 0.0 to 1.0 | 0.5 |
| `light-tint` | number | 0.0 to 1.0 | 0.06 |
| `dark-tint` | number | 0.0 to 1.0 | 0.10 |
| `auto-contrast` | true or false | | true |
| `round` | number | 0.55 to 1.45 | 1.0 |
| `shadow` | number | 0.0 to 2.0 | 1.0 |
| `frame` | number | 0 to 20 | 10.0 |
| `pace` | number | 0.55 to 3.0 | 1.0 |
| `mark` | true or false | | true |
| `desktops` | true or false | | false |
| `title` | true or false | | true |
| `date` | true or false | | true |
| `dated` | word | `"day-month"`, `"month"`, `"day"`, `"slash"`, `"us"`, `"iso"` | `"day-month"` |
| `seconds` | true or false | | false |
| `clock` | word | `"system"`, `"h12"`, `"h24"` | `"system"` |
| `meters` | true or false | | true |
| `memory` | true or false | | true |
| `network` | true or false | | true |
| `sound` | true or false | | true |
| `bell` | true or false | | true |
| `music` | word | `"off"`, `"bars"`, `"liquid"`, `"silk"`, `"aurora"`, `"beads"`, `"tide"`, `"dots"`, `"blocks"` | `"bars"` |
| `lively` | number | 0.4 to 1.8 | 1.0 |
| `dock` | word | `"touch"`, `"free"`, `"always"` | `"free"` |
| `icons` | number | 32 to 64 | 44.0 |
| `magnify` | true or false | | true |
| `swell` | number | 0.1 to 0.8 | 0.42 |
| `labels` | true or false | | true |
| `marks` | word | `"lines"`, `"dots"` | `"lines"` |
| `dock-downloads` | true or false | | false |
| `dock-bin` | true or false | | false |
| `stack-view` | word | `"fan"`, `"grid"` | `"fan"` |
| `columns` | whole number | 4 to 7 | 5 |
| `files` | true or false | | true |
| `web` | true or false | | true |
| `engine` | word | `"google"`, `"duck-duck-go"`, `"bing"`, `"kagi"`, `"own"` | `"google"` |
| `own` | words | a web address with `%s`, at most 300 bytes | `""` |
| `banners` | true or false | | true |
| `stays` | number | 3 to 60 seconds | 5.2 |
| `glide` | true or false | false: desktops are left to Windows | true |
| `at-once` | true or false | with `glide` true: no movement | false |
| `names` | true or false | | true |
| `update-daily` | true or false | | false |
| `night-light-by-itself` | true or false | | false |
| `night-light-by-the-sun` | true or false | | false |
| `do-not-disturb` | true or false | | false |
| `do-not-disturb-until` | whole number | seconds since 1970 by your clock; 0: until turned off | 0 |
| `dark-by-hand-since`, `dark-by-hand` | a whole number, true or false | kept by Suave: a choice by hand while `mode` is `"auto"` | 0, false |

A "number" may be written with or without a point; a "whole number" without one.

Files from older versions still work: `pace` may be `"calm"`, `"quick"` or `"instant"`, `icons` may be `"small"`, `"medium"` or
`"large"`, and `meters = false` without a `memory` line turns both rings off.

### keys.toml

[Change shortcuts](shortcuts.md#change-shortcuts) in this file. Saving a look or resetting the settings leaves it alone.

### look.toml

The saved look, written by *Save this look*. It holds only what is seen: `material`, `mode`, `hue`, `vivid`, `clear`, `light-tint`, `dark-tint`, `auto-contrast`, `round`,
`shadow`, `frame`, `pace`, `mark`, `desktops`, `title`, `date`, `dated`, `seconds`, `clock`, `meters`, `memory`, `network`,
`sound`, `bell`, `music`, `lively`, `icons`, `magnify`, `swell` and `marks`. Anything else in it is ignored, so a look from
somebody else cannot change where the web is searched or what is asked of GitHub. A key it does not have goes back to as made.

It is read when you press *Load saved look*. To share a look, share this file.

### dock.txt

Your pins, in order, one id on a line. An id is what `Get-StartApps` lists as `AppID`, or the full path of a program or a
shortcut. A line that stands twice counts once. A pin that leads nowhere for now is left out of the dock and kept in the file.
An empty file counts as no file, and the pins of Windows are taken again.

Edit it while Suave is not running.

### todo.txt

The to-do list:

```text
- [ ] buy milk
- [x] water the plants
```

A line without a box is an open one, and empty lines are left out. Suave reads the file each time it shows or adds to the list, so
you can edit it while Suave runs. A file over 64 KiB, or one that is not UTF-8 text, is left alone and never written over. The
limit of 100 lines of 200 characters is for adding in Suave; what you write by hand is kept.

### agenda.txt

Your events, one line each:

```text
2027-01-16 15:00 dentist
2027-01-20..2027-01-24 holiday
2027-02-01 09:30 standup [every weekday]
2027-02-02 water plants [every 3 days]
```

In brackets after the name stands what else there is to say: `[every day]`, `[every 3 days]`, `[every weekday]`, `[every week]`,
`[every 2 weeks]`, `[every month]`, `[every year]`, `[until 2027-06-30]`, `[not 2027-03-05]`, `[remind 30 min]`,
`[remind at time]` and `[no reminder]`.

You can edit it while Suave runs, and another program may keep it the same on two computers: before Suave writes, it takes over what
is new in it. A line Suave does not understand is kept as it is. A file over 256 KiB, or one that is not UTF-8 text, is left alone.

### The rest

Suave writes these for itself. Leave them alone.

| File | What it holds |
|---|---|
| `taskbar` | How the taskbar of Windows was before Suave hid it |
| `banners` | How the banner setting of Windows was before Suave turned it off |
| `screens` | That other screens have a bar, and how often Suave has fallen since. After a second fall they wait for the next start, so that the main screen keeps its bar |
| `snapbar` | The same for its bar of snap layouts |
| `tabs` | The same for the tabs of browsers in the Alt+Tab of Windows |
| `icons` | Notes about the icons of the notification area, for the next start |
| `looked` | Which repository the daily check asked, when it asked and what it found |

[Index](README.md) · Previous: [Guide](guide.md) · Next: [Shortcuts](shortcuts.md)
