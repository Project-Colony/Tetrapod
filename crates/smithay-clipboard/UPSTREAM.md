# smithay-clipboard 0.7.3, with drags

This is a copy of [smithay-clipboard](https://github.com/Smithay/smithay-clipboard)
0.7.3, commit 26c2f53f15f6bdc4f41a442d0ae2c2d63bbc617c, under the MIT license
(see [LICENSE](LICENSE)). The examples and the CI of the original are left out.

iced 0.14 uses it for the clipboard under Wayland. The `[patch.crates-io]` table
of the workspace puts this copy in the place of the original.

## Why there is a copy

winit 0.30 does not report files dropped on a window under Wayland. A second
connection to the compositor's data device is not a way around it: Hyprland sends
the drags and the clipboard to the first data device of a program only, so either
drops or pasting would stop. smithay-clipboard has that first data device and
receives the drags, with functions that do nothing.

## What was changed

- `src/drag.rs` is new: it accepts files and texts, reads them (1 MiB and 10
  seconds at most) and tells a listener.
- `src/state.rs`: the four functions about drags call it, and each data device is
  counted, so that the listener knows whether drops can come.
- `src/lib.rs`: the module is public.
- `Cargo.toml` is written by hand, without the examples.

## When to remove it

iced on winit 0.31 or newer reports drops by itself
([winit 4729](https://github.com/rust-windowing/winit/pull/4729)). Then remove
this folder, the patch in the `Cargo.toml` of the workspace and
`desktop/drops.rs`.

Until then, for each new release of smithay-clipboard that iced takes: compare
`src/state.rs` with the new one, copy it, and make the changes above again. Cargo
warns that the patch is not used when the versions no longer agree.
