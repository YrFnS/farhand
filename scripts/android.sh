#!/usr/bin/env bash
# Builds the Android app, installs it on the phone that is plugged in, and
# gives it the rights that Android's settings can't.
#
#   scripts/android.sh            build, install, set up
#   scripts/android.sh helper     after the phone restarted: only the helper
#   scripts/android.sh trust      let the phone start it by itself from now on
#   scripts/android.sh status     what the phone allows now
#   scripts/android.sh uninstall  put the phone back and remove the app
#
# It installs nothing on this computer but what Gradle fetches for the build.
# What is missing it names, with the command that gets it.
set -euo pipefail

repo=$(cd "$(dirname "$0")/.." && pwd)
app=com.yrfns.farhand
there=/data/local/tmp/farhand-setup.sh

say() { printf '%s\n' "$*"; }
stop() {
    say "$*" >&2
    exit 1
}

# The first of these folders that has this file in it.
first_with() { # <file> <folder>...
    local file=$1 folder
    shift
    for folder in "$@"; do
        if [ -n "$folder" ] && [ -e "$folder/$file" ]; then
            say "$folder"
            return
        fi
    done
}

find_sdk() {
    local written=
    if [ -e "$repo/android/local.properties" ]; then
        written=$(sed -n 's/^sdk\.dir=//p' "$repo/android/local.properties" | tail -n 1)
    fi
    sdk=$(first_with . "$written" "${ANDROID_HOME:-}" "${ANDROID_SDK_ROOT:-}" "$HOME/Android/Sdk" /opt/android-sdk)
    adb=$(first_with adb "${sdk:+$sdk/platform-tools}")
    if [ -n "$adb" ]; then adb=$adb/adb; else adb=$(command -v adb || true); fi
}

java_version() { "$1/java" -version 2>&1 | sed -n 's/.* version "\([0-9]*\).*/\1/p' | head -n 1; }

check_tools() {
    local java ndk missing=0
    PATH=$PATH:${CARGO_HOME:-$HOME/.cargo}/bin
    ndk=$(sed -n 's/^val newestNdk = "\(.*\)"/\1/p' "$repo/android/app/build.gradle.kts")

    java=$(first_with java "${JAVA_HOME:+$JAVA_HOME/bin}" "$(dirname "$(command -v java || echo /)")" \
        /opt/android-studio/jbr/bin "$HOME/android-studio/jbr/bin")
    if [ -z "$java" ] || [ "$(java_version "$java")" -lt 17 ]; then
        missing=1
        say "A JDK, 17 or newer:"
        say "  sudo pacman -S --needed jdk21-openjdk"
    else
        JAVA_HOME=$(dirname "$java")
        export JAVA_HOME
        # What is on the PATH only points to the real one, which Gradle takes.
        if [ ! -d "$JAVA_HOME/lib" ] || [ "$JAVA_HOME" = /usr ]; then unset JAVA_HOME; fi
    fi
    if [ -z "$sdk" ]; then
        missing=1
        say "Android's SDK: install Android Studio (yay -S android-studio) and start it once,"
        say "or say in ANDROID_HOME where it is."
    elif [ ! -e "$sdk/ndk/$ndk/toolchains/llvm/prebuilt" ]; then
        local manager
        manager=$(first_with sdkmanager "$sdk/cmdline-tools/latest/bin")
        missing=1
        say "Android's NDK, which links the Rust part:"
        if [ -n "$manager" ]; then
            say "  \"$manager/sdkmanager\" --licenses"
            say "  \"$manager/sdkmanager\" \"platform-tools\" \"ndk/$ndk\""
        else
            say "  In Android Studio: Settings, Android SDK, SDK Tools. Tick \"Show Package Details\","
            say "  then NDK (Side by side) $ndk and Android SDK Command-line Tools."
        fi
    fi
    if ! command -v rustup >/dev/null && ! command -v cargo >/dev/null; then
        missing=1
        say "Rust:"
        say "  sudo pacman -S --needed rustup && rustup default stable"
        say "  rustup target add aarch64-linux-android"
    elif [ ! -d "$(rustc --print target-libdir --target aarch64-linux-android 2>/dev/null || echo /nowhere)" ]; then
        missing=1
        say "Rust for the phone:"
        say "  rustup target add aarch64-linux-android"
    fi
    [ $missing = 0 ] || stop "Get what is named above, then run this script again."
}

