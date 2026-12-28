#!/system/bin/sh
# Gives farhand on this phone what Android's settings can't. It runs ON THE
# PHONE, with ADB's rights, so it is the same from Windows and Linux:
#   adb push farhand-setup.sh /data/local/tmp/
#   adb shell sh /data/local/tmp/farhand-setup.sh setup
# After a restart of the phone or an update of the app only the helper is
# missing:
#   adb shell sh /data/local/tmp/farhand-setup.sh helper
# Or let farhand start it by itself from then on. Between the steps ADB has to
# listen on a port, because only then Android asks about farhand's key:
# That port is open to every network, so "trust" leaves them all and "return"
# goes back:
#   adb shell sh /data/local/tmp/farhand-setup.sh trust
#   adb tcpip 5555
#   adb shell sh /data/local/tmp/farhand-setup.sh key 5555
#   adb usb
#   adb shell sh /data/local/tmp/farhand-setup.sh return
# `undo` puts back what `setup` changed. `status` changes nothing, and `log`
# shows what the helper said last. On Windows use the Command Prompt or
# PowerShell: Git Bash turns /data into a folder of its own.
APP=com.yrfns.farhand
SERVICE=$APP/$APP.host.TouchService
MAIN=$APP.helper.HelperMain
OPS="PROJECT_MEDIA TURN_SCREEN_ON"
# The last one exists since Android 17. RECORD_AUDIO is for what the phone
# plays: farhand never opens the microphone.
GRANTS="POST_NOTIFICATIONS RECORD_AUDIO ACCESS_LOCAL_NETWORK"
# For "trust" alone: Android's switch for wireless debugging is one of these.
SWITCH=android.permission.WRITE_SECURE_SETTINGS
DIR=${FARHAND_DIR:-/data/local/tmp}
LOG=$DIR/farhand-helper.log
# How things were before the first setup, for undo.
STATE=$DIR/farhand-setup.state
# The networks that "trust" left.
LEFT=$DIR/farhand-setup.left
# Xiaomi, Oppo, OnePlus, Realme and Vivo keep ADB from all this until asked.
HINT="In the phone's developer options turn on \"USB debugging (Security settings)\" or
\"Disable permission monitoring\", whichever is there, restart the phone and run this again."

fail() {
    echo "$*" >&2
    exit 1
}

apk() {
    pm path "$APP" 2>/dev/null | sed -n 's/^package://p' | head -n 1
}

need_app() {
    [ -n "$(apk)" ] || fail "Install farhand on this phone first."
}

op_mode() {
    mode=$(appops get "$APP" "$1" 2>/dev/null | sed -n "s/^$1: \([a-z]*\).*/\1/p" | head -n 1)
    echo "${mode:-default}"
}

granted() {
    dumpsys package "$APP" 2>/dev/null | grep -q "android.permission.$1: granted=true"
}

services() {
    settings get secure enabled_accessibility_services
}

# The accessibility services in $1 without farhand's.
others() {
    [ "$1" = null ] && return
    echo "$1" | tr ':' '\n' | grep -v "^$APP/" | grep . | tr '\n' ':' | sed 's/:$//'
}

touch_is_on() {
    services | tr ':' '\n' | grep -q "^$APP/"
}

# A line of the saved state.
saved() {
    sed -n "s/^$1=//p" "$STATE" | head -n 1
}

save_state() {
    # Only the first time, or undo would bring back what setup itself did.
    [ -e "$STATE" ] && return
    if ! {
        for op in $OPS; do echo "op.$op=$(op_mode "$op")"; done
        for grant in $GRANTS; do
            if granted "$grant"; then echo "grant.$grant=yes"; else echo "grant.$grant=no"; fi
        done
        if touch_is_on; then echo "touch=yes"; else echo "touch=no"; fi
        echo "services=$(services)"
        echo "accessibility=$(settings get secure accessibility_enabled)"
    } >"$STATE.new" || ! mv "$STATE.new" "$STATE"; then
        fail "Can't write to $DIR."
    fi
}

helper_runs() {
    # The brackets keep the pattern from matching this very command.
    pgrep -f '[c]om.yrfns.farhand.helper.HelperMain' >/dev/null
}

