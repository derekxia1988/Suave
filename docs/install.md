# Install, update and remove

[Index](README.md) · Next: [Guide](guide.md)

## What is needed

- Windows 11. The install script refuses older Windows.
- A computer with an Intel or AMD processor (x64). There is no build for ARM.
- PowerShell, and a way to reach github.com.
- No administrator rights.

Two things need Windows 11 24H2 or later: gliding between desktops and [all desktops at once](guide.md#all-desktops-at-once). On
an older Windows 11, Windows does both its own way.

With several screens each gets its own bar and dock, also one that is plugged in later. A second screen takes about 25 MB more memory, of
which 3 to 6 MB are in use while nothing moves. While Suave updates itself, only the main screen keeps its bar in sight; on the others it is
gone for a moment, and windows there move.

## Install a local build

From the [project folder](building.md), run these two lines to install this fork before its first release or to try your own changes.

```powershell
cargo build --locked --release --bin suave
.\target\release\suave.exe --install
```

This uses the same [installation steps](#what---install-does) as the script. It replaces an existing copy and keeps your settings.
The *About* page of each build checks the repository it came from. To switch from the original, use the command above or the
install line below once this fork has a published release. If both versions have the same number, choose **U** to reinstall.

The same executable can also [run without installing](#try-it-without-installing). Start it on its own for a preview or with
`--whole` to take over the taskbar for just this session.

## The install line

Open PowerShell and paste this. It asks before it changes anything.

```powershell
irm https://raw.githubusercontent.com/derekxia1988/Suave/main/install.ps1 | iex
```

It fetches a script and runs it. To read it first, open [install.ps1](../install.ps1).

### What the script does

1. It checks that PowerShell may run it, that Windows is 11 and that the processor is x64. If not, it says why and changes
   nothing.
2. It asks github.com which release is the newest.
3. It shows what it will do and asks you.
4. It fetches `suave.exe` and `suave.exe.sha256` of that release into a new folder under your temporary files. It compares the
   SHA-256 and the version of the program with what was asked for. A file that does not match is thrown away.
5. It starts `suave.exe --install`.
6. It deletes the temporary folder again.

### What `--install` does

1. Copies the program to `%LOCALAPPDATA%\Programs\Suave\suave.exe`.
2. Ends any copy of Suave that is running.
3. Makes a task named `Suave` in the Task Scheduler, which starts it when you sign in, with your own rights and no more. Only
   where tasks are forbidden, it puts a value named `Suave` under
   `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` instead.
4. Starts it.

If the new program does not start, everything is put back as it was, the older version of Suave included.

### What the running Suave changes

| What | How |
|---|---|
| The taskbar of Windows | How it was is written to `%LOCALAPPDATA%\Suave\taskbar` first. Then it is set to hide by itself, hidden and made transparent, on every screen |
| Banners of Windows | Turned off, only if Windows lets Suave read your notifications. This is one value in your part of the registry (`...\Notifications\Settings`, `NOC_GLOBAL_SETTING_TOASTS_ENABLED`); what was there before is kept in the file `banners` and in a second value ending in `.Suave` |
| Windows of other programs | Only what you turn on in [settings, *App windows*](settings.md#app-windows): their buttons, title bars, corners and the line around them. Each window that is changed carries a mark that says how it was, and gets all of it back when Suave ends or is removed |
| Bar of snap layouts | Turned off while the bar of Suave stands at the top, or while windows tile. One value in your part of the registry (`...\Explorer\Advanced`, `EnableSnapBar`), put back when Suave ends or is removed, but not when you sign out: Explorer looks at it when it starts, so what you see changes with the next sign-in |
| Tabs of browsers in the Alt+Tab of Windows | Turned off, for Alt+Tab is Suave's while it runs, and in some versions of Windows each of those tabs takes something from Explorer that it never gives back, until the wallpaper turns black. One value in your part of the registry (`...\\Explorer\\Advanced`, `MultiTaskingAltTabFilter`), put back when Suave ends or is removed. If you turn it on again in the settings of Windows (*System*, *Multitasking*), it stays on |
| Keys | It answers the [keys listed here](shortcuts.md#keys-of-windows-that-suave-takes) while it runs |
| The notification area | It receives the icons and hands each on to Explorer |
| Room on the screen | It asks Explorer for the strip at the top, as any program may |
| Pins | The first time, the pins of your taskbar are copied into Suave's own list. Those of Windows stay as they are |

A second, small copy of the program, the guard, watches the first one, and the first one watches the guard: whichever ends is started
again after a crash. Click **×** at the end of the bar to quit both until you start Suave or sign in again.
`--quit` only ends a copy you are trying out. No file of Windows is changed or deleted, and nothing is
loaded into other programs.

Suave does not appear in the list of installed apps in the settings of Windows. Remove it with the lines [below](#remove).

### The questions

One key answers each one; Enter is not needed after it.

| When | Keys |
|---|---|
| Suave is not installed | `I` install, `C` cancel. Enter means install |
| It is installed | `U` update or repair, `R` remove, `C` cancel. Enter updates when there is something newer, and changes nothing when you have the newest |
| You chose remove | `Y` keep your settings and to-do list, `N` delete them. Enter keeps them |

Escape cancels, and at the last question it keeps your settings.

### Without questions

Set `SUAVE_DO` before the line, for a script of your own.

```powershell
$env:SUAVE_DO = 'install'
irm https://raw.githubusercontent.com/derekxia1988/Suave/main/install.ps1 | iex
```

| Value | What it does |
|---|---|
| `install` | Installs; fetches the newest again if Suave is there already, but never replaces a newer one with an older one |
| `update` | Updates only when a newer release is out |
| `remove` | Removes Suave and keeps your settings and to-do list |

The variable stays set in that PowerShell window. Clear it with `Remove-Item Env:SUAVE_DO`.

## Try it without installing

Download `suave.exe` from the [releases](https://github.com/derekxia1988/Suave/releases) and start it. Windows warns you about a
program it does not know: choose *More info*, then *Run anyway*.

It then runs beside the taskbar of Windows:

- the bar, the dock and the panels are there, and the bar keeps its strip at the top;
- <kbd>Alt</kbd>+<kbd>Space</kbd> opens the search by default. You can [choose other shortcuts](shortcuts.md#change-shortcuts).
- the taskbar, the Start menu, the banners and the notification area stay with Windows;
- it does not start by itself, and there is no guard.

It writes its settings to `%LOCALAPPDATA%\Suave`, like the installed one. To end it, with the folder you saved it in:

```powershell
& "$HOME\Downloads\suave.exe" --quit
```

If you have not installed Suave and are done trying, end it, delete the file, and delete the folder `%LOCALAPPDATA%\Suave`.

To see the whole thing for one run, start it with `--whole`. It takes the place of the taskbar, with the guard, for as long as it
runs. `--quit` gives the taskbar back.

```powershell
& "$HOME\Downloads\suave.exe" --whole
```

Only one copy runs at a time. If Suave is installed and running, starting another file just opens the search of the running one.

## Update

Three ways, and your settings stay.

1. **The install line** again. It says which version you have, which one is out and what is new.
2. **In Suave**: settings, *About*, *Look for a new version*, then *Update*. A copy that is not installed offers the releases
   page instead.
3. **On the console**:

   ```powershell
   & "$env:LOCALAPPDATA\Programs\Suave\suave.exe" --update
   ```

If way 2 says **"Windows did not start the new one"** (versions up to 0.3.5, with *error 6* since 0.3.3): that was a mistake of Suave,
which had kept something of the window you installed it from. Use the install line, or restart the computer and try way 2 again.

Ways 2 and 3 fetch over https from GitHub only, compare the SHA-256 and the version, and never go to an older version.

After an update a short note says which version runs now and what changed first; click it for the page of that release. Should an
update from *About* fail after the old copy was already ended, the old one comes back and says why.

When you run `suave.exe` with `--update`, `--install` or `--uninstall` yourself, PowerShell gives the prompt back at once and the
lines of Suave follow. Wait for the last one, and do not close the window before it: that would end the work half done.

Suave can also look once a day. That is off unless you turn it on, in *About*. It only tells you; it installs nothing by itself.

## Go back to an older version

The updater never does this. By hand:

1. Keep a copy of `%LOCALAPPDATA%\Suave\suave.toml`. An older version skips the lines it does not know, and when it next saves,
   they are gone.
2. Download `suave.exe` and `suave.exe.sha256` of the older release from the
   [releases](https://github.com/derekxia1988/Suave/releases).
3. [Check the file](#check-the-file-by-hand).
4. Run it with `--install`, from the folder you saved it in:

   ```powershell
   .\suave.exe --install
   ```

## Remove

Removing Suave gives the taskbar and the Start menu of Windows back. This line removes it and keeps your settings and to-do
list:

```powershell
irm https://raw.githubusercontent.com/derekxia1988/Suave/main/uninstall.ps1 | iex
```

Or run the install line, press `R`, and answer whether to keep them.

Without a script, which also works with no network:

```powershell
& "$env:LOCALAPPDATA\Programs\Suave\suave.exe" --uninstall --keep   # keeps settings and to-do list
& "$env:LOCALAPPDATA\Programs\Suave\suave.exe" --uninstall          # deletes them too
```

Removing ends Suave and its guard, restores the taskbar, the banners and the bar of snap layouts, takes away the task (or the `Run` value) and deletes the
program. If somebody deleted the program by hand, the uninstall line fetches a fresh copy and uses that to put things back.

### What is left behind

- With `--keep`: the folder `%LOCALAPPDATA%\Suave`, with your settings, saved look, pins and to-do list.
- What you changed in Windows from Suave's panels stays changed: dark or light, wallpaper, volume, brightness, Wi-Fi,
  Bluetooth, desktops. These are settings of Windows.
- After an update from inside Suave, a folder named `suave-update-...` with the downloaded program can remain among your
  temporary files. You may delete it.
- After removing without a script, a file named `suave-removed-....tmp` can remain there too. You may delete it.
- If you set `SUAVE_HOME`, that folder is never deleted.

## Smart App Control and SmartScreen

Suave is not signed yet.

- **SmartScreen** warns about a downloaded file that it does not know. *More info*, then *Run anyway*.
- **Smart App Control**, where it is turned on, blocks programs without a known signature. The install script says so and changes
  nothing. Whether to turn it off is your decision; it is a protection of your computer. Read what Windows says about turning it
  on again before you do. See *Windows Security*, *App & browser control*.

## Computers that somebody else manages

- Where PowerShell only runs approved scripts, the script says so and changes nothing.
- Where a rule blocks unknown programs, or a virus scanner does, the script says which of the two it was.
- Where tasks are forbidden, the `Run` value is used, and Windows then starts Suave some seconds later at sign-in.
- Install from a PowerShell window of the person who is signed in. One that was opened with another account's password is
  refused.

If your computer belongs to an organisation, ask before you install.

## Check the file by hand

Each release has `suave.exe.sha256` beside the program. In the folder with both files:

```powershell
(Get-FileHash .\suave.exe -Algorithm SHA256).Hash
Get-Content .\suave.exe.sha256
```

The two must be the same; upper and lower case do not matter. Where PowerShell does not find `Get-FileHash`, use
`certutil -hashfile suave.exe SHA256`.

This shows that the file arrived whole. It does not show who built it: the checksum lies beside the file, and there is no
signature.

[Index](README.md) · Next: [Guide](guide.md)
