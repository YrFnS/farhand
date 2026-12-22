# The Android app

Kotlin for the screen, the touches and the service; the core is Rust, in
`crates/android`, and Gradle builds it with cargo. Android 13 and newer.

## Build and install

Once, on Linux or Windows:

1. A JDK, version 17 or newer, and Rust from <https://rustup.rs>.
2. Android Studio, or only Google's "command line tools". Say where the SDK is
   in `ANDROID_HOME`, or in `android/local.properties` as `sdk.dir=…` (on
   Windows with `/` or `\\` in the path).
3. In a terminal, with `sdkmanager` from the SDK's `cmdline-tools/latest/bin`:

   ```
   sdkmanager --licenses
   sdkmanager "platform-tools" "ndk;29.0.14206865"
   rustup target add aarch64-linux-android
   ```

   Gradle gets the rest of the SDK itself.
4. On the phone: Developer options > USB debugging, then plug it in and allow
   this computer. `adb devices` shows it.

Each time, in `android/`:

| | Linux | Windows |
| --- | --- | --- |
| Build and install | `./gradlew installRelease` | `gradlew.bat installRelease` |
| With debugging, much slower | `./gradlew installDebug` | `gradlew.bat installDebug` |

Judge the speed only with the release build. It is signed with this computer's
debug key, so an update has to come from the same computer; from another one,
uninstall farhand first.

For an emulator add `-Pfarhand.abis=arm64-v8a,x86_64` and run
`rustup target add x86_64-linux-android` once.

The core alone: `./gradlew buildRustRelease` leaves `libfarhand_android.so`
under `app/build/generated/`.

## Set up a phone to be controlled

farhand works without this, but Android then asks each time someone wants to
see the screen, may stop when the phone locks, and shares the clipboard only
now and then. With the phone plugged in, in `android/scripts/` (on Windows in
the Command Prompt or PowerShell, not in Git Bash):

```
adb push farhand-setup.sh /data/local/tmp/
adb shell sh /data/local/tmp/farhand-setup.sh setup
```

After each restart of the phone and each update of farhand only the helper is
missing: the same with `helper` in place of `setup`. `status` says what is on,
`log` what the helper said last, and `undo` takes all of it back.

When something doesn't work, "Share a report" at the bottom of farhand's first
screen has the phone's model, what works on it and what went wrong.

## What the core needs from the app

- **Permissions** in the manifest: `INTERNET`, `ACCESS_NETWORK_STATE` (the core
  asks for the network's DNS servers) and `CHANGE_WIFI_MULTICAST_STATE`. From
  Android 17 on, an app that targets it also has to ask the person before it
  may talk to devices on the home network (`ACCESS_LOCAL_NETWORK`). Without
  that yes, nothing nearby is found or reached.
- **A multicast lock** while the app looks for devices or wants to be found.
  Wi-Fi drops the messages that discovery uses otherwise. It costs battery, so
  hold it only then:

  ```kotlin
  val wifi = context.applicationContext.getSystemService(WifiManager::class.java)
  val lock = wifi.createMulticastLock("farhand").apply { setReferenceCounted(false) }
  lock.acquire() // … and lock.release()
  ```

  The system also lets go of it when the process ends.
- **The application's context** for `Node.start`, not an activity's: the core
  keeps it for as long as the process lives.
- **Quick callbacks.** `Callbacks.kt` runs on the core's threads. Hand work for
  the screen to the main thread. What a listener throws is swallowed there, so
  a bug in one shows only as something that doesn't happen.
- **Buffers for one call.** A `ByteBuffer` that a callback brings points into
  the core's memory. Reading it later crashes the app.
- **No renaming.** The core finds `com.yrfns.farhand.core` by name. If R8 is
  ever turned on, it has to keep that package whole, or the library refuses to
  load.

`Types.kt`, `Callbacks.kt` and `Native.kt` go together with `crates/android`:
change both sides at once. `cargo test -p farhand-android` compares the enums,
and `crates/android/tests/run.sh` checks everything on a PC's JVM.
