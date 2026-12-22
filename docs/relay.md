# A relay of your own

Two devices away from each other need a place to meet. That is a relay: a
small program on a server with a public address. With farhand's setting at
"Through my own relays" no other server is used.

farhand also asks the router at home to let calls in (UPnP, NAT-PMP or PCP),
where the router offers that.

Most sessions only start there. Within a second or two the devices find a
direct way, and the relay is left with nothing to do. When both are behind
strict routers, as in many mobile networks, everything goes through the relay,
and the numbers on the screen say "through a relay".

The relay is [`iroh-relay`](https://crates.io/crates/iroh-relay). These steps
are for version 1.7.0, which fits the iroh in farhand.

## What the relay sees

- The ids of your devices, their addresses on the internet, when they are
  connected, which one talks to which, and how much.
- Not what they say: the picture, the keys, the clipboard, the files and the
  devices' names are sealed between the two devices, and the relay has no key.
- It can hold traffic back or stop, and nothing more. It can't let anyone in:
  a device answers only to those it is paired with.

## What you need

- A Linux server with a public address, and systemd 247 or newer.
- A name for it, such as `relay.example.org`, that points to that address.
- Two ports open from outside:

  | Port | For |
  | --- | --- |
  | 443/tcp | the relay itself, and Let's Encrypt's check of the name |
  | 7842/udp | telling devices their address outside, for the direct way |

  With ufw: `sudo ufw allow 443/tcp && sudo ufw allow 7842/udp`. Many hosts
  have a firewall of their own in their web panel, too.

If a web server already has port 443, read "Beside a web server" first.

## Set it up

1. Build it on the server, or on a PC whose Linux isn't newer than the
   server's. It takes Rust from <https://rustup.rs> and a C compiler
   (`sudo apt install build-essential`):

   ```
   cargo install iroh-relay --version 1.7.0 --locked --features server
   sudo install -m 755 ~/.cargo/bin/iroh-relay /usr/local/bin/
   ```

2. On your PC, `farhand ids` prints the id of that PC and of each device it is
   paired with, the phone included.

3. Copy [`relay/farhand-relay.toml`](relay/farhand-relay.toml) and put in the
   ids, the server's name and your mail address, which Let's Encrypt asks for.
   Then:

   ```
   sudo install -m 644 farhand-relay.toml /etc/
   sudo install -m 644 farhand-relay.service /etc/systemd/system/
   sudo systemctl daemon-reload
   sudo systemctl enable --now farhand-relay
   ```

   The second file is [`relay/farhand-relay.service`](relay/farhand-relay.service).

4. Look at it from another computer:

   ```
   curl https://relay.example.org/
   ```

   The answer is a short page that says "Iroh Relay". The first certificate can
   take a minute. If there is none, `journalctl -u farhand-relay` says why.

5. On each device, open farhand's settings, choose your own relays and enter
   `https://relay.example.org`. Turning relays on takes a restart of farhand.

6. Connect the devices once while they are near each other, or pair them now.
   Each tells the other where it waits, and from then on they find each other.

Within 15 seconds or so farhand says if it can't reach the relay, or if the
relay doesn't let a device in, and then also which id is missing.

## Who may use it

Only the ids in `access.allowlist`. A device proves its id with its private
key, so knowing an id is no use to anyone. Leave the list out and the relay
serves everyone who finds it.

For a new device, add its id and run `sudo systemctl restart farhand-relay`.
Open sessions survive that.

Mind the name of the file: when `iroh-relay` can't find its configuration, it
doesn't complain but starts open to everyone and without a certificate. The
service file refuses to start then.

## Beside a web server

Port 443 is taken, so use another one, and the web server's certificate. This
replaces the `[tls]` part, here for certificates from certbot:

```toml
[tls]
https_bind_addr = "0.0.0.0:8443"
cert_mode = "Manual"
manual_cert_path = "/run/credentials/farhand-relay.service/cert"
manual_key_path = "/run/credentials/farhand-relay.service/key"
hostname = "relay.example.org"
```

`sudo systemctl edit farhand-relay` opens a file for changes. Systemd hands the
two files to the relay, which has no right to read them itself:

```ini
[Service]
LoadCredential=cert:/etc/letsencrypt/live/relay.example.org/fullchain.pem
LoadCredential=key:/etc/letsencrypt/live/relay.example.org/privkey.pem
```

A renewed certificate needs a restart. Put this into
`/etc/letsencrypt/renewal-hooks/deploy/farhand-relay` and make it executable:

```
#!/bin/sh
systemctl restart farhand-relay
```

Open 8443/tcp in place of 443, and enter `https://relay.example.org:8443` in
farhand.

## Update it

When farhand moves to a newer iroh, or a hole in `iroh-relay` is fixed:

```
cargo install iroh-relay --version <the new one> --locked --features server
sudo install -m 755 ~/.cargo/bin/iroh-relay /usr/local/bin/
sudo systemctl restart farhand-relay
```

`sudo journalctl -u farhand-relay` shows what it says. It writes the addresses
of devices that it turned away.

## Move to another one

Enter the new address on one device after the other. That works without a
restart, and a device that is connected tells the others at once. Keep the old
relay running until each has been connected once since.
