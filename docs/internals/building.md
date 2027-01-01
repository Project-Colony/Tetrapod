# Building and testing

```bash
git clone https://github.com/Project-Colony/Tetrapod
cd Tetrapod
cargo build --release
```

Requires Rust 1.100 or newer. The binary is `target/release/tetrapod` (`tetrapod.exe` on Windows).

On Linux you also need a C compiler (gcc or clang) and no development package: Wayland, X11 and the
graphics drivers are loaded when the program starts.

Before you open a pull request, run what CI runs:

```bash
cargo fmt --package tetrapod --package tetrapod-scene --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
```

`--package` is there because `crates/tetrapod-localsend` stays as LocalSend wrote it.

Three more tests start the program itself and call the devices of the network:
`cargo test --test engine program:: -- --ignored --test-threads 1`.

The tests draw every screen without a display. To look at the pictures, name a folder that exists:
`TETRAPOD_SHOTS=/some/folder cargo test shots`. They draw with the processor, which shows each scene as a
still. `TETRAPOD_RENDERER=wgpu` draws them on the graphics card instead (with `WGPU_BACKEND=vulkan` on Linux):
the scene then moves. A few tests run only there, such as the one that measures the texts over the moving
scene.

## Where things are

| | |
|---|---|
| `crates/tetrapod/src/engine` | everything without a window: finding devices, sending, receiving. A test refuses iced, D-Bus and the like in it |
| `crates/tetrapod/src/app` | the state of the window and what each control does |
| `crates/tetrapod/src/screens`, `ui` | the drawing |
| `crates/tetrapod/src/desktop`, `computer` | the notifications, the icon beside the clock, the clipboard, firewalld, logind |
| `crates/tetrapod-localsend` | LocalSend's core, copied |
| `crates/tetrapod-scene` | the pictures of the ship and its world: where each one lies, where it goes in a window |
| `art` | the Blender files and scripts that render those pictures |
| `crates/smithay-clipboard` | the Wayland clipboard that iced uses, changed so that it tells of files dragged over the window |

The rest is in the
[contributing guide](https://github.com/Project-Colony/.github/blob/main/CONTRIBUTING.md) that every Project
Colony repository shares.
