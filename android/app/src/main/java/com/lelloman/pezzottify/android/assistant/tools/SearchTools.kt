package com.lelloman.pezzottify.android.assistant.tools

import com.lelloman.pezzottify.android.domain.remoteapi.RemoteApiClient
import com.lelloman.pezzottify.android.domain.remoteapi.response.DiscographyAlbum
import com.lelloman.pezzottify.android.domain.remoteapi.response.RemoteApiResponse
import com.lelloman.pezzottify.android.domain.statics.AlbumAvailability
import com.lelloman.pezzottify.android.domain.remoteapi.response.ResolvedSearchResult
import com.lelloman.pezzottify.android.domain.statics.StaticsStore
import com.lelloman.pezzottify.android.domain.statics.usecase.GetGenres
import com.lelloman.pezzottify.android.domain.statics.usecase.GetGenreTracks
import com.lelloman.pezzottify.android.domain.statics.usecase.GetWhatsNew
import com.lelloman.simpleaiassistant.tool.Tool
import com.lelloman.simpleaiassistant.tool.ToolResult
import com.lelloman.simpleaiassistant.tool.ToolSpec
import kotlinx.coroutines.flow.firstOrNull
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/**
 * Tool to search the music catalog for tracks, albums, and artists.
 * By default, excludes unavailable content (most users want to play music).
 * Set include_unavailable=true to explore/discover unavailable content.
 * The server names each result, so none needs to be on the device already.
 */
class SearchCatalogTool(
    private val remoteApiClient: RemoteApiClient,
) : Tool {
    override val spec = ToolSpec(
        name = "search_catalog",
        description = "Quick search of the music catalog for tracks, albums and artists by a few words. Only returns playable content by default; include_unavailable=true shows the rest of the catalog too. To search the library precisely (by composer, performer, title words, album, years), use find_music instead.",
        inputSchema = mapOf(
            "type" to "object",
            "properties" to mapOf(
                "query" to mapOf(
                    "type" to "string",
                    "description" to "The search query (artist name, album name, track name, etc.)"
                ),
                "filter" to mapOf(
                    "type" to "string",
                    "enum" to listOf("all", "tracks", "albums", "artists"),
                    "description" to "Optional filter to limit results to a specific type"
                ),
                "limit" to mapOf(
                    "type" to "integer",
                    "description" to "Maximum number of results to return (default: 10)"
                ),
                "include_unavailable" to mapOf(
                    "type" to "boolean",
                    "description" to "If true, include unavailable content in results (for exploration/discovery). Default: false"
                )
            ),
            "required" to listOf("query")
        )
    )

    override suspend fun execute(input: Map<String, Any?>): ToolResult {
        val query = input["query"] as? String
            ?: return ToolResult(success = false, error = "Missing query parameter")

        val filterInput = input["filter"] as? String ?: "all"
        val limit = (input["limit"] as? Number)?.toInt() ?: 10
        val includeUnavailable = input["include_unavailable"] as? Boolean ?: false

        val filters: List<RemoteApiClient.SearchFilter>? = when (filterInput.lowercase()) {
            "track", "tracks" -> listOf(RemoteApiClient.SearchFilter.Track)
            "album", "albums" -> listOf(RemoteApiClient.SearchFilter.Album)
            "artist", "artists" -> listOf(RemoteApiClient.SearchFilter.Artist)
            else -> null // "all" - no filter
        }

        return when (val response = remoteApiClient.searchResolved(query, filters, excludeUnavailable = !includeUnavailable)) {
            is RemoteApiResponse.Success -> {
                val results = response.data
                if (results.isEmpty()) {
                    val hint = if (!includeUnavailable) " Try with include_unavailable=true to search all content." else ""
                    ToolResult(success = true, data = "No results found for \"$query\".$hint")
                } else {
                    val formatted = buildString {
                        appendLine("Found ${results.size} results for \"$query\":")
                        results.take(limit).forEach { appendLine("- ${describe(it, includeUnavailable)}") }
                        if (results.size > limit) {
                            appendLine("(showing first $limit of ${results.size} results)")
                        }
                    }
                    ToolResult(success = true, data = formatted.trimEnd())
                }
            }
            is RemoteApiResponse.Error -> ToolResult(success = false, error = "Search failed: ${response.javaClass.simpleName}")
        }
    }

    private fun describe(result: ResolvedSearchResult, showAvailability: Boolean): String = when (result) {
        is ResolvedSearchResult.Track ->
            "[Track] \"${result.name}\" by ${artists(result.artistsIdsNames)} (ID: ${result.id}, album ID: ${result.albumId})" +
                availability(result.availability, showAvailability)
        is ResolvedSearchResult.Album -> {
            val year = result.year?.takeIf { it > 0 }?.let { " ($it)" }.orEmpty()
            "[Album] \"${result.name}\" by ${artists(result.artistsIdsNames)}$year (ID: ${result.id})" +
                availability(result.availability, showAvailability)
        }
        is ResolvedSearchResult.Artist -> "[Artist] \"${result.name}\" (ID: ${result.id})"
    }

    private fun artists(idsNames: List<List<String>>): String =
        idsNames.mapNotNull { it.getOrNull(1) }.joinToString(", ").ifEmpty { "Unknown Artist" }

    private fun availability(value: String, show: Boolean) = if (show) " [$value]" else ""
}

