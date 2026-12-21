plugins {
    alias(libs.plugins.android.application)
}

android {
    namespace = "com.yrfns.phase0"
    compileSdk { version = release(37) { minorApiLevel = 2 } }

    defaultConfig {
        applicationId = "com.yrfns.phase0"
        minSdk = 33
        targetSdk = 37
        versionCode = 1
        versionName = "0"
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}
