# Finding devices

On a phone, open LocalSend 1.18 or newer and leave it on screen, with its
encryption on. The phone and the computer have to be on the same network.

When a device is not found or cannot send, one sentence in the window says why and what to do: no
network, the port taken by another program, firewalld, a VPN, or a phone with its encryption off.

![No device found: the scene darker, what to do on the phone, a word about the firewall, Search again, Add an address and a link to write a report](../../assets/screenshots/nobody.jpg)

## How Tetrapod searches

1. It calls out by multicast and asks at the last addresses of the known devices.
2. When nobody has answered after 5 seconds, or when a firewall may keep the
   answers out, it tries the addresses of your network, 253 on most home networks.
   These calls go out, so they work behind a firewall that lets nothing in.

The second step runs only with the window open, on private networks, at most once an
hour for each network. `F5` starts it at once. A `/16` network is not tried whole:
only the 253 addresses around this computer.

The search starts again within 5 seconds when the computer wakes up or changes
network. While the window is open, it also runs every two and a half minutes.

## By address

The plate Add, at the end of the row, takes an IPv4 or IPv6 address, a host name, a
Tailscale address, or `#24` as LocalSend writes it. The device keeps its plate, tied to
the certificate it showed.

## The plates

Each device has a metal plate in the row under the ship, the first one larger. A known
device keeps its place. One that is away is faded, with the time it was last seen. When
there are more devices than plates (three in the default window, fewer with large
texts), the last plate says "+3 see the others" and opens the list of all of them.
With too many devices, all unknown ones go there.

A known device that is there has its lamp lit. An unknown one has its lamp off and the
first four characters of its certificate under its name. A device that takes the name
of a known one has a red lamp and says "another device, same name". It is always asked
about, even if it is a known device itself. Names that look the same because they use
letters of another alphabet count as the same name.

The drawing on the right of a plate opens the panel of the device, with its whole
fingerprint on a metal plate. For each of its addresses, it says
when the device last answered there and when it last reached this computer.

"Compare" shows the signs that have to be the same on both screens. In LocalSend, they
are behind the i next to this computer, then Verify, then Text. Another Tetrapod has the
same button. When they are the same, the device becomes known.

## Firewall

To receive, other devices must reach port 53317 in TCP and UDP. With firewalld,
Tetrapod shows the commands that open it for your local network only, then those that
undo them. It does not run them. They cover IPv4. For another firewall, open the port
by hand.

Tetrapod cannot see whether the port is open: asking firewalld opens a password
window. It says "probably" when firewalld runs, a device of the local network answers
this computer and none has ever reached it on this network and this port. The warning
goes away when one does. A program on the same computer, a container or a device behind
a VPN does not count, since the firewall treats them differently. While the commands are
on screen, Tetrapod calls the devices every 8 seconds, so you see at once whether they
worked.

The commands you copied are remembered. After a change of port or of network, the ones
that undo them are still listed.

When another program such as LocalSend already has the port, Tetrapod takes it as soon
as it is free, or listens on another one if you ask.

## Asking for help

Preferences, Network can write a report. It holds versions, kinds of network cards and
devices, dates and the last events. Names, addresses and fingerprints are left out. You
read it before you copy it.
