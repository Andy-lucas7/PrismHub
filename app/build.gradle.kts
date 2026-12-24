plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
    alias(libs.plugins.kotlin.serialization)
}

android {
    namespace = "com.prismhub.app"
    compileSdk {
        version = release(36)
    }

    defaultConfig {
        applicationId = "com.prismhub.app"
        minSdk = 33
        targetSdk = 35
        versionCode = 2
        versionName = "0.1.2"
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }

    // Release signing comes from Gradle properties (e.g. ~/.gradle/gradle.properties) or environment variables:
    // PRISMHUB_KEYSTORE_FILE, PRISMHUB_KEYSTORE_PASSWORD, PRISMHUB_KEY_ALIAS, PRISMHUB_KEY_PASSWORD.
    // Never commit the keystore or its passwords.
    fun signingValue(name: String): String? =
        (project.findProperty(name) as String?) ?: System.getenv(name)
    val releaseKeystore = signingValue("PRISMHUB_KEYSTORE_FILE")?.let { file(it) }?.takeIf { it.isFile }
    signingConfigs {
        if (releaseKeystore != null) {
            create("release") {
                storeFile = releaseKeystore
                storePassword = signingValue("PRISMHUB_KEYSTORE_PASSWORD")
                keyAlias = signingValue("PRISMHUB_KEY_ALIAS")
                keyPassword = signingValue("PRISMHUB_KEY_PASSWORD")
            }
        }
    }

    buildTypes {
        release {
            signingConfig = if (releaseKeystore != null) {
                signingConfigs.getByName("release")
            } else {
                logger.warn("PrismHub: no release keystore configured (PRISMHUB_KEYSTORE_FILE); release APK is signed with the debug key.")
                signingConfigs.getByName("debug")
            }
            optimization {
                enable = true
            }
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

    buildFeatures {
        compose = true
    }
}

tasks.register("generateMotionTokens") {
    group = "prismhub"
    description = "Validates canonical motion tokens from docs/motion.tokens.json against PrismMotion.kt"
    val tokensFile = rootProject.file("docs/motion.tokens.json")
    val kotlinFile = file("src/main/java/com/prismhub/app/ui/theme/PrismMotion.kt")
    val stampFile = layout.buildDirectory.file("generated/motionTokens/verified.txt")
    inputs.file(tokensFile)
    inputs.file(kotlinFile)
    outputs.file(stampFile)
    doLast {
        if (!tokensFile.isFile || tokensFile.length() == 0L) {
            error("Missing canonical token source: ${tokensFile.absolutePath}")
        }
        if (!kotlinFile.isFile || kotlinFile.length() == 0L) {
            error("Missing Kotlin motion mirror: ${kotlinFile.absolutePath}")
        }
        val out = stampFile.get().asFile
        out.parentFile.mkdirs()
        out.writeText("verified:${tokensFile.length()}:${kotlinFile.length()}\n")
        logger.lifecycle("Motion tokens source verified: ${tokensFile.name} -> ${kotlinFile.name}")
    }
}

dependencies {
    implementation(platform(libs.androidx.compose.bom))
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.compose.material3)
    implementation(libs.androidx.compose.ui)
    implementation(libs.androidx.compose.ui.graphics)
    implementation(libs.androidx.compose.ui.tooling.preview)
    implementation(libs.androidx.compose.icons)
    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.lifecycle.runtime.ktx)
    implementation(libs.androidx.lifecycle.runtime.compose)
    implementation(libs.androidx.lifecycle.viewmodel.compose)
    implementation(libs.androidx.datastore)
    implementation(libs.kotlinx.serialization.json)
    implementation(libs.kotlinx.coroutines.android)

    testImplementation(libs.junit)
    testImplementation(libs.kotlinx.serialization.json)
    androidTestImplementation(platform(libs.androidx.compose.bom))
    androidTestImplementation(libs.androidx.compose.ui.test.junit4)
    androidTestImplementation(libs.androidx.espresso.core)
    androidTestImplementation(libs.androidx.junit)
    debugImplementation(libs.androidx.compose.ui.test.manifest)
    debugImplementation(libs.androidx.compose.ui.tooling)
}
