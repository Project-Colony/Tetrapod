# Command line

```bash
tetrapod send FILE...                       # puts them in the window
tetrapod send --to "My phone" FILE...       # sends and waits for the end
tetrapod send --to "My phone" --later FILE...
tetrapod status [--json]
```

`--to` takes the name of a known device or its four-character code. It uses the Tetrapod that runs. When
none does, it sends by itself, without a window and without a desktop. It refuses what others try to send
meanwhile. It leaves alone the files that already wait for the window. `Ctrl+C` cancels.

A device that does not answer within 8 seconds ends the command with code 3. Once it has answered, the
command waits for it as long as it takes. If you open the window during such a wait, the window goes on with
the files and the command follows them there. While files are travelling, the window opens when they are done.
A notification says so.

`--later` puts the files in the outbox and ends. They leave when a Tetrapod with its window or its icon runs
and the device is there. If they cannot be written down, the command says why and ends with code 1.

Keys and passwords stop the command, which lists them and ends with code 1. `--yes-secrets` sends them.

`status` lists the known devices and the transfers. When no Tetrapod runs, it lists what waits in the outbox.
In JSON, `here` is then `null`.

| Exit code | Meaning |
|---|---|
| 0 | every file arrived, or the device needed none |
| 1 | nothing arrived |
| 2 | the device refused |
| 3 | no known device has this name, or it did not answer |
| 4 | a part arrived |
| 5 | several known devices have this name. Their codes are listed |
| 64 | the command line is wrong |

`tetrapod --background` starts without a window, to receive files. `tetrapod show` brings the window forward.
