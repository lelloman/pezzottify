// Paravoid (plugins and libraries) comes from JitPack by default, so anyone can build
// the app. paravoidSource=fucina takes the maintainers' build of the same commit from
// the private Fucina Maven registry instead; production shells and payloads need that
// one. Set it with -P, in ~/.gradle/gradle.properties or in local.properties; see
// PARAVOID.md.
pluginManagement {
    val localParavoidSource = file("local.properties").takeIf { it.isFile }?.let { file ->
        java.util.Properties().apply { file.inputStream().use { load(it) } }.getProperty("paravoidSource")
    }
    val paravoidSource = providers.gradleProperty("paravoidSource").orNull ?: localParavoidSource ?: "jitpack"
    require(paravoidSource in listOf("jitpack", "fucina")) {
        "paravoidSource must be jitpack or fucina, not \"$paravoidSource\""
    }
    val paravoidFromFucina = paravoidSource == "fucina"
    gradle.extra["paravoidFromFucina"] = paravoidFromFucina

    // The token comes from FUCINA_MAVEN_TOKEN, FUCINA_MAVEN_TOKEN_FILE or
    // ~/.config/fucina/lellodesign-maven-consume.token.
    val paravoidRepository: RepositoryHandler.() -> Unit = {
        exclusiveContent {
            forRepository {
                maven {
                    if (paravoidFromFucina) {
                        name = "Fucina"
                        url = uri("https://fucina.homelab/api/packages/lelloman/maven")
                        credentials {
                            username = "lelloman"
                            password = providers.environmentVariable("FUCINA_MAVEN_TOKEN").orNull?.takeIf { it.isNotBlank() }
                                ?: providers.environmentVariable("FUCINA_MAVEN_TOKEN_FILE").orNull?.let { File(it) }
                                    ?.takeIf { it.isFile }?.readText()?.trim()
                                ?: File(System.getProperty("user.home"), ".config/fucina/lellodesign-maven-consume.token")
                                    .takeIf { it.isFile }?.readText()?.trim()
                        }
                    } else {
                        name = "ParavoidJitPack"
                        url = uri("https://jitpack.io")
                    }
                }
            }
            filter {
                if (paravoidFromFucina) {
                    includeGroupByRegex("com\\.lelloman\\.paravoid(\\..*)?")
                } else {
                    includeGroup("com.github.lelloman.paravoid-android")
                }
            }
        }
    }
    gradle.extra["paravoidRepository"] = paravoidRepository

    repositories {
        paravoidRepository()
        google {
            content {
                includeGroupByRegex("com\\.android.*")
                includeGroupByRegex("com\\.google.*")
                includeGroupByRegex("androidx.*")
            }
        }
        mavenCentral()
        gradlePluginPortal()
    }
    if (!paravoidFromFucina) {
        // JitPack serves no plugin markers under Paravoid's plugin ids.
        resolutionStrategy.eachPlugin {
            when (requested.id.id) {
                "com.lelloman.paravoid" -> "paravoid-gradle-plugin"
                "com.lelloman.paravoid.hilt" -> "paravoid-hilt"
                else -> null
            }?.let { useModule("com.github.lelloman.paravoid-android:$it:${requested.version}") }
        }
    }
}

val paravoidFromFucina = gradle.extra["paravoidFromFucina"] as Boolean

@Suppress("UNCHECKED_CAST")
val paravoidRepository = gradle.extra["paravoidRepository"] as RepositoryHandler.() -> Unit

dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        paravoidRepository()
        google()
        mavenCentral()
        maven { url = uri("https://jitpack.io") }
        mavenLocal()  // For local DuckMapper development
    }
    versionCatalogs.create("libs") {
        // Adds to gradle/libs.versions.toml, which holds the JitPack version.
        val paravoidGroup = if (paravoidFromFucina) "com.lelloman.paravoid" else "com.github.lelloman.paravoid-android"
        if (paravoidFromFucina) {
            // Fucina's build of that same commit, made with Gradle 9 and build-tools 36.0.0.
            val commit = Regex("(?m)^paravoid = \"([0-9a-f]{12})\"$")
                .find(file("gradle/libs.versions.toml").readText())!!.groupValues[1]
            version("paravoid", "$commit-gradle9-bt36")
        }
        library("paravoid-api", paravoidGroup, "paravoid-api").versionRef("paravoid")
        library("paravoid-runtime", paravoidGroup, "paravoid-runtime").versionRef("paravoid")
    }
}

rootProject.name = "Pezzottify"

include(":app")
include(":ui")
include(":remoteapi")
include(":localdata")
include(":debuginterface")
include(":player")
include(":logger")
include(":domain")

include(":player-app")
include(":theme")
include(":equalizer")
