import javax.inject.Inject

plugins {
    id("ridetelemetry.library")
}

android.namespace = "dev.ridetelemetry.bridge"

/** Runs cargo and writes the result to [output]. */
abstract class CargoTask @Inject constructor(private val exec: ExecOperations) : DefaultTask() {
    @get:InputFiles
    @get:PathSensitive(PathSensitivity.RELATIVE)
    abstract val sources: ConfigurableFileCollection

    @get:Internal
    abstract val workspace: DirectoryProperty

    @get:OutputDirectory
    abstract val output: DirectoryProperty

    protected fun cargo(vararg args: String, ndk: String? = null) {
        exec.exec {
            workingDir(workspace)
            commandLine(listOf("cargo") + args)
            if (ndk != null) environment("ANDROID_NDK_HOME", ndk)
        }.assertNormalExitValue()
    }
}

/** Cross-compiles the Rust library for phones and the emulator. Needs `cargo-ndk`. */
abstract class BuildRustLibrary @Inject constructor(exec: ExecOperations) : CargoTask(exec) {
    @get:Input
    abstract val ndkPath: Property<String>

    @TaskAction
    fun run() = cargo(
        "ndk", "--target", "arm64-v8a", "--target", "x86_64", "--platform", "29",
        "--output-dir", output.get().asFile.path,
        "build", "--release", "--locked", "--package", "telemetry-ffi", "--lib",
        ndk = ndkPath.get(),
    )
}

/** Builds the library for this computer and generates its Kotlin bindings from it. */
abstract class GenerateBindings @Inject constructor(exec: ExecOperations) : CargoTask(exec) {
    @TaskAction
    fun run() {
        cargo("build", "--locked", "--package", "telemetry-ffi", "--lib")
        cargo(
            "run", "--locked", "--package", "telemetry-ffi", "--example", "uniffi-bindgen", "--",
            "generate", "--language", "kotlin", "--no-format",
            "--out-dir", output.get().asFile.path,
            "target/debug/" + System.mapLibraryName("ride_telemetry"),
        )
    }
}

val rustDir = rootDir.resolve("../rust")
val rustSources = fileTree(rustDir) {
    include("Cargo.*", "crates/**/*.rs", "crates/**/*.toml")
}

val buildRustLibrary = tasks.register<BuildRustLibrary>("buildRustLibrary") {
    sources.from(rustSources)
    workspace = rustDir
    ndkPath = androidComponents.sdkComponents.ndkDirectory.map { it.asFile.path }
}
val generateBindings = tasks.register<GenerateBindings>("generateBindings") {
    sources.from(rustSources)
    workspace = rustDir
}

androidComponents.onVariants { variant ->
    variant.sources.jniLibs?.addGeneratedSourceDirectory(buildRustLibrary, CargoTask::output)
    variant.sources.kotlin?.addGeneratedSourceDirectory(generateBindings, CargoTask::output)
}

dependencies {
    api(libs.jna) { artifact { type = "aar" } }
}
