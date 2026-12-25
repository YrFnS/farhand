import java.io.ByteArrayOutputStream
import javax.inject.Inject
import org.gradle.process.ExecOperations

plugins {
    alias(libs.plugins.android.application)
}

/** Android 13. The Rust library is linked for it too. */
val oldestAndroid = 33

/** The newest stable NDK, which the core is linked with. */
val newestNdk = "30.0.16248370"

android {
    namespace = "com.yrfns.farhand"
    compileSdk { version = release(37) { minorApiLevel = 2 } }
    ndkVersion = newestNdk

    defaultConfig {
        applicationId = "com.yrfns.farhand"
        minSdk = oldestAndroid
        targetSdk = 37
        versionCode = 1
        versionName = "0.1.0"
    }

    providers.environmentVariable("FARHAND_KEYSTORE").orNull?.let { path ->
        signingConfigs.create("kept") {
            storeFile = file(path)
            storePassword = providers.environmentVariable("FARHAND_KEYSTORE_PASSWORD").get()
            keyAlias = "farhand"
            keyPassword = storePassword
        }
    }

    buildTypes {
        release {
            // The kept key for the app that others download, and without one
            // this computer's own debug key, for the owner's phone.
            signingConfig = signingConfigs.findByName("kept") ?: signingConfigs.getByName("debug")
        }
    }

    lint {
        // `gradlew lint` runs it. Its opinion mustn't stop a build for the owner's own phone.
        checkReleaseBuilds = false
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

androidComponents {
    onVariants { variant ->
        val name = variant.name.replaceFirstChar(Char::uppercase)
        val rust = tasks.register<BuildRust>("buildRust$name") {
            repo = rootProject.layout.projectDirectory.dir("..")
            sdk = sdkComponents.sdkDirectory
            ndkVersion = newestNdk
            api = oldestAndroid
            release = variant.buildType == "release"
            // -Pfarhand.abis=arm64-v8a,x86_64 also builds for emulators.
            abis = providers.gradleProperty("farhand.abis").orElse("arm64-v8a")
            home = providers.systemProperty("user.home")
        }
        variant.sources.jniLibs?.addGeneratedSourceDirectory(rust, BuildRust::libraries)
    }
}

/** Builds `crates/android` with cargo and the NDK's own clang. */
@DisableCachingByDefault(because = "cargo knows itself what has changed")
abstract class BuildRust @Inject constructor(private val exec: ExecOperations) : DefaultTask() {
    @get:Internal abstract val repo: DirectoryProperty
    @get:Internal abstract val sdk: DirectoryProperty
    @get:Input abstract val ndkVersion: Property<String>
    @get:Input abstract val api: Property<Int>
    @get:Input abstract val release: Property<Boolean>
    @get:Input abstract val abis: Property<String>
    @get:Internal abstract val home: Property<String>
    @get:OutputDirectory abstract val libraries: DirectoryProperty

    init {
        outputs.upToDateWhen { false }
    }

    @TaskAction
    fun build() {
        val windows = File.separatorChar == '\\'
        val exe = if (windows) ".exe" else ""
        val sdkDir = sdk.get().asFile
        val prebuilt = sdkDir.resolve("ndk/${ndkVersion.get()}/toolchains/llvm/prebuilt")
        val tools = prebuilt.listFiles()?.firstOrNull { it.resolve("bin/clang$exe").exists() }
            ?.resolve("bin")
            ?: throw GradleException(
                "The Android NDK is missing from $sdkDir. Run:\n" +
                    "  sdkmanager \"ndk/${ndkVersion.get()}\"",
            )
        val targetDir = repo.get().asFile.resolve("target")
        val out = libraries.get().asFile
        out.deleteRecursively()
        for (abi in abis.get().split(',').map(String::trim)) {
            val target = when (abi) {
                "arm64-v8a" -> "aarch64-linux-android"
                "x86_64" -> "x86_64-linux-android"
                else -> throw GradleException("farhand.abis can hold arm64-v8a and x86_64, not $abi")
            }
            checkTarget(target, exe)
            cargo(target, tools, exe, targetDir)
            val profile = if (release.get()) "release" else "debug"
            val library = "libfarhand_android.so"
            targetDir.resolve("$target/$profile/$library").copyTo(out.resolve("$abi/$library"))
        }
    }

    private fun cargo(target: String, tools: File, exe: String, targetDir: File) {
        val clang = tools.resolve("clang$exe").path
        val clangTarget = "--target=$target${api.get()}"
        val lower = target.replace('-', '_')
        exec.exec {
            workingDir = repo.get().asFile
            // The linker is clang itself: its wrappers are scripts on Windows.
            environment("CARGO_TARGET_${lower.uppercase()}_LINKER", clang)
            environment("CC_$lower", clang)
            environment("CXX_$lower", tools.resolve("clang++$exe").path)
            environment("AR_$lower", tools.resolve("llvm-ar$exe").path)
            environment("CFLAGS_$lower", clangTarget)
            environment("CXXFLAGS_$lower", clangTarget)
            // For every crate and not only ours: cargo also links iroh-relay by itself.
            environment(
                "CARGO_ENCODED_RUSTFLAGS",
                listOf(
                    "-Clink-arg=$clangTarget",
                    // Phones with 16 KB pages load nothing that is packed tighter.
                    "-Clink-arg=-Wl,-z,max-page-size=16384",
                    // Rust keeps the paths of its sources, and they name whoever built it.
                    "--remap-path-prefix=${home.get()}=home",
                ).joinToString("\u001f"),
            )
            val command = mutableListOf(
                rustTool("cargo", exe), "rustc", "--locked", "-p", "farhand-android", "--lib",
                "--crate-type", "cdylib", "--target", target, "--target-dir", targetDir.path,
            )
            if (release.get()) command += "--release"
            commandLine(command)
        }
    }

    private fun checkTarget(target: String, exe: String) {
        val found = ByteArrayOutputStream()
        val result = try {
            exec.exec {
                workingDir = repo.get().asFile
                commandLine(
                    rustTool("rustc", exe), "--print", "target-libdir", "--target", target,
                )
                standardOutput = found
                isIgnoreExitValue = true
            }
        } catch (_: Exception) {
            throw GradleException("Rust is missing. Get it from https://rustup.rs, then run this again.")
        }
        if (result.exitValue != 0 || !File(found.toString().trim()).isDirectory) {
            throw GradleException("Rust can't build for this phone yet. Run:\n  rustup target add $target")
        }
    }

    /** Android Studio often starts without the PATH that rustup set up. */
    private fun rustTool(name: String, exe: String): String =
        File(home.get(), ".cargo/bin/$name$exe").takeIf(File::exists)?.path ?: name
}