/**
 * Tool to list an album's tracks, to tell versions apart or pick one to play.
 */
class GetAlbumTracksTool(
    private val remoteApiClient: RemoteApiClient,
) : Tool {
    override val spec = ToolSpec(
        name = "get_album_tracks",
        description = "List an album's tracks, with their track IDs, by album ID (from search_catalog or get_artist_discography). Use it to see what an album contains or to play some of its songs with play_tracks.",
        inputSchema = mapOf(
            "type" to "object",
            "properties" to mapOf(
                "album_id" to mapOf(
                    "type" to "string",
                    "description" to "The album ID"
                )
            ),
            "required" to listOf("album_id")
        )
    )

    override suspend fun execute(input: Map<String, Any?>): ToolResult {
        val albumId = input["album_id"] as? String
            ?: return ToolResult(success = false, error = "Missing album_id parameter")
        return when (val response = remoteApiClient.getAlbum(albumId)) {
            is RemoteApiResponse.Success -> {
                val album = response.data
                val tracks = album.discs.flatMap { it.tracks }
                val formatted = buildString {
                    val artists = album.artists.joinToString(", ") { it.name }.ifEmpty { "Unknown Artist" }
                    val year = album.album.releaseDate?.take(4)?.let { " ($it)" }.orEmpty()
                    appendLine("\"${album.album.name}\" by $artists$year, ${tracks.size} tracks:")
                    val discs = album.discs.size > 1
                    tracks.forEach { track ->
                        val number = if (discs) "${track.discNumber}.${track.trackNumber}" else "${track.trackNumber}"
                        appendLine("$number. \"${track.name}\" (${duration(track.durationMs)}) (ID: ${track.id})")
                    }
                }
                ToolResult(success = true, data = formatted.trimEnd())
            }
            RemoteApiResponse.Error.NotFound -> ToolResult(success = false, error = CatalogCheck.unknownAlbum(albumId))
            is RemoteApiResponse.Error -> ToolResult(success = false, error = "Couldn't get the album: ${response.javaClass.simpleName}")
        }
    }

    private fun duration(millis: Long): String {
        val seconds = millis / 1000
        return "%d:%02d".format(seconds / 60, seconds % 60)
    }
}

/**
 * An artist's playable albums, from the server (the phone's own copy of the catalog
 * may not hold them): their own albums and those they appear on.
 */
