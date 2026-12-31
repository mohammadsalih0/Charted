plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

android {
    namespace = "app.charted"
    compileSdk = 36
    defaultConfig {
        applicationId = "app.charted"
        minSdk = 26 // provisional; the real floor is decided in A8
        targetSdk = 36
        versionCode = 1
        versionName = "1.0"
        ndk { abiFilters += listOf("arm64-v8a", "x86_64") }
    }
    // Set by the release workflow; without it the release APK is left unsigned.
    signingConfigs {
        val store = System.getenv("SIGNING_STORE_FILE")
        if (!store.isNullOrBlank()) create("release") {
            storeFile = file(store)
            storePassword = System.getenv("KEY_STORE_PASSWORD")
            keyAlias = System.getenv("ALIAS")
            keyPassword = System.getenv("KEY_PASSWORD")
        }
    }
    buildTypes { release { signingConfigs.findByName("release")?.let { signingConfig = it } } }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    buildFeatures { compose = true }
}

dependencies {
    implementation(platform("androidx.compose:compose-bom:2025.01.01")) // Apache-2.0
    implementation("androidx.compose.material3:material3")
    implementation("androidx.activity:activity-compose:1.10.0") // Apache-2.0
    implementation("androidx.core:core:1.15.0") // Apache-2.0; FileProvider for camera photos
    implementation("net.java.dev.jna:jna:5.15.0@aar") // Apache-2.0 or LGPL-2.1; UniFFI needs it
}

kotlin { compilerOptions { jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17) } }
