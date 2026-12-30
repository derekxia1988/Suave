# Contributing

Thanks for helping. Bug reports, ideas and pull requests are welcome. Please
read the [Code of Conduct](CODE_OF_CONDUCT.md) first.

## Before you start

- For anything larger than a small fix, open an issue first, so that we agree on
  the way before you spend an evening on it.
- Security problems go to [SECURITY.md](SECURITY.md), not to public issues.
- [docs/DESIGN.md](docs/DESIGN.md) says how Suave works and why it is that way.

## What matters here

1. **Light and fast comes before every feature.** Nothing may run, wake up, be
   painted or hold memory for something nobody uses at the moment. Measure
   before and after, and say the numbers.
2. **The taskbar of Windows always comes back**: after leaving, removing, a crash
   and a power cut.
3. **One shape.** Panels swell out of the edge; the container comes first and its
   contents after it. Movements settle without bouncing.
4. **Suave's code is its own.** Do not paste code from other shells. What comes
   from elsewhere needs a licence that allows it under the GPL-3.0, and a line
   that says where it is from.
5. **Few dependencies.** A new crate needs a good reason.

## Setting up

You need Windows 11, [Rust](https://rustup.rs) 1.90 or newer and the C++ build
tools of Visual Studio.

```powershell
git clone https://github.com/derekxia1988/Suave
cd Suave
cargo build --profile fast --features tour
```

The first build takes some minutes, because the bindings of Windows are large.
The profile `fast` builds nearly as quick a program as a release in a fraction
of the time.

## Trying it out without losing your taskbar

`suave.exe` started by itself runs beside the taskbar, and with `--over` it does
not even make room for its bar. A *tour* shows one part after the other, checks
it, times every picture and saves pictures, without touching a copy that runs:

```powershell
$env:SUAVE_HOME = "$env:TEMP\suave-try"
target\fast\suave.exe --tour "$env:TEMP\suave-tour" dock
```

[docs/building.md](docs/building.md) lists the rounds and the other switches.

## Checks

```powershell
cargo fmt --check
cargo test --features tour
```

Tests that would disturb whoever sits at the computer are marked `ignore`. A
change that can be seen needs a look at the pictures of its tour round, in dark
and light. Partial painting is checked pixel by pixel with `SUAVE_EXACT=1`.

## Style

- Short, plain comments that say why, not what.
- Plain words in the interface: "Pin to dock", not "Add to favourites bar".
- Commit messages are one sentence about what is different now.
- A line in [CHANGELOG.md](CHANGELOG.md) for whatever a user would notice.

## Licence

Suave is under the [GPL-3.0](LICENSE). By contributing you agree that your
contribution is under the same licence.
