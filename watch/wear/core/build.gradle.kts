import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    alias(libs.plugins.kotlin.jvm)
    alias(libs.plugins.kotlin.serialization)
}

java {
    sourceCompatibility = JavaVersion.VERSION_17
    targetCompatibility = JavaVersion.VERSION_17
}

kotlin {
    compilerOptions { jvmTarget.set(JvmTarget.JVM_17) }
}

dependencies {
    implementation(libs.kotlinx.serialization.json)
    testImplementation(libs.junit)
}

tasks.test {
    // Shared vectors live next to this Gradle project: ui/watch/test-vectors.json.
    systemProperty("gs26.testVectors", rootProject.file("../test-vectors.json").absolutePath)
    // The one Actions colour table (phone, web app, Apple Watch, Wear OS).
    systemProperty("gs26.actionRoles", rootProject.file("../action-roles.json").absolutePath)
    // Every label the station can put on the watch (GroundStation26 contract fixture, UI copy).
    systemProperty(
        "gs26.actionLabels",
        rootProject.file("../../tests/fixtures/backend-contract/watch/action-labels.json").absolutePath,
    )
    testLogging { events("failed"); showStandardStreams = false }
}
