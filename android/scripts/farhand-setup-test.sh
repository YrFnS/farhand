#!/usr/bin/env bash
# Runs farhand-setup.sh against a phone made of files and stand-in commands.
# usage: farhand-setup-test.sh [shell to run it with, "dash" by default]
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
shell=${1:-dash}
phone=$(mktemp -d "${TMPDIR:-/tmp}/farhand-setup-test.XXXXXX")
export PHONE=$phone FARHAND_DIR=$phone/tmp
mkdir "$phone/bin" "$phone/tmp" "$phone/ops" "$phone/grants" "$phone/secure"

command_file() {
    { echo '#!/bin/sh'; cat; } >"$phone/bin/$1"
    chmod +x "$phone/bin/$1"
}

command_file pm <<'P'
case "$1" in
path) [ "$2" = com.yrfns.farhand ] && [ -e "$PHONE/apk" ] && echo "package:$PHONE/apk" ;;
list) printf 'package:com.yrfns.farhand.other uid:10111\npackage:com.yrfns.farhand uid:10234\n' ;;
grant)
    # Android older than 17 doesn't know this one.
    [ "$3" = android.permission.ACCESS_LOCAL_NETWORK ] && exit 255
    : >"$PHONE/grants/$3" ;;
revoke) unlink "$PHONE/grants/$3" ;;
esac
P
command_file appops <<'P'
case "$1" in
get)
    if [ -e "$PHONE/ops/$3" ]; then echo "$3: $(cat "$PHONE/ops/$3"); time=+1m ago"
    else printf 'No operations.\nDefault mode: ignore\n'; fi ;;
