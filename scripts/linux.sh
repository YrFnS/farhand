#!/usr/bin/env bash
# Builds farhand on this Linux PC and installs it for this account.
#
#   scripts/linux.sh              build and install
#   scripts/linux.sh --check      also try this PC's screen, graphics card and
#                                 sound, and write what it found into one file
#   scripts/linux.sh --check-locked
#                                 the same behind the lock with the screens off,
#                                 which is how one PC froze. Save your work first
#   scripts/linux.sh --uninstall  take away what this script put here
#
# It installs no packages and never asks for a password. What is missing it
# names, with the command that gets it. Made for Arch with Hyprland.
set -euo pipefail

repo=$(cd "$(dirname "$0")/.." && pwd)
bin=$HOME/.local/bin
share=${XDG_DATA_HOME:-$HOME/.local/share}
program=$bin/farhand
entry=$share/applications/farhand.desktop
icon=$share/icons/hicolor/scalable/apps/farhand.svg
unit=${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user/farhand.service
wants=${unit%/*}/graphical-session.target.wants/farhand.service

say() { printf '%s\n' "$*"; }
stop() {
    say "$*" >&2
    exit 1
}

# --- What building needs -----------------------------------------------------

missing=()
need() { # <package on Arch> <command that shows it is there>
    local package=$1
    shift
    "$@" >/dev/null 2>&1 || case " ${missing[*]-} " in
    *" $package "*) ;;
    *) missing+=("$package") ;;
    esac
}

check_tools() {
    # Rust from rustup may not be on the PATH of this terminal yet.
    PATH=$PATH:${CARGO_HOME:-$HOME/.cargo}/bin
    need rustup command -v cargo
    need gcc command -v cc
    need pkgconf command -v pkg-config
    need clang libclang
    local wanted
    for wanted in ffmpeg:libavcodec ffmpeg:libavfilter ffmpeg:libswscale \
        libpipewire:libpipewire-0.3 mesa:gbm alsa-lib:alsa libxkbcommon:xkbcommon \
        wayland:wayland-client fontconfig:fontconfig; do
        need "${wanted%%:*}" pkg-config --exists "${wanted#*:}"
    done
    if [ ${#missing[@]} -gt 0 ]; then
        say "This PC still needs:"
        say
        say "  sudo pacman -S --needed ${missing[*]}"
        case " ${missing[*]} " in *" rustup "*) say "  rustup default stable" ;; esac
        command -v pacman >/dev/null || say "(These are Arch's names. Here they are called something else.)"
        say
        stop "Run this, then this script again."
    fi
    local oldest have
    oldest=$(sed -n 's/^rust-version = "\(.*\)"/\1/p' "$repo/Cargo.toml")
    have=$(rustc --version 2>/dev/null | cut -d' ' -f2) || true
    [ -n "$have" ] || stop "Rust is there but not set up. Run: rustup default stable"
    [ "$(printf '%s\n' "$oldest" "$have" | sort -V | head -n1)" = "$oldest" ] ||
        stop "farhand needs Rust $oldest or newer, and this is $have. Run: rustup update stable"
}

libclang() {
    # Where bindgen looks for it.
    compgen -G '/usr/lib*/libclang.so*' || compgen -G '/usr/lib/*/libclang*.so*' ||
        compgen -G '/usr/lib/llvm*/lib/libclang.so*' ||
        { [ -n "${LIBCLANG_PATH:-}" ] && [ -e "$LIBCLANG_PATH" ]; }
}

# --- What running gains from ---------------------------------------------------

# The encoder on the graphics card is a part of its driver.
name_drivers() {
    local card vendor
    for card in /sys/class/drm/card*/device/vendor; do
        [ -e "$card" ] || continue
        read -r vendor <"$card"
        case $vendor in
        0x8086) have_file 'iHD_drv_video.so' || say "Intel's video encoder is missing: sudo pacman -S --needed intel-media-driver" ;;
        0x1002) have_file 'radeonsi_drv_video.so' || say "AMD's video encoder is missing: sudo pacman -S --needed mesa" ;;
        0x10de)
            if command -v nvidia-smi >/dev/null; then
                name_old_driver
            else
                say "NVIDIA's video encoder is missing: sudo pacman -S --needed nvidia-utils"
            fi
            ;;
        esac
    done
    # farhand plays sound through ALSA, which PipeWire has to be told of.
    if command -v pacman >/dev/null && ! pacman -Q pipewire-alsa >/dev/null 2>&1; then
        say "To hear other devices: sudo pacman -S --needed pipewire-alsa"
    fi
}

