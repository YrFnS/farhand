#!/usr/bin/env bash
# Runs the end-to-end check: two real farhand programs on two private Sway
# desktops. It needs sway, dbus-daemon, and for the sound pipewire with
# wireplumber.
#
#   scripts/e2e.sh                 all checks, about three minutes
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
exec cargo test --locked -p farhand-desktop --test e2e -- --nocapture "$@"
