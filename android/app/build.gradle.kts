// No kotlin-android plugin: AGP 9 compiles Kotlin itself, and applying that plugin is now
// an error. The Compose plugin is still needed, and its version sets the Kotlin version.
plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

android {
    namespace = "app.tinyasr.dictate"
    // The Compose BOM this build uses needs API 37.1 to compile against: material3 1.5.0
    // asks for 37, and foundation and ui 1.13 ask for the 37.1 minor release.
    compileSdk = 37
    compileSdkMinor = 1

    defaultConfig {
        applicationId = "app.tinyasr.dictate"
        minSdk = 26
        // Deliberately behind the compile SDK: raising this opts the app in to new runtime
        // behavior on devices nobody has tested yet.
        targetSdk = 36
        versionCode = 7
        versionName = System.getenv("TINYASR_VERSION") ?: "0.3.4"
        // The engine is compiled by cargo-ndk and dropped in as shared libraries. Which
        // ABIs end up in which APK is decided by the splits block below, not here.
    }

    // One APK per ABI, never a fat universal one. A release build carries arm64-v8a only,
    // which is what every phone this is for runs. The emulator ABI is added only when a
    // test build asks for it with -PincludeEmulatorAbi, so a release never carries a second
    // APK nobody ships.
    splits {
        abi {
            isEnable = true
            reset()
            val abis = mutableListOf("arm64-v8a")
            if (project.hasProperty("includeEmulatorAbi")) abis += "x86_64"
            include(*abis.toTypedArray())
            isUniversalApk = false
        }
    }

    // Declared before buildTypes, because the release type below picks one of these
    // and this block runs in order.
    signingConfigs {
        create("ci") {
            val store = System.getenv("ANDROID_KEYSTORE_PATH")
            if (store != null) {
                storeFile = file(store)
                // The release keystore is PKCS12, made with keytool -storetype PKCS12, so it
                // says so here rather than relying on what the file is called.
                storeType = "PKCS12"
                storePassword = System.getenv("ANDROID_KEYSTORE_PASSWORD")
                keyAlias = System.getenv("ANDROID_KEY_ALIAS")
                keyPassword = System.getenv("ANDROID_KEY_PASSWORD")
            }
        }
    }

    buildTypes {
        release {
            // R8 and resource shrinking: the phone build shipped everything, including the parts
            // of Compose and of our own code nothing reaches. The engine's JNI methods are named
            // from Rust, so they are kept by name below; everything else can be renamed and
            // dropped. The emulator job installs this minified APK rather than a debug one, so
            // the proof runs against what users get.
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro",
            )
            // The CI keystore when the repository has one, the debug key otherwise so
            // the APK still installs for testing.
            signingConfig =
                if (System.getenv("ANDROID_KEYSTORE_PATH") != null) {
                    signingConfigs.getByName("ci")
                } else {
                    signingConfigs.getByName("debug")
                }
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    buildFeatures { compose = true }
}

dependencies {
    implementation(platform("androidx.compose:compose-bom:2026.12.00"))
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.ui:ui-tooling-preview")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.activity:activity-compose:1.11.0")
    implementation("androidx.core:core-ktx:1.17.0")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.9.4")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.11.0")
    testImplementation("junit:junit:4.13.2")
    androidTestImplementation("androidx.test.ext:junit:1.3.0")
    androidTestImplementation("androidx.test:runner:1.7.0")
    androidTestImplementation("androidx.test.uiautomator:uiautomator:2.4.1")
}
