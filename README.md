<p align="center"><img src="res/icon.svg" width="112" alt=""></p>
<h1 align="center">Suave</h1>
<p align="center"><b>A fast, lightweight desktop shell for Windows 11, written in Rust.</b></p>
<p align="center">The polish of macOS and the freedom of a custom Linux desktop, right on Windows.<br>Bar, dock, launcher, notifications, calendar and music visualizer in <b>one 3.0 MB file</b>.</p>
<p align="center"><b>4 MB</b> of memory in use at rest · <b>0.1 %</b> of one CPU core at rest · <b>180 fps</b> on a 180 Hz screen<br>No Electron. No web view. No account. No telemetry.</p>

<p align="center">
<a href="https://github.com/derekxia1988/Suave/releases/latest"><img src="https://img.shields.io/github/v/release/derekxia1988/Suave" alt="Newest release"></a>
<a href="https://github.com/derekxia1988/Suave/releases"><img src="https://img.shields.io/github/downloads/derekxia1988/Suave/suave.exe?label=downloads" alt="Downloads of suave.exe, all versions"></a>
<a href="https://github.com/derekxia1988/Suave/releases/latest"><img src="https://img.shields.io/github/downloads/derekxia1988/Suave/latest/suave.exe?label=newest%20version" alt="Downloads of suave.exe, newest version"></a>
<a href="LICENSE"><img src="https://img.shields.io/github/license/derekxia1988/Suave" alt="Licence: GPL-3.0"></a>
<a href="https://github.com/derekxia1988/Suave/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/derekxia1988/Suave/ci.yml?branch=main&amp;label=CI" alt="State of the checks"></a>
<img src="https://img.shields.io/badge/Windows-11-0078D4" alt="Windows 11">
<img src="https://img.shields.io/badge/Rust-1.90%2B-B7410E" alt="Rust 1.90 or newer">
</p>

<p align="center"><a href="#install"><b>Install</b></a> · <a href="https://voxdroid.github.io/Suave/">See it move</a> · <a href="docs/README.md">Documentation</a> · <a href="https://github.com/derekxia1988/Suave/releases">Releases</a></p>

<p align="center"><img src="docs/images/open.webp" width="100%" alt="A bar of frosted glass grows into the home panel with music and a calendar, and flows back again"></p>

## Why Suave

- **Lightweight.** Native Rust, drawn on your graphics card with Direct2D. Nothing runs while nothing happens, and only what changed is
  painted again.
- **Fluid.** The bar, the dock and every panel are one shape. A panel does not pop up: the edge of your screen swells until there is room
  for it, and flows back when you are done.
- **Yours.** Liquid glass or solid, colours from your wallpaper, four shapes on any side of the screen, eight music visualizers.
- **Complete.** It replaces the taskbar, the Start menu, quick settings, notifications and Alt+Tab, with one look and one set of keys.
- **Safe to try.** One line installs it, one line removes it. No administrator rights, no system files changed, and if it ever falls, it is
  back in a moment. When you remove it, Windows is as it was.

## Install

