#!/usr/bin/env bash
# Builds the Linux download: one file that brings its own FFmpeg.
#
#   scripts/appimage.sh            into target/farhand-<version>-linux-x86_64.AppImage
#   scripts/appimage.sh <folder>   the same with FFmpeg's sources that are there already
#
# Build it on Ubuntu 24.04, or it won't start on anything older than your own
# system. THIRD-PARTY.txt has to be in target/ first: docs/release.md.
#
# The graphics card's parts, PipeWire and ALSA stay the PC's own, because they
# have to fit its drivers.
set -euo pipefail

repo=$(cd "$(dirname "$0")/.." && pwd)
target=${CARGO_TARGET_DIR:-$repo/target}
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$repo/Cargo.toml" | head -n 1)
result=$target/farhand-$version-linux-x86_64.AppImage
runtime=https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64
runtime_sum=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d

for tool in mksquashfs:squashfs-tools patchelf:patchelf curl:curl cargo:rustup; do
    command -v "${tool%%:*}" >/dev/null || {
        echo "This PC still needs ${tool#*:}." >&2
        exit 1
    }
done
[ -f "$repo/target/THIRD-PARTY.txt" ] || {
    echo "target/THIRD-PARTY.txt isn't there. docs/release.md says how it is made." >&2
    exit 1
}

"$repo/scripts/ffmpeg.sh" --linux "$@"
ffmpeg=$repo/target/ffmpeg-linux
cd "$repo"
export PKG_CONFIG_PATH=$ffmpeg/lib/pkgconfig
# Without the second one the name of whoever builds it is in the program.
RUSTFLAGS="-C link-arg=-Wl,-rpath,\$ORIGIN/../lib --remap-path-prefix=$HOME=home" \
    cargo build --release --locked -p farhand-desktop

folder=$(mktemp -d)
trap 'rm -rf "$folder"' EXIT
app=$folder/app
mkdir -p "$app/usr/bin" "$app/usr/lib" "$app/usr/share/doc/farhand"
cp "$target/release/farhand" "$app/usr/bin/"
for library in "$ffmpeg"/lib/*.so; do
    name=$(patchelf --print-soname "$library")
    cp -L "$library" "$app/usr/lib/$name"
    patchelf --set-rpath "\$ORIGIN" "$app/usr/lib/$name"
    strip --strip-unneeded "$app/usr/lib/$name"
done
cp LICENSE NOTICE target/THIRD-PARTY.txt "$app/usr/share/doc/farhand/"
cp crates/desktop/assets/icon.svg "$app/farhand.svg"
ln -s farhand.svg "$app/.DirIcon"
cat >"$app/farhand.desktop" <<'END'
[Desktop Entry]
Type=Application
Name=farhand
Comment=Control your own devices from each other
Exec=farhand
Icon=farhand
Terminal=false
Categories=Network;RemoteAccess;
StartupWMClass=farhand
END
cat >"$app/AppRun" <<'END'
#!/bin/sh
# Says what is missing by name, and all of it at once.
here=$(dirname "$(readlink -f "$0")")
missing=$(ldd "$here/usr/bin/farhand" 2>/dev/null | sed -n 's/^[[:space:]]*\(.*\) => not found.*/  \1/p')
if [ -n "$missing" ]; then
    printf 'farhand needs these from your system:\n%s\n' "$missing" >&2
    exit 1
fi
exec "$here/usr/bin/farhand" "$@"
END
chmod 755 "$app/AppRun"

# An AppImage is a small program with the packed folder behind it.
curl -fsSLo "$folder/runtime" "$runtime"
echo "$runtime_sum  $folder/runtime" | sha256sum --check --quiet
mksquashfs "$app" "$folder/packed" -root-owned -noappend -comp zstd -quiet -no-progress
cat "$folder/runtime" "$folder/packed" >"$result"
chmod 755 "$result"
echo "Done: $result"
