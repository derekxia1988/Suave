# Guide

[Index](README.md) · Previous: [Install](install.md) · Next: [Settings](settings.md)

The bar, the dock and every panel are one shape around your screen. A panel is a swelling of that edge: it grows where you clicked
and flows back when you are done. To close what is open, press <kbd>Esc</kbd>, click beside it, or go to another window.

This is about the installed Suave. [Beside the taskbar](install.md#try-it-without-installing) the only key from anywhere is
<kbd>Alt</kbd>+<kbd>Space</kbd>, and the banners and the notification area stay with Windows.

- [The bar](#the-bar)
- [Search](#search)
- [The dock](#the-dock)
- [The home panel](#the-home-panel)
- [Quick settings](#quick-settings)
- [Notifications](#notifications)
- [All desktops at once](#all-desktops-at-once)
- [Switching windows](#switching-windows)
- [The session screen](#the-session-screen)
- [The colour picker](#the-colour-picker)
- [Music in the bar](#music-in-the-bar)
- [The windows of other programs](#the-windows-of-other-programs)
- [Films and games](#films-and-games)

## Your first five minutes

1. Press <kbd>Win</kbd> and type the name of an app. <kbd>Enter</kbd> starts it. Try a sum too, or `timer 10`.
2. Click the **time** in the bar. The home panel flows out, with your music, the month, a to-do list and a timer.
3. Click the **sliders** at the end of the bar for quick settings, and the **gear** in there for everything you can change. On the page
   *Look*, try the six looks: one click each, and *Suave* is how it was made.
4. Right click an app in the **dock** to pin it, or drag one in.
5. Press <kbd>Win</kbd>+<kbd>/</kbd> to see every shortcut.

It is not for you? The same line that installed it takes it away again: see [remove](install.md#remove).

## The bar

![Above, the left end, the middle with a running timer and the right end of the bar. Below, the bars of the music beside the clock](images/bar.webp)

From left to right:

| Part | What it does |
|---|---|
| The mark | Opens the search |
| The dots (optional) | Turn on *Desktops* in *Settings* → *Bar*. Click a dot to switch desktops, turn the wheel to step through them or click the plus for a new one. A right or middle click shows [all of them](#all-desktops-at-once) |
| The title | The window in front |
| Time and date | Opens the [home panel](#the-home-panel). While a timer or the stopwatch runs, its time stands here too |
| Icons of the notification area | Once Suave is installed. Those you chose in Windows to be always visible, with the clicks and menus of their own programs. The others are behind the small arrow |
| The weather | If you turn it on: the sky and the warmth. A click opens [its page](#the-weather) |
| Two rings | How busy the processor is and how full the memory is, and if you turn it on a third for the graphics card, and what goes over the network. A click opens [Resources](#resources) |
| Network, Bluetooth, sound | Each opens its page of [quick settings](#quick-settings). The wheel on the speaker changes the volume. The Bluetooth sign is there while Bluetooth is on |
| Bell | Your [notifications](#notifications), with a dot when something came |
| Sliders | [Quick settings](#quick-settings) |
| × | Quit Suave on all screens and bring back the Windows taskbar. An installed copy starts again at the next sign-in |

Most of these can be turned off in [settings, *Bar*](settings.md#bar). The sliders stay, as the way back to the settings.

**Right click the mark**, or press <kbd>Win</kbd>+<kbd>X</kbd>, for Task Manager, Settings, Terminal, File Explorer, Run, Device Manager, Disk
Management, installed apps and Power. **Right click an empty place** for the settings of the bar, Task Manager, the desktop and *Do not
disturb*. While that is on, a crossed bell stands in the bar and nothing hangs from it; what comes waits in the list.

While the window in front is maximised, the frame at the sides goes, so that the window has the whole width.

## Search

Press <kbd>Win</kbd>, <kbd>Win</kbd>+<kbd>S</kbd> or <kbd>Alt</kbd>+<kbd>Space</kbd>, or click the mark.

With nothing typed you see your apps, the pinned ones first and the rest by name. Arrows and the wheel move through them,
<kbd>Enter</kbd> starts one.

Type, and the answers stand above the field, the best one nearest to it.

![Search offering to start a timer of 10 minutes, and above it a search of the web](images/search-timer.webp)

| Type | You get |
|---|---|
| `notepad`, `ntpd`, `vsc`, `chrmoe` | Apps. Part of a name, letters with small gaps, first letters of words, or one typing mistake. Accents and capitals do not matter |
| `invoice` | Files and folders from the index Windows keeps, from two letters on |
| `(12+3)*8/2.5` | The result, 48. <kbd>Enter</kbd> copies it |
| `20% of 340`, `340 + 20%` | 68, and 408 |
| `sqrt(16)`, `sin 30`, `2pi`, `1920x1080` | Sums with functions (angles in degrees), constants and `x` for times |
| `timer 10`, `10 min`, `timer 1:30`, `1h 30m` | A timer. After the word `timer` a plain number means minutes, and `1:30` is a minute and a half |
| `stopwatch` | The stopwatch |
| `todo buy milk`, `to do: call Ana` | Adds that line to your to-do list |
| `github.com`, `localhost:3000` | Opens the address in your browser |
| anything | A search of the web with the engine you chose, as the last answer |

![The answer to a sum, with the word Copy beside it](images/sum.webp)

Sums know `+ - * / ^ %`, brackets, `sqrt`, `sin`, `cos`, `tan`, `ln`, `log`, `log2`, `abs`, `round`, `pi` and `e`. A number that
could be read two ways, such as `1,000`, gets no answer rather than a wrong one.

Files are not looked for inside Windows, the program folders, `AppData` and a few stores of packages.

A right click on an app in the search turns the field into what can be done with it: *Pin to dock* or *Unpin*, and for a program
in a file also *As administrator* and *Open folder*.

## The dock

![The dock at the lower edge of the screen](images/dock.webp)

The dock holds your pinned apps and the ones that are open on this desktop. As made, it shows when no window covers its place,
and when you touch the lower edge of the screen. It does not keep room for itself.

- **Click** an app to start it or bring it forward. A click on the app in front minimises it; where that app has several
  windows, the click goes to the next one instead.
- **Middle click** opens one more window.
- **Rest** on an app to see its windows live. Click a picture to go there; the cross or a middle click closes that window. When
  there are too many for pictures, you get a list of their titles.

  ![Two windows of File Explorer shown above its icon in the dock, with stand-ins where the live pictures are](images/previews.webp)

- **Right click** for the menu.
- **<kbd>Win</kbd>+<kbd>1</kbd> to <kbd>9</kbd>** work like a click on the first nine.
- An app that **flashes for attention** is marked on its icon, and a hidden dock comes up for a moment.

![The menu of File Explorer: recent files, windows, new window, run as administrator, open file location, unpin, close all windows](images/menu.webp)

The menu has the files the app had open lately, its windows, *New window*, *Pin to dock* or *Unpin from dock* and, while it is
open, *Close window* or *Close all windows*. For a program in a file it also has *Run as administrator* and *Open file
location*. Arrows and <kbd>Enter</kbd> work in it. The tasks that some programs add to their taskbar list are not there.

### Pins

The pins are Suave's own list; those of the Windows taskbar were copied into it once and are not changed. There are three ways
to add an app:

- right click it in the search and choose *Pin to dock*;
- right click an open app in the dock and choose *Pin to dock*;
- pull an open app in the dock in among the pinned ones.

Pull any icon sideways to move it, or well away from the dock to unpin it: it says *Unpin* before you let go.

You can also **drag things into the dock** from the desktop, Explorer or a browser: programs, shortcuts, folders, files and links. The
icons make room where it will land. Dropped on the middle of an icon that says *Open with*, a file opens with that app. An app can be
pulled out of the search into the dock. Nothing you drop is moved or deleted.

An installed Suave adds **Pin to Suave's dock** to the right click menu of Explorer and the desktop (in Windows 11 behind *Show more
options*). What you pin to the taskbar of Windows joins the dock too.

### Its side and its shape

![Four shapes of the bar and the dock](images/shapes.webp)

The dock stands across from the bar, or at a side of its own. It is shaped like the bar, or grows out of the edge, lies along it as a
strip, or floats, and then its roundness, air, length and background are yours to choose: [settings, *Dock*](settings.md#dock).

Bar and dock can also share a side, both at the bottom for one. The dock then floats on the inner side of the bar, and makes
way while a panel of the bar is out where it stands. A dock that is hidden comes when the pointer rests at the inner edge of
the bar near its place, so that going to the bar does not call it.

## The home panel

Click the time in the bar. Music stands at the left, and beside it one of three pages: month, to do, timer. Choose on the narrow
rail or with <kbd>Tab</kbd>.

### Music

The cover, the name of the song and the artist, a spectrum, a line that shows where the song is, and the buttons for the song
before, pause and the next. Pull the line to seek, where the player allows it. It shows what players tell the media controls of
Windows.

### Month

![The home panel with the month beside the music](images/month.webp)

Arrows or the wheel turn the months; the name of the month leads to months and years, and *Today* back.

**Choose a day** and what it holds stands where the song was. Type into the line below and press Enter: `dentist 15:00`, `lunch 12-13 with
Ana`, `birthday Ana every year`, `holiday until Friday`. The line above it says at every letter what was understood. Click an event to
change it, pull it to another day, or take it away and bring it back. Pull across days to count them. In the search, begin with `event`
or `remind me`.

**Reminders** hang from the bar, with *Later*. What was missed while the computer slept is told once, together.

**Calendars of others** are read, never changed: an `.ics` file or an address from Google, Outlook or iCloud, added on the *Calendar* page of
the settings. An address is asked by https, at most once an hour, and shown to nobody.

Your events are a small file, `agenda.txt`, one readable line each. If you or a program that keeps files the same on two computers change
it, Suave takes that over.

The week begins on Sunday where Windows
says so, and on Monday otherwise. It needs no account.

### To do

![The to-do list with four lines and the field for a new one](images/todo.webp)

Type and press <kbd>Enter</kbd> to add a line. Click a line to tick it; click again to take the tick away. The cross removes it,
pulling moves it, and *Clear done* removes the ticked ones. It holds up to 100 lines of 200 characters. The list is the file
[`todo.txt`](settings.md#todotxt), which you can also edit.

### Timer and stopwatch

![A running timer with the time it ends](images/timer.webp)

**Timer**: choose 1, 5, 10 or 25 minutes, or set it with the plus and minus, the wheel, or by typing a number. <kbd>Enter</kbd>
or <kbd>Space</kbd> starts and pauses; while it runs, add 1 or 5 minutes. At the end it plays a sound of Windows, three times at
most, and unless you are looking at it, hangs a note from the bar.

**Stopwatch**: start, pause, lap and set back. The last lap is shown.

A running one counts beside the clock; a click there opens this page. Neither is kept when Suave ends.

## Quick settings

Click the sliders at the right end of the bar, or press <kbd>Win</kbd>+<kbd>A</kbd>.

![Quick settings with six tiles, the volume, wallpapers and a row of small buttons for settings, tools, lock and power](images/quick.webp)

| | |
|---|---|
| **Wi-Fi or network** | The round picture switches Wi-Fi; the rest of the tile opens the page |
| **Bluetooth** | The same for Bluetooth |
| **Dark** | Dark or light, for Windows and its programs too |
| **Night light** | [Warmer screens](#night-light). A slider for how warm comes out while it is on |
| **Do not disturb** | Notifications and reminders wait in their list and show no banner |
| **Keep awake** | While this is on, the screen does not go dark and the computer does not go to sleep by itself |
| **Volume** | A slider; the arrow beside it opens the sound page |
| **Brightness** | A slider, shown when the main screen can be dimmed, a laptop panel or a monitor that takes it (DDC/CI) |
| **Wallpapers** | Up to four: the present one, earlier ones and some of those on the computer. A click makes it the wallpaper of Windows |
| **The small buttons** | Settings, [resources](#resources), [power modes](#power), [colour picker](#the-colour-picker), all [shortcuts](shortcuts.md); on the right, lock and the [session screen](#the-session-screen) with sleep, restart and shut down. Point at one and its name appears |

By the keyboard: <kbd>Tab</kbd> or the arrows go from one thing to the next, and a ring shows where you are. <kbd>Enter</kbd> or <kbd>Space</kbd>
does what a click does, <kbd>←</kbd> and <kbd>→</kbd> move a slider, and <kbd>Backspace</kbd> goes back to the first page. The settings work
the same way.

### Night light

It takes blue out of the light of your screens, which many find easier on the eyes in the evening. The slider says how much. To have it come on
by itself at 20:00 and go at 7:00, turn on *Night light from 20:00 to 7:00* in [settings, *Look*](settings.md#look); if you switch it by hand,
that counts until the next of the two.

It is Suave's own and not the night light of Windows, so use one of the two. A screen in HDR stays as it is. When Suave ends or is removed,
every screen gets back what it had, a calibration too.

The pages:

- **Wi-Fi**: up to six networks. Click a known or open one to join, the joined one to leave. A network that needs a password is
  joined in the list of Windows. Windows lists networks only with its location permission.
- **Bluetooth**: paired devices, with the battery where the device tells it. Connecting is done in the settings of Windows,
  which the button below opens.
- **Sound**: outputs, volume and mute, the microphone, and a volume for up to five programs that make a sound.
- **Running in the background**: the icons of the notification area that are not in the bar. If one does not answer, the page
  says which program to start again.

### Resources

A click on the rings in the bar, or *Resources* in quick settings.

![Resources, and the page about power](images/resources.webp)

- **Processor**: how busy it is, how fast it runs just now, and each thread as a small column.
- **Memory**, and each **graphics card** with the memory it uses. A second card shows as soon as something uses it.
- **Drives**: how busy each is, and what it reads and writes, or how much is free on it while it rests. Drives on the network are left out.
- **Network**: what comes in and goes out, over all adapters. What goes through a VPN is not counted twice.
- **Programs**: the six that take the most of the processor and the memory. All processes of one name count as one.

Every box shows its last minute as a line. Suave measures once a second while the page is open and not at all otherwise, so the lines begin when
you open it. The button below opens the Task Manager.

### The weather

Turn on *Weather* in [settings, *Bar*](settings.md#bar), and type a town: some 350 are known, or write two numbers, north and east, as `38.7, -9.1`.

![The weather in the bar and its page, with the next hours and days](images/weather.webp)

The page shows how it is now, the next 24 hours with how likely rain is as columns, and six days. <kbd>°C</kbd> and <kbd>°F</kbd> begin as they are usual in
the country Windows is set to. The forecast comes from [Open-Meteo](https://open-meteo.com), every half hour while the bar can be seen. What goes
out are the two numbers of the town and nothing else; see [privacy](../PRIVACY.md).

### Power

A click on the battery in the bar, or *Power* in quick settings.

- **The battery**: how full it is, how long that lasts or how long until it is full, and how many watts go in or out.
- **Each battery on its own**: what it holds, its *health*, which is how much of what it held when it was new still fits in, and how often it has been
  filled. Not every battery says all of that.
- **Power mode**: *Efficient*, *Balanced* or *Fast*, the three modes of Windows, one for mains power and one for the battery. An older Windows 11
  does not offer them to other programs; then they are missing here. A computer without a battery has the mode alone.
- **Devices** that are connected by Bluetooth and say how full they are.

The volume keys change the volume in steps of 2 %, and the level shows at the right edge.

## Notifications

![Three notifications in a list under the bell](images/news.webp)

A new one hangs from the bar for a few seconds. Click it to open its app, or the cross to put it away. It stays longer while the
pointer is on it.

The bell, or <kbd>Win</kbd>+<kbd>N</kbd>, opens the list, which shows the newest six. A cross removes one and *Clear* removes all,
in Windows too.

Your "do not disturb", the rules of Windows for being quiet and your choice for single apps still count. While Suave shows the
banners, the settings of Windows say that "do not disturb" is on; that is how Windows' own banners are kept away. It is as you had
it as soon as Suave ends.

So for quiet while Suave runs, turn off *Show them as they arrive* in [settings, *Notifications*](settings.md#notifications):
they then only wait in the list. If you turn "do not disturb" off in Windows while Suave runs, Windows shows its own banners
again.

## All desktops at once

![All desktops side by side, each with its windows, shown here as plain boxes, and a button for a new desktop](images/desktops.webp)

Press <kbd>Win</kbd>+<kbd>Tab</kbd> or, if the desktop dots are on, right or middle click them. In daily use the boxes hold live pictures of your windows;
the picture above has stand-ins.

- Click a desktop or a window to go there.
- Pull a window onto another desktop.
- The cross, a middle click or <kbd>Del</kbd> closes a window. The cross on a desktop removes the desktop; its windows move to
  another one.
- *New desktop* adds one.
- Arrows or the wheel choose a desktop, <kbd>Tab</kbd> a window on it, <kbd>Enter</kbd> goes there.
- Start typing to search. <kbd>Esc</kbd>, or a click beside the desktops, goes back.

This needs Windows 11 24H2 or later. On an older one Windows shows its own view instead.

## Switching windows

Hold <kbd>Alt</kbd> and press <kbd>Tab</kbd>. The windows of this desktop stand in a row, the one used last first, with the title
of the chosen one below.

- <kbd>Tab</kbd> steps on, <kbd>Shift</kbd>+<kbd>Tab</kbd> back, as do the right and left arrows.
- Keep <kbd>Alt</kbd> down and turn the wheel anywhere. Scroll down for the next window or up for the previous one. At either end the list wraps around.
  The first step is immediate. A fast spin advances at most one window every 120 ms. Extra steps are discarded.
- <kbd>Del</kbd> or <kbd>W</kbd> closes the chosen window.
- <kbd>Esc</kbd> changes nothing.
- Let go of <kbd>Alt</kbd>, or click an icon, to switch.

A quick press changes to the window before without showing anything.

## The session screen

![Lock, sleep, sign out, hibernate, restart and shut down, with a line saying that two programs may have unsaved work](images/session.webp)

The power button of quick settings opens it: lock, sleep, sign out, hibernate (where the computer can), restart, shut down. It
opens on *Lock*. Arrows choose, <kbd>Enter</kbd> does. Everything but lock asks for a second press.

The line below names programs that mark unsaved work in their title or ask Windows to wait. It can miss some: save before you
leave.

## The colour picker

![A loupe on the wallpaper, with the colour under it written as a hex value](images/picker.webp)

Click the dropper in quick settings. A loupe follows the pointer on every screen. A click copies the colour of the pixel as
`#RRGGBB` and says so. <kbd>Esc</kbd> or another button leaves. It ends by itself after a minute without use.

## Music in the bar

![The eight looks of the music](images/music.webp)

While something plays, it moves beside the clock as bars, the low notes near the clock. You can have it as silk that flows
out from the clock, an aurora, beads, a tide that stands in the bar, dots, blocks, or a liquid along the edge of the frame instead, or not at all, and choose its colour,
size and liveliness: [settings, *Bar*](settings.md#bar). A new song says its name
in the pill for a moment.

Suave listens to what the computer plays only while a song plays and something of it can be seen. What comes out of the listening
is the height of 28 bars; no sound is kept.

## The windows of other programs

Windows can suit Suave: with three **beads** in the place of their buttons, title bars of **glass**, other corners and a line in your colour.
Turn them on in [settings, *App windows*](settings.md#app-windows).

The beads are closed while nobody is near. When the pointer comes they open and say what they do: the left one minimises, the middle one
maximises, and the lit one closes. The title bar around them works as always: pull it, or press it twice.

## Films and games

When a window fills the screen, Suave steps out of the way. No banner is shown then; what arrives waits in the list. The keys
with the Windows key and <kbd>Alt</kbd>+<kbd>Tab</kbd> still work over it, <kbd>Alt</kbd>+<kbd>Space</kbd> does not. The volume keys
work too, but no level is shown. See [keys](troubleshooting.md#a-key-does-nothing) for what a full-screen game keeps.

[Index](README.md) · Previous: [Install](install.md) · Next: [Settings](settings.md)
