# Tetrapod documentation

## Using Tetrapod

| | |
|---|---|
| [guide/install.md](guide/install.md) | the file for each system, the first start, what each system has, what was tried, checking a download |
| [guide/finding-devices.md](guide/finding-devices.md) | why a device is not there, what the firewall has to let in |
| [guide/sending.md](guide/sending.md) | dropping, choosing and pasting files, a device that is away, a transfer that is cut |
| [guide/receiving.md](guide/receiving.md) | who can send, where files go, the same folder sent again |
| [guide/window.md](guide/window.md) | the scene and what it needs, Preferences, the keyboard |
| [guide/command-line.md](guide/command-line.md) | `tetrapod send`, `tetrapod status` and their exit codes |
| [guide/privacy.md](guide/privacy.md) | each thing that is stored or sent and where |

## Reading the code

| | |
|---|---|
| [internals/building.md](internals/building.md) | building, the tests, the pictures they draw |
| [../crates/tetrapod-localsend/UPSTREAM.md](../crates/tetrapod-localsend/UPSTREAM.md) | the copy of LocalSend's core |
| [../crates/smithay-clipboard/UPSTREAM.md](../crates/smithay-clipboard/UPSTREAM.md) | the copy of the Wayland clipboard, changed so that files can be dropped |

## Tetrapod and LocalSend

A phone and a computer that both have the [LocalSend](https://localsend.org) app can already
exchange files. Tetrapod replaces the computer's side only. It speaks the LocalSend protocol (v2)
and is a separate project from LocalSend. Beside LocalSend 1.19 it differs on these points:

- Devices, files and progress are on one screen. Each device is a metal plate under a landed ship.
  You drop files on a plate or click it. Once the other device takes them, the ship flies to it. The
  window shows the speed and what is left.
- When a device is not found or cannot send, one sentence says why and what to do
  ([Finding devices](guide/finding-devices.md)). LocalSend 1.19 does not mention the firewall
  ([open request](https://github.com/localsend/localsend/issues/3172)).
- Files for a device that is away wait for it. A transfer that was cut goes on with the files that
  had not arrived ([Sending](guide/sending.md#a-device-that-is-away-or-a-transfer-that-is-cut)).
  LocalSend 1.19 has neither ([sending later](https://github.com/localsend/localsend/issues/2201),
  [resuming](https://github.com/localsend/localsend/issues/1191)).
- A stranger that takes the name of a device you know is shown in red, because devices are told
  apart by their certificate.
