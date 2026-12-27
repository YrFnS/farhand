#!/usr/bin/env bash
# Builds a small FFmpeg for farhand's downloads, on a Linux PC. It has what
# farhand uses and nothing else: a third of the files' size.
#
#   scripts/ffmpeg.sh                    for Windows, into target/ffmpeg-windows
#   scripts/ffmpeg.sh --linux            for the AppImage, into target/ffmpeg-linux
#   scripts/ffmpeg.sh [--linux] <folder> the same from sources that are there already
#
# For Windows, take the finished folder to the Windows PC and name it before the usual
# script: $env:FFMPEG_DIR = 'C:\...\ffmpeg-windows'
#
# For NVIDIA, AMD and Intel cards and the processor. x264 makes the result GPL.
set -euo pipefail

repo=$(cd "$(dirname "$0")/.." && pwd)
work=$repo/target/ffmpeg-build
system=windows
if [ "${1:-}" = --linux ]; then
    system=linux
    shift
fi
done=$repo/target/ffmpeg-$system
host=x86_64-w64-mingw32
sources=${1:-}
[ -z "$sources" ] || sources=$(cd "$sources" && pwd)

ubuntu=https://archive.ubuntu.com/ubuntu/pool
# <file> <where from> <SHA-256>
parts=(
    "ffmpeg-9.0.2.tar.xz https://ffmpeg.org/releases/ffmpeg-9.0.2.tar.xz
     8c3850283eb25fa026482078a04051e0be17347b09ef81a0849bec15a96e002e"
    "opus-1.5.2.tar.gz https://downloads.xiph.org/releases/opus/opus-1.5.2.tar.gz
     65c1d2f78b9f2fb20082c38cbe47c951ad5839345876e46941612ee87f9a7ce1"
    "x264-0480cb0.tar.xz $ubuntu/universe/x/x264/x264_0.165.3223+git20250910.0480cb0.orig.tar.xz
     de68ca43d0c6e09baeb86a38ed5cde86b0a84a21d6babcc569804201dc9df133"
    "nv-codec-headers-12.1.14.0.tar.xz $ubuntu/universe/n/nv-codec-headers/nv-codec-headers_12.1.14.0.orig.tar.xz
     0ca1a0c85b149646fa6ce4d600584507fdccf5a23d58e668d8701e89cee0c3fb"
    "amf-headers-1.5.3.tar.gz https://github.com/GPUOpen-LibrariesAndSDKs/AMF/releases/download/v1.5.3/AMF-headers-v1.5.3.tar.gz
     0f521ad98041f8001147cded4a660127f18b1c27a801a5cd691bda1fa48381be"
    "libvpl-2.18.0.tar.gz https://github.com/intel/libvpl/archive/refs/tags/v2.18.0.tar.gz
     94c7cec85c81564f5d3c2f0226dfd74c72cdcc35ab881a4b143d27ec6c2028be"
)

stop() {
    printf '%s\n' "$*" >&2
    exit 1
}

missing=()
tools=(gcc:gcc)
[ $system = linux ] || tools=("$host-gcc:mingw-w64-gcc" "$host-g++:mingw-w64-gcc" cmake:cmake)
for tool in "${tools[@]}" nasm:nasm make:make pkg-config:pkgconf curl:curl xz:xz; do
    command -v "${tool%%:*}" >/dev/null || missing+=("${tool#*:}")
