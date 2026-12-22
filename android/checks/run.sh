#!/usr/bin/env bash
# Runs the checks of the app's plain logic on a JVM: every *Checks.kt here.
# usage: run.sh <folder with the compiled classes in classes/>
# Compile the app and this folder together first, with Android's API to compile against.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
out=$(realpath "$1")
std=${KOTLIN_STDLIB:-$(find /opt/gradle*/lib -name 'kotlin-stdlib-2*.jar' | sort | tail -n 1)}
for file in "$here"/*Checks.kt; do
    name=$(sed -n 's/^package //p' "$file").$(basename "$file" .kt)
    echo "== $name"
    java -cp "$out/classes:$std" -Drepo="$here/../.." "${name}Kt"
done
