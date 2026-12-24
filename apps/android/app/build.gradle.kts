// SPDX-License-Identifier: GPL-2.0-or-later
plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.android)
    alias(libs.plugins.kotlin.compose)
}

val keystore = System.getenv("ANDROID_KEYSTORE_FILE")
val keystorePassword = System.getenv("ANDROID_KEYSTORE_PASSWORD")

android {
    namespace = "io.github.itscheney.nscript"
    compileSdk = 36

    defaultConfig {
        applicationId = "io.github.itscheney.nscript"
        minSdk = 28
        targetSdk = 36
        versionCode = System.getenv("VERSION_CODE")?.toInt() ?: 1
        versionName = "0.1.1"
        // Only the processors for which the engine was built. Libraries bring more.
        val built = file("src/main/jniLibs").list().orEmpty()
        if (built.isNotEmpty()) ndk { abiFilters += built }
    }

    // Lists the languages in the settings of the phone.
    androidResources { generateLocaleConfig = true }

    signingConfigs {
        if (!keystore.isNullOrEmpty() && !keystorePassword.isNullOrEmpty()) {
            create("release") {
                storeFile = file(keystore)
                storeType = "PKCS12"
                storePassword = keystorePassword
                keyAlias = "nscript"
                keyPassword = keystorePassword
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            signingConfig = signingConfigs.findByName("release")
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

    lint {
        // Newer versions need compileSdk 37, which this app does not use yet.
        disable += listOf("GradleDependency", "NewerVersionAvailable", "AndroidGradlePluginVersion", "OldTargetApi")
    }
}

kotlin {
    jvmToolchain(21)
    compilerOptions { jvmTarget = org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17 }
}

/** The fonts and instruments, which both apps share and which are downloaded, not committed. */
abstract class CopyShared : DefaultTask() {
    @get:InputFiles
    abstract val files: ConfigurableFileCollection

    @get:OutputDirectory
    abstract val output: DirectoryProperty

    @get:javax.inject.Inject
    abstract val fileSystem: FileSystemOperations

    @TaskAction
    fun copy() {
        val missing = files.files.filterNot { it.isFile }
        check(missing.isEmpty()) { "Missing shared files: $missing" }
        fileSystem.sync {
            from(files)
            into(output.dir("shared"))
        }
    }
}

val copyShared = tasks.register<CopyShared>("copyShared") {
    val shared = rootProject.layout.projectDirectory.dir("../shared")
    files.from(
        listOf(
            "BIZUDGothic-Regular.ttf",
            "NotoSansSC-Regular.otf",
            "TimGM6mb.sf2",
            "BIZUDGothic-OFL.txt",
            "NotoSansSC-OFL.txt",
        ).map { shared.file(it) },
    )
}

androidComponents {
    onVariants { variant ->
        variant.sources.assets?.addGeneratedSourceDirectory(copyShared, CopyShared::output)
    }
}

dependencies {
    implementation(platform(libs.compose.bom))
    implementation(libs.compose.ui)
    implementation(libs.compose.material3)
    implementation(libs.compose.icons)
    implementation(libs.androidx.core)
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.lifecycle.viewmodel.compose)
    implementation(libs.coroutines.android)
    testImplementation(libs.junit)
    testImplementation(libs.json)
}
