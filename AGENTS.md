# AGENTS.md

Rules for every agent and contributor in this repository. [`PLAN.md`](PLAN.md)
holds what to build, in what order, and how far each part has been checked.

farhand lets a person's own devices control each other: screen, touch, mouse,
keyboard, clipboard, files and sound, in every direction between Android 13+,
Windows and Hyprland. It is made for one person first. Speed comes before
features, and safety before speed.

## Scope

- Build what `PLAN.md` lists. A new idea becomes a `PLAN.md` entry first and
  code second.
- What a device test could change is listed in `PLAN.md` under "Waiting for a
  device". Keep both ways open there until the test has run.

## Safety

Whoever gets in owns the device, so none of this is a setting.

- No session, clipboard, file or screen without pairing. A key that isn't
  paired is dropped before any message of its is read, and pairing answers
  only while its owner has it open.
- A device that controls this one can't give trust here: while it does, and for
  a moment after, farhand refuses to pair, approve or raise rights.
- The host checks the device's rights for each thing it does, at the moment it
  does it. A viewer's own checks are only for its buttons.
- Everything from the network has a limit that is checked before memory is set
  aside: messages, pictures, clipboards, file names, streams, transfers.
- A received file never lands outside the download folder and never replaces
  a file that was there.
- The controlled device always shows that it is controlled, and has a way to
  stop it that the viewer can't reach.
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

`PLAN.md` says for each part and system one of:

- **runs**: someone ran it there and saw it work.
- **stand-in**: it ran, but not on the real thing (Sway for Hyprland, Wine for
  Windows, a JVM for Android).
- **compiles**: a compiler accepted it, and it has never run.
- **unbuilt**: no compiler has seen it.

## Gates

Before every commit: `cargo fmt --all --check`,
`cargo clippy --workspace --all-targets --locked -- -D warnings` and
`cargo test --workspace --locked`. New logic ships with its test.

## Git

- Conventional commits, one focused change each. Branches are `feat/<slug>`,
  `fix/<slug>` or `chore/<slug>`. `main` moves only on the owner's word.
- Commits and pull requests carry no AI attribution.
- No keys, tokens, addresses or real device names in the repository, in tests
  either.
