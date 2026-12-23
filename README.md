<div align="center">

# Tetrapod

**File transfer between devices on the same local network.**

</div>

[![License: GPL-3.0-or-later](https://img.shields.io/badge/License-GPL--3.0--or--later-blue.svg)](LICENSE)
[![Platforms](https://img.shields.io/badge/platforms-linux%20%7C%20windows%20%7C%20macOS-lightgrey)](#installation)

Tetrapod sends and receives files between the computers and phones on your
network, without an account or a server in between. It speaks the LocalSend
protocol (v2), so a phone that has the LocalSend app, 1.18 or newer, needs
nothing else. Tetrapod is a separate project from LocalSend.

> **Status:** 0.1.0 is not released yet, and nobody has used it on a real desktop
> or with a phone so far. The tests send, refuse, cut and forge transfers between
> two copies of the engine on one machine, and draw every screen without a
> display. They run on Linux and Windows for each pull request, and on macOS after
> the merge. On Linux the finished program has also been run whole in a sandbox,
> where it exchanged files with LocalSend's own command line (1.19.1) in both
> directions, with stand-ins for the desktop, the notifications and the icon
> beside the clock. Pictures of its screens were drawn on an NVIDIA card. Not
> tried yet: a real phone, a real firewall, the file picker, the notifications of
> a real desktop, a file copied in a real file manager.

![The radar: this computer in the middle, files on their way to a phone, and a laptop that asks to send photos.zip](assets/screenshots/radar.png)

## Why Tetrapod

A phone and a computer that both have the
[LocalSend](https://localsend.org) app can already exchange files. Tetrapod
replaces the computer's side only, and differs on these points:

- When a device is not found or cannot send, one sentence says why, and what to
  do: no network, the port taken by another program, firewalld, a VPN, or a phone
  with its encryption off. LocalSend 1.19 does not mention the firewall
  ([open request](https://github.com/localsend/localsend/issues/3172)).
- A stranger that takes the name of a device you know is shown in red, because
  devices are told apart by their certificate.
- Devices, files and progress are on one screen: you click the device, and its
  ring fills.
- Files for a device that is away wait for it, and a transfer that was cut goes
  on with the files that had not arrived. LocalSend 1.19 has neither
  ([sending later](https://github.com/localsend/localsend/issues/2201),
  [resuming](https://github.com/localsend/localsend/issues/1191)).

## What it does

- Shows this computer in the middle and the devices around it. A known device
  has a full outline, an unknown one a dashed outline and the first four
  characters of its certificate. Click a known device and the files leave. The
  ring around it is the progress. An unknown device first shows its card.
- Finds devices in stages. It calls out by multicast and asks at the addresses of
  the known devices. When nobody has answered after 5 seconds, or when a firewall
  may keep the answers out, it tries the addresses of your network, 253 on most
  home networks. This last stage goes out, so it works behind a firewall that lets
  nothing in. It runs only with the window open, on private networks, at most once
  an hour for each network and each time you press F5. A `/16` network is not
  tried whole: only the 253 addresses around this computer.
- Adds a device by its address, with the circle marked + on the outer ring: an
  IPv4 or IPv6 address, a host name, a Tailscale address, or `#24` as LocalSend
  writes it. The device stays on the radar, tied to the certificate it showed.
- Keeps each known device at the same place. One that is away is faded, with the
  time it was last seen. When there are more devices than places (8 in the default
  window), the unknown ones share a circle with their number.
- Searches again by itself within 5 seconds when the computer wakes up or changes
  network, and every two and a half minutes while the window is open.
- Sends files, whole folders or a text, with speed, time left and cancel. Asks
  for the PIN when the other device has one. Add files with the file picker, with
  Ctrl+V after a copy in the file manager, or with `tetrapod send FILE...`.
- Sends to several devices: Shift+click, or Shift+Enter, picks them, then a click
  on one of them sends to all. Two transfers run at once, the others wait.
- Keeps the computer awake during a transfer, with one logind lock on Linux. The
  screen still locks.
- Receives after you accept, in the window or with the two buttons of the
  notification. The card can show each file with a box to tick, the real folder
  and what stays free on the disk. Without an answer for 3 minutes the request is
  refused, so that other devices can ask, and stays on screen as missed. The card
  counts down the last minute.
- Takes only the new files when a device sends the same folder again, and never
  replaces one: a second `photo.jpg` becomes `photo (1).jpg`.
- Shows a text from a known device at once. One from a stranger stays hidden until
  you ask for it. A link in it is shown whole, with the name of its site, and only
  `http` and `https` can be opened.
- After a transfer, shows the files selected in the file manager, copies them, or
  copies their paths.
- Recognises a device by its certificate. Another device that takes the name of
  a known one is shown in red, and is always asked about, even if it is a known
  device itself. Names that look the same because they use letters of another
  alphabet count as the same name.
- Shows on the card of a device its whole fingerprint, and for each of its
  addresses when it last answered and when it last reached this computer.
- Writes a report to paste in a request for help. It holds versions, kinds of
  network cards and devices, dates and the last events. Names, addresses and
  fingerprints are left out, and you read it before you copy it.
- On Linux, keeps receiving when the window is closed, with an icon beside the
  clock, and can start with the session (Preferences, General).

![No device found: what to do on the phone, a word about the firewall, and links to search again, to add an address and to write a report](assets/screenshots/nobody.png)

A click on the program's name opens Preferences: who can send, the folders and the
size limits, the known devices, the port, the start with the session, the Colony
themes, text size, high contrast, a dyslexia-friendly font, reduced motion, and
English or French.

What a sender cannot do: write outside the folder, whatever the name it sends or
the links that lie there; fill the disk (the transfer stops when less than 1 GB
would stay free, which is checked before it starts, at each file and every 64 MB);
send more than 10,000 files at once; keep the place by staying silent for more than
60 seconds; bring its card back again and again; put anything in a `.git` folder,
since git runs programs from there.
Received files are never opened, unpacked or made executable.

### The same folder again

![A phone offers its Camera folder a second time: 312 files are here already, 14 are new, and they can join the folder of the first time](assets/screenshots/request.png)

A file is known when the same device sent it before with the same path and size,
and with the same date or the same SHA-256, and the file saved then is still there,
unchanged. A copy in another folder does not count. Known files are left out, and
one click takes them again. When everything is known, nobody is asked and nothing
travels. A file without a date and without a checksum always counts as new.

When a device is accepted without a question, the notification and the result say
how many files were left out. "Take all again" on the result then takes the next
offer of that device whole, in a new folder, if it comes within 10 minutes.

A received folder is a new one: `Camera`, then `Camera (1)`. You can choose to
complete the first one instead, on the card of the request, and for the next times
on the card of the device or in Preferences. When you accept a device without a
question from now on, completing is preselected beside that choice, since each day
of photos would otherwise get a folder of its own. Tetrapod then adds files and
replaces none. It only completes a folder that it made for the same device. Files
that would go through a link, into a hidden folder or into a Git repository get a
new folder.

The rest of a transfer that was cut goes on in the same folder without another
question, for 7 days, if it holds nothing but files you had accepted. Other
transfers of the same device in between change nothing, and neither does a crash of
this computer. The last 10 cut transfers of each device are kept.

### Who comes in

| What you choose | What it means |
|---|---|
| Who can send | Everyone with your agreement, known devices, or nobody. The icon beside the clock opens the door to everyone for 10 minutes, and it closes by itself, also after a restart. A guest let in that way stays unknown unless you tick the box that keeps it |
| For each device | Accept without asking: never, for 24 hours, for 30 days or always |
| Limits without a question | 5 GB for one transfer and 20 GB in 24 hours for each device. Above them you are asked. You can change both |
| Where files go | The download folder, another one for a device, and one for each kind of file, such as `cbz`. This last rule is only for files sent without a folder |

A device that you refuse twice within 10 minutes is not heard for the next 10. For a
stranger, leaving before the answer or getting none counts as a refusal too. It is
told by its certificate and its address, so a new certificate does not help it. The
card of the device says so and has a link that ends the silence.

A device becomes known when you accept its files or when it accepts yours. Reading a
text from a stranger does not make it known. A device that has the name of a known one is asked about every time.

### A device that is away, or a transfer that is cut

Click a known device that is away and the files wait on the middle ring. They
leave when it calls this computer or answers the question that Tetrapod sends to
its last addresses every 30 seconds. On a phone, LocalSend has to be open for
that. A parcel is kept for 7 days, then Tetrapod asks once whether it still has to
go. Only its paths are kept, so the files are read when they leave: those that
changed go as they are then and are named, those that are gone are named too.

![A phone that is away: the ring shows that 62% had arrived, and the card says what happens to the rest](assets/screenshots/waiting.png)

| What happens | What Tetrapod does |
|---|---|
| The connection breaks, or nothing moves for 60 seconds | Tries again when the device answers, with the files it has not confirmed. After a try that brings nothing over it waits 30 seconds, then 2 and 10 minutes |
| The device receives something else | Tries every 15 seconds for 10 minutes |
| The device still waits for the rest of a cut transfer: this computer has another address now, or its answer was lost in the cut | Says so: its receiving screen has to be closed |
| The user of the device refuses or cancels | Stops. You can send again |
| You cancel while the device is away | Tells the device as soon as it answers, and before it offers anything else, also after a restart |
| The device wants a PIN | Asks you, three times at most. The PIN is never written on the disk |
| The device no longer listens, after wrong PINs | Tries every minute for 10 minutes. Its app has to be started again |
| Its user does not answer | Asks four times in all, for 5 minutes each |

A file that was cut in the middle starts again from its beginning, because the
protocol sends whole files. If the connection breaks between the last byte of a
file and its confirmation, that file is offered again. Another Tetrapod knows it and
leaves it; LocalSend saves it a second time.

At the end there is one result for the whole parcel: what arrived, the files that
did not with the reason for each, and one button that tries those again.

Files that wait for a device are not sent to it twice: one more click on it opens
its card. They can still be sent to another device.

A text also waits, but only as long as Tetrapod runs, since texts are never
written on the disk. If you cancel it, it goes back to the card where you wrote it.

### Command line

```bash
tetrapod send FILE...                       # puts them in the window
tetrapod send --to "My phone" FILE...       # sends, and waits for the end
tetrapod send --to "My phone" --later FILE...
tetrapod status [--json]
```

`--to` takes the name of a known device or its four-character code. It uses the
Tetrapod that runs. When none does, it sends by itself, without a window and
without a desktop, and refuses what others try to send meanwhile. It leaves alone
the files that already wait for the window. Ctrl+C cancels.

A device that does not answer within 8 seconds ends the command with code 3. Once
it has answered, the command waits for it as long as it takes. If you open the
window during such a wait, the window goes on with the files and the command
follows them there. While files are travelling, the window opens when they are
done, and a notification says so.

`--later` puts the files in the outbox and ends. They leave when a Tetrapod with
its window or its icon runs and the device is there. If they cannot be written
down, the command says why and ends with code 1.

`status` lists the known devices and the transfers. When no Tetrapod runs, it
lists what waits in the outbox; in JSON, `here` is then `null`.

| Exit code | Meaning |
|---|---|
| 0 | every file arrived, or the device needed none |
| 1 | nothing arrived |
| 2 | the device refused |
| 3 | no known device has this name, or it did not answer |
| 4 | a part arrived |
| 5 | several known devices have this name; their codes are listed |
| 64 | the command line is wrong |

### Firewall

To receive, other devices must reach port 53317 in TCP and UDP. With firewalld,
Tetrapod shows the commands that open it for your local network only, and those
that undo them. It does not run them. They cover IPv4. For another firewall, open
the port by hand.

Tetrapod cannot see whether the port is open: asking firewalld opens a password
window. It says "probably" when firewalld runs, a device of the local network
answers this computer and none has ever reached it on this network and this port.
The warning goes away when one does. A program on the same computer, a container
or a device behind a VPN does not count, since the firewall treats them
differently. While the commands are on screen, Tetrapod calls the devices every
8 seconds, so you see at once whether they worked.

The commands you copied are remembered. After a change of port or of network, the
ones that undo them are still listed.

When another program such as LocalSend already has the port, Tetrapod takes it as
soon as it is free, or listens on another one if you ask.

### Limits

- Files dropped on the window are ignored under Wayland, because iced 0.14 does
  not report them. The window says so. X11, Windows and macOS report them,
  which was tested only with simulated events.
- The icon beside the clock, the notifications and the start with the session
  exist on Linux only. Without the icon, closing the window quits.
- Hyprland, Sway and niri do not read the autostart folder by themselves.
  Preferences then shows the line to add to their configuration.
- The window needs Vulkan, Metal or DirectX 12. Without them it is drawn by the
  processor, because iced leaves shapes out with OpenGL. `WGPU_BACKEND` overrides
  this.

## Installation

There is nothing to install yet, neither in
[Colony](https://github.com/Project-Colony/Colony) nor on the releases page. Until
the first release, build it from source.

### Build from source

```bash
git clone https://github.com/Project-Colony/Tetrapod
cd Tetrapod
cargo build --release
```

Requires Rust 1.100 or newer. The binary is `target/release/tetrapod`
(`tetrapod.exe` on Windows).

On Linux you also need a C compiler (gcc or clang), and no development package:
Wayland, X11 and the graphics drivers are loaded when the program starts.

Before you open a pull request, run what CI runs:

```bash
cargo fmt --package tetrapod --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
```

Three more tests start the program itself and call the devices of the network:
`cargo test --test engine program:: -- --ignored --test-threads 1`.

The tests draw every screen without a display. To look at the pictures, name a
folder that exists: `TETRAPOD_SHOTS=/some/folder cargo test shots`.

The rest is in the
[contributing guide](https://github.com/Project-Colony/.github/blob/main/CONTRIBUTING.md)
that every Project Colony repository shares.

## Code signing policy

No release exists yet. When one does, every asset on its page is signed by the
Project Colony organisation in CI, never on a developer machine, and comes with
three more files:

| File | What it is |
|---|---|
| `<asset>.sig` | an ed25519 signature over the asset, made with the organisation's release key |
| `<asset>.meta` | three lines binding the asset to its file name, its sha256 and the release version |
| `<asset>.meta.sig` | an ed25519 signature over the `.meta` |

The private key is an organisation secret, used only by the shared
[sign-and-publish workflow](https://github.com/Project-Colony/Project-Colony-Resources/blob/main/.github/workflows/sign-and-publish.yml)
in a job that builds nothing; the jobs that compile Tetrapod never see it.
Colony checks all three files before it installs or updates Tetrapod, and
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

Tetrapod sends no telemetry, no analytics and no crash reports, and connects to
no server. It talks to the devices of your local network, encrypted (TLS), and
refuses a device that has encryption switched off.

| Data | Stored or sent | Where, and why |
|---|---|---|
| The name of this computer, "Linux", "Windows" or "macOS", and the fingerprint of its certificate | sent on the local network | in each announcement and to each device it finds, as the protocol asks: other devices show them |
| Files and texts you send | sent to the device you chose | after its certificate was checked and its user accepted |
| Files you receive | stored on this computer | the download folder, or the one you choose |
| Texts you receive | in memory only | gone when Tetrapod closes |
| The certificate of this computer and its key | stored on this computer | `identity.json` in the data folder, readable by you only. Other devices recognise this computer by it |
| Known devices and those you added by address: name, certificate fingerprint, place on the radar, last addresses, when each one worked, its folder, how it is accepted, whether it completes its folders and what it sent without a question in the last 24 hours | stored on this computer | `known.json` in the data folder, readable by you only |
| The firewall commands you copied: zone, local network and port | stored on this computer | `firewall.json` in the data folder, readable by you only, to show how to undo them. The last 8 rules |
| What each device sent: path, size, date and SHA-256 of the files, and where they are | stored on this computer | `received` and `folders.json` in the data folder, readable by you only, to know a file that is offered again and where the rest of a cut transfer goes. At most about 120,000 files for each device. "Forget this device" removes its lists and leaves the files |
| Parcels that wait or were cut: the device, the paths, sizes and dates of the files, and which ones arrived | stored on this computer | the `outbox` folder in the data folder, readable by you only, until the parcel arrives or you cancel it. Never a text or a PIN |
| Hidden folders of unfinished transfers | stored on this computer | `unfinished.json` in the data folder, to remove them after a crash |
| Files or text in the clipboard | read on this computer | only when you press Ctrl+V or Paste |
| An entry to start with the session | stored on this computer | `~/.config/autostart/tetrapod.desktop`, only while you ask for it in Preferences |
| The report for a request for help | copied when you press its button | nothing is sent, and the clipboard is the only copy |
| Your preferences | stored on this computer | `preferences/preferences.json` in the config folder, written when you change one and read at launch |
| Log | stored on this computer | `tetrapod.log` in the data folder: the version, then warnings and errors, which can hold local addresses. Never a PIN or a text. Each launch starts the file over |

| Platform | Config folder | Data folder |
|---|---|---|
| Linux | `~/.config/Colony/Tetrapod/` | `~/.local/share/Colony/Tetrapod/` |
| Windows | `%LOCALAPPDATA%\Colony\Tetrapod\` | the same |
| macOS | `~/Library/Application Support/Colony/Tetrapod/` | the same |

The About category of Preferences shows both paths. Delete the preferences file
to go back to the defaults. Delete `identity.json` only if you want to be a new
computer for every device.

This program will not transfer any information to other networked systems
unless specifically requested by the user or the person installing or operating
it.

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).

[crates/tetrapod-localsend](crates/tetrapod-localsend) is a copy of the Rust
core of [LocalSend](https://github.com/localsend/localsend), under the Apache
License 2.0. [UPSTREAM.md](crates/tetrapod-localsend/UPSTREAM.md) says which
version it is and what was changed.