# Each FFmpeg wants a driver of some age, and old cards get no new ones. FFmpeg
# says so itself when it is to encode one picture.
name_old_driver() {
    local said
    said=$(ffmpeg -hide_banner -v error -f lavfi -i color=s=256x144 -frames:v 1 \
        -c:v h264_nvenc -f null - 2>&1 </dev/null) && return 0
    case $said in *"required nvenc API version"*) ;; *) return 0 ;; esac
    said=$(sed -n 's/.*minimum required Nvidia driver for nvenc is \([0-9.]*\).*/ (it wants \1)/p' <<<"$said")
    say "NVIDIA's driver is too old for this FFmpeg$said, so its card can't encode"
    say "the pictures. farhand still works, but without another graphics chip the"
    say "processor encodes them. A newer driver changes that, if this card has one."
}

have_file() { compgen -G "/usr/lib*/dri/$1" >/dev/null || compgen -G "/usr/lib/*/dri/$1" >/dev/null; }

# New versions of Hyprland read hyprland.lua, those before it hyprland.conf.
# The first line is the one that `farhand --help` has.
name_hyprland_lines() {
    local folder=${XDG_CONFIG_HOME:-$HOME/.config}/hypr file=hyprland.lua
    local stop="hl.bind(\"CTRL + ALT + SHIFT + Escape\", hl.dsp.exec_cmd(\"$program stop\"), { dont_inhibit = true, locked = true })"
    local see="hl.permission(\"$program\", \"screencopy\", \"allow\")"
    if [ -f "$folder/hyprland.conf" ] && [ ! -f "$folder/hyprland.lua" ]; then
        file=hyprland.conf
        stop="bindpl = CTRL ALT SHIFT, Escape, exec, $program stop"
        see="permission = $program, screencopy, allow"
    fi
    say "Add to $folder/$file, for a key that ends every session that controls this PC:"
    say "  $stop"
    say "Only if your Hyprland asks before a program may see the screen:"
    say "  $see"
}

name_firewall() {
    if command -v systemctl >/dev/null && systemctl --quiet is-active ufw 2>/dev/null; then
        say
        say "This PC has a firewall (ufw). To let your devices at home in:"
        say "  sudo ufw allow from 192.168.0.0/16 to any port 47800 proto udp comment farhand"
        say "Use your own network's numbers if they aren't 192.168. To undo it: sudo ufw delete allow from ..."
    fi
}

# --- Putting it there and taking it away ---------------------------------------

# Ends the running farhand, so that the new one can take its place. Whether
# there was one.
end_running() {
    [ -x "$program" ] || return 1
    "$program" status >/dev/null 2>&1 || return 1
    "$program" quit >/dev/null || return 1
    local tries
    for ((tries = 0; tries < 50; tries++)); do
        "$program" status >/dev/null 2>&1 || return 0
        sleep 0.2
    done
    stop "farhand is still running. Quit it with its icon in the bar, then run this again."
}

install_farhand() {
    mkdir -p "$bin" "${entry%/*}" "${icon%/*}"
    # Beside the old one and then in its place, which works while that runs.
    install -m 755 "$1" "$program.new"
    local ran=no
    if end_running; then ran=yes; fi
    mv -f "$program.new" "$program"
    install -m 644 "$repo/crates/desktop/assets/icon.svg" "$icon"
    # A backslash, a quote, a dollar and a backtick mean something in here.
    local quoted
    quoted=$(printf '%s' "$program" | sed 's/[\\"$`]/\\\\&/g; s/%/%%/g')
    cat >"$entry" <<END
[Desktop Entry]
Type=Application
Name=farhand
Comment=Control your own devices from each other
Exec="$quoted"
Icon=farhand
Terminal=false
Categories=Network;RemoteAccess;
StartupWMClass=farhand
END
    if [ $ran = yes ]; then
        if [ -e "$wants" ]; then
            systemctl --user restart farhand.service 2>/dev/null || start
        else
            start
        fi
    fi
}

