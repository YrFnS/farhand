#!/usr/bin/env bash
# Runs the end-to-end check: two real farhand programs on two private Sway
# desktops. It needs sway, dbus-daemon, wl-clipboard, and for the sound
# pipewire with wireplumber. It fails where one of them is missing.
#
#   scripts/e2e.sh                 all checks, about three minutes, with those
#                                  of the Linux part that need a desktop
#   scripts/e2e.sh clipboard       those with this in their name
#   scripts/e2e.sh --speed         the measurements, optimised, five minutes
#
# FARHAND_E2E_PICTURES=<folder> keeps pictures of what it saw.
set -euo pipefail
cd "$(dirname "$0")/.."
export FARHAND_E2E=1

if [ "${1:-}" = "--speed" ]; then
    shift
    # Optimised but without the long link of a real release.
    export CARGO_PROFILE_RELEASE_LTO=off CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
    exec cargo test --locked --release -p farhand-desktop --test e2e -- \
        --ignored --nocapture "${1:-speed}"
fi
if [ $# -eq 0 ]; then
    cargo test --locked -p farhand-linux
fi
# The other two that a plain `cargo test` leaves out aren't checks.
exec cargo test --locked -p farhand-desktop --test e2e -- \
    --include-ignored --skip speed --skip the_phone --nocapture "$@"
