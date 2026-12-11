// Paravoid (plugins and libraries) is a commit build from the private Fucina Maven
// registry, at the version in gradle/libs.versions.toml; see PARAVOID.md. The read
// token comes from FUCINA_MAVEN_TOKEN, FUCINA_MAVEN_TOKEN_FILE or
// ~/.config/fucina/lellodesign-maven-consume.token.
pluginManagement {
    repositories {
        exclusiveContent {
            forRepository {
                maven {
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
                }
            }
            filter { includeGroupByRegex("com\\.lelloman\\.paravoid(\\..*)?") }
        }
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
}
dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        exclusiveContent {
            forRepository {
                maven {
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
                }
            }
            filter { includeGroup("com.lelloman.paravoid") }
        }
        google()
        mavenCentral()
        maven { url = uri("https://jitpack.io") }
        mavenLocal()  // For local DuckMapper development
    }
}

rootProject.name = "Pezzottify"

// The Rust-backed 0.2 API requires the matching source checkout until release.
// CI provisions the revision in simple-android-assistant.rev; developers can
// run scripts/checkout-simple-android-assistant.sh or override assistantCheckout.
val assistantCheckout = providers.gradleProperty("assistantCheckout").orNull
    ?: file("../../simple-android-assistant").takeIf { it.isDirectory }?.absolutePath
    ?: error("Run bash scripts/checkout-simple-android-assistant.sh from the repository root or set -PassistantCheckout=/path/to/checkout")
assistantCheckout.let { checkout ->
    includeBuild(checkout) {
        dependencySubstitution {
            listOf("assistant-core", "assistant-compose", "provider-ollama", "provider-simpleai").forEach { artifact ->
                substitute(module("com.github.lelloman.simple-android-assistant:$artifact"))
                    .using(project(":$artifact"))
            }
        }
    }
}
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
