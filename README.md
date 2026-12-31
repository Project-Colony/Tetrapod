<div align="center">

<img src="assets/icons/icon.png" alt="" width="128">

# Tetrapod

**File transfer between devices on the same local network.**

</div>

[![License: GPL-3.0-or-later](https://img.shields.io/badge/License-GPL--3.0--or--later-blue.svg)](LICENSE)
[![Colony app](https://img.shields.io/badge/Colony-Network-purple)](https://github.com/Project-Colony/Colony)
[![Platforms](https://img.shields.io/badge/platforms-linux%20%7C%20windows%20%7C%20macOS-lightgrey)](#installation)

Tetrapod sends and receives files between the computers and phones on your
network, without an account or a server in between. It speaks the LocalSend
protocol (v2), so a phone that has the LocalSend app, 1.18 or newer, needs
nothing else. Tetrapod is a separate project from LocalSend.

![The ship landed on its terrace in the evening, one metal plate for each device under it: the phone, a laptop, a tablet, then Add](assets/screenshots/home.jpg)

> **Status:** the tests send, refuse, cut and forge transfers between two copies
> of the engine on one machine. They also draw every screen without a display. They
> run on Linux and Windows for each pull request, then on macOS once it is merged. On
> Linux the program was also used whole in a sandbox. There it exchanged files with
> LocalSend's own command line (1.19.1) in both directions. On a Hyprland without a
> screen, files were dragged to it from Nautilus, a link and a text from Chromium.
> The notifications and the icon beside the clock were played by scripts. Not tried
> yet: a phone, a real firewall, the file picker, the notifications of a desktop,
> KDE Plasma. An [issue](https://github.com/Project-Colony/Tetrapod/issues) with
> what you see there helps.

## Why Tetrapod

A phone and a computer that both have the
[LocalSend](https://localsend.org) app can already exchange files. Tetrapod
replaces the computer's side only. It differs on these points:

- Devices, files and progress are on one screen. Each device is a metal plate
  under a landed ship. You drop files on a plate or click it. Once the other device
  takes them, the ship flies to it. The window shows the speed and what is left.
- When a device is not found or cannot send, one sentence says why and what to
  do: no network, the port taken by another program, firewalld, a VPN, or a phone
  with its encryption off. LocalSend 1.19 does not mention the firewall
  ([open request](https://github.com/localsend/localsend/issues/3172)).
- Files for a device that is away wait for it. A transfer that was cut goes on
  with the files that had not arrived. LocalSend 1.19 has neither
  ([sending later](https://github.com/localsend/localsend/issues/2201),
  [resuming](https://github.com/localsend/localsend/issues/1191)).
- A stranger that takes the name of a device you know is shown in red, because
  devices are told apart by their certificate.

## What it does

![Five files held over the plate of the phone, which turns amber. The ramp of the ship is down and the photos lie on the ground](assets/screenshots/drop.jpg)

- Sends files, folders, texts and pasted pictures, with speed, time left and
  cancel. Drop them on a device, choose them, press `Ctrl+V` after a copy, or type
  `tetrapod send FILE...`. An entry in the menu of Nautilus is there if you want it.
- Shows what is about to leave. You can leave `node_modules`, `.git` or a Rust
  `target` here. Keys and passwords are named and need a second answer.
- Receives after you accept, in the window or with the buttons of the notification.
  You can accept a device without a question for a day, a month or always, within
  limits of size.
- Takes only the new files when a device sends the same folder again. A file never
  replaces another one.
- Finds devices behind a firewall that lets nothing in, by calling the addresses of
  your network itself.
- Remembers the last 50 exchanges with each known device, to send one again. This can
  be switched off.
- On Linux, keeps receiving when the window is closed, with an icon beside the
  clock. It can start with the session.

![Files on their way to two devices: the two ships seen from above, with the light of each device and its progress](assets/screenshots/flight.jpg)

A click on the program's name opens Preferences: who can send, folders, limits,
known devices, the port, the Colony themes, text size, high contrast, a
dyslexia-friendly font, reduced motion, English or French. Everything can be done with
the keyboard; Preferences lists the keys. On macOS, Cmd takes the place of Ctrl.

The ship and its world were rendered with Blender from the files in [art](art). Dark
themes show them in the evening, light themes in the morning. With a graphics card the
scene moves: vapour drifts after a move of the pointer, the ship takes off when a device
accepts, flies while the files travel and lands on the terrace of the device. A device
that sends lands its own ship on yours. Drawn by the processor, with reduced motion or in
high contrast, each scene is a still picture.

### Limits

- Dropping on a device needs Wayland. On X11, Windows and macOS the files join the
  list at the top left of the window, then you click a device. On X11 a file was dragged from
  Nautilus, through Xwayland. On Windows and macOS it was tested only with simulated
  events.
- The icon beside the clock, the notifications and the start with the session exist
  on Linux only. Without the icon, closing the window quits.
- Hyprland, Sway and niri do not read the autostart folder by themselves.
  Preferences then shows the line to add to their configuration.
- The window needs Vulkan, Metal or DirectX 12. Without them it is drawn by the
  processor, because iced leaves shapes out with OpenGL. The scene then stays still.
  `WGPU_BACKEND` overrides this. When the frames of a moving scene are too slow for the
  graphics card, the scene also stays still until Tetrapod starts again.

## Installation

### Via Colony (recommended)

Install [Colony](https://github.com/Project-Colony/Colony), open the **Network**
category and install Tetrapod. Colony checks the signature of the file before it
installs it. It offers the updates later.

### Direct binary download

Each file of the [latest release](https://github.com/Project-Colony/Tetrapod/releases/latest)
is the whole program. There is no installer.

| Platform | File |
|---|---|
| Linux (x86_64) | `tetrapod-linux` |
| Windows (x86_64) | `tetrapod-windows.exe` |
| macOS (Apple Silicon) | `tetrapod-macos` |
| macOS (Intel) | `tetrapod-macos-x86` |

- On Linux, run `chmod +x tetrapod-linux && ./tetrapod-linux`. It needs glibc 2.39 or
  newer, as in Ubuntu 24.04, Debian 13 and Fedora 40. Put it where it will stay before
  you choose to start it with the session.
- On macOS, make the file executable and take the download mark off before you
  start it. On an Intel Mac, use `tetrapod-macos-x86`.

  ```bash
  chmod +x tetrapod-macos
  xattr -d com.apple.quarantine tetrapod-macos
  ./tetrapod-macos
  ```

- On Windows, start `tetrapod-windows.exe`. If SmartScreen shows "Windows protected
  your PC", click **More info**, then **Run anyway**.

The files have the signatures of Colony, described below. Apple and Microsoft have
not signed them, which is why macOS and Windows warn at the first start.

### Build from source

```bash
git clone https://github.com/Project-Colony/Tetrapod
cd Tetrapod
cargo build --release
```

Requires Rust 1.100 or newer. Linux also needs a C compiler. The binary is
`target/release/tetrapod` (`tetrapod.exe` on Windows). What the tests need is in
[docs/internals/building.md](docs/internals/building.md).

## Documentation

- [Finding devices](docs/guide/finding-devices.md), with the firewall
- [Sending](docs/guide/sending.md), a device that is away and a transfer that is cut
- [Receiving](docs/guide/receiving.md), who can send and where files go
- [Command line](docs/guide/command-line.md) and its exit codes
- [Every page](docs/README.md)

## Code signing policy

Every file of a release is signed by the Project Colony organisation in CI, never
on a developer machine. It comes with three more files:

| File | What it is |
|---|---|
| `<asset>.sig` | an ed25519 signature over the asset, made with the organisation's release key |
| `<asset>.meta` | three lines binding the asset to its file name, its sha256 and the release version |
| `<asset>.meta.sig` | an ed25519 signature over the `.meta` |

The private key is an organisation secret, used only by the shared
[sign-and-publish workflow](https://github.com/Project-Colony/Project-Colony-Resources/blob/main/.github/workflows/sign-and-publish.yml)
in a job that builds nothing; the jobs that compile Tetrapod never see it.
Colony checks all three files before it installs or updates Tetrapod. It
refuses a release older than the one installed. To check a download yourself
with OpenSSL 3 (the same commands work for every asset):

```bash
cat > colony-release.pub <<'EOF'
-----BEGIN PUBLIC KEY-----
MCowBQYDK2VwAyEARNjg3Nn8H6/aBg1unwGjkUTcrdTxERNefVaqU8cFu0s=
-----END PUBLIC KEY-----
EOF
a=tetrapod-linux
openssl pkeyutl -verify -pubin -inkey colony-release.pub -rawin -in "$a" -sigfile "$a.sig"
openssl pkeyutl -verify -pubin -inkey colony-release.pub -rawin -in "$a.meta" -sigfile "$a.meta.sig"
cat "$a.meta"     # version=<tag>, asset=<file name>, sha256=<digest>
sha256sum "$a"    # the digest must equal the sha256 line
```

How releases are built, signed and published:
[design/releases.md](https://github.com/Project-Colony/Project-Colony-Resources/blob/main/design/releases.md#5-signing).

## Privacy

Tetrapod sends no telemetry, no analytics and no crash reports. It connects to
no server. It talks to the devices of your local network, encrypted (TLS). It
refuses a device that has encryption switched off.

Each device it finds learns the name of this computer, its system ("Linux",
"Windows" or "macOS") and the fingerprint of its certificate, as the protocol asks.
Files and texts go to the device you chose, after its certificate was checked and its
user accepted.

The rest stays on this computer: the certificate and its key, the known devices, the
names of the files exchanged with them, what waits to leave, your preferences and a log.
Texts and PINs are never written on the disk. Every item and its place is in
[docs/guide/privacy.md](docs/guide/privacy.md).

This program will not transfer any information to other networked systems
unless specifically requested by the user or the person installing or operating
it.

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).

The pictures in [crates/tetrapod-scene](crates/tetrapod-scene) come from the Blender
files and scripts in [art](art), under the same licence. The thin letters of the titles are
JetBrains Mono Light and ExtraLight, under the SIL Open Font License
([OFL.txt](crates/tetrapod/assets/fonts/OFL.txt)).

[crates/tetrapod-localsend](crates/tetrapod-localsend) is a copy of the Rust
core of [LocalSend](https://github.com/localsend/localsend), under the Apache
License 2.0. [UPSTREAM.md](crates/tetrapod-localsend/UPSTREAM.md) says which
version it is and what was changed.

[crates/smithay-clipboard](crates/smithay-clipboard) is a copy of
[smithay-clipboard](https://github.com/Smithay/smithay-clipboard), under the MIT
license, with a change that lets files be dropped under Wayland. See its
[UPSTREAM.md](crates/smithay-clipboard/UPSTREAM.md).
