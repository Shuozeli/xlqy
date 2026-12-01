plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

android {
    namespace = "com.xlqy.mobile"
    compileSdk = 35

    defaultConfig {
        applicationId = "com.xlqy.mobile"
        minSdk = 26
        targetSdk = 35
        versionCode = 1
        versionName = "1.0.0"
        manifestPlaceholders["appLabel"] = "仙侣奇缘2"
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro"
            )
        }
        debug {
            isDebuggable = true
            // Device test builds install beside any other XLQY app on the phone:
            // the test build (.v2test), and with -PxlqyE2e=true the device-tier
            // E2E build (.v2e2e, scripts/build-e2e-apk.sh), which talks only to a
            // local test server and keeps its own storage.
            val e2e = project.findProperty("xlqyE2e") == "true"
            applicationIdSuffix = if (e2e) ".v2e2e" else ".v2test"
            versionNameSuffix = if (e2e) "-v2e2e" else "-v2test"
            manifestPlaceholders["appLabel"] = if (e2e) "仙侣奇缘2 E2E" else "仙侣奇缘2 测试版"
        }
    }

    // Keep all offline game asset pack shards & WASM uncompressed inside the APK
    // for instant O(1) AssetManager.openFd() random-access reads and fast builds.
    androidResources {
        noCompress += listOf("pack", "idx", "wasm", "fbs", "webp", "mp3", "wav")
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    kotlinOptions {
        jvmTarget = "17"
    }
}

dependencies {
    implementation("androidx.core:core-ktx:1.15.0")
    implementation("androidx.appcompat:appcompat:1.7.0")
    implementation("androidx.webkit:webkit:1.12.1")
}
