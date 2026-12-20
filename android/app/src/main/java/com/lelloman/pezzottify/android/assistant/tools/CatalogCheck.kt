package com.lelloman.pezzottify.android.assistant.tools

import com.lelloman.pezzottify.android.domain.remoteapi.RemoteApiClient
import com.lelloman.pezzottify.android.domain.remoteapi.response.RemoteApiResponse
import com.lelloman.pezzottify.android.domain.statics.StaticsStore
import kotlinx.coroutines.flow.firstOrNull

/**
 * Whether the catalog has what a play tool was given, before the player waits
 * for it. A model may pass an ID it made up; the player would only keep loading.
 * What is on the device is known; anything else the server is asked about, and
 * only a clear "not found" counts as unknown.
 */
class CatalogCheck(
    private val staticsStore: StaticsStore,
    private val remoteApiClient: RemoteApiClient,
) {
    suspend fun albumIsUnknown(albumId: String): Boolean {
        if (staticsStore.getAlbum(albumId).firstOrNull() != null) return false
        return remoteApiClient.getAlbum(albumId) == RemoteApiResponse.Error.NotFound
    }

    /** The given tracks the catalog doesn't have, checking at most [MAX_CHECKED] that aren't on the device. */
    suspend fun unknownTracks(trackIds: List<String>): List<String> = trackIds
        .filter { staticsStore.getTrack(it).firstOrNull() == null }
        .take(MAX_CHECKED)
        .filter { remoteApiClient.getTrack(it) == RemoteApiResponse.Error.NotFound }

    companion object {
        private const val MAX_CHECKED = 20

        fun unknownAlbum(albumId: String) =
            "There is no album with ID $albumId. Use an album ID exactly as search_catalog or get_artist_discography gave it."

        fun unknownTracks(trackIds: List<String>) =
            "There is no track with ID ${trackIds.joinToString(", ")}. Use track IDs exactly as search_catalog, get_album_tracks or get_genre_tracks gave them."
    }
}
