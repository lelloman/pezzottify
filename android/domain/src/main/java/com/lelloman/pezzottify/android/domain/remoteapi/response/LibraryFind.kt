package com.lelloman.pezzottify.android.domain.remoteapi.response

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

/**
 * A structured search of the playable library: `POST /v1/content/library/find`.
 * Every field given narrows the result; artist fields take names or IDs, and a track
 * must credit each one listed.
 */
@Serializable
data class LibraryFindRequest(
    val text: String? = null,
    val title: String? = null,
    val album: String? = null,
    val artist: List<String>? = null,
    val composer: List<String>? = null,
    val performer: List<String>? = null,
    val conductor: List<String>? = null,
    @SerialName("year_from") val yearFrom: Int? = null,
    @SerialName("year_to") val yearTo: Int? = null,
    /** `tracks` or `albums`. */
    @SerialName("group_by") val groupBy: String? = null,
    /** `relevance`, `popularity`, `oldest` or `newest`. */
    val sort: String? = null,
    val limit: Int? = null,
    val offset: Int? = null,
)

@Serializable
data class LibraryFindResponse(
    /** For each artist field, the library's artists it was understood as. */
    @SerialName("matched_artists") val matchedArtists: Map<String, List<LibraryArtistRef>> = emptyMap(),
    val total: Int,
    val offset: Int = 0,
    @SerialName("has_more") val hasMore: Boolean = false,
    val tracks: List<LibraryTrack>? = null,
    val albums: List<LibraryAlbum>? = null,
)

@Serializable
data class LibraryArtistRef(val id: String, val name: String)

@Serializable
data class LibraryCredit(val id: String, val name: String, val role: String)

@Serializable
data class LibraryAlbumRef(val id: String, val name: String, val year: Int? = null)

@Serializable
data class LibraryTrack(
    val id: String,
    val name: String,
    @SerialName("disc_number") val discNumber: Int = 1,
    @SerialName("track_number") val trackNumber: Int = 0,
    @SerialName("duration_ms") val durationMs: Long = 0,
    val album: LibraryAlbumRef,
    val artists: List<LibraryCredit> = emptyList(),
)

@Serializable
data class LibraryAlbum(
    val id: String,
    val name: String,
    val year: Int? = null,
    val artists: List<LibraryArtistRef> = emptyList(),
    @SerialName("matching_track_count") val matchingTrackCount: Int,
    @SerialName("matching_tracks") val matchingTracks: List<LibraryMatchingTrack> = emptyList(),
)

@Serializable
data class LibraryMatchingTrack(val id: String, val name: String)
