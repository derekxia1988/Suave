# Shortcuts

[Index](README.md) · Previous: [Settings](settings.md) · Next: [Troubleshooting](troubleshooting.md)

Press <kbd>Win</kbd>+<kbd>/</kbd> for this list on screen, with the shortcuts of Windows on a second half. Type to find one. It is
also behind the keyboard button of quick settings. On keyboards where `/` is not a key of its own, use the keys that type it
(German: <kbd>Win</kbd>+<kbd>Shift</kbd>+<kbd>7</kbd>) or the `/` of the number pad.

![The sheet of all shortcuts](images/keys.webp)

On screen, the lines of *Panels* and *Dock and desktops* that open something light up under the pointer, and a click does what they
say.

While Suave only runs beside the taskbar, its one default key is <kbd>Alt</kbd>+<kbd>Space</kbd>. The Windows key, volume and switching
keys below are Suave's once it is installed, or started with `--whole`.

## Change shortcuts

1. In the shortcuts list click **Edit keys.toml** or press <kbd>F4</kbd>. Suave opens the file in Notepad and starts it with
   [commented examples](../keys.toml) if it is missing.
2. Remove the `#` before a line and choose the keys. Save the file.
3. Open the list again and click **Reload** or press <kbd>F5</kbd>. You can always reach the list with the keyboard button in quick settings.

```toml
search = "Ctrl+Alt+Space"
quick = "Ctrl+Shift+A"
shortcuts = "Ctrl+Alt+K"
menu = "off"
```

Each entry replaces the shortcut in the tables below. Use `"off"` to release it or remove the line to restore its defaults.
`search` replaces Alt+Space, its fallback and Win+S/Q. Win alone still opens search while Suave is the shell.

| Names in the file | When they work |
|---|---|
| `search`, `quick`, `notifications`, `menu`, `shortcuts`, `overview` | Also beside the taskbar with Ctrl or Alt |
| `tiling` | Installed or running with `--whole` |
| `float`, `fill`, `close` | While windows tile |

Use Ctrl, Alt or Win, optionally with Shift, and one letter A–Z, number 0–9, Space or F1–F11. Shortcuts with Win only work
when Suave is the shell. Win+L, Win+Space, the dock numbers and Alt+F4 keep their usual use. Choose keys you can spare in other apps.

Suave reads `%LOCALAPPDATA%\Suave\keys.toml` at startup and on **Reload**. With `SUAVE_HOME` set it reads `keys.toml` there.
If a line is wrong, two actions share a key or Windows refuses a registration, the list shows the problem and the previous keys stay.

## Panels

| Keys | What they do |
|---|---|
| <kbd>Win</kbd> or <kbd>Alt</kbd>+<kbd>Space</kbd> | Search |
| <kbd>Win</kbd>+<kbd>S</kbd> or <kbd>Win</kbd>+<kbd>Q</kbd> | Search too |
| <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Space</kbd> | Search, if <kbd>Alt</kbd>+<kbd>Space</kbd> is taken by another program |
| <kbd>Win</kbd>+<kbd>A</kbd> | Quick settings |
| <kbd>Win</kbd>+<kbd>N</kbd> | Notifications |
| <kbd>Win</kbd>+<kbd>X</kbd> | The menu of the mark: Task Manager, Settings, Terminal, Run, Power and more |
| <kbd>Win</kbd>+<kbd>/</kbd> | This list |
| <kbd>Esc</kbd> | Close what is open; in the search and this list, first empty the field |

## In quick settings and the settings

| Keys | What they do |
|---|---|
| <kbd>Tab</kbd>, <kbd>Shift</kbd>+<kbd>Tab</kbd>, arrows | Go from one thing to the next |
| <kbd>Enter</kbd> or <kbd>Space</kbd> | What a click does |
| <kbd>←</kbd> <kbd>→</kbd> on a slider | Move it |
| <kbd>Page Up</kbd>, <kbd>Page Down</kbd>, <kbd>Home</kbd>, <kbd>End</kbd> | Scroll, or go to the first or the last thing |
| <kbd>Backspace</kbd> | Back to the first page |

## Dock and desktops

| Keys | What they do |
|---|---|
| <kbd>Win</kbd>+<kbd>1</kbd> to <kbd>9</kbd> | Open, show or hide a dock app |
| <kbd>Win</kbd>+<kbd>Ctrl</kbd>+<kbd>←</kbd> <kbd>→</kbd> | The desktop beside this one |
| <kbd>Win</kbd>+<kbd>Tab</kbd> | All desktops at once |
| <kbd>Win</kbd>+<kbd>D</kbd> | Show the desktop, and bring the windows back |

## Windows as tiles

<kbd>Win</kbd>+<kbd>T</kbd> lets windows tile, or stand as they like again. While they do, these are about the window in front:

