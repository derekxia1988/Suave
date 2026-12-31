# Privacy

Suave has no account, no analytics, no advertising and no server of its own.
By itself it sends nothing anywhere.

## What goes over the network

| When | To whom | What they see |
| --- | --- | --- |
| You press *Look for a new version*, run `suave.exe --update`, or have turned on *once a day* (it is off) | GitHub | Your internet address and the version of Suave, as with any download |
| You paste the install line | GitHub | The same |
| You have added a calendar by its address | The server of that address, by https, at most once an hour while you are there | Your internet address, the address itself, and that you use Suave and which version (also any server it sends on to). Your own events are never sent |
| You have put the weather into the bar and chosen a town (it is off) | open-meteo.com, by https, every half hour while you are there and the bar can be seen | Your internet address, where the town is to a tenth of a degree (some ten kilometres), and that you use Suave and which version. Some 350 towns are known inside Suave, and the name of one of them is not sent |
| You look up a town that is not among those, by pressing *Look up* or <kbd>Enter</kbd> | geocoding-api.open-meteo.com, by https, up to three times for one press | Your internet address, the words you typed, and that you use Suave and which version. Nothing goes out while you type |
| You choose to search the web, or open an address | Your browser opens it | What your browser shows them. Suave itself asks nobody while you type |

That is all. The network page in quick settings talks to Windows, not to the
internet.

## What stays on your computer

Suave keeps a few small files in `%LOCALAPPDATA%\Suave`, among them:

- `suave.toml` holds your settings, `keys.toml` your choice of shortcuts and `look.toml` a look you have saved
- `dock.txt`: the apps you have pinned
- `todo.txt`: your to-do list, as plain text
- `agenda.txt`: your events, as plain text
- `calendars.txt`: the calendars you have added. An address can be a secret, for
  whoever has it can read that calendar, so Suave never shows it whole; beside it
  lies a copy of what each of them said last
- `night.txt`: whether the night light is on, how warm it is, and how your screens were before
- `version`: which version ran here last, so that what is new is said once after an update
- `falls.txt`: when Suave has ended unexpectedly, and what is known of why. Written
  so that a fault can be found; you may add it to a report yourself
- small links to things you have dragged into the dock
- notes about how your taskbar and notifications were before, so that they can
  be put back

Removing Suave without `--keep` deletes them.

## What Suave can see, and what for

A shell stands between you and Windows, so it can see a lot. None of the
following is written to a file or sent anywhere, except where it says so.

- **Keys.** To answer the Windows key and its other shortcuts, Suave hears the
  keyboard before other programs do. It looks for its own shortcuts and passes
  everything else on.
- **Mouse wheel.** While you choose a window with Alt+Tab, Suave takes vertical
  wheel turns anywhere on the screen. It passes other mouse input on.
- **The place of bar and dock.** While a new version takes over, it shows a copy of
  that part of the screen for a few seconds and forgets it.
- **Sound.** While music plays and the bars are shown, Suave listens to what your
  computer plays, not to the microphone, turns it into the height of a few bars
  and forgets it.
- **Windows.** Titles, icons and small live pictures of your windows, for the
  dock, the switcher and the overview.
- **Notifications.** Only if you allow it in Windows. They are shown and listed.
- **What you copied.** Only when you open the clipboard history in the search: the list Windows keeps is asked for, shown, and
  forgotten when the search closes.
- **Files.** The search asks the index Windows keeps anyway. The menu of the
  dock shows the files an app has opened lately, as the taskbar does.
- **Who uses the microphone or the camera.** Windows keeps that list for its own
  privacy settings. Suave reads it to show a dot and the name of the program, and
  never listens or looks itself.
- **What keeps the computer busy.** While the page *Resources* is open: which programs
  run, how much of the processor and the memory each takes, and how much goes through
  the network and the drives, not what. It is forgotten when the page closes.
- **The clipboard.** Read when you paste into a field of Suave, written when you
  copy, choose a result or pick a colour.
- **The screen.** The colour picker reads the few pixels around the pointer while
  you use it.

You can check all of this: the program is what is in [src/](src/), and releases
are built from it by [GitHub Actions](.github/workflows/release.yml).
