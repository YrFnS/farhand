#!/usr/bin/env bash
# Runs every *Checks.kt here on a JVM, without a phone or the Android SDK.
# usage: KOTLIN_CHECK=<script that compiles the app and extra sources> run.sh <scratch dir>
# The script is called as: <script> <app dir> <package> <out dir> <extra sources...>
# and leaves the classes in <out dir>/classes. KOTLIN_STDLIB is Kotlin's own jar.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
: "${KOTLIN_CHECK:?set it to the script that compiles the app}"
std=${KOTLIN_STDLIB:-/opt/gradle-8.14.3/lib/kotlin-stdlib-2.0.21.jar}
out=${1:?where to put the classes}

"$KOTLIN_CHECK" "$here/../app" com.yrfns.farhand "$out" "$here"
failed=0
for file in "$here"/*Checks.kt; do
    name=$(basename "$file" .kt)
    package=$(sed -n 's/^package //p' "$file")
    echo "== $name"
    # Some checks read the repository, for tables that must match the Rust side.
    env -u JAVA_TOOL_OPTIONS java -Dfarhand.repo="$here/../.." -cp "$out/classes:$std" \
        "${package:+$package.}${name}Kt" || failed=1
done
exit $failed
