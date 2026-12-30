# Security Policy

## Supported versions

Security fixes go into the newest release and the `main` branch.

| Version            | Supported |
| ------------------ | --------- |
| The newest release | Yes       |
| `main`             | Yes       |
| Older releases     | No        |

## Reporting a vulnerability

Please report vulnerabilities privately, never in a public issue.

- **GitHub**: on the repository's
  [Security tab](https://github.com/VoxDroid/Suave/security/advisories/new),
  choose **Report a vulnerability**. Only the maintainer can see the report.
- If that option is not offered to you, open an issue that asks for a private
  channel and leave every detail of the problem out of it.

Include the version (`suave.exe --version`), your version of Windows, the
steps to reproduce, and what an attacker could achieve. You will get an answer
within a week, and credit in the changelog if you want it.

## What Suave does to stay safe

- **No administrator rights.** Suave installs into your own folder and runs
  with your own rights. Run as administrator in the menu of the dock goes
  through Windows, which asks you.
- **Nothing is loaded into other programs**, and no file of Windows is changed.
- **A guard.** A second, tiny copy only watches. If Suave falls over, it starts
  it again, and after three falls within two minutes it gives the taskbar of
  Windows back.
- **Updates only on request.** They are fetched from GitHub over https, only
  from the project's own releases, and compared with the SHA-256 beside them
  and with the version they name before they are started. Never an older one.
- **Libraries of Windows only.** Before anything else Suave tells Windows to
  load libraries from its own system folder and not from where the program
  lies.
- **Web addresses** that are typed into the search are opened as http or https and
  nothing else. The address of a search engine of your own is only used when it
  is one of these, and your words are encoded before they go into it.

## What it cannot promise

- **Suave is not signed.** The checksum finds a file that was damaged on its
  way. It cannot tell who has built a file: whoever can publish a release of
  this project on GitHub is trusted.
- **The install line runs a script from GitHub.** You can read
  [install.ps1](install.ps1) first, or download `suave.exe` and its checksum
  from the [releases](https://github.com/derekxia1988/Suave/releases) by hand.
- **Suave hears the keyboard**, as every program that answers the Windows key
  has to. It acts on its own shortcuts and passes everything else on; no keys
  are written down or sent anywhere. The code is in
  [src/os/keys.rs](src/os/keys.rs).

## Scope

In scope: `suave.exe`, the scripts `install.ps1` and `uninstall.ps1`, and the
workflows that build a release. Out of scope: Windows itself, the programs that
Suave starts, and problems that need a computer somebody else already controls.
