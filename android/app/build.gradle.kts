import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

val repoRoot = rootProject.projectDir.parentFile
val uniffiDir = layout.buildDirectory.dir("generated/uniffi")
val rustLibsDir = layout.buildDirectory.dir("rustJniLibs")

// CI overrides this with a monotonic value (1000 + Azure DevOps build id) so
// every published APK installs over the previous one. Local builds keep 9.
val ciVersionCode = (findProperty("scx2VersionCode") as String?)?.toIntOrNull()

android {
    namespace = "com.scx2.amp"
    compileSdk = 35

    defaultConfig {
        applicationId = "com.scx2.amp"
        minSdk = 26
        targetSdk = 35
        versionCode = ciVersionCode ?: 9
        versionName = "0.1.8"
        ndk {
            // The build script compiles whichever of these targets are
            // installed. arm64 is every modern phone; x86_64 runs the emulator.
            abiFilters += listOf("arm64-v8a", "x86_64")
        }
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    sourceSets["main"].kotlin.srcDir(uniffiDir)
    sourceSets["main"].jniLibs.srcDirs(rustLibsDir)

    packaging {
        jniLibs {
            // JNA loads libscx2.so by name; extraction keeps that reliable on
            // every Android version we support.
            useLegacyPackaging = true
        }
    }

    // A committed debug keystore keeps the APK signature stable across local
    // builds and CI agents. Without it every hosted pipeline run generates a
    // fresh ~/.android/debug.keystore, and Android refuses to install a new
    // build over an existing one (INSTALL_FAILED_UPDATE_INCOMPATIBLE).
    // Debug keys are public by definition; this one carries no release trust.
    signingConfigs {
        getByName("debug") {
            storeFile = file("../keystore/scx2-debug.keystore")
            storePassword = "android"
            keyAlias = "scx2debug"
            keyPassword = "android"
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = false
        }
    }
}

kotlin {
    compilerOptions {
        jvmTarget.set(JvmTarget.JVM_17)
    }
}

// Build the Rust cdylib and generate the UniFFI Kotlin binding before the app
// is compiled. The script is idempotent; Gradle skips the task when nothing in
// the Rust sources changed.
val buildRust = tasks.register<Exec>("buildRust") {
    group = "rust"
    description = "Build scx2 for Android and generate the UniFFI Kotlin bindings"
    workingDir = repoRoot
    commandLine(
        "bash",
        "android/build-rust.sh",
        uniffiDir.get().asFile.absolutePath,
        rustLibsDir.get().asFile.absolutePath,
    )
    inputs.files(
        fileTree(repoRoot) {
            include("Cargo.toml", "Cargo.lock", "uniffi.toml")
            include("src/**")
        },
    )
    outputs.dir(uniffiDir)
    outputs.dir(rustLibsDir)
}

tasks.named("preBuild").configure { dependsOn(buildRust) }

dependencies {
    val composeBom = platform("androidx.compose:compose-bom:2024.12.01")
    implementation(composeBom)

    implementation("androidx.core:core-ktx:1.15.0")
    implementation("androidx.activity:activity-compose:1.9.3")
    implementation("androidx.lifecycle:lifecycle-runtime-ktx:2.8.7")
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.ui:ui-tooling-preview")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.material:material-icons-core")

    // UniFFI's Kotlin binding uses JNA for the direct FFI mapping.
    implementation("net.java.dev.jna:jna:5.14.0@aar")

    testImplementation("junit:junit:4.13.2")

    debugImplementation("androidx.compose.ui:ui-tooling")
}
