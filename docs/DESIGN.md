# How Suave works

[Index](README.md). For using it, see the [guide](guide.md).

What the parts are, the rules that hold them together, and the reasons that cannot be read from the code.

## Rules

1. **Windows can always be had back.** The program may die on any line. Whatever it takes from Windows is written down first, and there is
   always somebody else who can return it: the installer, or Explorer itself. Nobody does so unasked: an installed Suave comes back instead.
2. **Nothing runs while nothing happens.** The thread that draws sleeps until something is reported. The few things that have to be asked for
   are asked seldom: the load of the processor only while its rings are on screen, networks only while their page is, and whether a
   notification has come by the time of the file Windows keeps them in, once a second while Suave shows the banners and less often
   otherwise.
3. **The thread that draws never waits** for Explorer, a disk or another program. Those questions go to threads of their own, which post what
   they find.
4. **The container leads, the contents follow.** Nothing is shown before there is something for it to stand on.
5. **No bounce.** Every movement is a critically damped spring: it can be turned around at any moment without a jump, and never overshoots.

## The parts

```
base/     boxes, colours, dates, search, sums, drops, a text field: no Windows in it, all of it tested
os/       one file for each thing asked of Windows: windows, apps, sound, network, tray, notifications, keys, taskbar, ...
gfx       the graphics card, text, and the picture that is shown          glass   what is behind a pane of glass
liquid    the one shape: where the edge runs, and how round it is         motion  springs
          (liquid/pieces: what floats by itself; shell/style: the shapes)
prefs     what can be chosen, and the file it is kept in                 settings what a choice does
view/     what the bar and each panel look like                           shell   what there is, and what a click does
whole     what is only needed when there is no other shell                desk    the desktops of Windows, and their stages
ear       what the computer plays, as 28 bars                             tour    shows everything, checks it, times every picture
setup     installing and removing                                         sys     the threads, and the one line back to the shell
relay     what stands in for bar and dock while a new version takes over
beads     the buttons of other programs' windows, on a thread of its own   os/dress what is changed on those windows, and giving it back
planner   the list, the timer and the stopwatch of the home panel         ending  the session screen
win       the windows of our own, and what Windows tells them              theme   every colour, from one hue
row       which apps stand in the dock, in which order                    sheet   the sheet of all shortcuts
newer     looking for a newer version, from the About page
```

## The shape

One outline runs around the screen, and everything Suave shows is inside it. A panel is a bulge in that line. Corners are not circles set on a
box: each has only as much radius as the line has room for, so a bulge that is a few pixels deep is already soft. Width, depth and contents of
a panel share one speed. The contents are laid out once and scaled with the panel, so nothing reflows on the way.

## Any side

Each of the four sides has a thickness and what swells out of it, said as how far along the side and how far out from it
(`base/side.rs`), so that the same swelling stands at any side. The bar, the dock and the volume are laid out in those two words
(`shell/places.rs`). What is inside a panel stays upright; only its place changes. Swellings of one side that run into each other are
drawn as one line, as far out as the farthest of them. Those of two neighbouring sides may cross for a moment on their way; the frame is
filled by winding, so that they stay one.

## Shapes

The frame is one closed line with the body outside it. What floats is further closed lines with the body inside them
(`liquid/pieces.rs`), walked the other way round, so that one fill, one shadow and one light on the edge serve all of it. A piece
is laid out like a side of the frame: the same swellings and waves come out of its inner face. A straight bar is the frame with no
sides and square corners; a straight dock is its side made thicker. Where the bar is three pieces nothing swells out of them: the
piece a panel belongs to grows into the panel, and the others make way when it would reach them.

The dock has a shape of its own (`shell/style.rs`). A floating dock can have a strength of its own, so it is filled by itself,
and throws as much shadow as there is of it; where it is seen through, the glass of Windows is put under the picture, which only
shows where the picture is not solid. A frame and a straight bar flow into each other. To and from a floating shape the bar goes
out at its edge and the new one comes in, the frame flowing away first or in last.

