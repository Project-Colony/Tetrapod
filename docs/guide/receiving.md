# Receiving

You are asked before anything is written, in the window or with the two buttons of the
notification. In the window the ship of the other device lands on yours and a panel on the right
lists each file with a box to tick, the folder and what stays free on the disk. Without an answer
for 3 minutes the request is refused, so that other devices can ask. It stays on screen as missed.
The panel shows the time left.

A text from a known device shows at once. One from a stranger stays hidden until you ask for it.
A link in it is shown whole, with the name of its site. Only `http` and `https` can be opened.

After a transfer, Tetrapod shows the files selected in the file manager, copies them, or copies
their paths.

On Linux, Tetrapod keeps receiving when the window is closed, with an icon beside the clock.
In Preferences, General, one box switches that off and another starts Tetrapod with the session,
without a window.

## Who comes in

| What you choose | What it means |
|---|---|
| Who can send | Everyone with your agreement, known devices, or nobody. The icon beside the clock opens the door to everyone for 10 minutes. It closes by itself, also after a restart. A guest let in that way stays unknown unless you tick the box that keeps it |
| For each device | Accept without asking: never, for 24 hours, for 30 days or always |
| Limits without a question | 5 GB for one transfer and 20 GB in 24 hours for each device. Above them you are asked. You can change both |
| Where files go | The download folder, another one for a device or one for each kind of file, such as `cbz`. This last rule is only for files sent without a folder |

A device that you refuse twice within 10 minutes is not heard for the next 10. For a stranger,
leaving before the answer or getting none counts as a refusal too. It is told by its certificate and
its address, so a new certificate does not help it. The panel of the device says so and has a link that
ends the silence.

A device becomes known when you accept its files, when it accepts yours, or when you say so on its
panel. Reading a text from a stranger does not make it known. A device that has the name of a known one
is asked about every time.

## The same folder again

![The phone offers its Camera folder a second time. Its ship hovers over yours. 312 of the 326 files are here already. The 14 new ones can join the Camera folder of the first time](../../assets/screenshots/request.jpg)

A file is known when the same device sent it before with the same path and size, then the same date
or the same SHA-256. The file saved then has to be there still, unchanged. A copy in another folder does
not count. Known files are left out. One click takes them again. When everything is known, nobody is
asked and nothing travels. A file without a date and without a checksum always counts as new.

When a device is accepted without a question, the notification and the result say how many files were left
out. "Take all again" on the result then takes the next offer of that device whole, in a new folder, if it
comes within 10 minutes.

A received folder is a new one: `Camera`, then `Camera (1)`. You can choose to complete the first one
instead, on the panel of the request. For the next times, the choice is on the panel of the device and in
Preferences. When you accept a device without a question from now on, completing is preselected beside that
choice, since each day of photos would otherwise get a folder of its own.

Tetrapod then adds files and replaces none. It only completes a folder that it made for the same device.
Files that would go through a link, into a hidden folder or into a Git repository get a new folder.

The rest of a transfer that was cut goes on in the same folder without another question, for 7 days, if it
holds nothing but files you had accepted. Other transfers of the same device in between change nothing, nor
does a crash of this computer. The last 10 cut transfers of each device are kept.

## What a sender cannot do

- Write outside the folder, whatever the name it sends or the links that lie there.
- Replace a file: a second `photo.jpg` becomes `photo (1).jpg`.
- Fill the disk. The transfer stops when less than 1 GB would stay free. This is checked before it starts,
  at each file and every 64 MB.
- Send more than 10,000 files at once.
- Keep the place by staying silent for more than 60 seconds.
- Put anything in a `.git` folder, since git runs programs from there.

Received files are never opened, unpacked or made executable.