This fork of [VoxDroid/Suave](https://github.com/VoxDroid/Suave) gets its updates from **derekxia1988/Suave**.
The commands below need a published release here. To install a [local build](docs/install.md#install-a-local-build),
run `.\target\release\suave.exe --install` from the project folder.

Open PowerShell and paste this line. It shows what it will do, asks first, and needs no administrator rights.

```powershell
irm https://raw.githubusercontent.com/derekxia1988/Suave/main/install.ps1 | iex
```

Suave then starts when you sign in, in place of the taskbar and Start menu of Windows. The same line updates it and keeps your settings,
and so does *Settings*, *About*. **To remove it** and have Windows back as it was:

```powershell
irm https://raw.githubusercontent.com/derekxia1988/Suave/main/uninstall.ps1 | iex
```

**Just want a look?** Download `suave.exe` from the [releases](https://github.com/derekxia1988/Suave/releases) and start it. It runs beside your
taskbar without installing anything, and <kbd>Alt</kbd>+<kbd>Space</kbd> opens its search. Windows warns you about a program it does not
know: choose *More info*, then *Run anyway*. This line ends it, with the folder you saved it in:

```powershell
& "$HOME\Downloads\suave.exe" --quit
```

### Good to know first

| | |
|---|---|
| **Windows** | Windows 11 on an Intel or AMD processor (x64). All desktops at once and the gliding between them need 24H2 or later |
| **Screens** | Each has a bar and a dock of its own. Tested with two |
| **Signing** | Suave is not signed yet, so Smart App Control blocks it where that is turned on |
| **Not there yet** | Names for screen readers, languages other than English, and the tasks programs put into their taskbar list |

[Install, update and remove](docs/install.md) says what each line does, what is changed and how to check the download.

## Make it yours

![Suave in four shapes: glass islands with quick settings, a frame with the home panel, a floating bar, and a bar on the left with the dock on the right](docs/images/shapes.webp)

The bar and the dock stand at the **top, bottom, left or right**. The bar is part of the **frame**, a **straight** strip, a **floating** piece
or three **islands**, and the dock can have a shape of its own. Take the colour of your wallpaper or any other, dark or light, solid or liquid
glass, round or tight. Eight looks are one click away, the app icons can be dark, tinted or clear, and you can save your own.

**Liquid glass**, blurred live over whatever is behind it. One slider goes from tinted, dark and calm, to frosted, bright and full of colour:

![The home panel as frosted glass, and as tinted glass](docs/images/glass.webp)

**Your music moves in the bar**, in eight ways: bars, liquid, silk, aurora, beads, tide, dots and blocks.

![The eight looks of the music beside the clock](docs/images/music.webp)

## What is in it

| | |
|---|---|
| ![A day with three events and a month, with the song below](docs/images/month.webp) | ![A list of things to do beside the music](docs/images/todo.webp) |
| **A calendar to work with.** Choose a day, type "dentist 15:00" and get reminded. Other calendars can be read along. | **To do, timer and stopwatch.** Type to add, tick it off. A running timer counts in the bar. |
| ![Quick settings](docs/images/quick.webp) | ![Notifications](docs/images/news.webp) |
| **Quick settings.** Network, Bluetooth, dark mode, night light, do not disturb, keep awake, brightness, wallpapers, and a volume of its own for up to five programs that play. | **Notifications.** They hang from the bar for a moment and wait in a list. Your choices for single apps still count. |
| ![Search with a sum](docs/images/sum.webp) | ![Settings](docs/images/look.webp) |
| **Search that does things.** Apps, files, sums and the web, `70 f in c`, `time in tokyo`, `lock` or `wifi off`. <kbd>Ctrl</kbd>+<kbd>H</kbd> shows what you copied. | **Settings that show what they do.** Every change is seen at once, and one button brings back how it was made. |
| ![Two windows of File Explorer shown above the dock](docs/images/previews.webp) | ![All desktops side by side](docs/images/desktops.webp) |
| **A dock that does what a taskbar does.** Live windows, recent files, pins you pull into place, and files you drop on an app to open them. | **All desktops at once.** Go to one, pull a window to another, add or remove. The windows glide; the wallpaper and the bar stand still. |

| | |
|---|---|
| ![The newest downloads fanned out above the dock](docs/images/stack.webp) | ![A picture shown large above the search](docs/images/quick-look.webp) |
| **Your Downloads fan out of the dock**, and the Recycle Bin stands beside them. Turn them on in the settings of the dock. | **Quick Look.** The space bar shows a file of the search or of the Downloads without opening it. |

![Two pages of quick settings: what the processor, memory, graphics, drives and network are doing, and the battery with its power modes](docs/images/resources.webp)

**What keeps the computer busy** is one click away: processor, memory, graphics, drives, network and the programs that take the most, each with
its last minute. The battery has a page too, with watts, wear and the power modes of Windows. Both ask only while you look.

**The windows of other programs can match**: three beads for the buttons that Windows paints, glass or coloured title bars, corners, and a thin
line that is lit on the window in front. Off until you [turn it on](docs/settings.md#app-windows).

**Windows can tile**, on every screen and every desktop: as a spiral, with one large beside the others, or on a ribbon that glides along.
Pull the edge of one and its neighbour follows your hand. <kbd>Win</kbd>+<kbd>T</kbd> turns it on, and off again.

![Three ways to tile: Spiral, Main and Ribbon](docs/images/layouts.webp)

**And also:** every icon of the notification area with its own menu · battery, keyboard layout, and a dot while a program uses your
microphone or camera · processor, memory and graphics card as rings, with
figures if you like · network speed and the weather in the bar · a session screen that warns of unsaved work · a colour
picker · light by day and dark by evening, and a night light that follows the sun · hot corners ·
<kbd>Win</kbd>+<kbd>D</kbd> that lets the windows glide aside · a menu behind <kbd>Win</kbd>+<kbd>X</kbd> · every shortcut on one sheet.

The [guide](docs/guide.md) goes through all of it.

## Keys

| | |
|---|---|
| <kbd>Win</kbd>, <kbd>Win</kbd>+<kbd>S</kbd>, <kbd>Alt</kbd>+<kbd>Space</kbd> | Search |
| <kbd>Win</kbd>+<kbd>A</kbd>, <kbd>Win</kbd>+<kbd>N</kbd> | Quick settings, notifications |
| <kbd>Win</kbd>+<kbd>X</kbd>, or a right click on the mark | Task Manager, Settings, Terminal, Run, Power and more |
| <kbd>Win</kbd>+<kbd>1</kbd> … <kbd>9</kbd> | The apps in the dock |
| <kbd>Win</kbd>+<kbd>/</kbd> | Every shortcut, of Suave and of Windows; type to find one. Also in quick settings |
| <kbd>Win</kbd>+<kbd>Ctrl</kbd>+<kbd>←</kbd> <kbd>→</kbd> | The next desktop |
| <kbd>Win</kbd>+<kbd>Tab</kbd>, or a right click on the desktops | All desktops at once: arrows, <kbd>Tab</kbd>, <kbd>Enter</kbd>, <kbd>Del</kbd>, <kbd>Esc</kbd>; typing searches |
| <kbd>Win</kbd>+<kbd>T</kbd> | Windows tile, or stand freely. While they tile, <kbd>Win</kbd>+arrows go from one to the next |
| <kbd>Alt</kbd>+<kbd>Tab</kbd>, then arrows, <kbd>Del</kbd>, <kbd>Esc</kbd> | Choose a window, close it, or change nothing |

If another program has <kbd>Alt</kbd>+<kbd>Space</kbd>, it is <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Space</kbd>. While Suave only runs beside the
taskbar, that is its only key by default. [Change shortcuts](docs/shortcuts.md#change-shortcuts) in `keys.toml` from the shortcuts list.
Click the **×** at the far end of the bar to quit Suave on all screens and bring back the Windows taskbar.

## Light

| | |
|---|---|
| The program | 3.3 MB, one file |
| While nothing happens | about 0.1 % of one processor core, and 4 MB of memory in use |
| While music plays in the bar | 1 to 3 % of one core with seven of the eight looks. The liquid takes more, about 13 % |
| With everything open | up to 100 MB of memory in use |
| Memory reserved | about 60 to 80 MB, most of it by the graphics driver |
| Movement | 180 pictures a second on a screen of 180 Hz; the work for one takes 1 to 3 of the 5.6 ms there are |

Measured on one computer: a Ryzen 5 5600G with a GeForce RTX 5060 Ti and one screen of 1920 × 1080. Yours will differ.
[How it stays light](docs/performance.md) says what was measured, with which version, and what the numbers do not say.

## Your taskbar comes back when you remove Suave

- What it was like is **written down before** it is hidden.
- A second, tiny copy of Suave only **watches**, and the two start each other again, whoever ends one of them. If Suave keeps falling, it
  comes back with less, and goes on trying. The taskbar of Windows returns only when you remove Suave
- **No system files are changed**, and nothing is loaded into other programs.
- While Suave shows your notifications, the settings of Windows say that "do not disturb" is on, which keeps Windows' own banners away. It
  is as you had it as soon as Suave ends.

If something did go wrong, see [troubleshooting](docs/troubleshooting.md#the-taskbar-did-not-come-back).

## Private

By itself Suave sends nothing anywhere. Your to-do list, events and settings are small text files in `%LOCALAPPDATA%\Suave`. It goes online
only for what you ask of it: a web search opens your browser, a calendar you added by its address is fetched from there at most once an hour,
the weather for a town you chose comes from open-meteo.com, and github.com is asked for a newer version when you press the button, or once a day if you turn that on. GitHub then sees your internet
address and the version of Suave, as with any download. More in [privacy](PRIVACY.md).

## Documentation

| | |
|---|---|
| [Install](docs/install.md) | What is needed, what happens, updating and removing |
| [Guide](docs/guide.md) | Every part in daily use |
| [Settings](docs/settings.md) | Every setting and the files behind them |
| [Shortcuts](docs/shortcuts.md) | All keys, and what Windows keeps |
| [Troubleshooting](docs/troubleshooting.md) | When something is wrong |
| [Questions](docs/faq.md) | Screens, games, safety and more |
| [Performance](docs/performance.md) | How it stays light |
| [Design](docs/DESIGN.md) | How it works, and why |
| [Building](docs/building.md) | Tools, tests, the tour and releases |
| [Changes](CHANGELOG.md) | What each version brought |

## Build it

With [Rust](https://rustup.rs) 1.90 or newer:

```powershell
cargo build --release
cargo test
target\release\suave.exe
```

`target\release\suave.exe --help` lists the rest. See [building](docs/building.md).

## What comes next

Other languages, and names for screen readers. Ideas are welcome in the [discussions](https://github.com/VoxDroid/Suave/discussions).

If you like Suave, **a star helps others find it**.

## Support

For help and questions see [SUPPORT.md](SUPPORT.md), and report a security problem in private as [SECURITY.md](SECURITY.md) says.

If Suave is of use to you, you can support the work:
[Ko-fi](https://ko-fi.com/izeno) · [Buy Me a Coffee](https://buymeacoffee.com/izeno) · [Liberapay](https://liberapay.com/izeno) ·
[Open Collective](https://opencollective.com/voxdroid)

## Contributing

Reports, ideas and changes are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) first.

## Licence

Copyright (C) 2026 VoxDroid. Suave is free software under the [GNU General Public License, version 3](LICENSE): use it, change it and pass it on, but
whoever passes on a changed version has to publish its code under the same licence.
