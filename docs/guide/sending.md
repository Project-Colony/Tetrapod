# Sending

## Choosing what leaves

- Drop files or folders on the plate of a device. A known device gets them at once. For an
  unknown one, Tetrapod asks first and shows its code.
- Drop them elsewhere in the window, on the ring of light for instance: they wait for the
  device you click next. The top left of the window then says how many files there are and
  their size, the ramp of the ship comes down and the photos lie on the ground. Several drops
  add up.
- The footer has Files, Folder, Text and Paste. `Ctrl+O`, `Ctrl+Shift+O`, `Ctrl+T` and `Ctrl+V`
  do the same. A press on the ring also opens the file picker. On macOS, Cmd takes the place
  of Ctrl.
- A text or a link works too. On a device it leaves as a text, elsewhere it goes to the panel
  where you write one.

![Five files held over the plate of the phone, which turns amber. The ramp of the ship is down and the photos lie on the ground](../../assets/screenshots/drop.jpg)

Dropping on a device needs Wayland. On X11, Windows and macOS, Tetrapod is told of the files
and not of the place: they wait at the top left, then you click a device.

A drop of about 15,000 files or more is refused with a message. So is a text above 1 MB.
Drop the folder that holds the files instead, or save the text in a file.

`Ctrl+V` takes files copied in the file manager, a picture or a text. A picture becomes a
PNG named after the date. A text that is the path of a file adds this file, with a link to
send the text instead.

In Preferences, General, a box adds "Send with Tetrapod" to the Scripts menu of Nautilus.

## Looking at it before it leaves

A click on the number of files at the top left opens the list. Each file and folder has a
cross that takes it out. `Ctrl+Z` puts it back.

![The list of what is about to leave, in the panel on the right: four items. A line offers to leave node_modules here](../../assets/screenshots/parcel.jpg)

- The list gives the weight of `node_modules`, `.git` and the `target` of a Rust project.
  You can leave them here.
- Keys and passwords are named and need a second answer: `.ssh`, `.gnupg`, `.env`,
  private keys, password databases and Lilypad vaults. A quick Enter answers no.

Two devices or more: Shift+click, or Shift+Enter, picks them. A click on one of them sends
to all. Two transfers run at once, the others wait.

If the other device has a PIN, Tetrapod asks you for it.

During a transfer the computer stays awake, with one logind lock on Linux. The screen still
locks.

## While files travel

Once the other device accepts, the ship takes off and the window shows it from above, flying
toward the light of the device. The figure is the part that arrived. Beside it are the speed,
the time left and Cancel. Two transfers run at once, each with its column and its ship; those
that wait their turn are on the line "Next". "Send something else" goes back to the plates.
A press on the plate of the device brings the journey back.

![Files on their way to two devices: the two ships seen from above, with the light of each device and its progress](../../assets/screenshots/flight.jpg)

## A device that is away, or a transfer that is cut

Click a known device that is away and the files wait for it. "2 waiting" in the footer opens
them, one plate for each device in front of the crates of the ship. They leave when it calls
this computer or answers the question that Tetrapod sends to its last addresses every
30 seconds. On a phone, LocalSend has to be open for that.

A parcel is kept for 7 days, then Tetrapod asks once whether it still has to go. Only its
paths are kept, so the files are read when they leave. Those that changed go as they are
then. They are named. So are those that are gone.

![What waits: the phone, cut at 62 %, with Try now and Cancel. A laptop seen 20 hours ago, whose parcel is kept 7 days](../../assets/screenshots/waiting.jpg)

| What happens | What Tetrapod does |
|---|---|
| The connection breaks, or nothing moves for 60 seconds | Tries again when the device answers, with the files it has not confirmed. After a try that brings nothing over it waits 30 seconds, then 2 and 10 minutes |
| The device receives something else | Tries every 15 seconds for 10 minutes |
| The device still waits for the rest of a cut transfer: this computer has another address now, or its answer was lost in the cut | Says so: its receiving screen has to be closed |
| The user of the device refuses or cancels | Stops. You can send again |
| You cancel while the device is away | Tells the device as soon as it answers and before it offers anything else, also after a restart |
| The device wants a PIN | Asks you, three times at most. The PIN is never written on the disk |
| The device no longer listens, after wrong PINs | Tries every minute for 10 minutes. Its app has to be started again |
| Its user does not answer | Asks four times in all, for 5 minutes each |

A file that was cut in the middle starts again from its beginning, because the protocol sends
whole files. If the connection breaks between the last byte of a file and its confirmation,
that file is offered again. Another Tetrapod knows it and leaves it. LocalSend saves it a
second time.

At the end there is one result for the whole parcel: what arrived, the files that did not with
the reason for each. One button tries those again.

Files that wait for a device are not sent to it twice: one more click on it opens its panel. They
can still be sent to another device.

A text also waits, but only as long as Tetrapod runs, since texts are never written on the disk.
If you cancel it, it goes back to the panel where you wrote it.

## Sending the same again

The panel of a known device lists the last 50 exchanges with it: names, sizes and how each one
ended. From there you can send one again, open its folder or copy its files. Texts are not in
the list. "Clear" empties it. Preferences, Devices can switch it off.
