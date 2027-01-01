<div align="center">

<img src="assets/icons/icon.png" alt="" width="128">

# Tetrapod

Sends files, folders and texts between the computers and phones of your local
network, on Linux, Windows and macOS.

[![Latest release](https://img.shields.io/github/v/release/Project-Colony/Tetrapod?label=release&color=c08a3e)](https://github.com/Project-Colony/Tetrapod/releases/latest)
[![Colony: Network](https://img.shields.io/badge/Colony-Network-c08a3e)](https://github.com/Project-Colony/Colony)
[![Platforms](https://img.shields.io/badge/platforms-Linux%20%7C%20Windows%20%7C%20macOS-c08a3e)](#installation)
[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-c08a3e)](LICENSE)

[Installation](#installation) | [Documentation](docs/README.md) | [Privacy](#privacy) | [Releases](https://github.com/Project-Colony/Tetrapod/releases)

</div>

<div align="center">

<img src="assets/screenshots/home.jpg" width="880" alt="Tetrapod's window in the evening: the ship landed on its terrace, a ring of light to drop files on, then the metal plates Phone, Laptop, Tablet and Add">

</div>

Each device of your network is a metal plate under the ship. Drop files on its
plate, or drop them in the window and click the plate. They go straight to the
device over TLS, without an account or a server. On a phone, open the LocalSend
app, 1.18 or newer. Tetrapod is a separate project that speaks its protocol.

<br>

Once the device accepts, the ship flies to it. Files for a device that is away
wait for it. A transfer that was cut goes on with the files that had not
arrived.

<img src="assets/screenshots/sending.jpg" width="880" alt="Files on their way to two devices: 62 % to the phone at 12 MB/s, 24 % to the laptop at 9 MB/s, each with its ship seen from above flying toward the light of the device">

<br>

When a device sends, its ship lands on yours with the list of its files.
Tetrapod asks before it writes anything, except for the devices you accept
without a question. A file never replaces another one. A folder sent
again brings only its new files.

<img src="assets/screenshots/receiving.jpg" width="880" alt="The laptop wants to send 18 files. Its ship lands on yours. The panel on the right lists the files with 17 of 18 ticked, the folder, Refuse and Accept 17 files">

<br>

Tetrapod has the 59 palettes of Project Colony, text size, high contrast, a
dyslexia-friendly font, reduced motion, English and French.

## Installation

Install [Colony](https://github.com/Project-Colony/Colony), open the Network
category and install Tetrapod. Colony checks the signature of the file and
offers the updates.

Without Colony, take the file for your system. There is no installer: the file
is the program.

[![Linux](https://img.shields.io/badge/Linux-download-c08a3e?style=for-the-badge)](https://github.com/Project-Colony/Tetrapod/releases/latest/download/tetrapod-linux)
[![Windows](https://img.shields.io/badge/Windows-download-c08a3e?style=for-the-badge)](https://github.com/Project-Colony/Tetrapod/releases/latest/download/tetrapod-windows.exe)
[![macOS](https://img.shields.io/badge/macOS-Apple%20Silicon-c08a3e?style=for-the-badge)](https://github.com/Project-Colony/Tetrapod/releases/latest/download/tetrapod-macos)
[![macOS](https://img.shields.io/badge/macOS-Intel-c08a3e?style=for-the-badge)](https://github.com/Project-Colony/Tetrapod/releases/latest/download/tetrapod-macos-x86)

<details>
<summary>First start and building from source</summary>

<br>

On Linux and macOS, make the file executable. macOS also has to forget that it
came from the internet:

```sh
chmod +x tetrapod-linux && ./tetrapod-linux
chmod +x tetrapod-macos && xattr -d com.apple.quarantine tetrapod-macos && ./tetrapod-macos
```

The Linux file needs glibc 2.39 or newer: Ubuntu 24.04, Debian 13, Fedora 40 or
a later version. On Windows, if SmartScreen shows "Windows protected your PC",
click More info, then Run anyway.

`cargo build --release` in a clone builds Tetrapod, with Rust 1.100 or newer.
Linux also needs a C compiler. More in [Installing Tetrapod](docs/guide/install.md).

</details>

## Documentation

[Installing](docs/guide/install.md) | [Finding devices](docs/guide/finding-devices.md) | [Sending](docs/guide/sending.md) | [Receiving](docs/guide/receiving.md) | [The window](docs/guide/window.md) | [Command line](docs/guide/command-line.md) | [Every page](docs/README.md)

## Code signing policy

Every release file is signed in CI with the key of the Project Colony
organisation, never on a developer's machine. Colony checks that signature
before it installs or updates Tetrapod. You can
[check a download yourself](docs/guide/install.md#checking-a-download).

<details>
<summary>What is signed and what Colony accepts</summary>

<br>

Three more files sit next to each release file. `.sig` is its ed25519
signature. `.meta` holds its file name, sha256 and version. `.meta.sig` is the
signature of `.meta`. The private key is an organisation secret, used only by
the shared
[sign-and-publish workflow](https://github.com/Project-Colony/Project-Colony-Resources/blob/main/.github/workflows/sign-and-publish.yml)
in a job that builds nothing. The jobs that compile Tetrapod never see it.
Colony checks all three files and refuses a release older than the one
installed. [design/releases.md](https://github.com/Project-Colony/Project-Colony-Resources/blob/main/design/releases.md#5-signing)
explains how releases are built, signed and published.

</details>

## Privacy

Tetrapod sends no telemetry, no analytics and no crash reports. It connects to
no server, only to the devices of your local network. This program will not
transfer any information to other networked systems unless specifically
requested by the user or the person installing or operating it. Every item it
stores or sends: [docs/guide/privacy.md](docs/guide/privacy.md).

## License

Tetrapod is under [GPL-3.0-or-later](LICENSE), like the pictures of the scene
and the Blender files and scripts in [art](art) they come from. JetBrains Mono
Light and ExtraLight, the thin letters of the titles, are under the
[SIL Open Font License](crates/tetrapod/assets/fonts/OFL.txt).
[tetrapod-localsend](crates/tetrapod-localsend/UPSTREAM.md) copies the Rust core
of [LocalSend](https://github.com/localsend/localsend) (Apache License 2.0).
[smithay-clipboard](crates/smithay-clipboard/UPSTREAM.md) copies
[smithay-clipboard](https://github.com/Smithay/smithay-clipboard) (MIT).
