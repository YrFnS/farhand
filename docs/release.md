# Making a release

Two downloads: an installer for Windows and an APK for phones. Linux builds
its own with `scripts/linux.sh`.

Raise `version` in `Cargo.toml`, and `versionCode` and `versionName` in
`android/app/build.gradle.kts`. Then, from the repository's own folder:

1. **FFmpeg.** `scripts/ffmpeg.sh`, on Linux or in WSL, builds the small one.
   Take `target/ffmpeg-windows` to the Windows PC, and the six source archives
   from `target/ffmpeg-build` too.
2. **The licences.** `python scripts/notices.py THIRD-PARTY.txt` with a
   `Title=file` for FFmpeg, x264, Opus, NVIDIA's and AMD's
   headers, Intel's libvpl, GCC's C++ library and Skia.
3. **farhand.exe.** With `FFMPEG_DIR` on that small FFmpeg, and `RUSTFLAGS` on
   `--remap-path-prefix=C:\Users\<you>=home`, or your name is in the program:
   `cargo build --release --locked -p farhand-desktop`.
4. **The installer.** Put `farhand.exe`, the FFmpeg DLLs, Microsoft's
   `vcruntime140.dll`, `LICENSE`, `NOTICE` and `THIRD-PARTY.txt` into one empty
   folder. With [Inno Setup](https://jrsoftware.org/isinfo.php):
   `ISCC /DVersion=0.1.1 /DFiles=C:\...\folder scripts\farhand.iss`.
5. **The APK.** With `FARHAND_KEYSTORE` and `FARHAND_KEYSTORE_PASSWORD` set:
   `gradlew assembleRelease` in `android/`. Always the same key: Android takes
   an update only from the key that signed the first one.
6. **Try both** on a device that has never built farhand.
7. **Publish** them with `THIRD-PARTY.txt`, `SHA256SUMS.txt` and the six source
   archives. x264 makes this FFmpeg GPL, and the GPL wants its source beside it.