| Keys | What they do |
|---|---|
| <kbd>Win</kbd>+arrow | Go to the window on that side, also on the next screen |
| <kbd>Win</kbd>+<kbd>Shift</kbd>+arrow | Change places with it, or go on to the next screen |
| <kbd>Win</kbd>+<kbd>Alt</kbd>+arrow | Make it larger or smaller, as long as you hold it |
| <kbd>Win</kbd>+<kbd>F</kbd> | Let it float, or give it a tile again |
| <kbd>Win</kbd>+<kbd>M</kbd> | Fill the screen, or go back to its tile. It goes back by itself when you go to another window |
| <kbd>Win</kbd>+<kbd>W</kbd> | Close it |

![Three ways to tile: Spiral halves the window in front, Main has one large window, Ribbon lines them up side by side](images/layouts.webp)

How they share the screen is chosen in the settings, under *App windows*: [Spiral, Main or Ribbon](settings.md). On the ribbon the arrows also go to
windows that wait beside the screen, and bring them in.

## In all desktops

| Keys | What they do |
|---|---|
| Arrows | Choose a desktop |
| Wheel | Choose a desktop too |
| <kbd>1</kbd> to <kbd>9</kbd> | Go to that desktop |
| <kbd>Tab</kbd> or <kbd>Shift</kbd>+<kbd>Tab</kbd> | Choose a window on it |
| <kbd>Enter</kbd> or a click | Go there |
| <kbd>Del</kbd> or a middle click | Close that window |
| Letters | Search |
| <kbd>Esc</kbd>, or a right click beside the desktops | Go back |

## Switching windows

