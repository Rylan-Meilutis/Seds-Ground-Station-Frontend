import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.android)
    alias(libs.plugins.kotlin.compose)
}

// The Wear Data Layer only connects apps with the same applicationId and
// signing key as the phone app.
val gsApplicationId = (findProperty("gs26.applicationId") as String?) ?: "com.UBSEDS.GS26"

android {
    namespace = "com.ubseds.gs26.wear"
    compileSdk = 36

    defaultConfig {
        applicationId = gsApplicationId
        minSdk = 30
        targetSdk = 36
        // Release bundles get -Pgs26.versionCode (1_000_000_000 + the phone's
        // versionCode) and -Pgs26.versionName (the phone's); see
        // docs/releasing.md. Local/dev builds keep these defaults.
        versionCode = (findProperty("gs26.versionCode") as String?)?.toInt() ?: 1
        versionName = (findProperty("gs26.versionName") as String?) ?: "1.0"
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"))
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    buildFeatures { compose = true }
    lint {
        abortOnError = true
        checkReleaseBuilds = false
    }
}

kotlin {
    compilerOptions { jvmTarget.set(JvmTarget.JVM_17) }
}

dependencies {
    implementation(project(":core"))
    implementation(libs.kotlinx.serialization.json)
    implementation(libs.kotlinx.coroutines.play.services)
    implementation(platform(libs.compose.bom))
    implementation(libs.compose.ui)
    implementation(libs.compose.foundation)
    implementation(libs.wear.compose.material)
    implementation(libs.wear.compose.foundation)
    implementation(libs.activity.compose)
    implementation(libs.lifecycle.runtime.compose)
    implementation(libs.lifecycle.viewmodel.compose)
    implementation(libs.core.ktx)
    implementation(libs.play.services.wearable)
    implementation(libs.play.services.location)
    // Push-to-talk tile.
    implementation(libs.wear.tiles)
    implementation(libs.wear.protolayout)
    implementation(libs.concurrent.futures)
    // Ambient (always-on) support and the Ongoing Activity watch-face chip
    // while voice chat or a shared search track runs in the background.
    implementation(libs.wear)
    implementation(libs.wear.ongoing)
}
