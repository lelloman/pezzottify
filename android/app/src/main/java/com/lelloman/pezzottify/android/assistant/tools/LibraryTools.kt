package com.lelloman.pezzottify.android.assistant.tools

import com.lelloman.pezzottify.android.domain.remoteapi.RemoteApiClient
import com.lelloman.pezzottify.android.domain.remoteapi.response.ArtistRole
import com.lelloman.pezzottify.android.domain.remoteapi.response.LibraryAlbum
import com.lelloman.pezzottify.android.domain.remoteapi.response.LibraryFindRequest
import com.lelloman.pezzottify.android.domain.remoteapi.response.LibraryTrack
import com.lelloman.pezzottify.android.domain.remoteapi.response.RemoteApiResponse
import com.lelloman.pezzottify.android.domain.statics.AlbumAvailability
import com.lelloman.pezzottify.android.domain.statics.TrackAvailability
import com.lelloman.simpleaiassistant.tool.Tool
import com.lelloman.simpleaiassistant.tool.ToolResult
import com.lelloman.simpleaiassistant.tool.ToolSpec

private val artistList = mapOf(
    "anyOf" to listOf(
        mapOf("type" to "string"),
        mapOf("type" to "array", "items" to mapOf("type" to "string")),
    ),
)

/**
 * Structured search of the playable library, on the server: by title words, album,
 * artist in a role, years, or all together. Every result is named, with its album.
 */
