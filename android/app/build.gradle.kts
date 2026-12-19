import org.jetbrains.kotlin.gradle.dsl.JvmTarget
import org.jetbrains.kotlin.gradle.tasks.KotlinCompile

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
    alias(libs.plugins.kotlin.serialization)
}

// Architektury, pro které se sestaví jádro v Rustu (`-Psamar.abis=arm64-v8a,x86_64`).
// Výchozí je jen arm64-v8a (telefony a tablety), aby sestavení na slabém stroji netrvalo dlouho.
val rustAbis: List<String> =
    providers.gradleProperty("samar.abis").getOrElse("arm64-v8a").split(",").map(String::trim).filter(String::isNotEmpty)

android {
    // Stejný balíček jako dosavadní verze v GameActivity (packaging/android), aby šla nová verze
    // nainstalovat přes starou (podpis ladicím klíčem je u obou stejný).
    namespace = "io.github.luquas95.samar"
    compileSdk {
        version = release(libs.versions.compileSdk.get().toInt()) {
            minorApiLevel = libs.versions.compileSdkMinor.get().toInt()
        }
    }

    defaultConfig {
        applicationId = "io.github.luquas95.samar"
        minSdk = libs.versions.minSdk.get().toInt()
        targetSdk = libs.versions.targetSdk.get().toInt()
        versionCode = 1
        versionName = "0.1.0"
        ndk {
            abiFilters += rustAbis
        }
    }

    buildTypes {
        release {
            // Zmenšování zatím vypnuté; pravidla pro JNI jsou připravená v proguard-rules.pro.
            isMinifyEnabled = false
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
        }
        // Měření výkonu (`assemblePerf`): jako release, ale podepsané ladicím klíčem, aby šlo
        // nainstalovat přes ladicí verzi bez ztráty dat. Neladicí (ladicí build zpomaluje
        // Compose i sazbu textu několikanásobně), profilovatelné (gfxinfo, Perfetto).
        // Jádro v Rustu je ve všech typech stejné (`cargo ndk … build --release`).
        create("perf") {
            initWith(getByName("release"))
            isDebuggable = false
            isProfileable = true
            signingConfig = signingConfigs.getByName("debug")
            matchingFallbacks += "release"
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures {
        compose = true
    }

    testOptions {
        // Testy na JVM bez zařízení: třídy Androidu z android.jar (např. uvnitř SavedStateHandle)
        // vrátí výchozí hodnotu místo výjimky „Method … not mocked“. Testovaná logika Android nevolá.
        unitTests.isReturnDefaultValues = true
    }
}

tasks.withType<KotlinCompile>().configureEach {
    compilerOptions.jvmTarget.set(JvmTarget.JVM_17)
}

// Jádro v Rustu: `cargo ndk` sestaví `libsamar_ffi.so` (crate crates/samar-ffi) do src/main/jniLibs.
// Potřebuje `cargo install cargo-ndk`, cíle `rustup target add aarch64-linux-android …` a NDK
// (ANDROID_NDK_HOME nebo ndk/ v Android SDK). `-Psamar.skipCargo=true` krok přeskočí.
val repositoryRoot: File = rootDir.parentFile
val jniLibsDir: File = file("src/main/jniLibs")
val cargoNdk = tasks.register<Exec>("cargoNdk") {
    group = "build"
    description = "Sestaví jádro v Rustu (samar-ffi) pro Android přes cargo-ndk."
    workingDir = repositoryRoot
    val targets = rustAbis.flatMap { listOf("-t", it) }
    commandLine(
        listOf("cargo", "ndk") + targets +
            listOf("--platform", libs.versions.minSdk.get(), "-o", jniLibsDir.absolutePath) +
            listOf("build", "--release", "-p", "samar-ffi"),
    )
    inputs.dir(File(repositoryRoot, "crates"))
    inputs.file(File(repositoryRoot, "Cargo.lock"))
    inputs.property("abis", rustAbis)
    outputs.dir(jniLibsDir)
    // Provider se vyhodnotí až při běhu; uzávěr drží jen jeho, ne skript (konfigurační cache).
    val skipCargo = providers.gradleProperty("samar.skipCargo").map(String::toBoolean).orElse(false)
    onlyIf { !skipCargo.get() }
}

tasks.named("preBuild") {
    dependsOn(cargoNdk)
}

dependencies {
    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.lifecycle.runtime.compose)
    implementation(libs.androidx.lifecycle.viewmodel.compose)
    implementation(platform(libs.androidx.compose.bom))
    implementation(libs.androidx.compose.ui)
    implementation(libs.androidx.compose.foundation)
    implementation(libs.androidx.compose.material3)
    implementation(libs.androidx.compose.material.icons.core)
    implementation(libs.androidx.compose.ui.tooling.preview)
    debugImplementation(libs.androidx.compose.ui.tooling)
    implementation(libs.androidx.navigation.compose)
    implementation(libs.androidx.work.runtime)
    implementation(libs.kotlinx.coroutines.android)
    implementation(libs.kotlinx.serialization.json)

    testImplementation(libs.junit)
    testImplementation(libs.kotlinx.coroutines.test)
}
