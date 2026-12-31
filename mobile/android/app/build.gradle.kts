plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

val gamePkgFile = rootProject.file("../../desktop/electron/package.json")
val gameVersionName: String = if (gamePkgFile.isFile) {
    Regex("\"version\"\\s*:\\s*\"([^\"]+)\"")
        .find(gamePkgFile.readText())
        ?.groupValues
        ?.getOrNull(1)
        ?: "0.8.26"
} else {
    "0.8.26"
}
val semverParts = gameVersionName.split('.').map { it.toIntOrNull() ?: 0 }
val gameVersionCode =
    (semverParts.getOrElse(0) { 0 } * 10000) +
        (semverParts.getOrElse(1) { 8 } * 100) +
        semverParts.getOrElse(2) { 26 }

// The app icon is not in the repository (tools/app_icon/README.md). It replaces
// the old emblem in src/main/res, which only a developer build may show.
val appIconRes = rootProject.file("../../app-icon/out/android/res")
val hasAppIcon = appIconRes.resolve("mipmap-anydpi-v26/ic_launcher.xml").isFile

android {
    namespace = "com.xlqy.mobile"
    compileSdk = 35

    defaultConfig {
        applicationId = "com.xlqy.mobile"
        minSdk = 26
        targetSdk = 35
        versionCode = gameVersionCode.coerceAtLeast(1)
        versionName = gameVersionName
        manifestPlaceholders["appLabel"] = "仙侣奇缘2"

        ndk {
            abiFilters += listOf("arm64-v8a", "x86_64")
        }
    }

    // Release APKs are signed only with the project's own release key, kept
    // outside the repository. Players install updates over the old APK, which
    // Android allows only with the same key, so a release is never signed with
    // a machine's debug key: without the key, assembleRelease fails.
    val releaseKeystore = System.getenv("XLQY_ANDROID_KEYSTORE")?.takeIf { it.isNotBlank() }
    signingConfigs {
        if (releaseKeystore != null) {
            create("release") {
                storeFile = file(releaseKeystore)
                storePassword = System.getenv("XLQY_ANDROID_KEYSTORE_PASSWORD")
                keyAlias = System.getenv("XLQY_ANDROID_KEY_ALIAS") ?: "xlqy"
                keyPassword = System.getenv("XLQY_ANDROID_KEY_PASSWORD")
                    ?: System.getenv("XLQY_ANDROID_KEYSTORE_PASSWORD")
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            signingConfig = if (releaseKeystore != null) signingConfigs.getByName("release") else null
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro"
            )
        }
        debug {
            isDebuggable = true
            val e2e = project.findProperty("xlqyE2e") == "true"
            applicationIdSuffix = if (e2e) ".v2e2e" else ".v2test"
            versionNameSuffix = if (e2e) "-v2e2e" else "-v2test"
            manifestPlaceholders["appLabel"] = if (e2e) "仙侣奇缘2 E2E" else "仙侣奇缘2 测试版"
        }
    }

    if (hasAppIcon) {
        listOf("debug", "release").forEach { sourceSets[it].res.srcDir(appIconRes) }
    }

    // Keep Godot `.pck` and offline XLPK v1 game asset shards uncompressed inside the APK
    // for zero-copy `pread64` random access directly from `base.apk`. The 单机版 server
    // data (`xlqy-offline-data.tgz`, already gzip) is read the same way.
    androidResources {
        noCompress += listOf("pack", "idx", "cfg", "pck", "scn", "gdc", "binary", "fbs", "webp", "mp3", "wav", "tgz", "hash")
        ignoreAssetsPattern = "!.svn:!.git:!.gitignore:!.ds_store:!*.scc:!CVS:!thumbs.db:!picasa.ini:!*~"
    }

    // Store 16KB-aligned native `.so` libraries uncompressed in APK so Android mmaps them directly.
    packaging {
        jniLibs {
            useLegacyPackaging = false
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    kotlinOptions {
        jvmTarget = "17"
    }
}

tasks.matching { it.name == "preReleaseBuild" }.configureEach {
    val ready = hasAppIcon
    doFirst {
        if (!ready) throw GradleException("no app icon: run tools/app_icon/make.py (see its README.md)")
    }
}

dependencies {
    implementation("androidx.core:core-ktx:1.15.0")
    implementation("androidx.appcompat:appcompat:1.7.0")
    implementation("androidx.fragment:fragment:1.8.6")
    implementation("androidx.core:core-splashscreen:1.0.1")
    implementation("androidx.documentfile:documentfile:1.1.0")
    debugImplementation(fileTree("libs/debug") { include("*.aar", "**/*.jar") })
    releaseImplementation(fileTree("libs/release") { include("*.aar", "**/*.jar") })
}
