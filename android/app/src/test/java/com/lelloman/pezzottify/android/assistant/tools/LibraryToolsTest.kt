package com.lelloman.pezzottify.android.assistant.tools

import com.google.common.truth.Truth.assertThat
import com.lelloman.pezzottify.android.domain.remoteapi.RemoteApiClient
import com.lelloman.pezzottify.android.domain.remoteapi.response.AlbumData
import com.lelloman.pezzottify.android.domain.remoteapi.response.AlbumType
import com.lelloman.pezzottify.android.domain.remoteapi.response.ArtistData
import com.lelloman.pezzottify.android.domain.remoteapi.response.ArtistDiscographyResponse
import com.lelloman.pezzottify.android.domain.remoteapi.response.ArtistResponse
import com.lelloman.pezzottify.android.domain.remoteapi.response.ArtistRole
import com.lelloman.pezzottify.android.domain.remoteapi.response.DiscographyAlbum
import com.lelloman.pezzottify.android.domain.remoteapi.response.LibraryAlbum
import com.lelloman.pezzottify.android.domain.remoteapi.response.LibraryAlbumRef
import com.lelloman.pezzottify.android.domain.remoteapi.response.LibraryArtistRef
import com.lelloman.pezzottify.android.domain.remoteapi.response.LibraryCredit
import com.lelloman.pezzottify.android.domain.remoteapi.response.LibraryFindRequest
import com.lelloman.pezzottify.android.domain.remoteapi.response.LibraryFindResponse
import com.lelloman.pezzottify.android.domain.remoteapi.response.LibraryMatchingTrack
import com.lelloman.pezzottify.android.domain.remoteapi.response.LibraryTrack
import com.lelloman.pezzottify.android.domain.remoteapi.response.RemoteApiResponse
import com.lelloman.pezzottify.android.domain.remoteapi.response.TrackArtist
import com.lelloman.pezzottify.android.domain.remoteapi.response.TrackData
import com.lelloman.pezzottify.android.domain.remoteapi.response.TrackResponse
import com.lelloman.pezzottify.android.domain.statics.AlbumAvailability
import com.lelloman.pezzottify.android.domain.statics.TrackAvailability
import com.lelloman.pezzottify.android.domain.statics.Work
import com.lelloman.pezzottify.android.domain.statics.WorkPage
import io.mockk.coEvery
import io.mockk.mockk
import io.mockk.slot
import kotlinx.coroutines.test.runTest
import org.junit.Test

class LibraryToolsTest {
    private val remote = mockk<RemoteApiClient>()

    private val horowitz42 = LibraryTrack(
        id = "h42-5",
        name = "Etude in C-Sharp Minor, Op. 42, No. 5: Affannato",
        trackNumber = 5,
        album = LibraryAlbumRef("plays", "Horowitz Plays Scriabin (Remastered)", 1951),
        artists = listOf(
            LibraryCredit("scriabin", "Alexander Scriabin", "composer"),
            LibraryCredit("horowitz", "Vladimir Horowitz", "main"),
        ),
    )

    @Test
    fun `find_music sends every field and names what it finds`() = runTest {
        val sent = slot<LibraryFindRequest>()
        coEvery { remote.findInLibrary(capture(sent)) } returns RemoteApiResponse.Success(LibraryFindResponse(
            matchedArtists = mapOf(
                "composer" to listOf(LibraryArtistRef("scriabin", "Alexander Scriabin")),
                "performer" to listOf(LibraryArtistRef("horowitz", "Vladimir Horowitz")),
            ),
            total = 3,
            offset = 0,
            hasMore = true,
            tracks = listOf(horowitz42),
        ))

        val result = FindMusicTool(remote).execute(mapOf(
            "performer" to "Horowitz",
            "composer" to listOf("Scriabin"),
            "title" to " Op. 42 No. 5 ",
            "year_from" to 1940L,
            "year_to" to 1990.0,
            "limit" to 1L,
        ))

        assertThat(sent.captured).isEqualTo(LibraryFindRequest(
            title = "Op. 42 No. 5",
            composer = listOf("Scriabin"),
            performer = listOf("Horowitz"),
            yearFrom = 1940,
            yearTo = 1990,
            limit = 1,
        ))
        assertThat(result.success).isTrue()
        assertThat(result.data).isEqualTo(
            "composer understood as: Alexander Scriabin (ID: scriabin)\n" +
                "performer understood as: Vladimir Horowitz (ID: horowitz)\n" +
                "3 tracks match, showing 1-1:\n" +
                "- \"Etude in C-Sharp Minor, Op. 42, No. 5: Affannato\" by Vladimir Horowitz, composer Alexander Scriabin, " +
                "on \"Horowitz Plays Scriabin (Remastered)\" (1951) (ID: h42-5, album ID: plays)\n" +
                "More with offset 1."
        )
    }