| Keys | What they do |
|---|---|
| <kbd>Alt</kbd>+<kbd>Tab</kbd> | Choose the next window, with a live picture of it |
| <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>Tab</kbd> | Choose the one before |
| <kbd>Alt</kbd>+<kbd>`</kbd>, the key above <kbd>Tab</kbd> | The next window of the same app, with <kbd>Shift</kbd> the one before |

While choosing a window:

| Keys | What they do |
|---|---|
| <kbd>←</kbd> <kbd>→</kbd> | Step along |
| Mouse wheel anywhere | Down for next, up for previous. Wrap around at either end |
| <kbd>Del</kbd> or <kbd>W</kbd> | Close that window |
| <kbd>Q</kbd> | Close all windows of the app |
| <kbd>M</kbd> | Minimise that window into the dock |
| <kbd>Esc</kbd> | Change nothing |
| <kbd>Alt</kbd> | Let go to switch to it |

## Volume keys

| Keys | What they do |
|---|---|
| Volume up or down | Louder, quieter |
| Mute | Sound off and on |

## With the mouse

| Where | What it does |
|---|---|
| Wheel on the speaker | Volume |
| Wheel on the dots | Desktop |
| Wheel on a dock app | Its windows, one after the other |
| A corner of the screen | What it was given in the settings, *Desktops* |
| Wheel on the calendar | Month |
| Wheel on the brightness slider | Brightness |
| Right click on a dock app | Its menu |
| Right click on the dots | All desktops |
| Middle click on a dock app | New window |
| Click on the app in front, in the dock | Minimise |
| Drag in the dock | Move an app |
| Right click on a file of the Downloads stack | Open, show in folder, copy |
| Right click on Downloads or the Recycle Bin in the dock | Its menu |
| Right click on an app in search | Pin |

## In search

| Keys | What they do |
|---|---|
| Arrows | Choose an answer |
| <kbd>Tab</kbd> or <kbd>Shift</kbd>+<kbd>Tab</kbd> | Next, previous |
| <kbd>Enter</kbd> | Open it |
| <kbd>Space</kbd> | [Quick Look](guide.md#quick-look) at a file that the arrows chose; while you type it is a space |
| <kbd>Ctrl</kbd>+<kbd>←</kbd> <kbd>→</kbd> | A word at a time |
| <kbd>Shift</kbd>+<kbd>←</kbd> <kbd>→</kbd> | Mark text |
| <kbd>Ctrl</kbd>+<kbd>Backspace</kbd> | Delete a word |
| <kbd>Ctrl</kbd>+<kbd>A</kbd> | Mark everything |
| <kbd>Ctrl</kbd>+<kbd>C</kbd> | Copy |
| <kbd>Ctrl</kbd>+<kbd>X</kbd> | Cut |
| <kbd>Ctrl</kbd>+<kbd>V</kbd> | Paste |
| <kbd>Ctrl</kbd>+<kbd>H</kbd> | [Clipboard history](guide.md#what-you-copied), and back |
| <kbd>Del</kbd> | In the history: forget the chosen one |
| <kbd>Esc</kbd> | Empty the field; with nothing in it, close |

Every field has these keys for text: the search, the list of shortcuts, the calendar, the to-do list, and the fields of the
settings. <kbd>Ctrl</kbd>+<kbd>Insert</kbd>, <kbd>Shift</kbd>+<kbd>Insert</kbd> and <kbd>Shift</kbd>+<kbd>Delete</kbd> copy,
paste and cut as well.

## In the home panel

| Keys | What they do |
|---|---|
| <kbd>Tab</kbd> | Month, to do or timer |
| Letters | Type a task, in To do |

## In the session screen

| Keys | What they do |
|---|---|
| <kbd>←</kbd> <kbd>→</kbd> | Choose, then <kbd>Enter</kbd> |

## In the list of shortcuts

| Keys | What they do |
|---|---|
| Letters | Type to find a shortcut |
| <kbd>F4</kbd> or <kbd>F5</kbd> | Edit keys.toml or reload it |
| <kbd>Esc</kbd> | Empty the field; with nothing in it, close |
| <kbd>Tab</kbd> | Suave or Windows |
| <kbd>↑</kbd> <kbd>↓</kbd> | Scroll |
| <kbd>PgUp</kbd> <kbd>PgDn</kbd> | Scroll a page |

## Also

These are not on the sheet.

| Where | Keys |
|---|---|
| Month | <kbd>←</kbd> <kbd>→</kbd> turn the months, <kbd>Home</kbd> returns to this one |
| Timer | <kbd>Enter</kbd> or <kbd>Space</kbd> start and pause, <kbd>↑</kbd> <kbd>↓</kbd> a minute more or less, <kbd>←</kbd> <kbd>→</kbd> timer or stopwatch |
| Menu of a dock app | Arrows or <kbd>Tab</kbd> choose, <kbd>Enter</kbd> does it |
| Downloads stack | Arrows or <kbd>Tab</kbd> choose a file, <kbd>Space</kbd> Quick Look, <kbd>Enter</kbd> opens it, <kbd>Esc</kbd> closes it |

## Keys of Windows that Suave takes

While it is installed, or runs with `--whole`, Suave answers these in place of Windows:

| Keys | Note |
|---|---|
| <kbd>Win</kbd> alone | Pressed and released with nothing else |
| <kbd>Win</kbd>+<kbd>S</kbd>, <kbd>Q</kbd>, <kbd>A</kbd>, <kbd>N</kbd>, <kbd>/</kbd> | |
| <kbd>Win</kbd>+<kbd>1</kbd> to <kbd>9</kbd> | |
| <kbd>Win</kbd>+<kbd>Tab</kbd> | Only where Suave can show all desktops (Windows 11 24H2 or later) |
| <kbd>Win</kbd>+<kbd>Ctrl</kbd>+<kbd>←</kbd> <kbd>→</kbd> | Not when changing desktops is left to *Windows* in the settings |
| <kbd>Alt</kbd>+<kbd>Tab</kbd>, <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>Tab</kbd> | And the keys while choosing |
| <kbd>Alt</kbd> and the key above <kbd>Tab</kbd> | Only while the app in front has a second window here. Not on Japanese keyboards, where it switches the way of writing |
| <kbd>Win</kbd>+<kbd>D</kbd> | |
| Volume up, down, mute | |
| <kbd>Win</kbd>+<kbd>T</kbd> | Windows tile, or stand as they like again |
| <kbd>Win</kbd>+<kbd>←</kbd> <kbd>→</kbd> <kbd>↑</kbd> <kbd>↓</kbd>, also with <kbd>Shift</kbd> or <kbd>Alt</kbd> | Only while windows tile, and only while the one in front does. For any other window they snap as always |
| <kbd>Win</kbd>+<kbd>F</kbd>, <kbd>M</kbd>, <kbd>W</kbd> | Only while windows tile: let the one in front float, fill the screen, close |
| <kbd>Alt</kbd>+<kbd>Space</kbd> | As any program registers a key. It no longer opens the window menu |

While a full-screen game is in front, only <kbd>Win</kbd> alone and <kbd>Alt</kbd>+<kbd>Tab</kbd> are taken.
<kbd>Alt</kbd>+<kbd>Space</kbd> stays Suave's, but opens nothing while a window fills the screen.

## Keys that stay with Windows

Every other shortcut with the Windows key works as before: <kbd>Win</kbd>+<kbd>E</kbd>, <kbd>I</kbd>, <kbd>R</kbd>,
<kbd>L</kbd>, <kbd>V</kbd>, <kbd>X</kbd>, <kbd>.</kbd>, the arrows for snapping (while windows do not tile), <kbd>Win</kbd>+<kbd>Shift</kbd>+<kbd>S</kbd>,
<kbd>Win</kbd>+<kbd>Ctrl</kbd>+<kbd>D</kbd> and <kbd>F4</kbd> for desktops, and the rest. So do <kbd>Alt</kbd>+<kbd>F4</kbd>,
<kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Tab</kbd> and <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Esc</kbd>.

Some keys of Windows work on its taskbar, which is hidden, so they are of little use while Suave is installed:
<kbd>Win</kbd>+<kbd>B</kbd> and <kbd>Win</kbd>+<kbd>Shift</kbd>+<kbd>number</kbd>.

[Index](README.md) · Previous: [Settings](settings.md) · Next: [Troubleshooting](troubleshooting.md)
