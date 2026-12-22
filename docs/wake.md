# Wake a sleeping PC

farhand can wake a PC that sleeps or is off, if its network card stays on and
listens. The PC tells your other devices how when they connect. So connect to
it once while it is on, and "Wake" shows next to it whenever it can't be seen.
On the command line it is `farhand wake <device>`.

Give it up to a minute. Nothing answers the wake-up packet, so farhand can't
say whether it worked. The PC shows up again when farhand runs there, so let it
start at login.

## Only at home

The packet reaches a PC in the network that your phone or other PC is in. It
doesn't get in from outside, not over a relay either. For that another device
at home has to be on: connect to that one, and wake the PC from there.

A cable is the safe way. Over Wi-Fi it works with some cards from sleep, and
with almost none when the PC is off.

## Switch it on

**BIOS or UEFI.** Look under Power or Advanced for "Wake on LAN", "Power on by
PCI-E" or "Resume by PCI-E device" and switch it on. Switch "ErP" or "Deep
sleep" off: they cut the card's power.

**Windows.**

1. Device Manager > Network adapters > your card > Properties.
2. On "Power Management", tick "Allow this device to wake the computer" and
   "Only allow a magic packet to wake the computer".
3. On "Advanced", set "Wake on Magic Packet" to Enabled.
4. If it wakes from sleep but not when it is shut down: Control Panel > Power
   Options > "Choose what the power buttons do", and untick "Turn on fast
   startup".

**Linux with NetworkManager.** Find the name of the connection, change it, and
start it again:

```
nmcli connection show
sudo nmcli connection modify "Wired connection 1" 802-3-ethernet.wake-on-lan magic
sudo nmcli connection up "Wired connection 1"
```

For Wi-Fi it is `802-11-wireless.wake-on-wlan magic`.

**Linux without it.** `ethtool` shows and sets it, until the next start:

```
sudo ethtool enp3s0 | grep Wake-on
sudo ethtool -s enp3s0 wol g
```

`g` in the first line of the answer says that the card can do it, and
`Wake-on: g` that it is on. To keep it with systemd-networkd, put this into
`/etc/systemd/network/50-wake.link`:

```ini
[Match]
MACAddress=<the card's address, from "ip link">

[Link]
NamePolicy=kernel database onboard slot path
MACAddressPolicy=persistent
WakeOnLan=magic
```

## If it doesn't wake

- Connect once more after a new network card or another home network: the PC
  tells its card's address and its network in each session.
- Try it from sleep first, then from off.
- Some access points keep Wi-Fi and cable apart ("client isolation", "guest
  network"). The packet doesn't cross that.