    @Test
    fun `find_music lists albums with their matching tracks`() = runTest {
        coEvery { remote.findInLibrary(any()) } returns RemoteApiResponse.Success(LibraryFindResponse(
            total = 1,
            albums = listOf(LibraryAlbum(
                id = "plays",
                name = "Horowitz Plays Scriabin (Remastered)",
                year = 1951,
                artists = listOf(LibraryArtistRef("horowitz", "Vladimir Horowitz")),
                matchingTrackCount = 7,
                matchingTracks = listOf(LibraryMatchingTrack("h42-5", "Etude Op. 42 No. 5")),
            )),
        ))

        val result = FindMusicTool(remote).execute(mapOf("performer" to "Horowitz", "group_by" to "albums"))

        assertThat(result.data).isEqualTo(
            "1 albums match:\n" +
                "- \"Horowitz Plays Scriabin (Remastered)\" by Vladimir Horowitz (1951) (album ID: plays), " +
                "7 matching tracks: \"Etude Op. 42 No. 5\" (ID: h42-5); and 6 more"
        )
    }

    @Test
    fun `find_music says plainly when nothing matches or the server refuses`() = runTest {
        coEvery { remote.findInLibrary(any()) } returns RemoteApiResponse.Success(LibraryFindResponse(total = 0, tracks = emptyList()))
        assertThat(FindMusicTool(remote).execute(mapOf("title" to "nothing")).data).isEqualTo("Nothing in the library matches.")

        coEvery { remote.findInLibrary(any()) } returns
            RemoteApiResponse.Error.Unknown("No artist in the library matches performer \"Scriabin\".", 400)
        val refused = FindMusicTool(remote).execute(mapOf("performer" to "Scriabin"))
        assertThat(refused.success).isFalse()
        assertThat(refused.error).isEqualTo("No artist in the library matches performer \"Scriabin\".")
    }

    @Test
    fun `discography comes from the server and lists only what plays`() = runTest {
        fun album(id: String, name: String, date: String, availability: AlbumAvailability) =
            DiscographyAlbum(id, name, AlbumType.Album, releaseDate = date, albumAvailability = availability)
        coEvery { remote.getArtistDiscography("scriabin", limit = 100, appearsOn = false) } returns
            RemoteApiResponse.Success(ArtistDiscographyResponse(listOf(
                album("etudes", "Scriabin: Complete Etudes", "2009-01-15", AlbumAvailability.Complete),
                album("gone", "Not Here", "2000", AlbumAvailability.Missing),
            )))
        coEvery { remote.getArtistDiscography("scriabin", limit = 100, appearsOn = true) } returns
            RemoteApiResponse.Success(ArtistDiscographyResponse(listOf(
                album("silver", "Silver Age", "2020-11-06", AlbumAvailability.Partial),
            )))
        coEvery { remote.getArtist("scriabin") } returns RemoteApiResponse.Success(ArtistResponse(
            artist = ArtistData(id = "scriabin", name = "Alexander Scriabin", genres = emptyList()),
            relatedArtists = emptyList(),
        ))

        val result = GetArtistDiscographyTool(remote).execute(mapOf("artist_id" to "scriabin"))

        assertThat(result.data).isEqualTo(
            "Alexander Scriabin's playable albums (1):\n" +
                "- \"Scriabin: Complete Etudes\" (2009) (ID: etudes)\n" +
                "Playable albums Alexander Scriabin appears on (1):\n" +
                "- \"Silver Age\" (2020) (ID: silver) [partly playable]"
        )
    }

    @Test
    fun `works are found and their recordings listed`() = runTest {
        val work = Work(id = "w42", title = "Étude, op. 42 no. 5", creators = listOf("Alexander Scriabin"), compositionYear = "1903")
        coEvery { remote.searchWorks("scriabin 42", 10) } returns RemoteApiResponse.Success(listOf(work))
        assertThat(SearchWorksTool(remote).execute(mapOf("query" to "scriabin 42")).data).isEqualTo(
            "1 works match \"scriabin 42\":\n- \"Étude, op. 42 no. 5\" by Alexander Scriabin (1903) (work ID: w42)"
        )

        fun recording(id: String, album: String, availability: TrackAvailability) = TrackResponse(
            track = TrackData(id, "Etude Op. 42 No. 5", album, 1, 5, 150_000, availability),
            album = AlbumData(id = album, name = "Album $album", albumType = AlbumType.Album, releaseDate = "1951",
                albumAvailability = AlbumAvailability.Complete),
            artists = listOf(
                TrackArtist(ArtistData(id = "scriabin", name = "Alexander Scriabin", genres = emptyList()), ArtistRole.Composer),
                TrackArtist(ArtistData(id = "horowitz", name = "Vladimir Horowitz", genres = emptyList()), ArtistRole.MainArtist),
            ),
        )
        coEvery { remote.getWork("w42", 30, 0, "all") } returns RemoteApiResponse.Success(WorkPage(
            work = work,
            tracks = listOf(recording("t1", "a1", TrackAvailability.Available), recording("t2", "a2", TrackAvailability.Unavailable)),
            nextOffset = 2,
            hasMore = false,
        ))
        assertThat(GetWorkRecordingsTool(remote).execute(mapOf("work_id" to "w42")).data).isEqualTo(
            "\"Étude, op. 42 no. 5\" by Alexander Scriabin, recordings 1-2:\n" +
                "- \"Etude Op. 42 No. 5\" by Vladimir Horowitz, on \"Album a1\" (1951) (ID: t1, album ID: a1)\n" +
                "- \"Etude Op. 42 No. 5\" by Vladimir Horowitz, on \"Album a2\" (1951) (ID: t2, album ID: a2) [not playable]"
        )
    }
}