# One step of farhand's own part in "trust". Says "wait", "ok" or what went wrong.
ask_app() { # <step> [port]
    am broadcast --receiver-foreground --include-stopped-packages -n "$APP/$APP.helper.ReturnReceiver" --es step "$1" --ei port "${2:-0}" |
        sed -n 's/.*data="\(.*\)".*/\1/p'
}

# Android asks the owner meanwhile, and farhand gives up after a minute. Once it
# has a key it says "wait" and what Android shows of that key.
wait_for_app() { # <step> [port]
    answer=$(ask_app "$1" "$2")
    tries=0
    shown=
    while [ "${answer%% *}" = wait ] && [ $tries -lt 120 ]; do
        if [ -z "$shown" ] && [ "$answer" != wait ]; then
            shown=${answer#wait }
            echo "Allow it only if Android shows this as the fingerprint:"
            echo "$shown"
        fi
        sleep 1
        answer=$(ask_app state)
        tries=$((tries + 1))
    done
    [ "$answer" = ok ] || fail "That didn't work: ${answer:-farhand on the phone said nothing}."
}

wifi_is_on() {
    # 3 is off for airplane mode, and 2 is on in spite of it.
    case "$(settings get global wifi_on)" in 1 | 2) return 0 ;; *) return 1 ;; esac
}

# With more than one SIM slot Android keeps mobile data under the SIM's number.
data_is_on() {
    value=$(settings get global "mobile_data$(settings get global multi_sim_data_call)")
    [ "$value" != null ] || value=$(settings get global mobile_data)
    [ "$value" = 1 ]
}

# Someone else in the same network could ask for the owner's yes too, and get it.
leave_networks() {
    go_back
    if wifi_is_on; then
        echo wifi >>"$LEFT" || fail "Can't write to $DIR."
        svc wifi disable
    fi
    if data_is_on; then
        echo data >>"$LEFT" || fail "Can't write to $DIR."
        svc data disable
    fi
    tries=0
    while { wifi_is_on || data_is_on; } && [ $tries -lt 50 ]; do
        sleep 0.1
        tries=$((tries + 1))
    done
    if wifi_is_on; then
        go_back
        fail "The phone doesn't let ADB turn its Wi-Fi off. Turn it off yourself and run this again."
    fi
    if data_is_on; then
        go_back
        fail "The phone doesn't let ADB turn its mobile data off. Turn it off yourself and run this again."
    fi
}

go_back() {
    [ -e "$LEFT" ] || return
    while read -r network; do svc "$network" enable; done <"$LEFT"
    rm -f "$LEFT"
}

# Android turns wireless debugging off again where there is no Wi-Fi yet.
wait_for_wifi() {
    tries=0
    until cmd wifi status 2>/dev/null | grep -q 'is connected to' || [ $tries -ge 30 ]; do
        sleep 1
        tries=$((tries + 1))
    done
}

trust() {
    need_app
    pm grant "$APP" "$SWITCH" 2>/dev/null
    granted "${SWITCH##*.}" || fail "This phone doesn't let ADB give farhand that right. $HINT"
    leave_networks
    echo "farhand may now turn wireless debugging on. That right covers all of Android's own settings,"
    echo "and only \"undo\" takes it back. The phone is in no network until this is done."
}

# Gives farhand's key and its right back, if it ever had them.
untrust() {
    [ -n "$(apk)" ] && granted "${SWITCH##*.}" || return
    ask_app forget >/dev/null
    pm revoke "$APP" "$SWITCH"
}

stop_helper() {
    pkill -f '[c]om.yrfns.farhand.helper.HelperMain'
    tries=0
    while helper_runs && [ $tries -lt 20 ]; do
        sleep 0.1
        tries=$((tries + 1))
    done
    ! helper_runs
}