set) [ -e "$PHONE/strict" ] || echo "$4" >"$PHONE/ops/$3" ;;
esac
P
command_file settings <<'P'
case "$1" in
get) if [ -e "$PHONE/secure/$3" ]; then cat "$PHONE/secure/$3"; else echo null; fi ;;
put) printf '%s\n' "$4" >"$PHONE/secure/$3" ;;
delete) unlink "$PHONE/secure/$3"; echo "Deleted 1 rows" ;;
esac
P
command_file dumpsys <<'P'
for grant in "$PHONE"/grants/*; do
    [ -e "$grant" ] && echo "      $(basename "$grant"): granted=true, flags=[ USER_SET ]"
done
P
command_file svc <<'P'
[ -e "$PHONE/stuck" ] && exit
case "$1" in wifi) name=wifi_on ;; data) name=mobile_data$(cat "$PHONE/secure/multi_sim_data_call" 2>/dev/null) ;; esac
case "$2" in enable) echo 1 ;; disable) echo 0 ;; esac >"$PHONE/secure/$name"
P
command_file cmd <<'P'
[ "$(cat "$PHONE/secure/wifi_on")" = 1 ] && echo 'Wifi is connected to "home"'
P
# farhand's own part: the owner's yes comes after the second look.
command_file am <<'P'
while [ $# -gt 0 ]; do [ "$1 $2" = "--es step" ] && step=$3; [ "$1 $2" = "--ei port" ] && port=$3; shift; done
echo "$step $port" >>"$PHONE/asked"
case "$step" in
key | return) answer=wait; echo 2 >"$PHONE/looks" ;;
state)
    looks=$(cat "$PHONE/looks")
    if [ "$looks" -gt 0 ]; then answer="wait AB:CD"; echo $((looks - 1)) >"$PHONE/looks"
    elif [ -e "$PHONE/no" ]; then answer="the owner said no"
    else answer=ok; fi ;;
*) answer=ok ;;
esac
echo "Broadcasting: Intent { cmp=com.yrfns.farhand/.helper.ReturnReceiver (has extras) }"
echo "Broadcast completed: result=0, data=\"$answer\""
P
# So that a wait for the owner doesn't take long. The others wait for real.
command_file sleep <<P
case "\$1" in 1) set -- 0.02 ;; esac
exec "$(command -v sleep)" "\$@"
P
command_file setsid <<'P'
exec "$@"
P
command_file app_process <<'P'
echo "$CLASSPATH|$*" >"$PHONE/started"
[ -e "$PHONE/broken" ] && { echo "java.lang.Error: no"; exit 1; }
echo $$ >"$PHONE/pid"
echo "helper ready"
exec sleep 600
P
command_file pgrep <<'P'
echo com.yrfns.farhand.helper.HelperMain | grep -q "$2" && [ -e "$PHONE/pid" ] && kill -0 "$(cat "$PHONE/pid")" 2>/dev/null
P
command_file pkill <<'P'
pgrep "$@" && kill "$(cat "$PHONE/pid")"
P
export PATH=$phone/bin:$PATH

run() { "$shell" "$here/farhand-setup.sh" "$@"; }
# `appops set ... default` leaves a line behind that means the same as none.
snapshot() { (cd "$phone" && for f in ops/* grants/* secure/*; do if [ -e "$f" ]; then echo "$f=$(cat "$f")"; fi; done) | grep -v '=default$' || true; }
stop() { if [ -e "$phone/pid" ]; then kill "$(cat "$phone/pid")" 2>/dev/null || true; fi; }
trap stop EXIT
is() { [ "$2" = "$3" ] || { printf 'FAILED: %s\n  wanted: %s\n  got:    %s\n' "$1" "$3" "$2" >&2; exit 1; }; echo "ok: $1"; }
refuses() { if out=$("${@:2}" 2>&1); then echo "FAILED: $1 was accepted" >&2; exit 1; fi; echo "ok: $1 ($out)"; }
ours=com.yrfns.farhand/com.yrfns.farhand.host.TouchService

refuses "setup without the app" run setup
: >"$phone/apk"
refuses "no word" run
refuses "undo without a setup" run undo

# As on phones that ignore ADB without a word until a switch is on.
: >"$phone/strict"
refuses "a phone that ignores ADB" run setup
unlink "$phone/strict"
unlink "$phone/tmp/farhand-setup.state"

before=$(snapshot)
run setup >/dev/null
is "screen sharing allowed" "$(cat "$phone/ops/PROJECT_MEDIA")" allow
is "the service is on" "$(cat "$phone/secure/enabled_accessibility_services")" "$ours"
is "accessibility is on" "$(cat "$phone/secure/accessibility_enabled")" 1
is "the helper got its arguments" "$(cat "$phone/started")" \
    "$phone/apk|/ com.yrfns.farhand.helper.HelperMain com.yrfns.farhand 10234 $phone/apk"
first=$(cat "$phone/pid")
run setup >/dev/null
is "a second setup adds nothing" "$(cat "$phone/secure/enabled_accessibility_services")" "$ours"
is "the first helper has gone" "$(kill -0 "$first" 2>/dev/null && echo runs || echo gone)" gone
run undo >/dev/null
is "undo on a fresh phone" "$(snapshot)" "$before"
is "undo stops the helper" "$(pgrep -f '[c]om.yrfns.farhand.helper.HelperMain' && echo runs || echo gone)" gone

echo "a.b/.Reader:c.d/c.d.Buttons" >"$phone/secure/enabled_accessibility_services"
echo 1 >"$phone/secure/accessibility_enabled"
echo ignore >"$phone/ops/PROJECT_MEDIA"
: >"$phone/grants/android.permission.POST_NOTIFICATIONS"
before=$(snapshot)
run setup >/dev/null
is "other services stay" "$(cat "$phone/secure/enabled_accessibility_services")" "a.b/.Reader:c.d/c.d.Buttons:$ours"
echo "c.d/c.d.Buttons:$ours:e.f/.New" >"$phone/secure/enabled_accessibility_services"
run undo >/dev/null
is "undo keeps later changes of others" "$(cat "$phone/secure/enabled_accessibility_services")" "c.d/c.d.Buttons:e.f/.New"
echo "a.b/.Reader:c.d/c.d.Buttons" >"$phone/secure/enabled_accessibility_services"
is "undo on a used phone" "$(snapshot)" "$before"

run setup >/dev/null
is "a restart takes a computer" "$(run status | tail -n 2 | head -n 1)" "Helper after a restart: from a computer"
echo 1 >"$phone/secure/wifi_on"
echo 1 >"$phone/secure/mobile_data"
: >"$phone/stuck"
refuses "a phone that stays in its Wi-Fi" run trust
unlink "$phone/stuck"
networks() { cat "$phone/secure/wifi_on" "$phone/secure/mobile_data" | tr -d '\n'; }
run trust >/dev/null
is "it leaves its networks" "$(networks)" 00
is "farhand may start it" "$(run status | tail -n 2 | head -n 1)" "Helper after a restart: farhand may start it"
is "the key's fingerprint is shown once" "$(run key 5555 | grep -c '^AB:CD$')" 1
is "it stays away until the port is closed" "$(networks)" 00
run return >/dev/null
is "it goes back" "$(networks)" 11
echo 0 >"$phone/secure/mobile_data"
run trust >/dev/null
run online
is "it goes back only where it was" "$(networks)" 10
is "farhand was asked each step" "$(tr '\n' ',' <"$phone/asked")" "key 5555,state 0,state 0,state 0,return 0,state 0,state 0,state 0,"
# Two SIM slots: the plain setting is stale, the SIM's own one counts.
echo 3 >"$phone/secure/multi_sim_data_call"
echo 0 >"$phone/secure/mobile_data"
echo 1 >"$phone/secure/mobile_data3"
run trust >/dev/null
is "it turns off the SIM's mobile data" "$(cat "$phone/secure/mobile_data3")" 0
run online
is "and turns it on again" "$(cat "$phone/secure/mobile_data3")" 1
unlink "$phone/secure/multi_sim_data_call"
unlink "$phone/secure/mobile_data3"
: >"$phone/no"
refuses "a key that the owner refused" run key 5555
unlink "$phone/no"
unlink "$phone/secure/wifi_on"
unlink "$phone/secure/mobile_data"
run undo >/dev/null
is "undo makes farhand forget its key" "$(tail -n 1 "$phone/asked")" "forget 0"
is "undo takes farhand's right" "$(snapshot)" "$before"

: >"$phone/broken"
refuses "a helper that doesn't start" run helper
unlink "$phone/broken"
run helper >/dev/null
is "status" "$(run status | tail -n 1)" "Helper: runs"
run stop
is "stop" "$(run status | tail -n 1)" "Helper: doesn't run"
echo "all ok with $shell, in $phone"
