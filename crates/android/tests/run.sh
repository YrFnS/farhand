#!/usr/bin/env bash
# Runs the JNI layer on a PC's JVM, with -Xcheck:jni. Linux only.
#
#   run.sh           the checks in tests/jvm, with a stand-in for the core
#   run.sh nodes     two real nodes that pair and control each other, over
#                    this machine's own network (tests/nodes). It needs the
#                    real core: with `Node`'s stand-in it stops at once with
#                    "this part isn't built yet"
#
#   run.sh pc        the phone's looking side with the real PC app, on a desktop
#                    of its own that nobody sees (tests/pc). It needs sway, foot,
#                    wev, wl-clipboard, ffprobe, and in ANDROID_JAR any
#                    android.jar, for names only
#
# Needs cargo, a JDK of 17 or newer, and the Kotlin compiler: `kotlinc` on
# PATH, or the lib folder of any Gradle in GRADLE_LIB.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$here/../../.." && pwd)
what=${1:-jvm}
target=$(cargo metadata --manifest-path "$repo/Cargo.toml" --format-version 1 --no-deps |
    sed 's/.*"target_directory":"\([^"]*\)".*/\1/')
out=$target/jvm-checks/$what
mkdir -p "$out/classes" "$out/lib"

case $what in
jvm)
    main=ChecksKt
    cargo build --locked --manifest-path "$repo/Cargo.toml" -p farhand-android \
        --example farhand_jvm_checks
    built=$target/debug/examples/libfarhand_jvm_checks.so
    sources=("$here/jvm/kotlin")
    ;;
nodes)
    main=NodesKt
    cargo build --locked --manifest-path "$repo/Cargo.toml" -p farhand-android
    built=$target/debug/libfarhand_android.so
    sources=("$here/nodes")
    ;;
pc)
    main=PcKt
    cargo build --locked --manifest-path "$repo/Cargo.toml" -p farhand-android -p farhand-desktop
    built=$target/debug/libfarhand_android.so
    app=$repo/android/app/src/main/kotlin/com/yrfns/farhand
    sources=("$here/pc" "$app/input/"{DirectReader,Gestures,Keys,StickyKeys,Typing}.kt
        "$app/viewer/"{ParameterSets,ViewTransform}.kt)
    # Only the names of Android's keys. The rest of that file would hide the JDK's own classes.
    names=$out/names
    mkdir -p "$names"
    (cd "$names" && jar xf "${ANDROID_JAR:?Set it to any android.jar}" \
        android/view/KeyEvent.class android/view/InputEvent.class android/os/Parcelable.class)
    ;;
*)
    echo "usage: run.sh [jvm|nodes|pc]" >&2
    exit 2
    ;;
esac
# Kotlin loads it by the real library's name.
cp "$built" "$out/lib/libfarhand_android.so"

sources+=("$repo/android/app/src/main/kotlin/com/yrfns/farhand/core")
options=(-jvm-target 17 -Werror -d "$out/classes")
if command -v kotlinc >/dev/null; then
    kotlinc ${names:+-cp "$names"} "${options[@]}" "${sources[@]}"
    stdlib=$(dirname "$(readlink -f "$(command -v kotlinc)")")/../lib/kotlin-stdlib.jar
elif [ -n "${GRADLE_LIB:-}" ]; then
    stdlib=$(ls "$GRADLE_LIB"/kotlin-stdlib-[0-9]*.jar | head -n 1)
    java -cp "$GRADLE_LIB/*" org.jetbrains.kotlin.cli.jvm.K2JVMCompiler \
        -no-stdlib -no-reflect -cp "$stdlib${names:+:$names}" "${options[@]}" "${sources[@]}"
else
    echo "Put kotlinc on PATH, or set GRADLE_LIB to a Gradle's lib folder." >&2
    exit 2
fi

run=("com.yrfns.farhand.core.$main")
if [ "$what" = pc ]; then
    # A desktop, a home and a runtime folder of its own, so that nothing of whoever runs this is
    # touched.
    desk=$(mktemp -d)
    chmod 700 "$desk"
    unset DISPLAY WAYLAND_DISPLAY HYPRLAND_INSTANCE_SIGNATURE DBUS_SESSION_BUS_ADDRESS
    export HOME=$desk XDG_RUNTIME_DIR=$desk XDG_DATA_HOME=$desk/data XDG_CONFIG_HOME=$desk/config SWAYSOCK=$desk/ipc
    printf '%s\n' 'output HEADLESS-1 resolution 1920x1080' 'default_border none' 'focus_follows_mouse no' \
        'for_window [app_id="ticks"] floating enable, resize set 300 200, move position 0 0' >"$desk/sway"
    WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 sway -c "$desk/sway" >"$desk/sway.log" 2>&1 &
    sway=$!
    trap 'kill "$sway"' EXIT
    until swaymsg -q nop 2>/dev/null; do
        kill -0 "$sway" || { cat "$desk/sway.log" >&2; exit 1; }
        sleep 0.1
    done
    export WAYLAND_DISPLAY=wayland-1
    run+=("$target/debug/farhand" "$desk")
fi

# What -Xcheck:jni finds only goes to the output, so look for it there.
log=$out/log.txt
status=0
LC_ALL=C.UTF-8 java -Xcheck:jni -Xmx512m -Djava.library.path="$out/lib" -cp "$out/classes:$stdlib" \
    "${run[@]}" 2>&1 | tee "$log" || status=$?
if grep -E "WARNING.*(JNI|native)|FATAL ERROR in native" "$log" >/dev/null; then
    echo "-Xcheck:jni found something wrong, see above" >&2
    exit 1
fi
exit "$status"
