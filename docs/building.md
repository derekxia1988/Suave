# Building and working on Suave

[Index](README.md) · Previous: [Performance](performance.md) · Next: [Questions](faq.md)

Read [DESIGN.md](DESIGN.md) first for the parts and the rules, and [CONTRIBUTING.md](../CONTRIBUTING.md) for how to take part.

## Tools

- Windows 11.
- [Rust](https://rustup.rs) 1.90 or newer, with the MSVC toolchain.
- The C++ build tools of Visual Studio with the Windows SDK, which that toolchain needs.

## Build

```powershell
git clone https://github.com/derekxia1988/Suave
cd Suave
cargo build --release
target\release\suave.exe
```

| Command | Result |
|---|---|
| `cargo build --release` | The program as it is published, in `target\release`: small, optimised, slow to build |
| `cargo build --profile fast` | Nearly as quick and built in seconds, in `target\fast` |
| `cargo build --release --features tour` | With the [tour](#the-tour) |

The C runtime is linked into the program (`.cargo/config.toml`), so that it starts on a new Windows.

Only one Suave runs at a time. If the installed one is running, a build you start just opens its search. Use the
tour, which takes nothing away from a running copy, or remove the installed one first with `--uninstall --keep`.

## The command line

```text
suave [what]
  (nothing)       start; or open the search of the copy that runs already
  --install       take the place of the taskbar and the Start menu of Windows, for good
  --uninstall [--keep]
                  give them back and remove Suave, its settings and the to-do list; --keep leaves those two
  --update        fetch the newest version from GitHub and put it in the place of the installed one
  --restart       end the copy that runs, and start it again
  --quit          end the copy that runs, unless it is installed
  --over          start without making room for the bar
  --whole         take the place of the taskbar for as long as it runs
  --version
```

`--install` and `--uninstall` change your computer; see [install](install.md). `--whole` hides your taskbar until `--quit`.

## Tests

```powershell
cargo fmt --check
cargo test --features tour
```

The tests cover what can be decided without looking. Tests that would disturb the person at the computer are marked `ignore`; do not run them without reading what they do, as some press keys or speak to the desktop.

CI runs on pushes to `main` and on pull requests: it parses `install.ps1` and `uninstall.ps1`, then runs `cargo fmt --check` and
`cargo test --locked --features tour` on Windows.

## The tour

Built with `--features tour`, Suave opens everything once, checks some of it, saves pictures of what it drew and writes down how
long every picture took.

```powershell
cargo run --release --features tour -- --tour C:\temp\suave-tour          # everything
cargo run --release --features tour -- --tour C:\temp\suave-tour dock     # one round
```

It writes the pictures, and `frames.txt` with each check as `pass` or `FAIL` and the times. It runs on the screen: leave the mouse and keyboard alone, or set `SUAVE_UNSEEN`. It does not hide the taskbar, saves no settings and asks
nothing of GitHub. It does read your settings, your list of apps and what Windows says about sound and wallpapers, so **pictures can
show the apps installed on your computer, the names of sound devices and of programs that play, and your wallpapers**. Look at
pictures before you share them.

| Round | What it shows |
|---|---|
| `panels` | The bar at rest, search, a sum, the home panel, quick settings |
| `pages` | The pages of quick settings, each as deep as it says |
| `sky` | The third ring, network speed and the weather, all made up |
| `keys` | Keys in every field, and messages that come seldom |
| `vitals`, `power` | What keeps the computer busy, and the battery, both made up |
| `music` | A made-up song: bars in the bar, the home panel, the liquid |
| `whole` | With made-up icons and notifications: the notification area, banners and the list, the switcher |
| `motion` | Panels changed in the middle of a movement, the dock, painting only what differs |
| `film` | Pictures a sixtieth of a second apart of panels opening and closing |
| `hands` | Clicks and keys as a hand would give them: where they land, the session screen asking twice, a change of screen |
| `exact` | Pictures painted in parts, each compared with the same painted whole |
| `shapes`, `islands`, `mixed`, `ends` | The bar and the dock in every shape, mixed ones, and what stands at the end of an island |
| `together`, `upright` | The bar and the dock at one side, lying and upright |
| `sheet` | The sheet of shortcuts, searched and scrolled |
| `quit` | The last button on the bar in dark and light, and a click to quit |
| `overview` | All desktops with made-up windows |
| `settings` | Every page, the looks, the sliders, saving and loading a look |
| `update` | The About page through looking, finding, fetching and failing |
| `dock` | Pictures of windows, the menu, pulling an icon, attention, pinning from search |
| `home` | Month, to do, timer, stopwatch, the session screen, the loupe |
| `hum` | Only when asked for: music and nothing else, for what it costs |
| `glimpse` | Only when asked for: the live picture in the switcher, with two windows whose names begin with "Live " |
| `idle` | Only when asked for: nothing at all, for what rest costs |
| `show` | Only when asked for: the pictures for the project page |

`show` takes a folder with the wallpapers `dusk.png`, `tide.png`, `moss.png` and `iris.png`:

```powershell
cargo run --release --features tour -- --tour C:\temp\suave-show show C:\temp\wallpapers
```

## Variables

| Variable | What it does |
|---|---|
| `SUAVE_HOME` | The folder for everything Suave writes down, in place of `%LOCALAPPDATA%\Suave`. Use an empty one to try things. The tour keeps its to-do list and its saved look only in such a folder |
| `SUAVE_UNSEEN` | The windows are put far off the screen, for a tour that nobody watches |
| `SUAVE_SECOND` | In a build with the tour: a second screen beside the only one there is, made up. For the round `heads`, with `SUAVE_HEADS` and `SUAVE_HOME` |
| `SUAVE_CLOCK` | In a build with the tour: how many seconds after midnight its clock stands at the start; 86390 is ten seconds before the next midnight |
| `SUAVE_EXACT` | In a build with the tour: every picture is painted a second time as a whole and the two are compared |
| `SUAVE_TRACE` | A file: each step of the start is added to it with the milliseconds since the process began |

```powershell
$env:SUAVE_HOME = 'C:\temp\suave-home'
$env:SUAVE_TRACE = 'C:\temp\suave-trace.txt'
```

`SUAVE_HOME` moves Suave's own files and nothing else: a copy started with `--whole` still hides the taskbar and changes the same
settings of Windows.

`SUAVE_DO` belongs to the [install script](install.md#without-questions).

## A release

1. Set the version in `Cargo.toml` and `Cargo.lock` and give it a section in [CHANGELOG.md](../CHANGELOG.md). Suave shows its first lines before it
   updates, so keep the lines short.
2. Write the details into `.github/releases/<version>.md`: see [what belongs there](../.github/releases/README.md).
3. Check that Actions is enabled in the fork. Commit the changes and push `main` first so the install line finds the new script.
   Push the matching tag on the same commit.

   ```powershell
   git push origin main
   git tag v0.8.1
   git push origin v0.8.1
   ```

4. [release.yml](../.github/workflows/release.yml) checks the tag and repository against `Cargo.toml`, runs the tests and builds
   the files. Only the job that publishes has write access, through the built-in `GITHUB_TOKEN`. It checks the SHA-256, makes a
   draft with `suave.exe`, `suave.exe.sha256` and `CHANGELOG.md`, and publishes it.

To read the release text after a successful run, use `pwsh .github/release.ps1 v0.8.1 -Preview` with the GitHub CLI signed in.

A tag with a hyphen, such as `v0.4.0-beta`, becomes a pre-release, which the updater and the install line do not take.

Nothing is signed.

[Index](README.md) · Previous: [Performance](performance.md) · Next: [Questions](faq.md)