start() { setsid -f "$program" --background >/dev/null 2>&1; }

uninstall() {
    end_running || true
    local file
    for file in "$wants" "$unit" "$entry" "$icon" "$program"; do
        if [ -e "$file" ] || [ -L "$file" ]; then rm -- "$file"; fi
    done
    say "farhand is gone from this PC. If you added lines to Hyprland's settings, take them out."
    if [ -d "$share/farhand" ]; then
        say "Its key, paired devices and settings are still there, for the next time. To delete them too:"
        say "  rm -r '$share/farhand'"
    fi
}

# --- The hardware checks --------------------------------------------------------

noted() { # <title> <command>
    local title=$1 code=0
    shift
    say
    say "== $title"
    "$@" 2>&1 || code=$?
    if [ $code -ne 0 ]; then say "(ended with code $code)"; fi
}

# Shows each line, and has it on the disk before the next step starts. The file
# of a PC that froze then ends with the step that it froze in.
kept() { # <file>
    local line
    : >"$1"
    while IFS= read -r line; do
        printf '%s\n' "$line" | tee -a "$1"
        sync "$1"
    done
}

lock_and_darken() {
    say "This PC locks itself in 5 seconds and turns its screens off. Unlock it after"
    say "three minutes. If it froze, the last line of this file says in what:"
    say "  $1"
    sleep 5
    loginctl lock-session
    sleep 3
    # The first is for a Hyprland with settings in Lua, the second for older ones.
    [ "$(hyprctl dispatch 'hl.dsp.dpms({ action = "off" })' 2>&1)" = ok ] ||
        [ "$(hyprctl dispatch dpms off 2>&1)" = ok ] || say "(the screens stayed on)"
    sleep 3
}

about() {
    say "farhand on Linux"
    # shellcheck source=/dev/null
    (. /etc/os-release && say "${PRETTY_NAME:-}, kernel $(uname -r)")
    if command -v hyprctl >/dev/null; then hyprctl version 2>/dev/null | head -n 1; fi
    if command -v lspci >/dev/null; then lspci | grep -Ei 'vga|3d|display' || true; fi
    say "FFmpeg's libavcodec $(pkg-config --modversion libavcodec)"
}

check() {
    [ -n "${WAYLAND_DISPLAY:-}" ] || stop "Run the check from a terminal on the desktop, not over SSH."
    say
    say "Building the checks..."
    cargo build --release --locked -p farhand-desktop --example check_screen
    cargo build --release --locked -p farhand-media --example check_media
    say
    say "The next two minutes use the screen, and the pointer moves by itself."
    say "Leave the mouse alone until this says it is done."
    local file=$repo/target/farhand-check-linux.txt
    if [ "$with_check" = locked ]; then
        file=$repo/target/farhand-check-locked.txt
        lock_and_darken "$file"
    fi
    {
        about
        noted "The screen, as farhand sends it" "$repo/target/release/examples/check_screen"
        noted "Encoders and decoders" "$repo/target/release/examples/check_media"
    } | kept "$file"
    say
    say "Done. If a check failed, open an issue with this file:"
    say "  $file"
}

# --- Here it begins --------------------------------------------------------------

with_check=no
case "${1:-}" in
'') ;;
--check) with_check=yes ;;
--check-locked) with_check=locked ;;
--uninstall)
    uninstall
    exit
    ;;
*)
    sed -n '2,/^set /{/^set /d;s/^# \{0,1\}//;p;}' "$0"
    exit 1
    ;;
esac

cd "$repo"
check_tools
# Where it is built, whatever cargo's own settings say.
export CARGO_TARGET_DIR=$repo/target
say "Building farhand. The first time takes some minutes."
cargo build --release --locked -p farhand-desktop
install_farhand "$repo/target/release/farhand"
say
say "farhand is ready: it is in your menu, and here: $program"
case ":$PATH:" in *":$bin:"*) ;; *) say "$bin isn't on your PATH, so type the whole name in a terminal." ;; esac
name_drivers
name_firewall
say
name_hyprland_lines
say "Starting with the desktop is a switch in farhand's settings."
if [ $with_check != no ]; then
    check
else
    say "To try this PC's screen, graphics card and sound: scripts/linux.sh --check"
fi
