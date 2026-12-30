import org.jetbrains.kotlin.gradle.dsl.JvmTarget

// Same toolchain and library pins as the Exact stock Wear SDK
// (apps/wear-material3-reference/.../SDK/build.gradle.kts at Exact 1342cf3a):
// AGP 9.1.0, Kotlin Compose plugin 2.3.20, Compose BOM 2026.03.01,
// Wear Compose Material3/Foundation 1.6.0, activity-compose 1.13.0.
plugins {
    id("com.android.application") version "9.1.0"
    id("org.jetbrains.kotlin.plugin.compose") version "2.3.20"
}

android {
    namespace = "com.wawona.wearreference"
    compileSdk = 36
    defaultConfig {
        applicationId = "com.wawona.wearreference"
        minSdk = 30
        targetSdk = 36
        versionCode = 1
        versionName = "1"
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    buildFeatures { compose = true }
}

kotlin {
    compilerOptions { jvmTarget.set(JvmTarget.JVM_17) }
}

dependencies {
    implementation(platform("androidx.compose:compose-bom:2026.03.01"))
    implementation("androidx.wear.compose:compose-material3:1.6.0")
    implementation("androidx.wear.compose:compose-foundation:1.6.0")
    implementation("androidx.activity:activity-compose:1.13.0")
}
