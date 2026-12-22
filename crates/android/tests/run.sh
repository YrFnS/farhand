#!/usr/bin/env bash
# Runs the JNI layer on a PC's JVM, with -Xcheck:jni. Linux only.
#
#   run.sh           the checks in tests/jvm, with a stand-in for the core
#   run.sh nodes     two real nodes that pair and control each other, over
#                    this machine's own network (tests/nodes). It needs the
#                    real core: with `Node`'s stand-in it stops at once with
#                    "this part isn't built yet"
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
*)
    echo "usage: run.sh [jvm|nodes]" >&2
    exit 2
    ;;
esac
# Kotlin loads it by the real library's name.
cp "$built" "$out/lib/libfarhand_android.so"

sources+=("$repo/android/app/src/main/kotlin/com/yrfns/farhand/core")
options=(-jvm-target 17 -Werror -d "$out/classes")
if command -v kotlinc >/dev/null; then
    kotlinc "${options[@]}" "${sources[@]}"
    stdlib=$(dirname "$(readlink -f "$(command -v kotlinc)")")/../lib/kotlin-stdlib.jar
elif [ -n "${GRADLE_LIB:-}" ]; then
    stdlib=$(ls "$GRADLE_LIB"/kotlin-stdlib-[0-9]*.jar | head -n 1)
    java -cp "$GRADLE_LIB/*" org.jetbrains.kotlin.cli.jvm.K2JVMCompiler \
        -no-stdlib -no-reflect -cp "$stdlib" "${options[@]}" "${sources[@]}"
else
    echo "Put kotlinc on PATH, or set GRADLE_LIB to a Gradle's lib folder." >&2
    exit 2
fi

# What -Xcheck:jni finds only goes to the output, so look for it there.
log=$out/log.txt
status=0
LC_ALL=C.UTF-8 java -Xcheck:jni -Xmx512m -Djava.library.path="$out/lib" -cp "$out/classes:$stdlib" \
    "com.yrfns.farhand.core.$main" 2>&1 | tee "$log" || status=$?
if grep -E "WARNING.*(JNI|native)|FATAL ERROR in native" "$log" >/dev/null; then
    echo "-Xcheck:jni found something wrong, see above" >&2
    exit 1
fi
exit "$status"
