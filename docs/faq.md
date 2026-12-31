# Questions

[Index](README.md) · Previous: [Building](building.md)

**Is it safe?**
It is free software, so you can read what it does, and it needs no administrator rights. It is not signed, so Windows cannot tell
you who built the file; the checksum beside a release only shows that it arrived whole. It is early software. It does take over
keys, hide the taskbar and read notifications, which is its work; [install](install.md#what-the-running-suave-changes) lists what
it changes, and [PRIVACY.md](../PRIVACY.md) what it reads and sends.

**Can I try it without giving up my taskbar?**
Yes. Started by itself, without installing, it runs beside the taskbar: see [try it](install.md#try-it-without-installing).

**Does it send anything?**
Not by itself. It opens your browser when you ask it to search the web, and it asks github.com for a newer version when you press
the button, or once a day if you turn that on. A calendar that you add by its address is fetched from that address, and the
weather, if you turn it on and choose a town, from open-meteo.com.

**Is it a theme?**
No, and it does not paint over the taskbar. It is a program of its own that stands in place of the taskbar, the Start menu, quick settings, notifications and Alt+Tab while it runs.

**Does it change system files?**
No. No file of Windows is changed or deleted, and nothing is loaded into other programs. It changes a few settings of your own
account and puts them back.

**What if it crashes?**
A second, small copy starts it again at once. After three falls within ten minutes it comes back without glass, tiles and other
screens, and it goes on trying. The taskbar of Windows does not return by itself; if nothing helps, Suave asks whether to remove it.

**How do I get rid of it?**
One line in PowerShell: see [remove](install.md#remove).

**Does it work with several screens?**
Yes. Each has its own bar, dock and panels, and its windows tile by themselves. What opens with a key opens on the screen you are at.
Notifications, all desktops (<kbd>Win</kbd>+<kbd>Tab</kbd>) and the brightness slider stay with the main screen. If you want the bar on
the main screen only, choose that in *Settings*, *Bar*, *Screens*.

**Windows 10?**
No. It needs Windows 11; some things need 24H2 or later.

**ARM computers?**
There is no build for them, and the install script refuses.

**Does it show the battery level?**
Yes, on a computer that has one, at the end of the bar. A click on it shows [how long it lasts, how worn it is and the power modes](guide.md#power). *Battery percent* in [settings, *Bar*](settings.md#bar) adds the figure.

**Can the bar stand somewhere else than at the top?**
At any side, and so can the dock. The bar can be part of the frame, a straight strip, a floating piece or three islands: see
[settings, *Look*](settings.md#look).

**How do I update it?**
In settings, *About*, or with the install line again. If *About* says that Windows did not start the new one, see
[update](install.md#update).

**Games?**
While a game fills the screen, Suave is out of sight and draws nothing. In a full-screen game only <kbd>Win</kbd> and
<kbd>Alt</kbd>+<kbd>Tab</kbd> are still Suave's. How it fares with anti-cheat programs has not been tested.

**Tiling window managers?**
Suave tiles windows itself, with <kbd>Win</kbd>+<kbd>T</kbd>. It has not been tested together with another program that does.

**Screen readers?**
Not yet: Suave does not give its parts names for them. The high-contrast themes of Windows are not followed either. The animation
effects and transparency settings of Windows are followed.

**Other languages?**
Its own words are English only.

**How do I quit?**
Click **×** at the end of the bar. Suave closes on every screen and gives Windows its taskbar back. Your settings stay.
An installed copy starts again at the next sign-in. To stop that too, [remove it](install.md#remove).

**Why Rust?**
What it gives is one native program of little more than 3 MB that needs no runtime installed beside it.

**Where do I ask something else?**
See [SUPPORT.md](../SUPPORT.md): [discussions](https://github.com/VoxDroid/Suave/discussions) for questions and ideas,
[issues](https://github.com/VoxDroid/Suave/issues) for faults.

[Index](README.md) · Previous: [Building](building.md)
