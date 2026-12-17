import groovy.json.JsonOutput
import groovy.json.JsonSlurper
import java.io.ByteArrayOutputStream
import java.util.Properties
import javax.inject.Inject
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
    id("com.mikepenz.aboutlibraries.plugin.android")
}

abstract class RustLicenses @Inject constructor(private val exec: ExecOperations) : DefaultTask() {
    @get:Internal
    abstract val workspace: DirectoryProperty

    @get:InputFiles
    @get:PathSensitive(PathSensitivity.RELATIVE)
    abstract val manifests: ConfigurableFileCollection

    @get:Input
    abstract val roots: ListProperty<String>

    @get:Input
    abstract val target: Property<String>

    @get:InputFile
    @get:PathSensitive(PathSensitivity.NONE)
    abstract val privacy: RegularFileProperty

    @get:InputFile
    @get:PathSensitive(PathSensitivity.NONE)
    abstract val changelog: RegularFileProperty

    @get:OutputDirectory
    abstract val outputDir: DirectoryProperty

    @TaskAction
    fun write() {
        val output = ByteArrayOutputStream()
        exec.exec {
            workingDir = workspace.get().asFile
            commandLine("cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", target.get())
            standardOutput = output
        }
        val metadata = JsonSlurper().parseText(output.toString(Charsets.UTF_8)) as Map<*, *>
        val packages = (metadata["packages"] as List<*>).map { it as Map<*, *> }.associateBy { it["id"] as String }
        val nodes = ((metadata["resolve"] as Map<*, *>)["nodes"] as List<*>).map { it as Map<*, *> }.associateBy { it["id"] as String }
        val reached = linkedSetOf<String>()
        val waiting = ArrayDeque(packages.values.filter { it["source"] == null && it["name"] in roots.get() }.map { it["id"] as String })
        while (waiting.isNotEmpty()) {
            val id = waiting.removeFirst()
            if (!reached.add(id)) continue
            for (dep in nodes[id]?.get("deps") as List<*>? ?: emptyList<Any>()) {
                dep as Map<*, *>
                val kinds = (dep["dep_kinds"] as List<*>).map { (it as Map<*, *>)["kind"] }
                if (null in kinds) waiting.add(dep["pkg"] as String)
            }
        }
        val texts = mutableListOf<String>()
        fun keep(text: String) = texts.indexOf(text).takeIf { it >= 0 } ?: texts.size.also { texts.add(text) }
        val crates = reached.mapNotNull { packages[it] }.filter { it["source"] != null }.map { crate ->
            val license = crate["license"] as String? ?: "See its files"
            val folder = File(crate["manifest_path"] as String).parentFile
            val files = folder.listFiles { file ->
                file.isFile && listOf("license", "licence", "copying", "notice").any { file.name.lowercase().startsWith(it) }
            }.orEmpty().sortedBy { it.name }
            val found = files.map { keep(it.readText().trim()) }
            val authors = (crate["authors"] as List<*>?).orEmpty().joinToString(", ").ifEmpty { "the ${crate["name"]} authors" }
            mapOf(
                "name" to crate["name"],
                "version" to crate["version"],
                "license" to license,
                "texts" to found.ifEmpty { standardTexts(license, authors).map(::keep) },
            )
        }.sortedBy { (it["name"] as String).lowercase() }
        File(outputDir.get().asFile, "rust_crates.json").writeText(JsonOutput.toJson(mapOf("texts" to texts, "crates" to crates)))
        privacy.get().asFile.copyTo(File(outputDir.get().asFile, "PRIVACY.md"), overwrite = true)
        changelog.get().asFile.copyTo(File(outputDir.get().asFile, "CHANGELOG.md"), overwrite = true)
    }

    private fun standardTexts(license: String, authors: String): List<String> = buildList {
        add("The package of this crate has no license file. It is published by $authors under $license.")
        if ("MIT" in license) add(
            """
            Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

            The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

            THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
            """.trimIndent(),
        )
        if ("Apache-2.0" in license) add(
            """
            Licensed under the Apache License, Version 2.0 (the "License"); you may not use this software except in compliance with the License. You may obtain a copy of the License at

            https://www.apache.org/licenses/LICENSE-2.0

            Unless required by applicable law or agreed to in writing, software distributed under the License is distributed on an "AS IS" BASIS, WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied. See the License for the specific language governing permissions and limitations under the License.
            """.trimIndent(),
        )
    }
}

val rustNdkVersion = "28.2.13676358"
val keystoreProperties = rootProject.file("keystore.properties")