A dock that is chosen for the bar's side floats on the bar, for it has no edge of its own there. It has nowhere to slide in from
behind, so it leaves the face of the bar as it grows. It rides on that face while the bar comes in, goes out or sinks into the
frame, and it has gone before the bar changes sides. Whatever comes out of the bar where the dock stands sends it away. Hidden,
it is asked for at the face of the bar, and only by a pointer that stays there, for that is also the way to the bar.

A side that is chosen anew is not jumped to. What hangs on the bar goes back into it, the bar sinks into the frame, and only then
comes out on the other side, where the room for windows is asked for anew, so that they move once. The dock does the same.

## Two windows

A window can let every click through or none. So there are two of the same size: the face that shows and never feels, and the skin that feels
and never shows. The skin is cut to where something is drawn; everywhere else clicks reach the program below.

## Pictures

Everything is drawn anew for every picture, but not all of it is painted. What is drawn is first written down as a list, and set beside
the list of the picture before (`base/damage.rs`): only the boxes where the two differ are painted, clipped to, and handed to Windows as
the parts that changed. Three pictures take turns on the screen, so the one painted next also gets what changed in the two before it. A
box of the clip that nothing reaches is not clipped to at all, and a picture that would be the same is not handed over. A tour with
`SUAVE_EXACT` set, and its round `exact`, paint every picture once more as a whole and compare the two, pixel for pixel.

## Music

What stands beside the pill is not painted: it is made of visuals of DirectComposition, in a tree of their own above the picture. Each
look (`base/music.rs`) is a small still picture, painted once, and pieces cut out of it; while music plays only their cuts, their places
and how visible they are is said again, and a piece and its mirror image on the other side of the pill share one of each. A wave is
short stretches of a line, each slanted; a ribbon is trapezoids, rectangles seen at a slant. Handing over a picture of its own for every
beat was tried, and cost three times as much as all of the rest together: it wakes the graphics card. For pictures of the shell the same
pieces are laid on one another by the processor. Said to a tree of its own it costs about half of what it costs to say it to the
compositor that shows the picture, and no work of the graphics card here. The ear is the clock, sixty times a second, so that a beat
waits for no second one, and nothing is sent for what has not changed. A bar falls by the time that has passed and not by the sound that
has come in, or it would fall in uneven steps. The spectrum and the line of the song in the open panel are painted, but alone.

## Text

Letters are placed by the middle of their capitals and not by the line box, which is why a word and an icon side by side look level. Digits all
have the same width, small text uses the cut of the typeface that was drawn for small sizes, and cells have whole pixels.

## Desktops

Windows moves the whole picture when it changes desktops, and everything on it blinks. Suave puts a stage in front, lets Windows change behind
it, and moves live pictures of the windows itself. The wallpaper and the bar stand still. This uses calls that are not documented, as
Windows 11 24H2 and later have them; if a Windows does not answer to them as expected, Suave notices and leaves the change to Windows.

## What Windows says by itself

The battery, the keyboard layout and who listens are each asked for when Windows says that something has changed, and at no other
time. The battery comes with the messages about power. Who listens or looks is the list behind the privacy settings, in which
Windows writes when each program began and stopped; the registry signals an event when that list changes, and the thread that draws
waits for it together with its messages, so that no thread and no timer is added. The layout of the window in front is asked when
another window comes to the front, when the shell is told of another layout, and after the keyboard hook has seen Win+Space,
Alt+Shift or Ctrl+Shift go by.

The weather is the one thing besides calendars that is asked of the internet (`os/feeds.rs`), and only of one service. The larger towns are
known in `base/towns.rs`, so their names are never sent. Any other is asked for by name at the same service (`base/places.rs`), only when somebody
presses for it. Such a town is kept with where it is, so that it is looked up once.

Nobody says by itself how busy a graphics card or a drive is. That is asked of the performance counters of Windows, by a thread that
lives only while the page is open (`os/vitals.rs`); so do the batteries, each by its driver (`os/power.rs`).