start_helper() {
    stop_helper || fail "The old helper doesn't stop. Restart the phone and try again."
    file=$(apk)
    # "package:<name> uid:<number>", for each app whose name contains this one.
    uid=$(pm list packages -U "$APP" | sed -n "s/^package:$APP uid:\([0-9]*\).*/\1/p" | head -n 1)
    [ -n "$uid" ] || fail "Android doesn't say which user farhand is."
    # Emptied here and not by the helper, or the last one's "ready" would count.
    : >"$LOG" || fail "Can't write to $DIR."
    # A session of its own, so that it outlives this ADB connection.
    CLASSPATH=$file setsid app_process / "$MAIN" "$APP" "$uid" "$file" >>"$LOG" 2>&1 </dev/null &
    tries=0
    while [ $tries -lt 100 ]; do
        if grep -q '^helper ready' "$LOG"; then
            echo "The helper runs. It ends when the phone restarts, when farhand is updated, or when"
            echo "USB debugging is switched off."
            return
        fi
        # Give it a moment to come up before its absence means anything.
        [ $tries -gt 20 ] && ! helper_runs && break
        sleep 0.1
        tries=$((tries + 1))
    done
    cat "$LOG" >&2
    stop_helper
    fail "The helper didn't start. farhand still works without it, with what is set up above."
}

setup() {
    need_app
    save_state
    # The screen without a question, and through the lock screen.
    appops set "$APP" PROJECT_MEDIA allow
    # Some phones refuse with a message, others without a word.
    [ "$(op_mode PROJECT_MEDIA)" = allow ] || fail "This phone doesn't let ADB allow screen sharing. $HINT"
    appops set "$APP" TURN_SCREEN_ON allow 2>/dev/null
    for grant in $GRANTS; do
        pm grant "$APP" "android.permission.$grant" 2>/dev/null
    done
    if ! touch_is_on; then
        rest=$(others "$(services)")
        settings put secure enabled_accessibility_services "${rest:+$rest:}$SERVICE"
        touch_is_on || fail "This phone doesn't let ADB turn on farhand's accessibility service. $HINT"
    fi
    settings put secure accessibility_enabled 1
    status
    start_helper
}

status() {
    echo "Screen without a question: $(op_mode PROJECT_MEDIA)"
    for grant in $GRANTS; do
        if granted "$grant"; then echo "$grant: allowed"; else echo "$grant: not allowed"; fi
    done
    if touch_is_on; then echo "Touch service: on"; else echo "Touch service: off"; fi
    if granted "${SWITCH##*.}"; then echo "Helper after a restart: farhand may start it"; else echo "Helper after a restart: from a computer"; fi
    if helper_runs; then echo "Helper: runs"; else echo "Helper: doesn't run"; fi
}

undo() {
    go_back
    stop_helper
    rm -f "$LOG"
    untrust
    [ -e "$STATE" ] || fail "There is no setup to undo."
    if [ "$(saved touch)" = no ]; then
        # Services that were turned on since then stay on.
        rest=$(others "$(services)")
        if [ -n "$rest" ]; then
            settings put secure enabled_accessibility_services "$rest"
        else
            restore enabled_accessibility_services "$(saved services)"
            restore accessibility_enabled "$(saved accessibility)"
        fi
    fi
    if [ -n "$(apk)" ]; then
        for op in $OPS; do
            appops set "$APP" "$op" "$(saved "op.$op")" 2>/dev/null
        done
        for grant in $GRANTS; do
            if [ "$(saved "grant.$grant")" = no ] && granted "$grant"; then
                pm revoke "$APP" "android.permission.$grant"
            fi
        done
    fi
    rm -f "$STATE"
    echo "The phone is as it was before farhand's setup."
}

# A secure setting back to what it was. "null" is how Android writes one that was never set.
restore() {
    # The list had no other service then, so what is left of it is nothing.
    [ "$1" = enabled_accessibility_services ] && [ "$2" != null ] && set -- "$1" ""
    if [ "$2" = null ]; then
        settings delete secure "$1" >/dev/null
    else
        settings put secure "$1" "$2"
    fi
}

case "$1" in
setup) setup ;;
helper)
    go_back
    need_app
    start_helper
    ;;
trust) trust ;;
key)
    wait_for_app key "$2"
    echo "The phone trusts farhand's key."
    ;;
return)
    go_back
    wait_for_wifi
    wait_for_app return
    echo "It worked: farhand has just started the helper by itself. It does so again after each"
    echo "restart, on a Wi-Fi that you allowed. The switch to end that is in farhand's settings."
    ;;
online) go_back ;;
stop) stop_helper ;;
status)
    need_app
    status
    ;;
undo) undo ;;
log) cat "$LOG" ;;
*)
    echo "usage: farhand-setup.sh setup | helper | trust | key <port> | return | online | stop | status | log | undo"
    exit 1
    ;;
esac
