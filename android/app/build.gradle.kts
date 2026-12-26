plugins {
    id("com.android.application")
}

android {
    namespace = "io.github.gallifree.reliboard"
    compileSdk = 36

    defaultConfig {
        applicationId = "io.github.gallifree.reliboard"
        minSdk = 30
        targetSdk = 36
        versionCode = 1
        versionName = "0.1.0"
        ndk { abiFilters += "arm64-v8a" }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

// Cargo knows by itself what is out of date: always ask it.
val buildNative = tasks.register<Exec>("buildNative") {
    workingDir = rootDir.parentFile
    commandLine("./build-native.sh")
}

tasks.named("preBuild") { dependsOn(buildNative) }