Windows has no call for its night light, and does not follow everywhere what is written into the registry for it. So Suave has one of its own
(`os/night.rs`): the table by which the graphics card turns numbers into light, one for each screen. It costs nothing while it is on, and can be
read back to see that it was taken. How a screen was before is written down first, in `night.txt`, so that a table of a calibration comes
back as it was, also after a fall. Windows takes no table that keeps less than half of a colour, which is the limit to how warm it gets, and
leaves open what one does in HDR, so screens in HDR are left alone.

In some versions of Windows, Explorer keeps some five drawing objects of every browser tab that Windows lists in its Alt+Tab. That was
measured: 540 tabs took 2,600 of the 10,000 there are, and from the moment the list was turned off none were lost. So `os/tabs.rs` turns
it off while Suave runs.

For whatever else may fill it, `os/explorer.rs` looks every ten minutes how many of its drawing objects Explorer uses. With none left it
paints no wallpaper. Past half of them it is ended at a moment when nobody sees it, and Windows starts a new one: the screens are off or
locked, no folder is open, and nothing is being copied. Past nine tenths a banner asks.

The menu of the bar is one more bulge of the outline, out of the bar where it was asked for, with the lines of the dock's menu.

## All desktops at once

The overview is a stage of its own below the shell, there only while it is seen. Each desktop on it is a box of live pictures, of the
wallpaper and of every window, made small as one. A camera moves over them: it starts so close to the desktop that is shown that nothing
differs from the screen, and draws back. Going somewhere is the same way towards another box, behind which Windows changes the desktop.
Names, marks and crosses are drawn by the shell above the stage, and follow once the boxes are nearly there. Where everything goes, and
what is under the pointer, is worked out in `shell/overview/layout.rs`, which asks Windows for nothing.

## The dock

What comes out of an app in the dock is a bulge of the outline on top of the dock, one that goes on to the next icon with the pointer and
flows back when it has left. Where it is wider than the dock it reaches down to the edge of the screen. Resting on an app shows its windows,
a right click a menu. The pictures of the windows are live ones on a stage above the shell that lets every click through, there only while
they are seen. When what is where, and when resting on an icon does what, is in `shell/dock/layout.rs`, which asks Windows for nothing.

The pins are Suave's own list, `dock.txt` beside the settings, taken from Windows' the first time. A pin is an app id, or the path of a
program, a shortcut, a folder or a file. A pin that leads nowhere for now is left out of the dock and kept in the file. What Windows has
pinned to its taskbar is noted in `taskbar-pins.txt`; what appears there later joins the dock at its end, and unpinning there takes
nothing away here. The menu lists the files an app had open lately, asked the documented way. The tasks a program writes
into its list on the taskbar cannot be read back by any documented way, so they are not there. A window that flashes its button, which
nobody can see any more, is marked on its app until it has been looked at.

## Putting things into the dock

The window that feels is an OLE drop target (`os/drag.rs`). It reads what is dragged once, as it comes over, and then only asks the
shell what the pointer is over. Where that is along the dock is worked out in `base/drops.rs`, without Windows: between two pins a gap
opens and it would be pinned there; on the middle of an icon a document or a folder would be opened with that app. While the pointer is
on an icon the gap stays where it was, so that nothing moves under the hand. The answer to whoever drags is a link for pinning and a
copy for opening, never a move: nothing that is dropped on Suave is moved or deleted. Windows keeps programs of an administrator apart
from others, and may refuse drags from them.

A shortcut is pinned as the app it points to, when that is one of the list of apps, and otherwise as itself. An address from a browser
is kept as a shortcut of its own in `links` beside the settings. Which apps from the Store open which files is asked on a thread of its
own; a program takes what is handed to it, as when it is dropped on its file. Not one that would run it rather than show it, though:
command prompts, interpreters and script hosts, and the entries of the Start menu that give a program words of their own, such as
IDLE, are handed nothing.

