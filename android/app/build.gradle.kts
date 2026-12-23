plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
}

android {
    namespace = "io.github.yuhari278.vesper"
    compileSdk = 37

    defaultConfig {
        applicationId = "io.github.yuhari278.vesper"
        // Keep the same as API in native/build.sh.
        minSdk = 28
        targetSdk = 36
        versionCode = 1
        versionName = "0.1.0"
    }

    androidResources {
        // The big font files are kept as they are, so unpacking is quick.
        noCompress += "ttf"
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures {
        compose = true
    }

    lint {
        // This lint check crashes with these versions (IncompatibleClassChangeError).
        disable += "NullSafeMutableLiveData"
    }

    testOptions {
        unitTests.all {
            // The tests run on this computer with the engine built for it:
            // `cargo build -p vesper-android` in the project's main folder.
            it.systemProperty("java.library.path", rootDir.resolve("../target/debug").path)
            // Run them again when the engine changed.
            it.inputs.files(rootDir.resolve("../target/debug/libvesper_android.so")).optional()
        }
    }
}

kotlin {
    compilerOptions {
        jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17)
    }
}

/** The desktop app's fonts, so text boxes look the same. */
abstract class CopyFonts : Copy() {
    @get:OutputDirectory
    abstract val assets: DirectoryProperty
}

val copyFonts = tasks.register<CopyFonts>("copyFonts") {
    from(rootDir.resolve("../data/fonts"))
    into(assets.dir("fonts"))
}

androidComponents.onVariants { variant ->
    variant.sources.assets?.addGeneratedSourceDirectory(copyFonts, CopyFonts::assets)
}

dependencies {
    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.lifecycle.viewmodel.compose)

    implementation(platform(libs.compose.bom))
    implementation(libs.compose.ui)
    implementation(libs.compose.material3)

    testImplementation(libs.junit)
}
