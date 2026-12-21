#!/system/bin/sh
# Runs ON THE PHONE, with ADB's rights, so it is the same from Windows and Linux:
#   adb push scripts/phone.sh /data/local/tmp/phase0.sh
#   adb shell sh /data/local/tmp/phase0.sh setup    (or: helper, undo)
APP=com.yrfns.phase0
SERVICE=$APP/$APP.TouchService

installed() {
    pm path "$APP" >/dev/null 2>&1 || {
        echo "Install the app first: gradlew installDebug"
        exit 1
    }
}

# The accessibility services that are on, without this one.
others() {
    now=$(settings get secure enabled_accessibility_services)
    [ "$now" = null ] && now=
    echo "$now" | tr ':' '\n' | grep -v "^$APP/" | grep . | tr '\n' ':' | sed 's/:$//'
}

stop_helper() {
    # The brackets keep the pattern from matching this very command.
    pkill -f '[c]om.yrfns.phase0.Helper'
}

case "$1" in
setup)
    installed
    # Capture without a prompt, and through the lock screen.
    appops set "$APP" PROJECT_MEDIA allow || exit 1
    pm grant "$APP" android.permission.POST_NOTIFICATIONS 2>/dev/null
    pm grant "$APP" android.permission.ACCESS_LOCAL_NETWORK 2>/dev/null
    rest=$(others)
    settings put secure enabled_accessibility_services "${rest:+$rest:}$SERVICE" || exit 1
    settings put secure accessibility_enabled 1
    echo "Capture setting: $(appops get "$APP" PROJECT_MEDIA)"
    echo "Accessibility services now on: $(settings get secure enabled_accessibility_services)"
    ;;
helper)
    installed
    stop_helper
    apk=$(pm path "$APP" | head -n 1 | cut -d: -f2)
    token=$(head -c 16 /dev/urandom | od -An -tx1 | tr -d ' \n')
    CLASSPATH=$apk setsid app_process / "$APP.Helper" "$token" \
        >/data/local/tmp/phase0-helper.log 2>&1 </dev/null &
    sleep 2
    cat /data/local/tmp/phase0-helper.log
    am start -n "$APP/.MainActivity" --es helper_token "$token" >/dev/null
    ;;
undo)
    stop_helper
    rest=$(others)
    if [ -n "$rest" ]; then
        settings put secure enabled_accessibility_services "$rest"
    else
        settings delete secure enabled_accessibility_services >/dev/null
        settings put secure accessibility_enabled 0
    fi
    pm uninstall "$APP"
    ;;
*)
    echo "usage: phase0.sh setup | helper | undo"
    exit 1
    ;;
esac