While one of our own icons is in the hand the other button puts it back, and so does anything that comes up and would take the dock
from under it, so that no key unpins anything. So does Escape where the keyboard is ours, as in a pull out of the search; a pull in the
dock leaves the keyboard where it was.

`Pin to Suave's dock` in Explorer's menu is a verb of the old kind under the user's own classes (`os/verbs.rs`), written by
`--install`, checked when the installed copy starts, and taken away by `--uninstall` or its setting. It starts
`suave.exe --pin <path>`, which hands the path to the running copy through a file in `pin` beside the settings, a folder only this user
can write to, and a message that only says to look there. With no copy running it writes the list itself. Nothing is started because of
a path.

## Without the taskbar

- **Hiding it**: it is told to hide by itself, so that it needs no room, and is made invisible.
- **Icons**: programs send them to a window of the class `Shell_TrayWnd`. Suave has one in front of Explorer's, reads what comes by, and hands
  it on, so Explorer knows everything too and has it when Suave ends.
- **Room for the bar** is asked of Explorer as any program may. When the program dies, Explorer takes it back.
- **Notifications** are read only if Windows lets us. Banners of Windows are switched off only while Suave shows its own.
- **Room for the bar** is asked of Explorer as any program may, on whichever side it stands. When the program dies, Explorer takes it
  back.
- **Notifications** are read with the permission Windows asks for. Banners of Windows are switched off only while Suave shows its own.
- **Keys**: a hook decides about each stroke in well under a millisecond. Modifiers are never kept from Windows. The list of shortcuts
  (`base/shortcuts`) is held to the hook by tests: a new key without a line fails them, and so does a line the hook would not answer.
  During Alt+Tab the same thread listens for the mouse wheel. A full turn of one notch steps through the list like an arrow key.
- **The guard** is the same program with one argument. It loads nothing but what it needs to sleep. Suave and the guard watch each other:
  the guard waits for the end of the process, Suave for a mutex the guard holds. Neither has started the other directly, so ending one
  with its whole tree leaves the other. When somebody quits from the bar, Suave returns the taskbar and tells the guard to go too.

## The windows of other programs

- **Nothing is loaded into anybody.** Everything is asked of Windows from outside: a window without `WS_SYSMENU` has no buttons of its
  own, and the rest are attributes of the compositor (`os/dress.rs`).
- **A mark comes first.** Before a window is changed it gets a property that says which process has done it, what, and what Windows said was
  there before. So everything can be given back by whoever is left: Suave itself, the guard, the installer, or the next start.
- **Never on a window without its frame.** A program that fills the screen for a film keeps the style it had and writes it back afterwards:
  what is given back in between would be lost again, so it waits, and the mark with it.
- **A thread of its own** (`beads.rs`). Following other windows means waiting for them now and then, and the thread that draws never waits.
  It is started when something is turned on, sleeps until a window moves or the pointer comes, and ends when all is off.
- **The beads are painted by the processor** (`base/beads.rs`), a few thousand pixels, into a window with its own transparency. There is no
  picture on the graphics card for each window, and what is clear lets the pointer through: so the title bar around the beads is still
  that of the program.
- **Who paints the buttons itself**, as browsers do, keeps them. Beads can be laid over those, and it was tried: but Windows shows its own
  last picture of a window while that closes or goes down, and then the old buttons are back.
- **Nothing is done to a window before it is seen**, and its style is read again right before it is written: all of it is written at once,
  and what the program has changed in between would be undone, even that it is seen at all.
- **Windows' own three corners** are all there are. Others would need code inside the compositor, which Suave does not do.

## Settings

`suave.toml` holds them, one on a line, so that a wrong value or an unknown name costs nothing else. A file that is not TOML says nothing
at all, and everything is as made. It is read by
`base/flat.rs`, which the tests hold to a full TOML parser; words that meant a speed or a size
before still mean it. A choice counts at once and is written down a moment later, and only what it touches is made anew. A saved look is
`look.toml` beside it: only what is seen comes out of that file, never where the web is searched or what is asked of GitHub. An address of
one's own is only opened when it is http or https with `%s` for the words.