android {
    namespace = "dev.mkzk.manifold.hub"
    compileSdk = 37
    ndkVersion = rustNdkVersion

    defaultConfig {
        applicationId = "dev.mkzk.manifold" + (findProperty("idSuffix") ?: "")
        minSdk = 29
        targetSdk = 36
        versionCode = 19
        versionName = "2.0.1"

        ndk {
            abiFilters += listOf("arm64-v8a", "armeabi-v7a")
        }
    }

    signingConfigs {
        if (keystoreProperties.exists()) {
            create("release") {
                val keys = Properties().apply { keystoreProperties.inputStream().use(::load) }
                storeFile = rootProject.file(keys.getProperty("storeFile"))
                storePassword = keys.getProperty("storePassword")
                keyAlias = keys.getProperty("keyAlias")
                keyPassword = keys.getProperty("keyPassword")
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"))
            // Contributors without the release key still get an installable build.
            // Anything that is published must come from a build that has the key.
            signingConfig = signingConfigs.findByName("release") ?: signingConfigs.getByName("debug").also {
                logger.warn("keystore.properties not found: the release build is signed with the debug key")
            }
        }
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

    packaging {
        resources {
            // jspecify ships this OSGi file; Android never reads it.
            excludes += "META-INF/versions/9/OSGI-INF/MANIFEST.MF"
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }


    testOptions {
        unitTests.isReturnDefaultValues = true
    }
}

val buildRustAndroid = tasks.register<Exec>("buildRustAndroid") {
    workingDir = file("../rust")
    doFirst {
        val localProps = rootProject.file("local.properties")
        val sdkDir = if (localProps.isFile) {
            Properties().apply { localProps.inputStream().use { load(it) } }.getProperty("sdk.dir")
        } else {
            null
        } ?: System.getenv("ANDROID_HOME") ?: System.getenv("ANDROID_SDK_ROOT")
        val ndkHome = System.getenv("ANDROID_NDK_HOME")
            ?: sdkDir?.let { File(it, "ndk/$rustNdkVersion").takeIf(File::isDirectory)?.absolutePath }
        if (ndkHome != null) {
            environment("ANDROID_NDK_HOME", ndkHome)
        }
    }
    commandLine("cargo", "ndk", "-t", "arm64-v8a", "-t", "armeabi-v7a", "-o", file("src/main/jniLibs").absolutePath, "build", "--release", "--locked")
    inputs.dir("../rust/src")
    inputs.files("../rust/Cargo.toml", "../rust/Cargo.lock")
    inputs.dir("../../core/src")
    inputs.file("../../core/Cargo.toml")
    outputs.dir("src/main/jniLibs")
}

val rustLicenses = tasks.register<RustLicenses>("rustLicenses") {
    group = "build"
    description = "Lists the Rust crates built into the app with their license texts, and adds the privacy policy"
    workspace.set(rootProject.layout.projectDirectory.dir("rust"))
    manifests.from(rootProject.file("rust/Cargo.lock"), rootProject.file("rust/Cargo.toml"), rootProject.file("../core/Cargo.toml"))
    roots.set(listOf("manifold-android"))
    target.set("aarch64-linux-android")
    privacy.set(rootProject.layout.projectDirectory.file("../PRIVACY.md"))
    changelog.set(rootProject.layout.projectDirectory.file("CHANGELOG.md"))
    outputDir.set(layout.buildDirectory.dir("generated/licenses"))
}

tasks.named("preBuild") {
    dependsOn(buildRustAndroid)
}

androidComponents {
    onVariants { variant ->
        variant.sources.assets?.addGeneratedSourceDirectory(rustLicenses, RustLicenses::outputDir)
    }
}

kotlin {
    compilerOptions {
        jvmTarget.set(JvmTarget.JVM_17)
    }
}

dependencies {
    implementation(project(":sdk"))

    implementation(platform("androidx.compose:compose-bom:2025.10.00"))
    implementation("androidx.compose.material3:material3")
    implementation("com.composables:icons-lucide-cmp:2.2.1")
    implementation("androidx.compose.ui:ui")
    implementation("sh.calvin.reorderable:reorderable:3.1.0")
    implementation("androidx.activity:activity-compose:1.11.0")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.9.4")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.10.2")

    implementation("com.mikepenz:aboutlibraries-core:15.2.0")

    testImplementation("junit:junit:4.13.2")
    // The android.jar used by unit tests only has stubs for org.json.
    testImplementation("org.json:json:20250517")
    testImplementation("com.squareup.okhttp3:mockwebserver:4.12.0")
}