class FindMusicTool(
    private val remoteApiClient: RemoteApiClient,
) : Tool {
    override val spec = ToolSpec(
        name = "find_music",
        description = "Find music in the user's library (only what can be played) by any combination of: words of the " +
            "track title, words of the album title, artists in a role (composer, performer, conductor, or any role), " +
            "release years, or free text. Every field given must match, so combine them to narrow: " +
            "{\"performer\": \"Horowitz\", \"composer\": \"Scriabin\", \"title\": \"Op. 42 No. 5\"}. " +
            "Title words match whole numbers exactly (\"5\" is not \"15\"), accents and case don't matter, \"No.\" is optional " +
            "and a roman numeral counts as its number; artist names may be misspelt slightly. Use only words you are sure " +
            "of: a wrong key or nickname finds nothing. If nothing matches, drop a field and try again. " +
            "Group by albums to see which records hold the matches. Every track and album comes with its ID, for " +
            "play_tracks, play_album and get_album_tracks.",
        inputSchema = mapOf(
            "type" to "object",
            "properties" to mapOf(
                "text" to mapOf("type" to "string", "description" to "Words that must all appear somewhere: track title, album title or an artist's name"),
                "title" to mapOf("type" to "string", "description" to "Words that must all appear in the track title, e.g. \"Op. 42 No. 5\" or \"Moonlight\""),
                "album" to mapOf("type" to "string", "description" to "Words that must all appear in the album title"),
                "artist" to artistList + mapOf("description" to "Artist names or IDs credited in any role; a track must credit each one"),
                "composer" to artistList + mapOf("description" to "Composer names or IDs"),
                "performer" to artistList + mapOf("description" to "Performer names or IDs: soloist, band, singer, orchestra or conductor"),
                "conductor" to artistList + mapOf("description" to "Conductor names or IDs"),
                "year_from" to mapOf("type" to "integer", "description" to "Earliest album release year (reissues carry the reissue's year)"),
                "year_to" to mapOf("type" to "integer", "description" to "Latest album release year"),
                "group_by" to mapOf("type" to "string", "enum" to listOf("tracks", "albums"), "description" to "List matching tracks (default) or the albums holding them"),
                "sort" to mapOf("type" to "string", "enum" to listOf("relevance", "popularity", "oldest", "newest"), "description" to "Order (default: relevance)"),
                "limit" to mapOf("type" to "integer", "description" to "How many to list (default 20, at most 100)"),
                "offset" to mapOf("type" to "integer", "description" to "How many to skip, for the next page"),
            ),
        ),
    )

    override suspend fun execute(input: Map<String, Any?>): ToolResult {
        val request = LibraryFindRequest(
            text = input.text("text"),
            title = input.text("title"),
            album = input.text("album"),
            artist = input.names("artist"),
            composer = input.names("composer"),
            performer = input.names("performer"),
            conductor = input.names("conductor"),
            yearFrom = input.number("year_from"),
            yearTo = input.number("year_to"),
            groupBy = input.text("group_by"),
            sort = input.text("sort"),
            limit = input.number("limit") ?: DEFAULT_LIMIT,
            offset = input.number("offset"),
        )
        return when (val response = remoteApiClient.findInLibrary(request)) {
            is RemoteApiResponse.Success -> ToolResult(success = true, data = describe(response.data))
            is RemoteApiResponse.Error.Unknown -> ToolResult(
                success = false,
                error = if (response.httpStatus == 400) response.message else "The search failed: ${response.message}",
            )
            is RemoteApiResponse.Error -> ToolResult(success = false, error = "The search failed: ${response.javaClass.simpleName}")
        }
    }

    private fun describe(found: com.lelloman.pezzottify.android.domain.remoteapi.response.LibraryFindResponse) = buildString {
        found.matchedArtists.forEach { (field, artists) ->
            appendLine("$field understood as: " + artists.joinToString(", ") { "${it.name} (ID: ${it.id})" })
        }
        val albums = found.albums
        val tracks = found.tracks
        val noun = if (albums != null) "albums" else "tracks"
        val shown = albums?.size ?: tracks?.size ?: 0
        if (found.total == 0) {
            append("Nothing in the library matches.")
            return@buildString
        }
        appendLine(
            "${found.total} $noun match" +
                if (shown < found.total) ", showing ${found.offset + 1}-${found.offset + shown}:" else ":"
        )
        albums?.forEach { appendLine("- ${describe(it)}") }
        tracks?.forEach { appendLine("- ${describe(it)}") }
        if (found.hasMore) append("More with offset ${found.offset + shown}.")
    }.trimEnd()

    private fun describe(track: LibraryTrack): String {
        val composers = track.artists.filter { it.role == "composer" }.map { it.name }
        val performers = track.artists.filter { it.role != "composer" }.map { it.name }
        val credits = buildList {
            if (performers.isNotEmpty()) add("by ${performers.joinToString(", ")}")
            if (composers.isNotEmpty()) add("composer ${composers.joinToString(", ")}")
        }.joinToString(", ")
        val year = track.album.year?.let { " ($it)" }.orEmpty()
        return "\"${track.name}\" $credits, on \"${track.album.name}\"$year (ID: ${track.id}, album ID: ${track.album.id})"
    }

    private fun describe(album: LibraryAlbum): String {
        val by = album.artists.takeIf { it.isNotEmpty() }?.joinToString(", ", prefix = " by ") { it.name }.orEmpty()
        val year = album.year?.let { " ($it)" }.orEmpty()
        val tracks = album.matchingTracks.joinToString("; ") { "\"${it.name}\" (ID: ${it.id})" }
        val more = (album.matchingTrackCount - album.matchingTracks.size).takeIf { it > 0 }?.let { "; and $it more" }.orEmpty()
        val count = if (album.matchingTrackCount == 1) "1 matching track" else "${album.matchingTrackCount} matching tracks"
        return "\"${album.name}\"$by$year (album ID: ${album.id}), $count: $tracks$more"
    }

    private fun Map<String, Any?>.text(key: String): String? =
        (this[key] as? String)?.trim()?.takeIf { it.isNotEmpty() }

    private fun Map<String, Any?>.number(key: String): Int? = when (val value = this[key]) {
        is Number -> value.toInt()
        is String -> value.trim().toIntOrNull()
        else -> null
    }

    private fun Map<String, Any?>.names(key: String): List<String>? = when (val value = this[key]) {
        is String -> listOf(value)
        is List<*> -> value.filterIsInstance<String>()
        else -> null
    }?.map { it.trim() }?.filter { it.isNotEmpty() }?.takeIf { it.isNotEmpty() }

    private companion object {
        const val DEFAULT_LIMIT = 20
    }
}

/**
 * Compositions (works) by title or composer, to then list every recording of one.
 */
