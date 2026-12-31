# Sending

## Choosing what leaves

- Drop files or folders on a device. A known device gets them at once. For an unknown
  one, Tetrapod asks first and shows its code.
- Drop them elsewhere in the window: they wait in the middle, for the device you click
  next. Several drops add up.
- The four arms of the middle are files, a folder, paste and a text. `Ctrl+O`,
  `Ctrl+Shift+O`, `Ctrl+V` and `Ctrl+T` do the same. On macOS, Cmd takes the place of Ctrl.
- A text or a link works too. On a device it leaves as a text, elsewhere it goes to the card
  where you write one.

![Files held over the phone, which has grown, while the other devices are faded](../../assets/screenshots/drop.png)

Dropping on a device needs Wayland. On X11, Windows and macOS, Tetrapod is told of the files
and not of the place: they go to the middle, then you click a device.

A drop of about 15,000 files or more is refused with a message, and so is a text above 1 MB.
Drop the folder that holds the files instead, or save the text in a file.

`Ctrl+V` takes files copied in the file manager, a picture or a text. A picture becomes a
PNG named after the date. A text that is the path of a file adds this file, with a link to
send the text instead.

In Preferences, General, a box adds "Send with Tetrapod" to the Scripts menu of Nautilus.

## Looking at it before it leaves

A click on the middle opens it. Each file and folder has a cross that takes it out.
`Ctrl+Z` puts it back.

![The middle is open: four items. A card offers to leave node_modules here](../../assets/screenshots/parcel.png)

- The card gives the weight of `node_modules`, `.git` and the `target` of a Rust project.
  You can leave them here.
- Keys and passwords are named and need a second answer: `.ssh`, `.gnupg`, `.env`,
  private keys, password databases and Lilypad vaults. A quick Enter answers no.

Two devices or more: Shift+click, or Shift+Enter, picks them. A click on one of them sends
to all. Two transfers run at once, the others wait.

If the other device has a PIN, Tetrapod asks you for it.

During a transfer the computer stays awake, with one logind lock on Linux. The screen still
locks.

## A device that is away, or a transfer that is cut

Click a known device that is away and the files wait on the middle ring. They leave when it
calls this computer or answers the question that Tetrapod sends to its last addresses every
30 seconds. On a phone, LocalSend has to be open for that.

A parcel is kept for 7 days, then Tetrapod asks once whether it still has to go. Only its
paths are kept, so the files are read when they leave. Those that changed go as they are
then. They are named. So are those that are gone.

![A phone that is away: the ring shows that 62% had arrived. The card says what happens to the rest](../../assets/screenshots/waiting.png)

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

Files that wait for a device are not sent to it twice: one more click on it opens its card. They
can still be sent to another device.

A text also waits, but only as long as Tetrapod runs, since texts are never written on the disk.
If you cancel it, it goes back to the card where you wrote it.

## Sending the same again

The card of a known device lists the last 50 exchanges with it: names, sizes and how each one
ended. From there you can send one again, open its folder or copy its files. Texts are not in
the list. "Clear" empties it. Preferences, Devices can switch it off.