class GetArtistDiscographyTool(
    private val remoteApiClient: RemoteApiClient,
) : Tool {
    override val spec = ToolSpec(
        name = "get_artist_discography",
        description = "List the playable albums of an artist (by artist ID from search_catalog or find_music): " +
            "their own albums, then those they appear on (compilations, or a composer's works played by others). " +
            "Returns album IDs for play_album and get_album_tracks. To find what an artist plays or composed " +
            "by title, use find_music.",
        inputSchema = mapOf(
            "type" to "object",
            "properties" to mapOf(
                "artist_id" to mapOf(
                    "type" to "string",
                    "description" to "The artist ID"
                )
            ),
            "required" to listOf("artist_id")
        )
    )

    override suspend fun execute(input: Map<String, Any?>): ToolResult {
        val artistId = (input["artist_id"] as? String)?.trim()?.takeIf { it.isNotEmpty() }
            ?: return ToolResult(success = false, error = "Missing artist_id parameter")

        val own = when (val response = remoteApiClient.getArtistDiscography(artistId, limit = PAGE, appearsOn = false)) {
            is RemoteApiResponse.Success -> response.data
            RemoteApiResponse.Error.NotFound -> return ToolResult(success = false, error = "There is no artist with ID $artistId.")
            is RemoteApiResponse.Error -> return ToolResult(success = false, error = "Couldn't get the discography: ${response.javaClass.simpleName}")
        }
        val appearsOn = (remoteApiClient.getArtistDiscography(artistId, limit = PAGE, appearsOn = true)
            as? RemoteApiResponse.Success)?.data
        val name = (remoteApiClient.getArtist(artistId) as? RemoteApiResponse.Success)?.data?.artist?.name ?: artistId

        // The server lists playable albums first.
        val ownPlayable = own.albums.filter { it.albumAvailability != AlbumAvailability.Missing }
        val appearsPlayable = appearsOn?.albums.orEmpty()
            .filter { it.albumAvailability != AlbumAvailability.Missing && ownPlayable.none { own -> own.id == it.id } }
        if (ownPlayable.isEmpty() && appearsPlayable.isEmpty()) {
            return ToolResult(success = true, data = "None of $name's albums can be played. Try find_music with their name.")
        }
        return ToolResult(success = true, data = buildString {
            if (ownPlayable.isNotEmpty()) {
                appendLine("$name's playable albums (${ownPlayable.size}):")
                ownPlayable.sortedByDescending { it.releaseDate.orEmpty() }.forEach { appendLine("- ${describe(it)}") }
            }
            if (appearsPlayable.isNotEmpty()) {
                appendLine("Playable albums $name appears on (${appearsPlayable.size}):")
                appearsPlayable.sortedByDescending { it.releaseDate.orEmpty() }.forEach { appendLine("- ${describe(it)}") }
            }
            if (own.hasMore || appearsOn?.hasMore == true) {
                append("Only the first $PAGE of each list were checked; find_music with the artist finds the rest.")
            }
        }.trimEnd())
    }

    private fun describe(album: DiscographyAlbum): String {
        val year = album.releaseDate?.take(4)?.let { " ($it)" }.orEmpty()
        val partial = if (album.albumAvailability == AlbumAvailability.Partial) " [partly playable]" else ""
        return "\"${album.name}\"$year (ID: ${album.id})$partial"
    }

    private companion object {
        const val PAGE = 100
    }
}

/**
 * Tool to get the latest releases / what's new in the catalog.
 */
class WhatsNewTool(
    private val getWhatsNew: GetWhatsNew
) : Tool {
    override val spec = ToolSpec(
        name = "whats_new",
        description = "Get the latest releases and recent additions to the music catalog. Use this when the user asks about new music, latest releases, or what's new.",
        inputSchema = mapOf(
            "type" to "object",
            "properties" to mapOf(
                "limit" to mapOf(
                    "type" to "integer",
                    "description" to "Maximum number of recent batches to return (default: 5)"
                )
            )
        )
    )

    override suspend fun execute(input: Map<String, Any?>): ToolResult {
        val limit = (input["limit"] as? Number)?.toInt() ?: 5

        return getWhatsNew(limit).fold(
            onSuccess = { response ->
                if (response.batches.isEmpty()) {
                    ToolResult(success = true, data = "No recent updates found in the catalog.")
                } else {
                    val dateFormat = SimpleDateFormat("MMM d, yyyy", Locale.getDefault())
                    val formatted = buildString {
                        appendLine("Recent catalog updates:")
                        response.batches.forEach { batch ->
                            val date = dateFormat.format(Date(batch.closedAt * 1000))
                            appendLine()
                            appendLine("📦 ${batch.name} ($date)")
                            if (batch.description != null) {
                                appendLine("   ${batch.description}")
                            }

                            // Show added albums with names
                            val addedAlbums = batch.summary.albums.added
                            if (addedAlbums.isNotEmpty()) {
                                appendLine("   New albums:")
                                addedAlbums.forEach { album ->
                                    appendLine("   - \"${album.name}\" (ID: ${album.id})")
                                }
                            }

                            // Show added artists with names
                            val addedArtists = batch.summary.artists.added
                            if (addedArtists.isNotEmpty()) {
                                appendLine("   New artists:")
                                addedArtists.forEach { artist ->
                                    appendLine("   - \"${artist.name}\" (ID: ${artist.id})")
                                }
                            }

                            // Show track counts
                            val tracksAdded = batch.summary.tracks.addedCount
                            if (tracksAdded > 0) {
                                appendLine("   $tracksAdded new tracks added")
                            }
                        }
                    }
                    ToolResult(success = true, data = formatted.trimEnd())
                }
            },
            onFailure = { error ->
                ToolResult(success = false, error = "Failed to get latest releases: ${error.message ?: "Unknown error"}")
            }
        )
    }
}

