package com.lelloman.pezzottify.android.apptools

import com.google.common.truth.Truth.assertThat
import com.lelloman.pezzottify.android.assistant.tools.PlayTracksTool
import com.lelloman.pezzottify.android.assistant.tools.PlaybackControlTool
import com.lelloman.pezzottify.android.domain.auth.AuthState
import com.lelloman.pezzottify.android.domain.auth.AuthStore
import com.lelloman.pezzottify.android.domain.player.ControlsAndStatePlayer.PlayerError
import com.lelloman.pezzottify.android.domain.player.PezzottifyPlayer
import com.lelloman.pezzottify.android.domain.player.PlaybackPlaylist
import com.lelloman.simpleaiassistant.tool.Tool
import com.lelloman.simpleaiassistant.tool.ToolRegistry
import com.lelloman.simpleaiassistant.tool.ToolResult
import com.lelloman.simpleaiassistant.tool.ToolSpec
import io.mockk.every
import io.mockk.mockk
import io.mockk.verify
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class AppToolsTest {
    private val playlist = MutableStateFlow<PlaybackPlaylist?>(null)
    private val playing = MutableStateFlow(false)
    private val progress = MutableStateFlow<Int?>(null)
    private val playerError = MutableStateFlow<PlayerError?>(null)
    private val player = mockk<PezzottifyPlayer>(relaxed = true) {
        every { playbackPlaylist } returns playlist
        every { isPlaying } returns playing
        every { currentTrackProgressSec } returns progress
        every { playerError } returns this@AppToolsTest.playerError
    }
    private val auth = MutableStateFlow<AuthState>(AuthState.LoggedIn("alice", "token", null, "https://music"))
    private val authStore = mockk<AuthStore> { every { getAuthState() } returns auth }

    private class Plain(name: String, private val answer: ToolResult) : Tool {
        var input: Map<String, Any?>? = null
        override val spec = ToolSpec(name, "About $name", mapOf("type" to "object", "properties" to mapOf("limit" to mapOf("type" to "integer"))))
        override suspend fun execute(input: Map<String, Any?>): ToolResult {
            this.input = input
            return answer
        }
    }

    private val search = Plain("search_catalog", ToolResult(success = true, data = "Found"))
    private val nowPlaying = Plain("now_playing", ToolResult(success = true, data = "Currently playing:\nTrack: Wuthering Heights"))
    private val delete = Plain("delete_playlist", ToolResult(success = true, data = "Deleted"))

    private fun tools(): AppTools {
        val all = listOf(search, nowPlaying, delete, PlayTracksTool(player), PlaybackControlTool(player))
        return AppTools(ToolRegistry(all.associateBy { it.spec.name }, emptyList()), authStore, player)
    }

    private fun parse(json: String) = Json.parseToJsonElement(json).jsonObject
    private fun String.field(name: String) = parse(this)[name]?.jsonPrimitive?.content

    /** The player plays what it is given after a while, a second at a time. */
    private fun music(scope: CoroutineScope, afterMillis: Long = 500, loaded: PlaybackPlaylist = mockk()) {
        every { player.loadTrackIds(any()) } answers {
            playing.value = true
            scope.launch {
                delay(afterMillis)
                playlist.value = loaded
                for (second in 0..30) {
                    progress.value = second
                    delay(1_000)
                }
            }
        }
    }

    @Test
    fun `it offers what finds and plays music, and nothing that deletes`() {
        val described = parse(tools().describe())
        assertThat(described["version"]?.jsonPrimitive?.content).isEqualTo("1")
        val offered = described["tools"]!!.jsonArray.map { it.jsonObject }
        assertThat(offered.map { it["name"]!!.jsonPrimitive.content })
            .containsExactly("search_catalog", "play_tracks", "playback_control", "now_playing").inOrder()
        val schema = offered[1]["input_schema"]!!.jsonObject
        assertThat(schema["required"]!!.jsonArray.single().jsonPrimitive.content).isEqualTo("track_ids")
    }

    @Test
    fun `a tool it doesn't offer can't be run`() = runTest {
        val result = tools().run("delete_playlist", "{}")
        assertThat(result.field("code")).isEqualTo(AppTools.UNKNOWN_TOOL)
        assertThat(delete.input).isNull()
    }

    @Test
    fun `arguments arrive as the assistant's do`() = runTest {
        val result = tools().run("search_catalog", """{"query":"Verdena","limit":3,"include_unavailable":false,"filter":null}""")
        assertThat(result.field("output")).isEqualTo("Found")
        assertThat(search.input).isEqualTo(mapOf("query" to "Verdena", "limit" to 3L, "include_unavailable" to false, "filter" to null))
        assertThat(tools().run("search_catalog", "[1]").field("code")).isEqualTo(AppTools.BAD_INPUT)
    }

    @Test
    fun `signed out, it says so and does nothing`() = runTest {
        auth.value = AuthState.LoggedOut
        assertThat(tools().run("search_catalog", """{"query":"x"}""").field("code")).isEqualTo(AppTools.SIGNED_OUT)
        assertThat(search.input).isNull()
    }

    @Test
    fun `it answers once the music is heard, with what plays`() = runTest {
        // Another song is playing, and goes on until the new one is loaded.
        playlist.value = mockk()
        playing.value = true
        progress.value = 57
        music(backgroundScope)
        val result = tools().run("play_tracks", """{"track_ids":["t1"]}""")
        assertThat(result.field("output")).contains("Wuthering Heights")
        assertThat(progress.value).isEqualTo(1)
        verify { player.loadTrackIds(listOf("t1")) }
    }

    @Test
    fun `the same album again is heard too`() = runTest {
        val album = mockk<PlaybackPlaylist>()
        playlist.value = album
        playing.value = true
        progress.value = 57
        music(backgroundScope, loaded = album)
        assertThat(tools().run("play_tracks", """{"track_ids":["t1"]}""").field("output")).contains("Wuthering Heights")
        // And after it was refused, when nothing plays.
        playing.value = false
        progress.value = 0
        assertThat(tools().run("play_tracks", """{"track_ids":["t1"]}""").field("output")).contains("Wuthering Heights")
    }

    @Test
    fun `what played before isn't taken for the new music`() = runTest {
        playlist.value = mockk()
        playing.value = true
        backgroundScope.launch {
            for (second in 57..200) {
                progress.value = second
                delay(1_000)
            }
        }
        assertThat(tools().run("play_tracks", """{"track_ids":["t1"]}""").field("code")).isEqualTo(AppTools.NOT_STARTED)
    }

    @Test
    fun `music that doesn't start is an error`() = runTest {
        assertThat(tools().run("play_tracks", """{"track_ids":["t1"]}""").field("code")).isEqualTo(AppTools.NOT_STARTED)
        every { player.loadTrackIds(any()) } answers {
            playerError.value = PlayerError("t1", "No connection", null, true)
        }
        val failed = tools().run("play_tracks", """{"track_ids":["t1"]}""")
        assertThat(failed.field("code")).isEqualTo(AppTools.NOT_STARTED)
        assertThat(failed.field("error")).isEqualTo("The music didn't start: No connection.")
    }

    @Test
    fun `pausing answers at once`() = runTest {
        assertThat(tools().run("playback_control", """{"action":"pause"}""").field("output")).isEqualTo("Paused playback")
        verify { player.setIsPlaying(false) }
    }
}
