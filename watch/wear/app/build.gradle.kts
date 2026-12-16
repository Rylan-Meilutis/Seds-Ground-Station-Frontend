import groovy.json.JsonSlurper
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
}

// The Wear Data Layer only connects apps with the same applicationId and
// signing key as the phone app.
val gsApplicationId = (findProperty("gs26.applicationId") as String?) ?: "com.UBSEDS.GS26"

// Release signing with the phone app's key (scripts/build_targets.py passes
// these as ORG_GRADLE_PROJECT_* environment, never on the command line). A
// signingConfig is what signs a bundle (and the APK). The names have no dots
// on purpose: gradlew is a /bin/sh script, and dash (Ubuntu's /bin/sh, the CI
// runners') drops environment variables whose names are not shell
// identifiers, so ORG_GRADLE_PROJECT_gs26.signing.* never reached Gradle there
// and the Play bundle came out unsigned.
val gsSigningStore = findProperty("gs26SigningStoreFile") as String?

// The standalone Wear build checks the same packaged IDs and aliases as the phone overlay.
val iconRepo = rootProject.file("../..")
val iconCatalog = iconRepo.resolve("icons/app-icons.json")
val verifyLauncherCatalog = tasks.register<Exec>("verifyLauncherCatalog") {
    workingDir(iconRepo)
    val python = providers.environmentVariable("PYTHON").orElse(
        if (System.getProperty("os.name").startsWith("Windows")) "python" else "python3"
    )
    commandLine(python.get(), "scripts/android_launcher_catalog.py", "--check")
}
tasks.named("preBuild") { dependsOn(verifyLauncherCatalog) }

// Wear supplies the default artwork. Other IDs share the phone's packaged artwork.
val entries = (JsonSlurper().parse(iconCatalog) as Map<*, *>)["icons"] as List<*>
val alternateLauncherIds = entries.drop(1).map { (it as Map<*, *>)["id"] as String }

abstract class WearLauncherResources : Sync() {
    @get:OutputDirectory abstract val iconResources: DirectoryProperty
}

val wearLauncherResources = tasks.register<WearLauncherResources>("copyLauncherResources") {
    iconResources.set(layout.buildDirectory.dir("generated/launcherIcons"))
    into(iconResources)
    from(rootProject.file("../../platform/android/res")) {
        for (id in alternateLauncherIds) {
            include("mipmap-*/ic_launcher_${id}.*", "mipmap-*/ic_launcher_${id}_*")
        }
    }
    from(rootProject.file("../../platform/android/res")) {
        include("values/ic_launcher_colors.xml")
        filter { line: String -> line.takeUnless { it.contains("name=\"ic_launcher_background\"") } }
    }
}

androidComponents.onVariants { variant ->
    variant.sources.res?.addGeneratedSourceDirectory(wearLauncherResources, WearLauncherResources::iconResources)
}

android {
    sourceSets["main"].java.directories.add(rootProject.file("../../platform/android/launcher/java").absolutePath)
    sourceSets["androidTest"].java.directories.add(rootProject.file("../../platform/android/launcher/androidTest").absolutePath)
    namespace = "com.ubseds.gs26.wear"
    // API 37.2: Compose UI 1.13 needs at least 37.1. targetSdk stays 36.
    compileSdk {
        version = release(37) { minorApiLevel = 2 }
    }

    defaultConfig {
        testInstrumentationRunner = "com.ubseds.gs26.wear.WatchIconInstrumentation"
        applicationId = gsApplicationId
        minSdk = 30
        targetSdk = 36
        // Release bundles get -Pgs26.versionCode (1_000_000_000 + the phone's
        // versionCode) and -Pgs26.versionName (the phone's); see
        // docs/releasing.md. Local/dev builds keep these defaults.
        versionCode = (findProperty("gs26.versionCode") as String?)?.toInt() ?: 1
        versionName = (findProperty("gs26.versionName") as String?) ?: "1.0"
    }

    signingConfigs {
        if (gsSigningStore != null) {
            create("gs26Release") {
                storeFile = file(gsSigningStore)
                storePassword = findProperty("gs26SigningStorePassword") as String?
                keyAlias = findProperty("gs26SigningKeyAlias") as String?
                keyPassword = findProperty("gs26SigningKeyPassword") as String?
                (findProperty("gs26SigningStoreType") as String?)?.let { storeType = it }
            }
        }
    }

    buildTypes {
        release {
            if (gsSigningStore != null) signingConfig = signingConfigs.getByName("gs26Release")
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