## The list, the timer, the colour

A running timer or stopwatch wakes the program only when what is shown changes, once a second, and only the pill's time is painted.
The end wakes it whether or not anything is seen.

The to-do list is read each time it is looked at or added to, because it can be edited by hand as well, and written by a thread a
moment after a change. What the file says counts; what was added in the meantime goes after it. A file that cannot be read is never
written over.

The colour picker is a thread of its own for as long as the picking lasts (`os/pick.rs`): a window over all screens with no picture,
which only takes the clicks, and a small one beside the pointer that shows the pixels around it. Only those few pixels are copied,
and nothing is left of it afterwards.

## The calendar

A chosen day takes the place of the song in the home panel, so that the panel keeps its size and the month stays under the
pointer. What is typed is read by `base/phrase`: only what is surely a day, a time or a repetition is taken, the rest is the
name, and words in quotes are only words. The line under the list says at every letter what was understood.

`agenda.txt` is kept with the same care as `todo.txt`: read when looked at, written by a thread through a new file, never written
over when it cannot be read, nor when somebody else has changed it since: then that is read and taken over first. A line that Suave did not change is written back as it was, and so is a line it does not understand.

Calendars of others are read only. `base/ical` reads them with suspicion: every length and count has an end, and repeated events
are only counted out for the days that are looked at. Zones are matched to those of Windows by name, and Windows does the
arithmetic; a time whose zone is unknown is shown as written and said to be so. An address is a secret: it stays in
`calendars.txt`, is never shown whole, and is fetched as the updater fetches, by https only, at most once an hour, only while
somebody is there, and only when the calendar is looked at or a reminder or the bar needs it. What was read is let go when
things come to rest; only the next two weeks are kept for reminders.

Reminders cost one time in the loop: the next moment at which something has to be said, or the turn of the day. `reminded` says
up to when they have been seen to, so that what was missed while the computer slept or was off is told once, together.

## One version takes over from another

The installer is the new version. While it swaps the two, nothing of that is to be seen (`relay.rs`).

- It asks the one that runs where its bar, its pill and its dock are. That one closes its panels and writes it into `handover`; from then on
  it leaves without giving anything back: the taskbar stays hidden, windows keep their beads, and the notes of how Windows was stay.
- The installer lays a copy of the screen over these places, in windows nobody can touch, with three beads and one word where the time was.
  When the old one is gone it takes the same room at the edges at once: Explorer acts on such a change some 50 ms later, so windows stand still.
- The new one is told by a name in its environment that it is an heir. It comes without its entrance, says when it takes the room and when
  it can be seen, and then the picture goes. After nine seconds it goes in any case.
- **Nobody is left without a taskbar.** A helper waits for the end of the installer. If no Suave runs by then, it gives everything back.
- A version before 0.4 does not answer. Then only its bar is covered, where Windows says that windows leave room.

## Newer versions

Suave sends nothing by itself. Somebody presses *Look for a new version*, or chooses a look once a day, which is off. The newest version is
read from where github.com sends `releases/latest`, the changes from the `CHANGELOG.md` of that release. An update is fetched into a new
folder, compared with the SHA-256 beside it and with the version it names, held open so that nobody can change it, and started with
`--install`, which puts the old one back if the new one does not start. Only one at a time installs or removes. Only https, only GitHub,
never an older version. It is not signed, so this trusts whoever can publish a release.

## Trying it out

Built with `--features tour`, `suave --tour <folder>` opens everything once, checks some of it, saves pictures of what it drew and writes down how long every picture took. It
takes nothing away from a copy that runs, and with `SUAVE_UNSEEN` set it does not even show. `cargo test` covers what can be decided without looking; tests that would disturb the person at the
computer are marked `ignore`.
