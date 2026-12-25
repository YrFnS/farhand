# Security

Whoever gets into farhand controls the whole device, so a hole in it matters.

**Please don't open a public issue for one.** On GitHub open the
[Security tab](https://github.com/YrFnS/farhand/security) and press "Report a
vulnerability". Only the maintainer sees it. Say what an attacker needs, what
they get, and how to repeat it.

Only the newest code on `main` gets fixes. farhand is looked after by one person
in their free time, so an answer can take some days.

## What to know before using it

- farhand is young and nobody from outside has reviewed it.
- [`spake2`](https://crates.io/crates/spake2), which pairing uses, has had no
  public audit.
- A paired device gets every right at first, also when nobody is there. Each
  device has its own switches.
- With "Run as administrator" on, which it isn't at first, whoever controls a
  Windows PC can change all of Windows.

The rules that the code keeps are in [`AGENTS.md`](AGENTS.md#safety).
