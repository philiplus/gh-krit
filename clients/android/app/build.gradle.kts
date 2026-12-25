import javax.inject.Inject
import org.gradle.process.ExecOperations

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.compose.compiler)
}

android {
    namespace = "io.github.philiplus.ghkrit"
    compileSdk { version = release(37) { minorApiLevel = 2 } }
    ndkVersion = "30.0.16248370"

    defaultConfig {
        applicationId = "io.github.philiplus.ghkrit"
        minSdk = 26
        targetSdk = 37
        versionCode = 1
        versionName = "0.1.0"
        ndk { abiFilters += listOf("arm64-v8a", "x86_64") }
    }
    buildFeatures { compose = true }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    lint {
        warningsAsErrors = true
        // New versions come out all the time; Dependabot reports them.
        disable += listOf("GradleDependency", "NewerVersionAvailable", "AndroidGradlePluginVersion")
    }
}

/** Runs `engine.sh`. Cargo knows what changed, so this always asks it. */
abstract class BuildEngine @Inject constructor(private val exec: ExecOperations) : DefaultTask() {
    @get:Internal abstract val script: RegularFileProperty
    @get:OutputDirectory abstract val libraries: DirectoryProperty
    @get:OutputDirectory abstract val code: DirectoryProperty

    @TaskAction
    fun build() {
        exec.exec { commandLine(script.get().asFile.path, libraries.get().asFile.path, code.get().asFile.path) }
    }
}

androidComponents.onVariants { variant ->
    val engine = tasks.register<BuildEngine>("build${variant.name.replaceFirstChar(Char::uppercase)}Engine") {
        script.set(rootProject.layout.projectDirectory.file("engine.sh"))
        outputs.upToDateWhen { false }
    }
    variant.sources.jniLibs?.addGeneratedSourceDirectory(engine, BuildEngine::libraries)
    variant.sources.kotlin?.addGeneratedSourceDirectory(engine, BuildEngine::code)
}

dependencies {
    implementation(platform(libs.compose.bom))
    implementation(libs.compose.material3)
    implementation(libs.compose.navigation.suite)
    implementation(libs.activity.compose)
    implementation(libs.lifecycle.viewmodel.compose)
    implementation(variantOf(libs.jna) { artifactType("aar") })
}
