# Changes

Each version has its own section. It becomes the text of its release, and Suave shows its first lines before it updates, so the lines are short.

## 0.9.0

- **Liquid Glass** is a separate material, with light and dark tints, automatic contrast and a reflection that follows the pointer
- **The search does things**: lock, sleep, empty the bin, wifi off; it turns 70 f into c and knows the time in tokyo
- **Clipboard history**: Ctrl+H in the search shows what Windows has kept, and Suave keeps none of it
- **App icons can be dark, tinted or clear**, and there are two new looks, *Crystal* and *Mono*
- **The dock can end with your Downloads**, which fan out of it, **and with the Recycle Bin** (settings, *Dock*)
- **Quick Look**: the space bar shows a file of the search or of the Downloads without opening it
- **Notifications of one app lie in a stack**; a click spreads it, and a flick sends one away
- **Show the desktop** with Win+D: the windows glide aside, and back to where they were
- **Hot corners**: give each corner of the screen something to do (settings, *Desktops*)
- **Minimised windows fly back out of the dock**; Alt and the key above Tab go through the windows of one app, and so does the wheel over its icon
- **Light by day, dark by evening**, a night light that follows the sun, and a *Do not disturb* that ends by itself
- **Panels open with what is in them**, not with an empty box first
- **Reminders without a time** are no longer set for an hour that has gone, and "every 2 days" and "in half an hour" are understood
- **The music moves again** with headsets whose surround sound gives nothing to listen to, and you can choose the output (settings, *Bar*)
- Some eighty more faults that a second audit of all of the code has found

### Fixes from upstream 0.8.1

- **Small towns have weather now**: type the name and press <kbd>Enter</kbd> or *Look up*, with a region or a country behind it if there are
  several. Only then does its name go out, to the same weather service
- **Islands keep their glass** behind every widget when quick settings, a page or a notification opens below them
- **A maximised window goes back to its tile** when you go on to another one, on the ribbon too, where it stayed as wide as the screen
- **Tiles keep their widths** when windows are minimised and come back, also when all of them were
- **A window dragged by its title to a screen of another scale** no longer pulls its neighbours along
- **Windows that need more room than there is** no longer lie over each other for good when the screen gets smaller
- **A notification waits** while the switcher needs its place on a small screen, and the song waits for a notification; both lost their glass before
- **What stepped back on a small screen** comes back as soon as you make room for it in the bar
- **The weather is asked again at once** when the internet is back after signing in or waking, not five minutes later
- The bar no longer jumps when the battery goes from 100 to 99 %

## 0.8.1

- Change shortcuts in `keys.toml` and reload them from the shortcuts list.
- Click the cross at the end of the bar to quit Suave and bring back the Windows taskbar.
- The installer and the updater now get releases from derekxia1988/Suave.
- After an update Suave checks again for missing notification icons and restores their click actions.
- The desktop dots and the plus on the bar are off by default. Win+Tab still shows all desktops.
- Hold Alt after Alt+Tab and turn the wheel anywhere to cycle through windows. Let go of Alt to switch.
- A fast spin moves one window every 30 ms at most. At either end the highlight goes straight to the other end.

## 0.8.0

- **Night light**: a tile in quick settings makes every screen warmer, a slider says how much, and it can come on by itself in the evening
  (settings, *Look*)
- **Quick settings are cleaner**: six equal tiles that say whether they are on, plain sliders, and one row of small buttons for the rest
- **Tiles that glide are no longer cut off** when a menu, a tip or a window comes or goes meanwhile; they jumped to their end then
- **A program that puts its window where it stood the last time** no longer lies across the tiles: it goes back to its place
- **Pull the edge of a tile and its neighbour follows** the hand, not only when you let go
- **The wallpaper no longer turns black** after many hours: in some versions of Windows every browser tab in the Alt+Tab of Windows takes something
  from Explorer for good. Suave turns those tabs off while it runs, and should Explorer run full all the same, has it begin anew in time
- **Reminders of the calendar** keep quiet with do not disturb, and one that you missed waits in the list
- **"tonight at 8", "tomorrow morning at 6", "3 to 5 jan"** and "on Mondays" are read as you mean them
- **"This day" on an event that runs over midnight** takes the night you clicked, not the one before
- Some thirty more faults that an audit of all of the code has found

## 0.7.1

- **Alt+Tab with the bar at the bottom**: the icons can be clicked again. Since 0.6.0 a click there did nothing, or took another window
- **The weather** comes back at once after the clock was put back, is known on a screen that is plugged in later, and is not asked for while
  a short bar has no room for it
- **Resources and Power** no longer measure while the screen is off
- **Settings that cannot be read** are kept as `suave.toml.bad` also if the file is still held when something is changed
- **Escape** closes quick settings at once after the page of the weather
- **If Suave falls, it writes down when and why** in `falls.txt`, on your computer only, so that a fault can be found

## 0.7.0