/**
 * Tool to list all available music genres with their track counts.
 */
class ListGenresTool(
    private val getGenres: GetGenres
) : Tool {
    override val spec = ToolSpec(
        name = "list_genres",
        description = "List all available music genres with track counts. Use this when the user wants to browse by genre or asks what genres are available.",
        inputSchema = mapOf(
            "type" to "object",
            "properties" to mapOf(
                "limit" to mapOf(
                    "type" to "integer",
                    "description" to "Maximum number of genres to return (default: 20)"
                )
            )
        )
    )

    override suspend fun execute(input: Map<String, Any?>): ToolResult {
        val limit = (input["limit"] as? Number)?.toInt() ?: 20

        return getGenres(limit).fold(
            onSuccess = { genres ->
                if (genres.isEmpty()) {
                    ToolResult(success = true, data = "No genres found in the catalog.")
                } else {
                    val formatted = buildString {
                        appendLine("Available genres (${genres.size}):")
                        genres.sortedByDescending { it.trackCount }.forEach { genre ->
                            appendLine("- ${genre.name} (${genre.trackCount} tracks)")
                        }
                    }
                    ToolResult(success = true, data = formatted.trimEnd())
                }
            },
            onFailure = { error ->
                ToolResult(success = false, error = "Failed to get genres: ${error.message ?: "Unknown error"}")
            }
        )
    }
}

/**
 * Tool to get tracks for a specific genre.
 * Can be used with queue tool to play genre tracks.
 */
class GetGenreTracksTool(
    private val getGenreTracks: GetGenreTracks,
    private val staticsStore: StaticsStore
) : Tool {
    override val spec = ToolSpec(
        name = "get_genre_tracks",
        description = "Get track IDs for a specific genre. Use the track IDs with play_tracks to play music from this genre. Returns random tracks from the genre.",
        inputSchema = mapOf(
            "type" to "object",
            "properties" to mapOf(
                "genre_name" to mapOf(
                    "type" to "string",
                    "description" to "The genre name (from list_genres)"
                ),
                "limit" to mapOf(
                    "type" to "integer",
                    "description" to "Maximum number of tracks to return (default: 20)"
                ),
                "shuffle" to mapOf(
                    "type" to "boolean",
                    "description" to "If true, return random tracks from the genre (default: true)"
                )
            ),
            "required" to listOf("genre_name")
        )
    )

    override suspend fun execute(input: Map<String, Any?>): ToolResult {
        val genreName = input["genre_name"] as? String
            ?: return ToolResult(success = false, error = "Missing genre_name parameter")
        val limit = (input["limit"] as? Number)?.toInt() ?: 20
        val shuffle = input["shuffle"] as? Boolean ?: true

        return getGenreTracks(genreName, limit = 100).fold(
            onSuccess = { response ->
                if (response.trackIds.isEmpty()) {
                    ToolResult(success = true, data = "No tracks found for genre \"$genreName\".")
                } else {
                    val trackIds = if (shuffle) {
                        response.trackIds.shuffled().take(limit)
                    } else {
                        response.trackIds.take(limit)
                    }

                    // Resolve track names for display
                    val tracksWithInfo = trackIds.mapNotNull { trackId ->
                        val track = staticsStore.getTrack(trackId).firstOrNull()
                        if (track != null) {
                            val artistNames = track.artistsIds.mapNotNull {
                                staticsStore.getArtist(it).firstOrNull()?.name
                            }.joinToString(", ").ifEmpty { "Unknown Artist" }
                            Triple(trackId, track.name, artistNames)
                        } else {
                            Triple(trackId, "Unknown Track", "Unknown Artist")
                        }
                    }

                    val formatted = buildString {
                        appendLine("Tracks from \"$genreName\" (${trackIds.size} of ${response.total} total):")
                        tracksWithInfo.forEach { (id, name, artists) ->
                            appendLine("- \"$name\" by $artists (ID: $id)")
                        }
                        appendLine()
                        appendLine("Use play_tracks with these track IDs to play them.")
                    }
                    ToolResult(success = true, data = formatted.trimEnd())
                }
            },
            onFailure = { error ->
                ToolResult(success = false, error = "Failed to get genre tracks: ${error.message ?: "Unknown error"}")
            }
        )
    }
}
