# Privacy

Tetrapod sends no telemetry, no analytics and no crash reports. It connects to no server. It
talks to the devices of your local network, encrypted (TLS). It refuses a device that has
encryption switched off. Texts and PINs are never written on the disk.

| Data | Stored or sent | Where and why |
|---|---|---|
| The name of this computer, "Linux", "Windows" or "macOS", then the fingerprint of its certificate | sent on the local network | in each announcement and to each device it finds, as the protocol asks: other devices show them |
| Files and texts you send | sent to the device you chose | after its certificate was checked and its user accepted |
| Files you receive | stored on this computer | the download folder, or the one you choose |
| Texts you receive | in memory only | gone when Tetrapod closes |
| The certificate of this computer and its key | stored on this computer | `identity.json` in the data folder, readable by you only. Other devices recognise this computer by it |
| Known devices and those you added by address: name, certificate fingerprint, place in the row of plates, last addresses, when each one worked, its folder, how it is accepted, whether it completes its folders and what it sent without a question in the last 24 hours | stored on this computer | `known.json` in the data folder, readable by you only |
| The last 50 exchanges with each known device: names, sizes, dates, results and the paths here. Never a text | stored on this computer | the `exchanges` folder in the data folder, readable by you only. "Clear" on the card empties a list, Preferences, Devices switches it off and erases all of them |
| What each device sent: path, size, date and SHA-256 of the files, with the place where they are | stored on this computer | `received` and `folders.json` in the data folder, readable by you only, to know a file that is offered again and where the rest of a cut transfer goes. At most about 120,000 files for each device. "Forget this device" removes its lists and leaves the files |
| Parcels that wait or were cut: the device, the paths, sizes and dates of the files, which ones arrived, the names of the keys you agreed to send | stored on this computer | the `outbox` folder in the data folder, readable by you only, until the parcel arrives or you cancel it. Never a text or a PIN |
| Pictures you pasted | stored on this computer | the `pasted` folder in the data folder, readable by you only. Removed after 7 days, at the next start |
| Hidden folders of unfinished transfers | stored on this computer | `unfinished.json` in the data folder, to remove them after a crash |
| The firewall commands you copied: zone, local network and port | stored on this computer | `firewall.json` in the data folder, readable by you only, to show how to undo them. The last 8 rules |
| What is in the clipboard | read on this computer | only when you press Ctrl+V or Paste |
| What is dragged over the window | read on this computer | when it comes over the window, before you let go of it. Forgotten when it leaves |
| The icon of the program | stored on this computer | `icon.png` in the data folder: a notification and the entry below read it from a file |
| An entry to start with the session | stored on this computer | `~/.config/autostart/tetrapod.desktop`, only while you ask for it in Preferences |
| An entry in the menu of Nautilus | stored on this computer | `~/.local/share/nautilus/scripts/`, only while you ask for it in Preferences |
| The report for a request for help | copied when you press its button | nothing is sent. The clipboard has the only copy |
| Your preferences | stored on this computer | `preferences/preferences.json` in the config folder, written when you change one and read at launch |
| Log | stored on this computer | `tetrapod.log` in the data folder: the version, then warnings and errors, which can hold local addresses. Never a PIN or a text. Each launch starts the file over. It stops at 10 MB |

| Platform | Config folder | Data folder |
|---|---|---|
| Linux | `~/.config/Colony/Tetrapod/` | `~/.local/share/Colony/Tetrapod/` |
| Windows | `%LOCALAPPDATA%\Colony\Tetrapod\` | the same |
| macOS | `~/Library/Application Support/Colony/Tetrapod/` | the same |

The About category of Preferences shows both paths. Delete the preferences file to go back to the
defaults. Delete `identity.json` only if you want to be a new computer for every device.
