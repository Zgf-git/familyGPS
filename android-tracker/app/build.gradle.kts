plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

android {
    namespace = "com.family.gpstracker"
    compileSdk = 34

    buildFeatures {
        buildConfig = true
    }

    defaultConfig {
        applicationId = "com.family.gpstracker"
        minSdk = 26
        targetSdk = 34
        versionCode = 3
        versionName = "1.1.1"

        val defaultServerUrl = (System.getenv("FATHER_SERVER_URL") ?: "")
            .trim()
            .ifEmpty { "https://resetcodex.xyz" }
            .replace("\"", "\\\"")
        val defaultDeviceToken = (System.getenv("FATHER_DEVICE_TOKEN") ?: "")
            .trim()
            .ifEmpty { "Q5wpgjr1QknIiFG7yclcSUvi" }
            .replace("\"", "\\\"")
        val defaultFamilyPhone = (System.getenv("FATHER_FAMILY_PHONE") ?: "")
            .trim()
            .ifEmpty { "15393511170" }
            .replace("\"", "\\\"")

        buildConfigField("String", "DEFAULT_SERVER_URL", "\"$defaultServerUrl\"")
        buildConfigField("String", "DEFAULT_DEVICE_TOKEN", "\"$defaultDeviceToken\"")
        buildConfigField("String", "DEFAULT_FAMILY_PHONE", "\"$defaultFamilyPhone\"")
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro"
            )
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    kotlinOptions {
        jvmTarget = "17"
    }
}

dependencies {
    implementation("androidx.core:core-ktx:1.13.1")
    implementation("androidx.appcompat:appcompat:1.7.0")
    implementation("com.squareup.okhttp3:okhttp:4.12.0")
}
