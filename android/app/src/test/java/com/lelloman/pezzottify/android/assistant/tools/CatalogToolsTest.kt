package com.lelloman.pezzottify.android.assistant.tools

import com.google.common.truth.Truth.assertThat
import com.lelloman.pezzottify.android.domain.player.PezzottifyPlayer
import com.lelloman.pezzottify.android.domain.remoteapi.RemoteApiClient
import com.lelloman.pezzottify.android.domain.remoteapi.response.AlbumData
import com.lelloman.pezzottify.android.domain.remoteapi.response.AlbumResponse
import com.lelloman.pezzottify.android.domain.remoteapi.response.AlbumType
import com.lelloman.pezzottify.android.domain.remoteapi.response.ArtistData
import com.lelloman.pezzottify.android.domain.remoteapi.response.Disc
import com.lelloman.pezzottify.android.domain.remoteapi.response.RemoteApiResponse
import com.lelloman.pezzottify.android.domain.remoteapi.response.ResolvedSearchResult
import com.lelloman.pezzottify.android.domain.remoteapi.response.TrackData
import com.lelloman.pezzottify.android.domain.statics.StaticsStore
import io.mockk.coEvery
import io.mockk.coVerify
import io.mockk.every
import io.mockk.mockk
import io.mockk.verify
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.test.runTest
import org.junit.Test

class CatalogToolsTest {
    private val remote = mockk<RemoteApiClient>()
    private val store = mockk<StaticsStore> {
        every { getAlbum(any()) } returns flowOf(null)
        every { getTrack(any()) } returns flowOf(null)
    }
    private val player = mockk<PezzottifyPlayer>(relaxed = true)
    private val catalog = CatalogCheck(store, remote)

    private val rasputin = AlbumResponse(
        album = AlbumData(id = "6PzY", name = "Rasputin", albumType = AlbumType.Single, releaseDate = "1978-08-01"),
        artists = listOf(ArtistData(id = "b", name = "Boney M.", genres = emptyList())),
        discs = listOf(
            Disc(1, listOf(
                TrackData("t1", "Rasputin", "6PzY", 1, 1, 266_000),
                TrackData("t2", "Rasputin - Extended", "6PzY", 1, 2, 371_000),
            )),
        ),
    )

    @Test
    fun `search names what it finds, with artists and year`() = runTest {
        coEvery { remote.searchResolved("Rasputin", listOf(RemoteApiClient.SearchFilter.Album), true) } returns RemoteApiResponse.Success(listOf(
            ResolvedSearchResult.Album("6PzY", "Rasputin", listOf(listOf("b", "Boney M.")), year = 1978, availability = "complete"),
            ResolvedSearchResult.Album("2CKP", "Rasputin", listOf(listOf("m", "Majestic"), listOf("j", "Boney M.")), availability = "complete"),
        ))

        val result = SearchCatalogTool(remote).execute(mapOf("query" to "Rasputin", "filter" to "albums"))

        assertThat(result.success).isTrue()
        assertThat(result.data).isEqualTo(
            "Found 2 results for \"Rasputin\":\n" +
                "- [Album] \"Rasputin\" by Boney M. (1978) (ID: 6PzY)\n" +
                "- [Album] \"Rasputin\" by Majestic, Boney M. (ID: 2CKP)"
        )
    }

    @Test
    fun `search names tracks with their album`() = runTest {
        coEvery { remote.searchResolved(any(), null, true) } returns RemoteApiResponse.Success(listOf(
            ResolvedSearchResult.Track("t1", "Rasputin", 266, listOf(listOf("b", "Boney M.")), albumId = "6PzY", availability = "available"),
            ResolvedSearchResult.Artist("b", "Boney M."),
        ))

        val result = SearchCatalogTool(remote).execute(mapOf("query" to "Rasputin"))

        assertThat(result.data.toString()).contains("[Track] \"Rasputin\" by Boney M. (ID: t1, album ID: 6PzY)")
        assertThat(result.data.toString()).contains("[Artist] \"Boney M.\" (ID: b)")
    }

    @Test
    fun `search says when the server fails`() = runTest {
        coEvery { remote.searchResolved(any(), any(), any()) } returns RemoteApiResponse.Error.Network

        val result = SearchCatalogTool(remote).execute(mapOf("query" to "Rasputin"))

        assertThat(result.success).isFalse()
    }

    @Test
    fun `album tracks are listed with their IDs`() = runTest {
        coEvery { remote.getAlbum("6PzY") } returns RemoteApiResponse.Success(rasputin)

        val result = GetAlbumTracksTool(remote).execute(mapOf("album_id" to "6PzY"))

        assertThat(result.data).isEqualTo(
            "\"Rasputin\" by Boney M. (1978), 2 tracks:\n" +
                "1. \"Rasputin\" (4:26) (ID: t1)\n" +
                "2. \"Rasputin - Extended\" (6:11) (ID: t2)"
        )
    }

    @Test
    fun `an album that doesn't exist is said so`() = runTest {
        coEvery { remote.getAlbum(any()) } returns RemoteApiResponse.Error.NotFound

        val tracks = GetAlbumTracksTool(remote).execute(mapOf("album_id" to "63b9402f"))
        val play = PlayAlbumTool(player, catalog).execute(mapOf("album_id" to "63b9402f"))

        assertThat(tracks.error).contains("no album with ID 63b9402f")
        assertThat(play.success).isFalse()
        assertThat(play.error).contains("no album with ID 63b9402f")
        verify(exactly = 0) { player.loadAlbum(any(), any()) }
    }

    @Test
    fun `an album on the server is played`() = runTest {
        coEvery { remote.getAlbum("6PzY") } returns RemoteApiResponse.Success(rasputin)

        val play = PlayAlbumTool(player, catalog).execute(mapOf("album_id" to "6PzY"))

        assertThat(play.success).isTrue()
        verify { player.loadAlbum("6PzY", null) }
    }

    @Test
    fun `an album is played when the server can't be asked`() = runTest {
        coEvery { remote.getAlbum(any()) } returns RemoteApiResponse.Error.Network

        PlayAlbumTool(player, catalog).execute(mapOf("album_id" to "6PzY"))

        verify { player.loadAlbum("6PzY", null) }
    }

    @Test
    fun `an album on the device isn't asked about`() = runTest {
        every { store.getAlbum("6PzY") } returns flowOf(mockk())

        PlayAlbumTool(player, catalog).execute(mapOf("album_id" to "6PzY"))

        coVerify(exactly = 0) { remote.getAlbum(any()) }
        verify { player.loadAlbum("6PzY", null) }
    }

    @Test
    fun `tracks that don't exist are named and nothing plays`() = runTest {
        coEvery { remote.getTrack("t1") } returns RemoteApiResponse.Success(mockk())
        coEvery { remote.getTrack("made-up") } returns RemoteApiResponse.Error.NotFound

        val play = PlayTracksTool(player, catalog).execute(mapOf("track_ids" to listOf("t1", "made-up")))

        assertThat(play.success).isFalse()
        assertThat(play.error).contains("no track with ID made-up.")
        verify(exactly = 0) { player.loadTrackIds(any()) }
    }
}