class SearchWorksTool(
    private val remoteApiClient: RemoteApiClient,
) : Tool {
    override val spec = ToolSpec(
        name = "search_works",
        description = "Search compositions (works) by title words and composer, e.g. \"Scriabin etude 42\". " +
            "A work groups every recording of the same piece, whoever plays it. Returns work IDs for get_work_recordings. " +
            "Not every track is linked to its work yet: if this finds nothing, use find_music.",
        inputSchema = mapOf(
            "type" to "object",
            "properties" to mapOf(
                "query" to mapOf("type" to "string", "description" to "Title words and/or the composer's name"),
                "limit" to mapOf("type" to "integer", "description" to "How many to list (default 10)"),
            ),
            "required" to listOf("query"),
        ),
    )

    override suspend fun execute(input: Map<String, Any?>): ToolResult {
        val query = (input["query"] as? String)?.trim()?.takeIf { it.isNotEmpty() }
            ?: return ToolResult(success = false, error = "Missing query parameter")
        val limit = ((input["limit"] as? Number)?.toInt() ?: 10).coerceIn(1, 50)
        return when (val response = remoteApiClient.searchWorks(query, limit)) {
            is RemoteApiResponse.Success -> {
                val works = response.data
                if (works.isEmpty()) {
                    ToolResult(success = true, data = "No work matches \"$query\". Try find_music.")
                } else {
                    ToolResult(success = true, data = buildString {
                        appendLine("${works.size} works match \"$query\":")
                        works.forEach { work ->
                            val by = work.creators.takeIf { it.isNotEmpty() }?.joinToString(", ", prefix = " by ").orEmpty()
                            val number = work.catalogNumber?.let { ", $it" }.orEmpty()
                            val year = work.compositionYear?.let { " ($it)" }.orEmpty()
                            appendLine("- \"${work.title}\"$by$number$year (work ID: ${work.id})")
                        }
                    }.trimEnd())
                }
            }
            is RemoteApiResponse.Error -> ToolResult(success = false, error = "Work search failed: ${response.javaClass.simpleName}")
        }
    }
}

/**
 * Every recording of a work, its parts included, with who plays it and on which album.
 */
class GetWorkRecordingsTool(
    private val remoteApiClient: RemoteApiClient,
) : Tool {
    override val spec = ToolSpec(
        name = "get_work_recordings",
        description = "List the recordings of a work (by work ID from search_works), its movements included: " +
            "each track with its performers and album, and whether it can be played. Use it for \"all versions of\" a piece.",
        inputSchema = mapOf(
            "type" to "object",
            "properties" to mapOf(
                "work_id" to mapOf("type" to "string", "description" to "The work ID"),
                "offset" to mapOf("type" to "integer", "description" to "How many to skip, for the next page"),
            ),
            "required" to listOf("work_id"),
        ),
    )

    override suspend fun execute(input: Map<String, Any?>): ToolResult {
        val workId = (input["work_id"] as? String)?.trim()?.takeIf { it.isNotEmpty() }
            ?: return ToolResult(success = false, error = "Missing work_id parameter")
        val offset = ((input["offset"] as? Number)?.toInt() ?: 0).coerceAtLeast(0)
        return when (val response = remoteApiClient.getWork(workId, limit = PAGE, offset = offset)) {
            is RemoteApiResponse.Success -> {
                val page = response.data
                ToolResult(success = true, data = buildString {
                    val by = page.work.creators.takeIf { it.isNotEmpty() }?.joinToString(", ", prefix = " by ").orEmpty()
                    appendLine("\"${page.work.title}\"$by, recordings ${offset + 1}-${offset + page.tracks.size}:")
                    if (page.tracks.isEmpty()) appendLine("None in the catalog.")
                    page.tracks.forEach { recording ->
                        val performers = recording.artists.filter { it.role != ArtistRole.Composer }
                            .joinToString(", ") { it.artist.name }.ifEmpty { "unknown performers" }
                        val year = recording.album.releaseDate?.take(4)?.let { " ($it)" }.orEmpty()
                        val playable = recording.track.availability == TrackAvailability.Available &&
                            recording.album.albumAvailability != AlbumAvailability.Missing
                        val part = recording.recordingWork?.title?.takeIf { it != page.work.title }?.let { " [part: $it]" }.orEmpty()
                        appendLine(
                            "- \"${recording.track.name}\" by $performers, on \"${recording.album.name}\"$year$part " +
                                "(ID: ${recording.track.id}, album ID: ${recording.album.id})" +
                                if (playable) "" else " [not playable]"
                        )
                    }
                    if (page.hasMore) append("More with offset ${page.nextOffset}.")
                }.trimEnd())
            }
            RemoteApiResponse.Error.NotFound -> ToolResult(success = false, error = "There is no work with ID $workId.")
            is RemoteApiResponse.Error -> ToolResult(success = false, error = "Couldn't get the work: ${response.javaClass.simpleName}")
        }
    }

    private companion object {
        const val PAGE = 30
    }
}