- **Weather in the bar**, off until you turn it on and choose a town: the sky and the warmth, and a page with the next 24 hours and six days.
  Only where the town is goes out, to a tenth of a degree
- **Network speed in the bar**, what comes in above and what goes out below; off as made
- **A third ring for the graphics card**, with its percent if you like; off as made

## 0.6.0

- **Resources**: a click on the rings opens a page with the processor and each of its cores, the memory, the graphics card, the drives,
  the network and the programs that take the most, each with the last minute as a line. It is measured only while you look
- **Power**: a click on the battery opens a page with how full it is, how long that lasts, how many watts go in or out, how worn each battery
  is, the batteries of Bluetooth devices, and the power modes of Windows, on mains power and on battery
- **Alt+Tab shows the window**: a live picture of the chosen one below the icons. A quick press still changes without showing anything
- **Quick settings say what each button is**, and have new ones: do not disturb, resources, power, and the way to the night light of Windows
- **An event early in the morning stays there**: "01:00-02:00" was read as 13:00-14:00, also when such an event was only edited
- **A whole-day event whose title begins with a time**, as "10:00 call mum", no longer becomes an event at that time after a restart
- **Settings that cannot be read at the start**, because a virus scanner holds the file, are kept as `suave.toml.bad` instead of being written over
- **The root of a drive opens from the menu of a pinned app** (`D:\` reached the app as `D:"`)

## 0.5.1

- **Settings > Dock no longer ends Suave** when the dock is at the left or right and as long as that side
- **Maximised windows are tiles too**: go on from one, and it no longer lies behind the next. On the ribbon it is glided past and fills the
  screen again when you come back; elsewhere it returns to its tile
- **A window that opens in the background** no longer makes the maximised one in front smaller, nor scrolls the ribbon away from it
- **The to-do list and the calendars** take over what another program has written into their files, instead of writing over it
- **Settings and pins survive a power cut**, and a `suave.toml` with a slip in it is kept as `suave.toml.bad`
- **Win+S, A, N or X held for longer** open their panel once, and no longer close it again
- **Files opened from the search** start in their own folder, as from Explorer
- And much that could go wrong one day, found by going through all of the code: see the details

## 0.5.0

- **A bar and a dock on every screen**, each with its own panels. Keys open things on the screen you are at. To have them on the main
  screen only: Settings > Bar > Screens
- **Windows tile**: they share the screen without gaps you did not ask for, evenly, and uneven only where an app cannot be that small. On
  every screen and every desktop, with <kbd>Win</kbd>+<kbd>T</kbd> (Settings > App windows)
- **Three layouts**: *Spiral* halves the window in front, *Main* keeps one large beside the others, *Ribbon* lines them up side by side and
  glides along. While you drag a window, a pane shows where it will land
- **Windows' snap bar stays away** while windows tile. Also under a bar at the top, where it still came down after every sign-in
- **Keys for the tiles**: <kbd>Win</kbd> and an arrow goes to the next window, with <kbd>Shift</kbd> it moves there, also to the next
  screen, and with <kbd>Alt</kbd> it grows as long as you hold it
- **Windows of every screen glide** from desktop to desktop, not only those of the main one
- **Windows fly into the dock** when you put them away with a click there or on their bead
- **Suave stays**: ended in the Task Manager, it is back at once, and so is its guard. After several falls it comes back with less instead
  of leaving you with the old taskbar. That one returns only when you remove Suave. New: `suave.exe --restart`
- **Quick settings and the settings by the keyboard**: <kbd>Tab</kbd> or arrows, <kbd>Enter</kbd>, and <kbd>←</kbd> <kbd>→</kbd> for sliders
- **Alt+Tab by the mouse**: the window under the pointer is lit, a click takes it, and the middle button closes it
- **Everything fits on small screens**: what is in the bar makes way in good time, so islands no longer touch, and panels no longer
  reach over the edge

## 0.4.2

- **Suave's glide between desktops works with a second screen**: with one connected, Windows slid the whole screen instead, bar and all.
  The overview shows the wallpaper again there too

## 0.4.1

- **Beads stay on old console windows**: those of `cmd` and others in the old console stood still when the window was moved

## 0.4.0

- **Beads for your windows**: three beads in the place of minimise, maximise and close, on File Explorer and every app that leaves its
  buttons to Windows (Settings > App windows)
- **Title bars as Suave**: frosted glass on the windows of other apps too, or Suave's colour
- **Corners and a line** for all windows: round, small or square, with a thin line in the tone
  of Suave's glass, or in your colour while it is solid
- **Updating without a gap**: bar and dock stay in sight and say that they are updating, while the new version takes over (from this
  version on)
- **Windows end at a dock that is always shown** and no longer go behind it (Settings > Dock)
- **Bar and dock at the same side**: the dock then stands on the bar

## 0.3.11

- **Win+Tab is Suave's again after signing in**: where Windows was slow to answer, its own task view came instead until Suave was restarted

## 0.3.10

- **The liquid music also moves on a short island**: beside a long window title it was gone, now it has fewer waves

## 0.3.9

- The processor no longer says 0 % for two seconds after Suave starts

## 0.3.8

- **Islands that make way are gone completely**: the rings of the processor and the memory, the clock and the music no longer stay behind on
  a box of their own beside an open panel

## 0.3.7

- **Liquid glass**: at the top of *Clearness* the glass is now truly clear, with a bright edge and all the colours of what is behind it.
  Up to 80 % it is as it was
- The look *Glass* uses it, one click in Settings > Look

## 0.3.6

- **Updating from the settings works again** where Suave was started by the install line and the computer was not restarted since. It said
  "Windows did not start the new one", since 0.3.3 with "error 6". From an older version, run the install line once more, or restart the
  computer first and then update from the settings

## 0.3.5

- **The lit button on islands** has real air around it and stands in the middle of the round end
- The music goes with its island when that makes way for the settings, and no longer stays behind in the air
- **Silk** is smooth from end to end: no blocks, no steps, and it runs out to fine tips
- **Usage percent**: the processor and the memory can say how much it is beside their rings (Settings > Bar)
- Updating from the settings waits while Windows still looks into the new file, instead of giving up at once, and says what blocks it if something does

## 0.3.4

- **Silk is whole again**: on the screen it fell into blocks as soon as it moved
- **Tide flows**: it has its second layer, a soft crest, and swells with the music where it jumped with every beat
- Beads and aurora move as calmly
- The button at the end of an island has the same air on every side, however round the corners and however high the bar

## 0.3.3

- **A calendar one can work with**: choose a day, type "dentist 15:00" or "standup 9:30 every weekday"; change, pull and take back
- Reminders with "Later", what was missed told together, and the next event beside the date if wished
- Calendars of others, read only: an .ics file, or an address from Google, Outlook or iCloud
- **What a taskbar has**: the battery, the keyboard layout, a dot while something listens or looks, and do not disturb
- **A menu of the bar**: Win + X or a right click on the mark for Task Manager, Settings, Terminal, Run and more
- **New looks for the music**: silk, aurora, beads and tide, beside the bars, the liquid, the dots and the blocks
- Months and years at a click, days counted by pulling across them, week numbers, a large size, a second time zone
- Shift + click in the dock gives one more window, with Ctrl as administrator
- Windows keep as much air below islands and a floating bar as there is above
- The bar of snap layouts of Windows no longer peeks out from under the bar; the Desktops page can bring it back
- The button of an open panel stays inside its island
- Tools of Windows are started by their whole path, so that nothing else can take their name
- When an update cannot be installed, the About page says why

## 0.3.0

- **The bar and the dock at any side**: top, bottom, left or right, and the height of the bar can be chosen
- **Shapes**: the bar as a frame, a straight strip, a floating piece or three islands; the dock with a shape of its own, down to a bare row of icons; two new looks
- **Drag things into the dock**: programs, folders, files and links; drop a file on an app to open it
- Pull an app from the search into the dock, or off it to unpin it
- *Pin to Suave's dock* in Explorer's menu, and pins of Windows' taskbar come along
- **Six more looks for the music**: wave, ribbon, dots, blocks, roots and glow, with a colour and a size of your choice, and a longer reach for some

## 0.2.0

- **Every shortcut on one sheet**: Win + /, with a search
- **All desktops at once**: Win + Tab, with live windows that can be pulled from one to another
- **Make it yours**: many more settings, on pages of their own, and looks that are one click away
- **The dock shows an app's windows live**, and a right click brings its recent files and more
- Pins of its own, moved by pulling icons, and marks for apps that ask for attention
- A to-do list, a timer and a stopwatch beside the calendar
- A session screen behind the power button
- A colour picker in quick settings
- **What a taskbar has**: battery, keyboard layout, a dot while something listens, do not disturb, and the menu behind Win + X
- **Lighter once more**: music costs less than half of 0.1.2, nothing is painted at rest, and only what changes is painted at all
- Memory comes back while music plays too, and the program needs less of the graphics card
- Update from the About page or `suave --update`
- The install line now says what is new
- Closing the window Suave was installed from no longer ends it for a moment
- It can look for a new version once a day

## 0.1.2

- **Music costs a third of what it did.** Windows moves the bars itself now, and the graphics card is not asked at all.
- **Rest is rest.** Changes that nobody can see, such as titles of windows in the background, no longer make a new picture.
- **Up twice as soon.** The bar no longer waits for the old taskbar to leave, nor for its guard to start.
- The program says who made it, in its properties and in the Task Manager.

## 0.1.1

- **Much lighter while music plays.** Only the bars that move are painted, not the whole screen: about a quarter of the processor time.
- **Next to no memory while nothing happens.** What was only needed to start, or by a panel, goes back to Windows after a few seconds.
- The pictures come more evenly, because the graphics driver no longer needs threads of its own.

## 0.1.0

The first one.
