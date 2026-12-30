# Troubleshooting

[Index](README.md) · Previous: [Shortcuts](shortcuts.md) · Next: [Performance](performance.md)

- [The taskbar of Windows came back](#the-taskbar-of-windows-came-back)
- [The taskbar did not come back](#the-taskbar-did-not-come-back)
- [The bar is gone](#the-bar-is-gone)
- [The dock does not show](#the-dock-does-not-show)
- [A key does nothing](#a-key-does-nothing)
- [Notifications are missing](#notifications-are-missing)
- [There are no music bars](#there-are-no-music-bars)
- [The colours are wrong](#the-colours-are-wrong)
- [The wallpaper is black](#the-wallpaper-is-black)
- [The night light does nothing](#the-night-light-does-nothing)
- [An app is missing in search](#an-app-is-missing-in-search)
- [An icon of the notification area is missing or does nothing](#an-icon-of-the-notification-area-is-missing-or-does-nothing)
- [Windows blocks Suave](#windows-blocks-suave)
- [The processor is busy](#the-processor-is-busy)
- [A report](#a-report)

## The taskbar of Windows came back

**After signing in, without a message.** Suave did not start. In safe mode Windows never starts it. Otherwise open the Task
Scheduler and look for the task `Suave`, or run the [install line](install.md#the-install-line) again and choose to repair it.

**While Suave runs.** Explorer may have started again or a screen been plugged in; Suave hides the taskbar again by itself within a
few seconds.

## The taskbar did not come back

With no taskbar you can still press <kbd>Win</kbd>+<kbd>R</kbd>, type `powershell` and press <kbd>Enter</kbd>, and
<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Esc</kbd> still opens the Task Manager.

Try in this order.

1. Remove Suave, if it is still there. As long as it is installed the taskbar stays away, on purpose.
   This line does it, which puts everything back from what it wrote down:

   ```powershell
   irm https://raw.githubusercontent.com/derekxia1988/Suave/main/uninstall.ps1 | iex
   ```

2. Sign out and in again, and run that line once more.

By hand, without Suave:

1. Give `suave.exe` in `%LOCALAPPDATA%\Programs\Suave` another name, and then end both `Suave` processes in the Task Manager. Under its
   own name each of the two would start the other again.
2. In the Task Manager, restart *Windows Explorer*. A new Explorer shows its taskbar.
3. In the settings of Windows, *Personalization*, *Taskbar*, *Taskbar behaviors*, turn off *Automatically hide the taskbar*, if
   you did not have it on before. Suave turns it on to get the room.
4. In *System*, *Notifications*, turn off *Do not disturb* if it is on and you did not choose it. That is how Suave keeps the
   banners of Windows away.
5. Delete your task `Suave` in the Task Scheduler (or the value `Suave` under the `Run` key of the registry), or it starts again
   at the next sign-in. On a computer with several users a task of that name may be another one's: leave that. The program is in
   `%LOCALAPPDATA%\Programs\Suave`; you may delete that folder.

After a power cut or a crash of the whole computer, the taskbar may still be set to hide by itself. Step 3 turns that off.

## The bar is gone

- **A window fills the screen**, such as a film or a game. Suave steps out of the way and comes back when it leaves.
- **Suave has ended.** It is started again at once, whatever has ended it. If nothing is there, start it:

  ```powershell
  & "$env:LOCALAPPDATA\Programs\Suave\suave.exe"
  ```

- **It is there but stuck.** Start it anew: `& "$env:LOCALAPPDATA\Programs\Suave\suave.exe" --restart`, or end the larger of the two `Suave`
  processes in the Task Manager.
- **It says that it has fallen several times.** After three falls within ten minutes it leaves out glass, tiles, the beads and the other
  screens, until it starts anew. Your settings are kept. To leave one of
  these off for good, turn it on and off again meanwhile. After six falls it asks whether to remove Suave, and goes on trying unless you say
  yes. Please [report it](#a-report).
- **It should end.** While it is installed it stays. [Remove it](install.md#remove) with `--keep`, and your settings wait for you.

## The dock does not show

As made, it shows while no window covers its place, and when you touch the lower edge of the screen. It is empty, and not there,
while nothing is pinned and nothing is open. [Settings, *Dock*](settings.md#dock) has *Always*.

## A key does nothing

- **<kbd>Alt</kbd>+<kbd>Space</kbd>**: another program may have it. Then it is <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Space</kbd>.
  While a window fills the screen it opens nothing; installed, <kbd>Win</kbd> alone still does.
- **Suave only runs beside the taskbar** (not installed): that one key is all it has.
- **A program with administrator rights is in front**: Windows does not let Suave see the Windows key, <kbd>Alt</kbd>+<kbd>Tab</kbd>
  or the volume keys then, and they do what they do in plain Windows. Click the mark in the bar instead, or go to another window.
- **A full-screen game is in front**: only <kbd>Win</kbd> alone and <kbd>Alt</kbd>+<kbd>Tab</kbd> are Suave's; the rest go to the
  game. Windows says what counts as one, and a game in a borderless window may not.
- **The volume keys or <kbd>Win</kbd>+<kbd>Tab</kbd> behave as in Windows**: see
  [which keys Suave takes](shortcuts.md#keys-of-windows-that-suave-takes).

## A window has no buttons

With *Beads* in [settings, *App windows*](settings.md#app-windows), Suave asks windows to go without their own buttons and stands its beads
there. If a window has neither:

1. Press <kbd>Alt</kbd>+<kbd>F4</kbd> to close it. That always works. A new window of the same program has buttons.
2. Turn *Buttons* to *Windows* and back to *Beads*.
3. If Suave is not running any more, start it once and turn the beads off, or run the line that [removes](install.md#remove) it: both give
   every window what it had.

Please [tell us](https://github.com/VoxDroid/Suave/issues) which program it was.

## Notifications are missing

- **The list says Windows does not let Suave see them.** Suave does not ask for that access itself. Allow access to
  notifications in the privacy settings of Windows. Until then Windows shows its own banners as usual.
- **No banner, but it is in the list.** Look for "do not disturb" or a rule of Windows for being quiet, for your choice for that
  app in the notification settings of Windows, and for *Show them as they arrive* in Suave's settings. While a window fills the
  screen, Suave shows nothing.
- **It takes a moment.** Windows tells programs like Suave nothing when a notification comes, so Suave looks once a second.
- **Not in the list either.** The app may not have sent one to Windows: some programs draw their own.

## There are no music bars

- *While it plays* in [settings, *Bar*](settings.md#bar) may be *Off* or *Liquid*.
- The bars move while a player tells Windows that something is playing. A player or a web page that does not use the media
  controls of Windows is not noticed.
- Suave hears what goes to the default output. A player that has the sound device to itself may not be heard.
- A silent stretch of a song leaves them still.

## The colours are wrong

- Every colour comes from the one that covers most of your wallpaper. A grey wallpaper gives quiet colours.
- In [settings, *Look*](settings.md#look), choose your own colour, the strength, and dark or light. The round picture at the left of
  the colour line returns to the wallpaper's.
- *Back to how it was made*, on the *About* page, resets every setting.
- Glass turns solid while the transparency effects of Windows are off, while energy saver is on and in a remote session.
- The high-contrast themes of Windows are not followed.

## The wallpaper is black

In some versions of Windows, Explorer slowly runs out of room for drawing, and then it can paint neither the wallpaper nor its menus. Suave takes care
of that by itself since 0.8.0. If you see it all the same: open the Task Manager with <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Esc</kbd>, choose
*Windows Explorer* and *Restart task*. Folder windows close by that, and copying stops. Signing out and in again does the same.

## The night light does nothing

- A screen that shows HDR is left as it is. Turn HDR off for that screen in the settings of Windows, *System*, *Display*.
- Some graphics drivers, and most remote sessions, do not let a program change the colours of a screen. Then the tile opens the night light of
  Windows instead.
- If the screen is too warm, look whether the night light of Windows is on as well: the two add up.

## An app is missing in search

- The list holds what Windows lists as installed apps, without uninstallers, manuals and web links.
- A portable program that was never installed is not among them. You can still find it as a file, if it lies in a place Windows
  indexes, and pin it from the dock while it runs.
- Files are found from the index of Windows, from two letters on. A folder that Windows does not index is not searched; see
  *Searching Windows* in its settings. The inside of Windows, the program folders and `AppData` are left out.
- *Find files* may be off in [settings, *Search*](settings.md#search).

## An icon of the notification area is missing or does nothing

- Only the installed Suave (or one started with `--whole`) has these icons.
- Those you set to be always visible in Windows (*Personalization*, *Taskbar*, *Other system tray icons*) stand in the bar. The
  others, and any that find no room, are behind the small arrow.
- A program that started before Suave and never said how it wants to hear of clicks does not answer. Suave names it; start that
  program again.

## Windows blocks Suave

Suave is not signed. Smart App Control, a rule of an organisation or a virus scanner may block it, and the install script says
which. See [install](install.md#smart-app-control-and-smartscreen).

## The processor is busy

First look at which process is busy in the Task Manager. A thread of the graphics driver inside `Suave` counts for Suave.

Then see whether it is one of these:

- music plays: set *While it plays* to *Off* and compare;
- the rings, seconds in the clock or a running timer are on;
- the home panel is open while a song plays.

[Performance](performance.md) says what to expect. If it stays high while nothing happens, please report it.

## A report

Open an [issue](https://github.com/VoxDroid/Suave/issues) and put in:

- the version of Suave (settings, *About*) and how you run it: installed, beside the taskbar or `--whole`;
- the version of Windows (<kbd>Win</kbd>+<kbd>R</kbd>, `winver`);
- the graphics card, and the screens with their size, scaling and refresh rate;
- what you did, what you expected and what happened, and whether it happens again;
- if Suave has ended by itself: `falls.txt` in `%LOCALAPPDATA%\Suave`. It says when that was and what is known of why, and nothing else;
- `suave.toml`, if a setting may play a part. Read it first: an address of your own search engine may hold something private.

Do not attach `todo.txt`, and look at screenshots before you post them. A security problem is reported in private; see
[SECURITY.md](../SECURITY.md).

[Index](README.md) · Previous: [Shortcuts](shortcuts.md) · Next: [Performance](performance.md)
