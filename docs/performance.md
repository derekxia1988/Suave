# Performance

[Index](README.md) · Previous: [Troubleshooting](troubleshooting.md) · Next: [Building](building.md)

Suave is one native program. It has no browser engine and no service. How its parts work is in [DESIGN.md](DESIGN.md); this page
is about what keeps it light.

## Nothing runs while nothing happens

The thread that draws sleeps until something is reported: a key, a window that came or went, a song, a new minute. What has to be
asked for is asked seldom, and mostly only while it is seen:

- the load of the processor, every two seconds, only while the rings are on screen;
- what the page [*Resources*](guide.md#resources) shows, once a second while it is open: about 20 ms of work each time, on a thread that ends with the page;
- the graphics card and the network, every two seconds, only if you put them into the bar and while it can be seen: about 3 ms of work;
- the weather, every half hour, only if you put it into the bar: an answer of 2 KB;
- batteries and power modes, every two seconds while their page is open;
- radios and networks, while their page is looked at;
- notifications, once a second while Suave shows the banners; while Windows shows them, every five seconds, or every twenty with
  nobody at the computer. Only the time of the database's file is looked at until it changes;
- GitHub, never, unless you press the button or turn the daily look on.

While a window fills the screen, the screen is off or the computer is locked, nothing is drawn and nothing is listened to.

## Only what differs is painted

Each picture is first written down as a list and compared with the one before. Only the boxes where the two differ are painted and
handed to Windows. A picture that would be the same is not handed over at all.

## What Windows moves for us

- The music beside the clock is not painted, except for the liquid. Its bars, veils, beads and waves are visuals of the Windows
  compositor, and only where they stand and how visible they are is said again, and only when it has changed.
- The arcs of the two rings are drawn by the compositor while nothing lies over that end of the bar.
- The clock, the title of a window and the time of a timer are painted by themselves, without the rest.

## What is let go at rest

A few seconds after things have come to rest, Suave gives back what only stood by to be quick again: icons and wallpaper pictures
on the graphics card, lines of text out of sight, and what was needed to start. The
guard, the second copy, only sleeps and waits.

## Measured

On a Ryzen 5 5600G with a GeForce RTX 5060 Ti, one screen of 1920 × 1080 at 180 Hz:

| | |
|---|---|
| The program | 3.3 MB, one file |
| Movement | 180 pictures a second; the work for one takes 1 to 3 of the 5.6 ms there are |
| Processor while nothing happens | about 0.1 % of one core, most of it a thread of the graphics driver |
| Processor while music plays in the bar | about 1 % of one core for bars, aurora, beads, tide, dots and blocks, 2.5 % for silk, about 13 % for the liquid, which is painted |
| Memory in use | 4 MB at rest, 10 to 20 MB while music plays, up to 100 MB with everything open |
| Memory reserved | about 60 to 80 MB, most of it by the graphics driver |
| The guard | 1 MB |

### What these numbers do not say

- They are from one computer with one screen. The size is from 0.9.0, the music from 0.3.6 and the rest from 0.2.0. Side by side, 0.4.0
  took as much memory and as much of the processor as 0.3.10, at rest and with music. For the music only the moving was measured, with a
  made-up song; listening adds a little. A laptop, an integrated graphics processor, another screen or another driver may give other numbers.
- Nothing is said about battery life; it was not measured.
- They are not a comparison with Windows or with any other program.
- The method is not written down beyond the computer and screen above, so compare your own numbers with care.

## Look for yourself

The Task Manager shows the two processes. For the time each picture takes, build with the tour and run the rounds `hum` (only
music) and `idle` (nothing at all):

```powershell
cargo run --release --features tour -- --tour C:\temp\suave-hum hum
cargo run --release --features tour -- --tour C:\temp\suave-idle idle
```

The times are written to `frames.txt` in that folder. See [building](building.md#the-tour).

## To make it lighter

- *While it plays*: *Off*, and nothing is listened to unless the home panel is open.
- Turn off *Processor* and *Memory*, and the load is not asked about.
- Leave *Seconds* off, and the clock changes once a minute.

All three are in [settings, *Bar*](settings.md#bar).

[Index](README.md) · Previous: [Troubleshooting](troubleshooting.md) · Next: [Building](building.md)
