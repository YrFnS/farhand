# AGENTS.md

Rules for everyone who changes this repository, people and AI agents.

farhand lets a person's own devices control each other: screen, touch, mouse,
keyboard, clipboard, files and sound, in every direction between Android 13+,
Windows and Hyprland. Speed comes before features, and safety before speed.

## Scope

- A new idea becomes an issue first and code second.
- What only a real device can settle keeps both ways in the code until someone
  has tried it. Issue 43 has the list. What fails there gets an issue of its own.

## Safety

Whoever gets in owns the device, so none of this is a setting.

- No session, clipboard, file or screen without pairing. A key that isn't
  paired is dropped before any message of its is read, and pairing answers
  only while its owner has it open. A door, for a PC that nobody has signed in
  to, never pairs: it has a list of its own, which takes an administrator.
- A device that controls this one can't give trust here: while it does, and for
  a moment after, farhand refuses to pair, approve or raise rights.
- The host checks the device's rights for each thing it does, at the moment it
  does it. A viewer's own checks are only for its buttons.
- Everything from the network has a limit that is checked before memory is set
  aside: messages, pictures, clipboards, file names, streams, transfers.
- A received file never lands outside the download folder and never replaces
  a file that was there.
- The controlled device always shows that it is controlled, and has a way to
  stop it that the viewer can't reach. The one exception is the dark screen,
  which hides that sign with everything else. A viewer that may control the
  device switches it on, and it is off at the start of each session. The way to
  stop goes on working. However the session ends, the device is locked and its
  screens light up, and no crash may leave them dark.
- Held keys, buttons and fingers are let go of when a session ends, however it
  ends.
- Keys, codes, clipboard text, file contents and typed text are never logged.
- Nothing contacts a server unless the person picked one in the settings.

## Code

The compiler and the tests enforce these. What they can't is checked in
review.

- **Layers.** `proto` is the wire: types and bytes. `platform` is what a system
  must offer, as traits. `core` is the network, pairing, sessions, clipboard
  and file rules, with no system code and no `unsafe`. `media` is encoding and
  decoding on PCs. `linux`, `windows` and `android` are one system each.
  `desktop` is the PC app and the only place that joins them on a PC.
  Dependencies point that way and never back.
- **One file, one job, 400 lines.** Tests live in a sibling `<name>_tests.rs`.
- **Exhaustive matches on our own enums.** A new message stops the build at
  each place that must handle it.
- **A trait needs two real implementations.** With one, call the type.
- **The wire is a contract.** Its bytes are pinned in tests. Changing one
  raises `PROTOCOL`.
- **Core runs against a fake device in tests.** A bug fix lands with the test
  that failed before it.
- **`unsafe` lives in the platform crates, `media` and `desktop/src/sys`,** each
  block under a `SAFETY:` comment naming what it relies on.
- **Errors reach people.** Their text says what happened and what to do, in
  plain words. Shipped code has no bare `unwrap`; an `expect` says why it can't
  happen.
- **No queue that grows.** A picture that is late is dropped before it is
  encoded, never after. Input is joined, not queued.
- **Kotlin uses Android's own classes only:** no AndroidX, no Compose. The app
  stays small, and it can be checked where Google's servers are out of reach.
- Anything a person could want changed is a setting with a default.
- Prefer std and what is already in `Cargo.toml`. A new crate gets a one-line
  reason in the commit that adds it, at its newest stable version.

## Borrowed code

Read any project for ideas. Copy code only from Apache-2.0 or MIT projects,
keep its notice, and add it to `NOTICE`. scrcpy, iroh and LocalSend are fine.
RustDesk, TailRemote, Sunshine, Moonlight, KDE Connect, lan-mouse, Deskflow,
Input Leap and Weylus are not: write your own from the system's documentation.

## Claims

[`docs/status.md`](docs/status.md) says how far each part has been checked on
each system, and what its words mean. A change that moves one updates it. Say
"runs" only for what someone saw work on the real thing.

## Gates

Before every commit: `cargo fmt --all --check`,
`cargo clippy --workspace --all-targets --locked -- -D warnings` and
`cargo test --workspace --locked`. New logic ships with its test. CI runs
the same three on Windows and Linux for every pull request.

## Git

- Conventional commits, one focused change each. Branches are `feat/<slug>`,
  `fix/<slug>` or `chore/<slug>`. `main` moves only on the owner's word.
- No keys, tokens or addresses in the repository, in tests either.
