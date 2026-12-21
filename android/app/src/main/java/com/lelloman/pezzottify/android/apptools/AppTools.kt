package com.lelloman.pezzottify.android.apptools

import com.lelloman.pezzottify.android.domain.auth.AuthState
import com.lelloman.pezzottify.android.domain.auth.AuthStore
import com.lelloman.pezzottify.android.domain.player.PezzottifyPlayer
import com.lelloman.simpleaiassistant.tool.Tool
import com.lelloman.simpleaiassistant.tool.ToolRegistry
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.doubleOrNull
import kotlinx.serialization.json.longOrNull
import kotlinx.serialization.json.put

/**
 * The assistant's tools as another app on this device may use them
 * (docs/app-tools.md): those that find and play music, none that changes the
 * user's playlists. Unlike the assistant's own, a call that starts music
 * answers once it is heard, or says that it didn't start.
 */
class AppTools(
    private val registry: ToolRegistry,
    private val authStore: AuthStore,
    private val player: PezzottifyPlayer,
    private val startTimeoutMillis: Long = START_TIMEOUT_MILLIS,
) {
    /** What [IAppTools.tools] answers. */
    fun describe(): String = buildJsonObject {
        put("version", VERSION)
        put("tools", buildJsonArray {
            tools().forEach { tool ->
                add(buildJsonObject {
                    put("name", tool.spec.name)
                    put("description", tool.spec.description)
                    put("input_schema", toJson(tool.spec.inputSchema))
                })
            }
        })
    }.toString()

    /** Runs a tool and answers what [IAppToolCallback.onResult] carries. Call it on the main thread, as the player needs. */
    suspend fun run(name: String, input: String): String = try {
        runChecked(name, input)
    } catch (cancelled: CancellationException) {
        throw cancelled
    } catch (failure: Exception) {
        error(FAILED, "Pezzottify couldn't do that (${failure.javaClass.simpleName}).")
    }

    private suspend fun runChecked(name: String, input: String): String {
        val tool = tools().firstOrNull { it.spec.name == name }
            ?: return error(UNKNOWN_TOOL, "Pezzottify has no tool called $name.")
        val arguments = runCatching { Json.parseToJsonElement(input) }.getOrNull() as? JsonObject
            ?: return error(BAD_INPUT, "The input must be a JSON object.")
        val auth = withTimeoutOrNull(AUTH_TIMEOUT_MILLIS) { authStore.getAuthState().first { it !is AuthState.Loading } }
        if (auth !is AuthState.LoggedIn) return error(SIGNED_OUT, "Nobody is signed in to Pezzottify on this device.")

        val starts = startsMusic(name, arguments)
        val before = Before(player.playbackPlaylist.value, player.isPlaying.value, player.playerError.value)
        val result = tool.execute(arguments.mapValues { fromJson(it.value) })
        if (!result.success) return error(FAILED, result.error ?: "It didn't work.")
        if (starts != Starts.No) {
            val heard = withTimeoutOrNull(startTimeoutMillis) {
                awaitMusic(before, starts)
            }
            if (heard != true) {
                val reason = player.playerError.value?.takeIf { it !== before.error }?.message?.trimEnd('.')
                return error(NOT_STARTED, "The music didn't start" + reason?.let { ": $it" }.orEmpty() + ".")
            }
            val playing = tools().firstOrNull { it.spec.name == NOW_PLAYING }?.execute(emptyMap())?.data?.toString()
            return output(playing?.takeUnless { it.startsWith("Nothing") } ?: "Playing.")
        }
        return output(result.data?.toString() ?: "Done.")
    }

    /** The player as a call finds it. */
    private class Before(val playlist: Any?, val playing: Boolean, val error: Any?)

    /** True once a second of music has gone by; false when the player fails. */
    private suspend fun awaitMusic(before: Before, starts: Starts): Boolean {
        var last: Int? = null
        // What played until now may go on while the new music loads. The same
        // album again doesn't change the playlist: its time going back shows it.
        var ours = starts == Starts.Resumes || !before.playing
        while (true) {
            val error = player.playerError.value
            if (error != null && error !== before.error) return false
            val loaded = player.playbackPlaylist.value
            val now = player.currentTrackProgressSec.value ?: 0
            val previous = last
            if (!ours && (loaded !== before.playlist || (previous != null && now < previous))) {
                ours = true
                last = now
            } else if (ours && loaded != null && player.isPlaying.value && previous != null && now > previous) {
                return true
            } else {
                last = now
            }
            delay(POLL_MILLIS)
        }
    }

    private fun startsMusic(name: String, input: JsonObject): Starts = when (name) {
        "play_album", "play_tracks", "play_playlist" -> Starts.Loads
        "playback_control" -> if ((input["action"] as? JsonPrimitive)?.content == "play") Starts.Resumes else Starts.No
        else -> Starts.No
    }

    private fun tools(): List<Tool> = OFFERED.mapNotNull(registry::findByName)

    private fun output(text: String) = buildJsonObject { put("output", text) }.toString()

    private fun error(code: String, text: String) = buildJsonObject {
        put("error", text)
        put("code", code)
    }.toString()

    private enum class Starts { No, Loads, Resumes }

    companion object {
        const val VERSION = 1
        const val SIGNED_OUT = "signed_out"
        const val NOT_STARTED = "not_started"
        const val UNKNOWN_TOOL = "unknown_tool"
        const val BAD_INPUT = "bad_input"
        const val FAILED = "failed"

        private const val NOW_PLAYING = "now_playing"
        private const val AUTH_TIMEOUT_MILLIS = 5_000L
        private const val START_TIMEOUT_MILLIS = 20_000L
        private const val POLL_MILLIS = 200L

        /** Nothing here deletes or edits; that needs a confirmation of its own first. */
        val OFFERED = listOf(
            "search_catalog",
            "find_music",
            "search_works",
            "get_work_recordings",
            "get_album_tracks",
            "get_artist_discography",
            "whats_new",
            "list_genres",
            "get_genre_tracks",
            "play_album",
            "play_tracks",
            "play_playlist",
            "list_playlists",
            "playback_control",
            "skip_track",
            "playback_mode",
            NOW_PLAYING,
            "queue",
        )

        internal fun toJson(value: Any?): JsonElement = when (value) {
            null -> JsonNull
            is JsonElement -> value
            is String -> JsonPrimitive(value)
            is Number -> JsonPrimitive(value)
            is Boolean -> JsonPrimitive(value)
            is Map<*, *> -> JsonObject(value.entries.associate { (key, item) -> key.toString() to toJson(item) })
            is Iterable<*> -> JsonArray(value.map(::toJson))
            else -> JsonPrimitive(value.toString())
        }

        internal fun fromJson(value: JsonElement): Any? = when (value) {
            is JsonNull -> null
            is JsonObject -> value.mapValues { fromJson(it.value) }
            is JsonArray -> value.map(::fromJson)
            is JsonPrimitive -> when {
                value.isString -> value.content
                else -> value.booleanOrNull ?: value.longOrNull ?: value.doubleOrNull ?: value.content
            }
        }
    }
}
