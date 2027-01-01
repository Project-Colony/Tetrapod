# Installing Tetrapod

## Through Colony

Install [Colony](https://github.com/Project-Colony/Colony), open the Network category and install
Tetrapod. Colony checks the signature of the file before it installs it. It offers the updates later.

## One file for each system

Each file of the [latest release](https://github.com/Project-Colony/Tetrapod/releases/latest) is the
whole program. There is no installer.

| System | File |
|---|---|
| Linux (x86_64) | `tetrapod-linux` |
| Windows (x86_64) | `tetrapod-windows.exe` |
| macOS (Apple Silicon) | `tetrapod-macos` |
| macOS (Intel) | `tetrapod-macos-x86` |

On Linux, make the file executable and start it:

```bash
chmod +x tetrapod-linux && ./tetrapod-linux
```

It needs glibc 2.39 or newer, as in Ubuntu 24.04, Debian 13 and Fedora 40. Put the file where it will
stay before you choose to start it with the session.

On macOS, make the file executable and take the download mark off before you start it. On an Intel
Mac, use `tetrapod-macos-x86`.

```bash
chmod +x tetrapod-macos
xattr -d com.apple.quarantine tetrapod-macos
./tetrapod-macos
```

On Windows, start `tetrapod-windows.exe`. If SmartScreen shows "Windows protected your PC", click
More info, then Run anyway.

The files carry the signatures of Project Colony, described below. Apple and Microsoft have not
signed them, which is why macOS and Windows warn at the first start.

To build Tetrapod yourself, you need Rust 1.100 or newer. Linux also needs a C compiler. The steps
are in [Building and testing](../internals/building.md).

## What each system has

- Dropping files on the plate of a device needs Wayland. On X11, Windows and macOS the dropped files
  join the list at the top left of the window, then you click a device.
- The icon beside the clock, the notifications and the start with the session are on Linux. Without
  the icon, closing the window quits Tetrapod. This is always the case on Windows and macOS.
- Hyprland, Sway and niri do not read the autostart folder by themselves. Preferences then shows the
  line to add to their configuration.
- The scene moves with Vulkan, Metal or DirectX 12. Otherwise each scene is a still picture, as
  [The window](window.md#the-scene) explains.

## What was tried

The tests send, refuse, cut and forge transfers between two copies of the engine on one machine.
They also draw every screen without a display. They run on Linux and Windows for each pull request.
macOS runs them once a change is merged.

On Linux the whole program was also used in a sandbox. There it exchanged files with LocalSend's own
command line (1.19.1) in both directions. On a Hyprland without a screen, files were dragged to it
from Nautilus, a link and a text from Chromium. On X11 a file was dragged from Nautilus, through
Xwayland. The notifications and the icon beside the clock were played by scripts. On Windows and
macOS, dropping was tested with simulated events.

Not tried yet: a phone, a real firewall, the file picker, the notifications of a desktop, KDE
Plasma. An [issue](https://github.com/Project-Colony/Tetrapod/issues) with what you see there helps.

## Checking a download

Every file of a release is signed by the Project Colony organisation in CI, never on a developer
machine. It comes with three more files:

| File | What it is |
|---|---|
| `<asset>.sig` | an ed25519 signature over the asset, made with the organisation's release key |
| `<asset>.meta` | three lines binding the asset to its file name, its sha256 and the release version |
| `<asset>.meta.sig` | an ed25519 signature over the `.meta` |

The private key is an organisation secret. Only the shared
[sign-and-publish workflow](https://github.com/Project-Colony/Project-Colony-Resources/blob/main/.github/workflows/sign-and-publish.yml)
uses it, in a job that builds nothing. The jobs that compile Tetrapod never see it. Colony checks all
three files before it installs or updates Tetrapod. It refuses a release older than the one installed.

To check a download yourself with OpenSSL 3 (the same commands work for every asset):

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