done
[ ${#missing[@]} -eq 0 ] ||
    stop "This PC still needs: sudo pacman -S --needed ${missing[*]}
(These are Arch's names.) Run this, then this script again."

if [ $system = linux ]; then
    pkg-config --exists libva libva-drm libdrm || stop "This PC still needs the headers of libva and libdrm."
    # The last two are for Windows only.
    parts=("${parts[@]:0:4}")
fi

rm -rf "$repo/target/ffmpeg-build" "$done"
mkdir -p "$work" "$done"
cd "$work"

for part in "${parts[@]}"; do
    read -r file from sum <<<"$(tr '\n' ' ' <<<"$part")"
    if [ -n "$sources" ]; then
        cp "$sources/$file" .
    else
        echo "Getting $file"
        curl -fsSLo "$file" "$from"
    fi
    echo "$sum  $file" | sha256sum --check --quiet || stop "$file isn't the one that was tried."
    mkdir "${file%%-[0-9]*}"
    tar -xf "$file" -C "${file%%-[0-9]*}" --strip-components=1
done

libs=$work/libs
# A shared library takes only code that can lie anywhere.
opus=(--with-pic) x264=(--enable-pic)
if [ $system = linux ]; then
    export PKG_CONFIG_PATH=$libs/lib/pkgconfig
else
    export PKG_CONFIG_LIBDIR=$libs/lib/pkgconfig
    opus=(--host=$host) x264=(--host=$host --cross-prefix=$host-)
fi
jobs=$(nproc)
quietly() {
    "$@" >>"$work/log" 2>&1 || {
        tail -n 30 "$work/log" >&2
        stop "This failed: $1 ... The whole story is in $work/log."
    }
}

echo "Building opus"
cd "$work/opus"
quietly ./configure "${opus[@]}" --prefix="$libs" --disable-shared --enable-static \
    --disable-doc --disable-extra-programs CFLAGS="-O2 -D_FORTIFY_SOURCE=0"
quietly make -j"$jobs" install

echo "Building x264"
cd "$work/x264"
quietly ./configure "${x264[@]}" --prefix="$libs" --enable-static \
    --disable-cli --bit-depth=8 --chroma-format=420
quietly make -j"$jobs" install

quietly make -C "$work/nv-codec-headers" PREFIX="$libs" install

common=(--prefix="$done" --pkg-config=pkg-config --pkg-config-flags=--static
    --enable-shared --disable-static --enable-gpl
    --disable-autodetect --disable-everything --disable-programs --disable-doc
    --disable-avdevice --disable-avformat --disable-network --disable-debug
    --enable-pthreads --enable-libx264 --enable-libopus --enable-ffnvcodec --enable-nvenc
    --enable-decoder=h264,hevc,opus)

if [ $system = linux ]; then
    echo "Building FFmpeg"
    cd "$work/ffmpeg"
    quietly ./configure "${common[@]}" --enable-pic \
        --enable-vaapi --enable-libdrm --enable-cuda --enable-cuvid --enable-nvdec \
        --enable-encoder=h264_nvenc,hevc_nvenc,h264_vaapi,hevc_vaapi,libx264,libopus \
        --enable-hwaccel=h264_vaapi,hevc_vaapi,h264_nvdec,hevc_nvdec \
        --enable-filter=hwmap,scale_vaapi
    quietly make -j"$jobs" install
    cp COPYING.GPLv2 "$done/"
    echo "Done: $done"
    exit
fi

cp -r "$work/amf-headers/AMF" "$libs/include/"

# Only what finds Intel's driver, which has the encoder itself.
echo "Building libvpl"
quietly cmake -S "$work/libvpl" -B "$work/libvpl/made" -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_SYSTEM_NAME=Windows -DCMAKE_SYSTEM_PROCESSOR=AMD64 \
    -DCMAKE_C_COMPILER=$host-gcc -DCMAKE_CXX_COMPILER=$host-g++ -DCMAKE_RC_COMPILER=$host-windres \
    -DCMAKE_INSTALL_PREFIX="$libs" -DCMAKE_INSTALL_LIBDIR=lib \
    -DBUILD_SHARED_LIBS=OFF -DBUILD_EXAMPLES=OFF -DINSTALL_EXAMPLES=OFF
quietly cmake --build "$work/libvpl/made" -j"$jobs" --target install

echo "Building FFmpeg"
cd "$work/ffmpeg"
quietly ./configure "${common[@]}" --target-os=mingw32 --arch=x86_64 \
    --cross-prefix=$host- --disable-avfilter --disable-w32threads --enable-d3d11va \
    --enable-amf --enable-libvpl \
    --enable-encoder=h264_nvenc,hevc_nvenc,h264_amf,hevc_amf,h264_qsv,hevc_qsv,libx264,libopus \
    --enable-hwaccel=h264_d3d11va,h264_d3d11va2,hevc_d3d11va,hevc_d3d11va2 \
    --extra-ldflags=-static-libgcc --extra-libs="-Wl,-Bstatic,-lstdc++,-lwinpthread"
quietly make -j"$jobs" install

# Where Microsoft's linker looks for them.
mv "$done"/bin/*.lib "$done/lib/"
cp COPYING.GPLv2 "$done/"
echo "Done: $done"
du -ch "$done"/bin/*.dll