# One phone, plugged in, that trusts this computer.
check_phone() {
    [ -n "$adb" ] || stop "adb is missing: sudo pacman -S --needed android-tools"
    local list ready
    list=$("$adb" devices | tail -n +2 | grep -v '^$' || true)
    ready=$(grep -c "$(printf '\tdevice$')" <<<"$list" || true)
    if [ -n "${ANDROID_SERIAL:-}" ] && grep -q "^$ANDROID_SERIAL$(printf '\t')device$" <<<"$list"; then
        return
    fi
    case $list in
    '') stop "No phone is there. On the phone: Settings, About, tap the build number seven times, then Developer options, USB debugging. Then plug it in." ;;
    *unauthorized*) stop "Unlock the phone and allow this computer, then run this again." ;;
    esac
    [ "$ready" -gt 0 ] || stop "The phone isn't ready: $list"
    [ "$ready" = 1 ] || stop "More than one phone is there. Say which: ANDROID_SERIAL=<the first word of its line> $0
$list"
}

on_phone() {
    "$adb" push "$repo/android/scripts/farhand-setup.sh" "$there" >/dev/null
    "$adb" shell sh "$there" "$1"
}

# ADB comes back a moment after it was told to listen elsewhere.
come_back() {
    sleep 2
    "$adb" wait-for-device
}

# Only while ADB listens on a port does Android ask about a key that comes from
# the phone itself. Whoever is in the same network could have it ask about
# theirs, so the phone leaves its networks meanwhile.
trust_phone() {
    local port=5555 trusted=yes
    case "$("$adb" get-serialno)" in
    *:*) stop "Plug the phone in with a cable for this." ;;
    esac
    trap close_port EXIT
    on_phone trust
    "$adb" tcpip $port
    come_back
    say
    say "The phone now asks whether to allow USB debugging. This time the \"computer\" is farhand on"
    say "the phone itself. Tick \"Always allow from this computer\", then press Allow."
    "$adb" shell sh "$there" key $port || trusted=no
    "$adb" usb
    trap - EXIT
    come_back
    [ $trusted = yes ] || without_trust
    say
    say "If the phone asks about wireless debugging on this network, tick \"Always allow\" and press Allow."
    "$adb" shell sh "$there" return || without_trust
}

# However this ends. The phone goes back into its networks after it.
close_port() {
    # An ADB that is still restarting takes no orders.
    come_back
    if ! "$adb" usb; then
        say "Port 5555 may still be open, so the phone stays out of its networks. Restart the phone,"
        say "then run this again with the word helper."
        return
    fi
    come_back
    "$adb" shell sh "$there" online || true
}

# The helper ended when ADB listened elsewhere.
without_trust() {
    "$adb" shell sh "$there" helper || true
    stop "The phone can't start it by itself yet. Run this again with the word trust."
}

find_sdk
case "${1:-install}" in
install)
    check_tools
    check_phone
    say "Building the app. The first time takes some minutes."
    # A debug build has the Rust part unoptimised, which is much too slow.
    (cd "$repo/android" && ANDROID_HOME=$sdk ./gradlew --console=plain installRelease)
    on_phone setup
    say
    say "farhand is on the phone. Open it there and pair it with your other devices."
    say "After each restart of the phone, plug it in and run: scripts/android.sh helper"
    say "Or let the phone do that by itself: scripts/android.sh trust"
    ;;
helper | status)
    check_phone
    on_phone "$1"
    ;;
trust)
    check_phone
    trust_phone
    ;;
uninstall)
    check_phone
    on_phone undo || say "Going on without that."
    "$adb" uninstall "$app"
    "$adb" shell rm -f "$there"
    ;;
*)
    sed -n '2,/^set /{/^set /d;s/^# \{0,1\}//;p;}' "$0"
    exit 1
    ;;
esac
