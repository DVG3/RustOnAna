import org.gradle.api.file.DirectoryProperty
import org.gradle.api.tasks.OutputDirectory
import org.gradle.api.tasks.Sync

plugins {
    id("com.android.application")
}

abstract class StagePackAssets : Sync() {
    @get:OutputDirectory
    abstract val outputDir: DirectoryProperty
}

val appVersionName = "0.2.1"
val appVersionCode = 4

android {
    namespace = "com.rustonana.app"
    compileSdk = 36
    ndkVersion = "28.2.13676358"

    defaultConfig {
        applicationId = "com.rustonana.app"
        minSdk = 26
        targetSdk = 34
        versionCode = appVersionCode
        versionName = appVersionName
        ndk {
            abiFilters.add("arm64-v8a")
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            signingConfig = signingConfigs.getByName("debug")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    packaging {
        jniLibs {
            useLegacyPackaging = false
        }
    }
}

// Stage only the files needed at runtime from the prebuilt pack. The pack
// itself stays gitignored at the repo root; it is never duplicated in the tree.
val stagePackAssets = tasks.register<StagePackAssets>("stagePackAssets") {
    val source = rootProject.layout.projectDirectory.dir("../assets/packs/za-anatomy")
    val required = listOf("manifest.toml", "anatomy.json", "model.glb", "i18n/vi.json")
    doFirst {
        val missing = required.filterNot { source.file(it).asFile.exists() }
        check(missing.isEmpty()) {
            "Missing anatomy pack files under ${source.asFile}: ${missing.joinToString()}. " +
                "Build the pack first with `cargo run --release --bin anatomy-cli -- pack build`."
        }
    }
    from(source) {
        include("manifest.toml", "anatomy.json", "model.glb", "i18n/vi.json")
    }
    into(outputDir.dir("za-anatomy"))
}

androidComponents {
    onVariants { variant ->
        variant.sources.assets?.addGeneratedSourceDirectory(
            stagePackAssets,
            StagePackAssets::outputDir,
        )
    }
}
