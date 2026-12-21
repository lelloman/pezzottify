package com.lelloman.pezzottify.android.remoteapi.internal

import com.lelloman.pezzottify.android.domain.listening.ListeningEventSyncData
import com.lelloman.pezzottify.android.domain.auth.bearerAuthorization
import com.lelloman.pezzottify.android.domain.remoteapi.DeviceInfo
import com.lelloman.pezzottify.android.domain.remoteapi.RemoteApiClient
import com.lelloman.pezzottify.android.domain.remoteapi.RemoteApiCredentialsProvider
import com.lelloman.pezzottify.android.domain.remoteapi.request.BatchContentRequest as DomainBatchContentRequest
import com.lelloman.pezzottify.android.domain.remoteapi.response.AlbumResponse
import com.lelloman.pezzottify.android.domain.remoteapi.response.BatchContentResponse as DomainBatchContentResponse
import com.lelloman.pezzottify.android.domain.remoteapi.response.CatalogStatsResponse
import com.lelloman.pezzottify.android.domain.remoteapi.response.BatchItemResult as DomainBatchItemResult
import com.lelloman.pezzottify.android.domain.remoteapi.response.ArtistDiscographyResponse
import com.lelloman.pezzottify.android.domain.remoteapi.response.ArtistResponse
import com.lelloman.pezzottify.android.domain.remoteapi.response.DownloadLimitsResponse
import com.lelloman.pezzottify.android.domain.remoteapi.response.DevicesResponse
import com.lelloman.pezzottify.android.domain.remoteapi.response.DeviceSharePolicy
import com.lelloman.pezzottify.android.domain.remoteapi.response.FullSkeletonResponse
import com.lelloman.pezzottify.android.domain.remoteapi.response.FeaturedAlbumsResponse
import com.lelloman.pezzottify.android.domain.remoteapi.response.GenreResponse
import com.lelloman.pezzottify.android.domain.remoteapi.response.GenreTracksResponse
import com.lelloman.pezzottify.android.domain.remoteapi.response.ImageResponse
import com.lelloman.pezzottify.android.domain.remoteapi.response.ListeningEventItem
import com.lelloman.pezzottify.android.domain.remoteapi.response.ListeningEventRecordedResponse
import com.lelloman.pezzottify.android.domain.remoteapi.response.LoginSuccessResponse
import com.lelloman.pezzottify.android.domain.remoteapi.response.MyDownloadRequestsResponse
import com.lelloman.pezzottify.android.domain.remoteapi.response.PopularContentResponse
import com.lelloman.pezzottify.android.domain.remoteapi.response.RemoteApiResponse
import com.lelloman.pezzottify.android.domain.remoteapi.response.RequestAlbumResponse
import com.lelloman.pezzottify.android.domain.remoteapi.response.SearchResponse
import com.lelloman.pezzottify.android.domain.remoteapi.response.SearchSection
import com.lelloman.pezzottify.android.domain.remoteapi.response.SkeletonDeltaResponse
import com.lelloman.pezzottify.android.domain.remoteapi.response.SkeletonVersionResponse
import com.lelloman.pezzottify.android.domain.remoteapi.response.SyncEventsResponse
import com.lelloman.pezzottify.android.domain.remoteapi.response.SyncStateResponse
import com.lelloman.pezzottify.android.domain.catalogsync.CatalogSyncResponse
import com.lelloman.pezzottify.android.domain.remoteapi.response.TrackResponse
import com.lelloman.pezzottify.android.domain.remoteapi.response.WhatsNewResponse
import com.lelloman.pezzottify.android.domain.sync.UserSetting
import com.lelloman.pezzottify.android.domain.remoteapi.SubmitBugReportResponse
import com.lelloman.pezzottify.android.remoteapi.internal.requests.AddTracksToPlaylistRequest
import com.lelloman.pezzottify.android.remoteapi.internal.requests.BatchAlbumResult
import com.lelloman.pezzottify.android.remoteapi.internal.requests.BatchArtistResult
import com.lelloman.pezzottify.android.remoteapi.internal.requests.BatchContentRequest
import com.lelloman.pezzottify.android.remoteapi.internal.requests.BatchItemRequest
import com.lelloman.pezzottify.android.remoteapi.internal.requests.BatchTrackResult
import com.lelloman.pezzottify.android.remoteapi.internal.requests.CreatePlaylistRequest
import com.lelloman.pezzottify.android.remoteapi.internal.requests.ContinuationRecommendationsRequest
import com.lelloman.pezzottify.android.remoteapi.internal.requests.ImpressionRequest
import com.lelloman.pezzottify.android.remoteapi.internal.requests.RemoveTracksFromPlaylistRequest
import com.lelloman.pezzottify.android.remoteapi.internal.requests.ListeningEventRequest
import com.lelloman.pezzottify.android.remoteapi.internal.requests.LoginRequest
import com.lelloman.pezzottify.android.remoteapi.internal.requests.RequestAlbumDownloadBody
import com.lelloman.pezzottify.android.remoteapi.internal.requests.SearchRequest
import com.lelloman.pezzottify.android.remoteapi.internal.requests.SubmitBugReportRequest
import com.lelloman.pezzottify.android.remoteapi.internal.requests.UpdatePlaylistRequest
import com.lelloman.pezzottify.android.remoteapi.internal.requests.UpdateUserSettingsRequest
import com.lelloman.pezzottify.android.domain.remoteapi.request.DeviceSharePolicyRequest
import com.lelloman.pezzottify.android.logger.Logger
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.isActive
import kotlinx.coroutines.withContext
import kotlinx.coroutines.currentCoroutineContext
import com.lelloman.pezzottify.android.domain.remoteapi.PassiveNetworkRequests
import okhttp3.OkHttpClient
import okhttp3.Request
import java.io.BufferedReader
import java.io.InputStreamReader
import java.net.URLEncoder
import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonNamingStrategy
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.Interceptor
import okhttp3.MediaType.Companion.toMediaType
import retrofit2.Response
import retrofit2.Retrofit
import retrofit2.converter.kotlinx.serialization.asConverterFactory

internal class RemoteApiClientImpl(
    private val hostUrlProvider: RemoteApiClient.HostUrlProvider,
    private val okHttpClientFactory: OkHttpClientFactory,
    private val credentialsProvider: RemoteApiCredentialsProvider,
    coroutineScope: CoroutineScope,
    private val interceptors: List<Interceptor> = emptyList(),
    private val logger: Logger? = null,
) : RemoteApiClient {

    private val authToken get() = bearerAuthorization(credentialsProvider.authToken)

    private fun isValidHttpUrl(url: String): Boolean {
        if (url.isBlank()) return false
        return try {
            val httpUrl = url.toHttpUrl()
            httpUrl.scheme == "http" || httpUrl.scheme == "https"
        } catch (_: IllegalArgumentException) {
            false
        }
    }

    @OptIn(ExperimentalSerializationApi::class)
    private val jsonConverter = Json {
        ignoreUnknownKeys = true
        namingStrategy = JsonNamingStrategy.SnakeCase
        classDiscriminator = "section"
        encodeDefaults = true
    }

    private val retrofitFlow = hostUrlProvider.hostUrl
        .map { url -> url.takeIf { isValidHttpUrl(it) } }
        .map { validUrl -> validUrl?.let { makeRetrofit(it) } }
        .stateIn(coroutineScope, SharingStarted.Eagerly, null)

    private val passiveRetrofitFlow = hostUrlProvider.hostUrl
        .map { url -> url.takeIf { isValidHttpUrl(it) } }
        .map { validUrl -> validUrl?.let { makeRetrofit(it, passive = true) } }
        .stateIn(coroutineScope, SharingStarted.Eagerly, null)

    private val <T>Response<T>.commonError
        get() = if (!isSuccessful) {
            when (code()) {
                401 -> RemoteApiResponse.Error.Unauthorized
                403 -> RemoteApiResponse.Error.Unauthorized
                404 -> RemoteApiResponse.Error.NotFound
                else -> RemoteApiResponse.Error.Unknown(message())
            }
        } else {
            null
        }

    private suspend fun getRetrofit(): RetrofitApiClient =
        (if (currentCoroutineContext()[PassiveNetworkRequests.Key] != null) passiveRetrofitFlow else retrofitFlow)
            .filterNotNull().first()

    private fun <T> Response<T>.parsedBody(): RemoteApiResponse<T> =
        try {
            val body = body()
            if (body == null) {
                @Suppress("UNCHECKED_CAST")
                RemoteApiResponse.Success(Unit as T)
            } else {
                RemoteApiResponse.Success(body)
            }
        } catch (t: Throwable) {
            RemoteApiResponse.Error.Unknown(t.message ?: "Unknown error")
        }

    private fun <T> Response<T>.returnFromRetrofitResponse(): RemoteApiResponse<T> =
        commonError ?: parsedBody()

    private fun makeRetrofit(baseUrl: String, passive: Boolean = false): RetrofitApiClient {
        val okHttpBuilder = okHttpClientFactory.createBuilder(baseUrl)
        if (passive) okHttpBuilder.interceptors().add(0, Interceptor { chain ->
            chain.proceed(chain.request().newBuilder().header("X-Wake-Mode", "passive").build())
        })
        // Radio computation may take longer than OkHttp's default read timeout.
        // The player controller bounds the entire operation to 60 seconds.
        okHttpBuilder.addInterceptor { chain ->
            val radioChain = if (chain.request().url.encodedPath.startsWith("/v1/content/radio/")) {
                chain.withReadTimeout(65, java.util.concurrent.TimeUnit.SECONDS)
            } else chain
            radioChain.proceed(chain.request())
        }
        interceptors.forEach { okHttpBuilder.addInterceptor(it) }
        return Retrofit.Builder()
            .client(okHttpBuilder.build())
            .baseUrl(baseUrl)
            .addConverterFactory(jsonConverter.asConverterFactory("application/json".toMediaType()))
            .build()
            .create(RetrofitApiClient::class.java)
    }

    override suspend fun login(
        userHandle: String,
        password: String,
        deviceInfo: DeviceInfo,
    ): RemoteApiResponse<LoginSuccessResponse> = catchingNetworkError {
        getRetrofit()
            .login(
                LoginRequest(
                    userHandle = userHandle,
                    password = password,
                    deviceUuid = deviceInfo.deviceUuid,
                    deviceType = deviceInfo.deviceType,
                    deviceName = deviceInfo.deviceName,
                    osInfo = deviceInfo.osInfo,
                )
            )
            .returnFromRetrofitResponse()
    }

    override suspend fun getServerStatus(): RemoteApiResponse<com.lelloman.pezzottify.android.domain.remoteapi.response.ServerStatus> =
        catchingNetworkError {
            getRetrofit()
                .getServerStatus()
                .returnFromRetrofitResponse()
        }

    override suspend fun logout(): RemoteApiResponse<Unit> = catchingNetworkError {
        getRetrofit()
            .logout(authToken = authToken)
            .returnFromRetrofitResponse()
    }

    override suspend fun getArtist(artistId: String): RemoteApiResponse<ArtistResponse> =
        catchingNetworkError {
            getRetrofit()
                .getArtist(authToken = authToken, artistId = artistId)
                .returnFromRetrofitResponse()
        }

    override suspend fun getArtistDiscography(
        artistId: String,
        offset: Int?,
        limit: Int?,
        appearsOn: Boolean
    ): RemoteApiResponse<ArtistDiscographyResponse> =
        catchingNetworkError {
            getRetrofit()
                .getArtistDiscography(
                    authToken = authToken,
                    artistId = artistId,
                    offset = offset,
                    limit = limit,
                    appearsOn = if (appearsOn) true else null
                )
                .returnFromRetrofitResponse()
        }

    override suspend fun getAlbum(albumId: String): RemoteApiResponse<AlbumResponse> =
        catchingNetworkError {
            getRetrofit()
                .getAlbum(authToken = authToken, albumId = albumId)
                .returnFromRetrofitResponse()
        }

    override suspend fun searchWorks(query: String, limit: Int): RemoteApiResponse<List<com.lelloman.pezzottify.android.domain.statics.Work>> =
        catchingNetworkError { getRetrofit().searchWorks(authToken, query, limit).returnFromRetrofitResponse() }

    override suspend fun getWork(id: String, limit: Int, offset: Int, scope: String): RemoteApiResponse<com.lelloman.pezzottify.android.domain.statics.WorkPage> =
        catchingNetworkError { getRetrofit().getWork(authToken, id, limit, offset, scope).returnFromRetrofitResponse() }

    override suspend fun getTrack(trackId: String): RemoteApiResponse<TrackResponse> =
        catchingNetworkError {
            getRetrofit()
                .getTrack(authToken = authToken, trackId = trackId)
                .returnFromRetrofitResponse()
        }

    override suspend fun getImage(imageId: String): RemoteApiResponse<ImageResponse> =
        catchingNetworkError {
            val retrofitResponse = getRetrofit().getImage(authToken = authToken, imageId = imageId)
            retrofitResponse.commonError?.let { return@catchingNetworkError it }
            val imageBytes = retrofitResponse.body()?.bytes()
                ?: return@catchingNetworkError RemoteApiResponse.Error.Unknown("No body")

            val mimeType = retrofitResponse.headers()["Content-Type"] ?: "image/*"

            return@catchingNetworkError RemoteApiResponse.Success(
                ImageResponse(
                    mimeType = mimeType,
                    content = imageBytes,
                )
            )
        }

    override suspend fun getBatchContent(
        request: DomainBatchContentRequest
    ): RemoteApiResponse<DomainBatchContentResponse> = catchingNetworkError {
        // Map domain request to serializable request
        val retrofitRequest = BatchContentRequest(
            artists = request.artists.map { BatchItemRequest(it.id, it.resolved) },
            albums = request.albums.map { BatchItemRequest(it.id, it.resolved) },
            tracks = request.tracks.map { BatchItemRequest(it.id, it.resolved) },
        )

        val response = getRetrofit().postBatchContent(authToken = authToken, request = retrofitRequest)
        response.commonError?.let { return@catchingNetworkError it }

        val body = response.body()
            ?: return@catchingNetworkError RemoteApiResponse.Error.Unknown("No body")

        // Map serializable response to domain response
        val domainResponse = DomainBatchContentResponse(
            artists = body.artists.mapValues { (_, result) ->
                when (result) {
                    is BatchArtistResult.Ok -> DomainBatchItemResult.Ok(result.ok)
                    is BatchArtistResult.Error -> DomainBatchItemResult.Error(result.error)
                }
            },
            albums = body.albums.mapValues { (_, result) ->
                when (result) {
                    is BatchAlbumResult.Ok -> DomainBatchItemResult.Ok(result.ok)
                    is BatchAlbumResult.Error -> DomainBatchItemResult.Error(result.error)
                }
            },
            tracks = body.tracks.mapValues { (_, result) ->
                when (result) {
                    is BatchTrackResult.Ok -> DomainBatchItemResult.Ok(result.ok)
                    is BatchTrackResult.Error -> DomainBatchItemResult.Error(result.error)
                }
            },
        )

        RemoteApiResponse.Success(domainResponse)
    }

    override suspend fun getPopularContent(
        albumsLimit: Int,
        artistsLimit: Int,
    ): RemoteApiResponse<PopularContentResponse> = catchingNetworkError {
        getRetrofit()
            .getPopularContent(
                authToken = authToken,
                albumsLimit = albumsLimit,
                artistsLimit = artistsLimit,
            )
            .returnFromRetrofitResponse()
    }

    override suspend fun getFeaturedAlbums(limit: Int): RemoteApiResponse<FeaturedAlbumsResponse> =
        catchingNetworkError {
            getRetrofit()
                .getFeaturedAlbums(authToken = authToken, limit = limit)
                .returnFromRetrofitResponse()
        }

    override suspend fun getCatalogStats(): RemoteApiResponse<CatalogStatsResponse> =
        catchingNetworkError {
            getRetrofit()
                .getCatalogStats(authToken = authToken)
                .returnFromRetrofitResponse()
        }

    override suspend fun getWhatsNew(limit: Int): RemoteApiResponse<WhatsNewResponse> =
        catchingNetworkError {
            getRetrofit()
                .getWhatsNew(authToken = authToken, limit = limit)
                .returnFromRetrofitResponse()
        }

    override suspend fun getGenres(): RemoteApiResponse<List<com.lelloman.pezzottify.android.domain.remoteapi.response.GenreResponse>> =
        catchingNetworkError {
            getRetrofit()
                .getGenres(authToken = authToken)
                .returnFromRetrofitResponse()
        }

    override suspend fun getGenreTracks(
        genreName: String,
        limit: Int,
        offset: Int,
    ): RemoteApiResponse<com.lelloman.pezzottify.android.domain.remoteapi.response.GenreTracksResponse> =
        catchingNetworkError {
            getRetrofit()
                .getGenreTracks(
                    authToken = authToken,
                    genreName = genreName,
                    limit = limit,
                    offset = offset,
                )
                .returnFromRetrofitResponse()
        }

    override suspend fun search(
        query: String,
        filters: List<RemoteApiClient.SearchFilter>?,
        excludeUnavailable: Boolean
    ): RemoteApiResponse<SearchResponse> = catchingNetworkError {
        getRetrofit()
            .search(
                authToken,
                SearchRequest(
                    query = query,
                    filters = filters?.map { it.name.lowercase() },
                    excludeUnavailable = excludeUnavailable
                )
            )
            .returnFromRetrofitResponse()
    }

    override suspend fun findInLibrary(
        request: com.lelloman.pezzottify.android.domain.remoteapi.response.LibraryFindRequest,
    ): RemoteApiResponse<com.lelloman.pezzottify.android.domain.remoteapi.response.LibraryFindResponse> = catchingNetworkError {
        val response = getRetrofit().findInLibrary(authToken, request)
        if (response.code() == 400) {
            // The server says what it couldn't do: no such artist, nothing to search for.
            val explanation = runCatching {
                val body = response.errorBody()?.string().orEmpty()
                jsonConverter.parseToJsonElement(body).jsonObject["message"]?.jsonPrimitive?.content
            }.getOrNull()
            RemoteApiResponse.Error.Unknown(explanation ?: response.message(), 400)
        } else {
            response.returnFromRetrofitResponse()
        }
    }

    override suspend fun searchResolved(
        query: String,
        filters: List<RemoteApiClient.SearchFilter>?,
        excludeUnavailable: Boolean
    ): RemoteApiResponse<List<com.lelloman.pezzottify.android.domain.remoteapi.response.ResolvedSearchResult>> = catchingNetworkError {
        getRetrofit()
            .searchResolved(
                authToken,
                SearchRequest(
                    query = query,
                    filters = filters?.map { it.name.lowercase() },
                    excludeUnavailable = excludeUnavailable,
                    resolve = true,
                )
            )
            .returnFromRetrofitResponse()
    }

    override suspend fun getLikedContent(contentType: String): RemoteApiResponse<List<String>> =
        catchingNetworkError {
            getRetrofit()
                .getLikedContent(authToken = authToken, contentType = contentType)
                .returnFromRetrofitResponse()
        }

    override suspend fun likeContent(contentType: String, contentId: String): RemoteApiResponse<Unit> =
        catchingNetworkError {
            getRetrofit()
                .likeContent(authToken = authToken, contentType = contentType, contentId = contentId)
                .returnFromRetrofitResponse()
        }

    override suspend fun unlikeContent(contentType: String, contentId: String): RemoteApiResponse<Unit> =
        catchingNetworkError {
            getRetrofit()
                .unlikeContent(authToken = authToken, contentType = contentType, contentId = contentId)
                .returnFromRetrofitResponse()
        }

    override suspend fun recordListeningEvent(
        data: ListeningEventSyncData
    ): RemoteApiResponse<ListeningEventRecordedResponse> = catchingNetworkError {
        val request = ListeningEventRequest(
            trackId = data.trackId,
            sessionId = data.sessionId,
            startedAt = data.startedAt,
            endedAt = data.endedAt,
            durationSeconds = data.durationSeconds,
            trackDurationSeconds = data.trackDurationSeconds,
            seekCount = data.seekCount,
            pauseCount = data.pauseCount,
            playbackContext = data.playbackContext,
            clientType = "android",
        )
        val response = getRetrofit().recordListeningEvent(authToken = authToken, request = request)
        if (response.code() == 400) {
            return@catchingNetworkError RemoteApiResponse.Error.Unknown("Listening event rejected", httpStatus = 400)
        }
        response.commonError?.let { return@catchingNetworkError it }
        val body = response.body()
            ?: return@catchingNetworkError RemoteApiResponse.Error.Unknown("No body")
        RemoteApiResponse.Success(
            ListeningEventRecordedResponse(id = body.id, created = body.created)
        )
    }

    override suspend fun recordImpression(itemType: String, itemId: String): RemoteApiResponse<Unit> =
        catchingNetworkError {
            getRetrofit()
                .recordImpression(
                    authToken = authToken,
                    request = ImpressionRequest(itemType = itemType, itemId = itemId)
                )
                .returnFromRetrofitResponse()
        }

    override suspend fun getListeningEvents(
        startDate: Int?,
        endDate: Int?,
        limit: Int?,
        offset: Int?,
    ): RemoteApiResponse<List<ListeningEventItem>> = catchingNetworkError {
        getRetrofit()
            .getListeningEvents(
                authToken = authToken,
                startDate = startDate,
                endDate = endDate,
                limit = limit,
                offset = offset,
            )
            .returnFromRetrofitResponse()
    }

    override suspend fun getSyncState(): RemoteApiResponse<SyncStateResponse> =
        catchingNetworkError {
            getRetrofit()
                .getSyncState(authToken = authToken)
                .returnFromRetrofitResponse()
        }

    override suspend fun getSyncEvents(since: Long): RemoteApiResponse<SyncEventsResponse> =
        catchingNetworkError {
            val response = getRetrofit().getSyncEvents(authToken = authToken, since = since)
            // Handle 410 Gone (events pruned)
            if (response.code() == 410) {
                return@catchingNetworkError RemoteApiResponse.Error.EventsPruned
            }
            response.returnFromRetrofitResponse()
        }

    override suspend fun getCatalogSync(since: Long): RemoteApiResponse<CatalogSyncResponse> =
        catchingNetworkError {
            getRetrofit()
                .getCatalogSync(authToken = authToken, since = since)
                .returnFromRetrofitResponse()
        }

    // UnifiedPush: 503 means push is disabled on the server; keep the status so callers
    // can tell it apart from transient failures.
    private fun <T> Response<T>.pushResponse(): RemoteApiResponse<T> =
        if (code() == 503) {
            RemoteApiResponse.Error.Unknown("Push disabled on server", httpStatus = 503)
        } else {
            returnFromRetrofitResponse()
        }

    override suspend fun getPushVapidKey(): RemoteApiResponse<String> = catchingNetworkError {
        when (val response = getRetrofit().getPushVapidKey(authToken).pushResponse()) {
            is RemoteApiResponse.Success -> RemoteApiResponse.Success(response.data.publicKey)
            is RemoteApiResponse.Error -> response
        }
    }

    override suspend fun putPushRegistration(
        endpoint: String,
        p256dh: String,
        auth: String,
        deviceId: String?,
    ): RemoteApiResponse<Unit> = catchingNetworkError {
        getRetrofit()
            .putPushRegistration(
                authToken,
                com.lelloman.pezzottify.android.remoteapi.internal.requests.PushRegistrationRequest(
                    endpoint = endpoint,
                    p256dh = p256dh,
                    auth = auth,
                    deviceId = deviceId,
                ),
            )
            .pushResponse()
    }

    override suspend fun deletePushRegistration(endpoint: String): RemoteApiResponse<Unit> =
        catchingNetworkError {
            getRetrofit()
                .deletePushRegistration(
                    authToken,
                    com.lelloman.pezzottify.android.remoteapi.internal.requests.PushRegistrationDeleteRequest(
                        endpoint
                    ),
                )
                .pushResponse()
        }

    override suspend fun updateUserSettings(settings: List<UserSetting>): RemoteApiResponse<Unit> =
        catchingNetworkError {
            getRetrofit()
                .updateUserSettings(
                    authToken = authToken,
                    request = UpdateUserSettingsRequest(settings = settings)
                )
                .returnFromRetrofitResponse()
        }

    override suspend fun getTrackLyrics(id: String): RemoteApiResponse<com.lelloman.pezzottify.android.domain.remoteapi.TrackLyrics?> =
        catchingNetworkError {
            val response = getRetrofit().getTrackLyrics(authToken, id)
            response.commonError?.let { return@catchingNetworkError it }
            // Retrofit erases nullable response types. Read JSON explicitly so a
            // valid null (no downloaded lyrics) is not a deserialization error.
            val body = response.body()
            RemoteApiResponse.Success(
                if (body == null || body is kotlinx.serialization.json.JsonNull) null
                else jsonConverter.decodeFromString<com.lelloman.pezzottify.android.domain.remoteapi.TrackLyrics>(body.toString())
            )
        }

    override suspend fun downloadLyrics(entityType: String, id: String): RemoteApiResponse<com.lelloman.pezzottify.android.domain.remoteapi.LyricsDownloadResponse> =
        catchingNetworkError {
            getRetrofit().downloadLyrics(authToken, entityType, id).returnFromRetrofitResponse()
        }

    override suspend fun getContinuationRecommendations(
        request: com.lelloman.pezzottify.android.domain.remoteapi.ContinuationRequest,
    ): RemoteApiResponse<com.lelloman.pezzottify.android.domain.remoteapi.ContinuationResult> =
        catchingNetworkError {
            fun com.lelloman.pezzottify.android.domain.remoteapi.ContinuationReference.toWire() =
                com.lelloman.pezzottify.android.remoteapi.internal.requests.ContinuationReferenceRequest(entityType, entityId, weight)
            val wireRequest = ContinuationRecommendationsRequest(
                contextTrackIds = request.contextTrackIds,
                excludeTrackIds = request.excludeTrackIds,
                count = request.count,
                sourceTrackIds = request.sourceTrackIds,
                sourceReferences = request.sourceReferences.map { it.toWire() },
                recentTrackIds = request.recentTrackIds,
                recencyWeight = request.recencyWeight,
                destination = request.destination?.map { it.toWire() },
                progress = request.progress,
                criteria = request.criteria?.map {
                    com.lelloman.pezzottify.android.remoteapi.internal.requests.ContinuationCriterionRequest(it.namespace, it.weight)
                },
                diversity = request.diversity,
                randomness = request.randomness,
                mode = request.mode,
                away = request.away.map { it.toWire() },
            )
            when (val response = getRetrofit()
                .getContinuationRecommendations(authToken = authToken, request = wireRequest)
                .returnFromRetrofitResponse()) {
                is RemoteApiResponse.Success -> RemoteApiResponse.Success(
                    com.lelloman.pezzottify.android.domain.remoteapi.ContinuationResult(
                        trackIds = response.data.trackIds,
                        diagnostics = com.lelloman.pezzottify.android.domain.player.GravityDiagnostics(
                            recencyWeight = response.data.recencyWeight,
                            progress = response.data.progress,
                            namespaces = response.data.namespaces.map {
                                com.lelloman.pezzottify.android.domain.player.GravityNamespaceDiagnostics(
                                    namespace = it.namespace,
                                    weight = it.weight,
                                    sourceToDestination = it.sourceToDestination,
                                    queryToSource = it.queryToSource,
                                    queryToDestination = it.queryToDestination,
                                    destinationComponents = it.destinationComponents.map { component ->
                                        com.lelloman.pezzottify.android.domain.player.GravityComponentDiagnostics(
                                            entityType = component.entityType,
                                            entityId = component.entityId,
                                            similarity = component.similarity,
                                        )
                                    },
                                )
                            },
                            at = System.currentTimeMillis(),
                        ),
                    )
                )
                is RemoteApiResponse.Error -> response
            }
        }

    override suspend fun getArtistGreatestHits(artistId: String): RemoteApiResponse<List<String>> = catchingNetworkError {
        when (val response = getRetrofit().getArtistGreatestHits(authToken, artistId).returnFromRetrofitResponse()) {
            is RemoteApiResponse.Success -> RemoteApiResponse.Success(response.data.trackIds)
            is RemoteApiResponse.Error -> response
        }
    }

    override suspend fun continueRadio(
        context: com.lelloman.pezzottify.android.domain.player.PlaybackPlaylistContext.Radio,
        recentTrackIds: List<String>, excludeTrackIds: List<String>,
    ): RemoteApiResponse<List<String>> = catchingNetworkError {
        val request = com.lelloman.pezzottify.android.remoteapi.internal.requests.RadioContinuationRequest(
            source = context.source,
            seed = com.lelloman.pezzottify.android.remoteapi.internal.requests.RadioContinuationSeed(context.seedEntityType, context.seedEntityId),
            settings = context.settings, contextTrackIds = recentTrackIds.takeLast(10), excludeTrackIds = excludeTrackIds,
        )
        when (val response = getRetrofit().continueRadio(authToken, request).returnFromRetrofitResponse()) {
            is RemoteApiResponse.Success -> RemoteApiResponse.Success(response.data.trackIds)
            is RemoteApiResponse.Error -> response
        }
    }

    override suspend fun getRadioTrackIds(
        entityType: String,
        entityId: String,
        count: Int,
    ): RemoteApiResponse<List<String>> =
        catchingNetworkError {
            when (val response = getRetrofit()
                .getRadioTrackIds(
                    authToken = authToken,
                    entityType = entityType,
                    entityId = entityId,
                    count = count,
                )
                .returnFromRetrofitResponse()) {
                is RemoteApiResponse.Success -> RemoteApiResponse.Success(response.data.trackIds)
                is RemoteApiResponse.Error -> response
            }
        }

    override suspend fun getRadioOptions(): RemoteApiResponse<com.lelloman.pezzottify.android.domain.remoteapi.response.RadioOptions> =
        catchingNetworkError {
            getRetrofit()
                .getRadioOptions(authToken = authToken)
                .returnFromRetrofitResponse()
        }

    override suspend fun getConcepts(
        query: String?,
        family: String?,
        limit: Int,
    ): RemoteApiResponse<com.lelloman.pezzottify.android.domain.remoteapi.response.ConceptsResponse> =
        catchingNetworkError {
            getRetrofit()
                .getConcepts(
                    authToken = authToken,
                    query = query?.trim()?.ifEmpty { null },
                    family = family,
                    limit = limit.coerceIn(1, 500),
                )
                .returnFromRetrofitResponse()
        }

    override suspend fun getDevices(): RemoteApiResponse<DevicesResponse> =
        catchingNetworkError {
            getRetrofit()
                .getDevices(authToken = authToken)
                .returnFromRetrofitResponse()
        }

    override suspend fun updateDeviceSharePolicy(
        deviceId: Int,
        policy: DeviceSharePolicyRequest
    ): RemoteApiResponse<DeviceSharePolicy> = catchingNetworkError {
        getRetrofit()
            .updateDeviceSharePolicy(
                authToken = authToken,
                deviceId = deviceId,
                request = policy
            )
            .returnFromRetrofitResponse()
    }

    // Download manager endpoints

    override suspend fun getDownloadLimits(): RemoteApiResponse<DownloadLimitsResponse> =
        catchingNetworkError {
            getRetrofit()
                .getDownloadLimits(authToken = authToken)
                .returnFromRetrofitResponse()
        }

    override suspend fun requestAlbumDownload(
        albumId: String,
        albumName: String,
        artistName: String
    ): RemoteApiResponse<RequestAlbumResponse> = catchingNetworkError {
        getRetrofit()
            .requestAlbumDownload(
                authToken = authToken,
                request = RequestAlbumDownloadBody(
                    albumId = albumId,
                    albumName = albumName,
                    artistName = artistName
                )
            )
            .returnFromRetrofitResponse()
    }

    override suspend fun getMyDownloadRequests(
        limit: Int?,
        offset: Int?
    ): RemoteApiResponse<MyDownloadRequestsResponse> = catchingNetworkError {
        getRetrofit()
            .getMyDownloadRequests(
                authToken = authToken,
                limit = limit,
                offset = offset
            )
            .returnFromRetrofitResponse()
    }

    // Skeleton sync endpoints

    override suspend fun getSkeletonVersion(): RemoteApiResponse<SkeletonVersionResponse> =
        catchingNetworkError {
            getRetrofit()
                .getSkeletonVersion(authToken = authToken)
                .returnFromRetrofitResponse()
        }

    override suspend fun getFullSkeleton(): RemoteApiResponse<FullSkeletonResponse> =
        catchingNetworkError {
            getRetrofit()
                .getFullSkeleton(authToken = authToken)
                .returnFromRetrofitResponse()
        }

    override suspend fun getSkeletonDelta(sinceVersion: Long): RemoteApiResponse<SkeletonDeltaResponse> =
        catchingNetworkError {
            val response = getRetrofit().getSkeletonDelta(authToken = authToken, sinceVersion = sinceVersion)
            // Handle 404 (version too old/pruned)
            if (response.code() == 404) {
                return@catchingNetworkError RemoteApiResponse.Error.NotFound
            }
            response.returnFromRetrofitResponse()
        }

    override suspend fun markNotificationRead(notificationId: String): RemoteApiResponse<Unit> =
        catchingNetworkError {
            getRetrofit()
                .markNotificationRead(authToken = authToken, notificationId = notificationId)
                .returnFromRetrofitResponse()
        }

    // Playlist endpoints

    override suspend fun createPlaylist(
        name: String,
        trackIds: List<String>,
    ): RemoteApiResponse<String> = catchingNetworkError {
        val response = getRetrofit().createPlaylist(
            authToken = authToken,
            request = CreatePlaylistRequest(name = name, trackIds = trackIds)
        )
        response.commonError?.let { return@catchingNetworkError it }
        val body = response.body()
            ?: return@catchingNetworkError RemoteApiResponse.Error.Unknown("No body")
        RemoteApiResponse.Success(body.id)
    }

    override suspend fun updatePlaylist(
        playlistId: String,
        name: String?,
        trackIds: List<String>?,
    ): RemoteApiResponse<Unit> = catchingNetworkError {
        getRetrofit()
            .updatePlaylist(
                authToken = authToken,
                playlistId = playlistId,
                request = UpdatePlaylistRequest(name = name, trackIds = trackIds)
            )
            .returnFromRetrofitResponse()
    }

    override suspend fun deletePlaylist(playlistId: String): RemoteApiResponse<Unit> =
        catchingNetworkError {
            getRetrofit()
                .deletePlaylist(authToken = authToken, playlistId = playlistId)
                .returnFromRetrofitResponse()
        }

    override suspend fun addTracksToPlaylist(
        playlistId: String,
        trackIds: List<String>,
    ): RemoteApiResponse<Unit> = catchingNetworkError {
        getRetrofit()
            .addTracksToPlaylist(
                authToken = authToken,
                playlistId = playlistId,
                request = AddTracksToPlaylistRequest(tracksIds = trackIds)
            )
            .returnFromRetrofitResponse()
    }

    override suspend fun removeTracksFromPlaylist(
        playlistId: String,
        positions: List<Int>,
    ): RemoteApiResponse<Unit> = catchingNetworkError {
        getRetrofit()
            .removeTracksFromPlaylist(
                authToken = authToken,
                playlistId = playlistId,
                request = RemoveTracksFromPlaylistRequest(tracksPositions = positions)
            )
            .returnFromRetrofitResponse()
    }

    override suspend fun submitBugReport(
        title: String?,
        description: String,
        clientVersion: String?,
        deviceInfo: String?,
        logs: String?,
        attachments: List<String>?,
    ): RemoteApiResponse<SubmitBugReportResponse> = catchingNetworkError {
        getRetrofit()
            .submitBugReport(
                authToken = authToken,
                request = SubmitBugReportRequest(
                    title = title,
                    description = description,
                    clientType = "android",
                    clientVersion = clientVersion,
                    deviceInfo = deviceInfo,
                    logs = logs,
                    attachments = attachments,
                )
            )
            .returnFromRetrofitResponse()
    }

    // Streaming search (SSE)

    private fun reportApi(serverUrl:String):RetrofitApiClient = Retrofit.Builder()
        .baseUrl(serverUrl)
        .client(okHttpClientFactory.createBuilder(serverUrl).followRedirects(false).followSslRedirects(false)
            .retryOnConnectionFailure(false).callTimeout(45,java.util.concurrent.TimeUnit.SECONDS).build())
        // Deliberately exclude general HTTP/logging interceptors from diagnostic requests.
        .addConverterFactory(jsonConverter.asConverterFactory("application/json".toMediaType()))
        .build().create(RetrofitApiClient::class.java)

    override suspend fun submitFeedback(report:com.lelloman.pezzottify.android.domain.remoteapi.FeedbackReport,serverUrl:String,token:String):com.lelloman.pezzottify.android.domain.remoteapi.FeedbackResult {
        return try {
            val response=reportApi(serverUrl).submitFeedback(bearerAuthorization(token),report)
            if(response.isSuccessful) response.body()?.let {com.lelloman.pezzottify.android.domain.remoteapi.FeedbackResult.Sent(it.id)} ?: com.lelloman.pezzottify.android.domain.remoteapi.FeedbackResult.Failed(response.code())
            else com.lelloman.pezzottify.android.domain.remoteapi.FeedbackResult.Failed(response.code(),response.headers()["Retry-After"]?.toLongOrNull())
        } catch(e:kotlinx.coroutines.CancellationException) {throw e}
        catch(_:Exception) {com.lelloman.pezzottify.android.domain.remoteapi.FeedbackResult.Failed(null)}
    }
    override suspend fun listFeedback(serverUrl:String,token:String,before:Long?):RemoteApiResponse<com.lelloman.pezzottify.android.domain.remoteapi.FeedbackPage> = catchingNetworkError {
        reportApi(serverUrl).listFeedback(bearerAuthorization(token),before).returnFromRetrofitResponse()
    }

    override fun streamingSearch(query: String, excludeUnavailable: Boolean): Flow<SearchSection> = flow {
        val baseUrl = hostUrlProvider.hostUrl.first { isValidHttpUrl(it) }
        val encodedQuery = URLEncoder.encode(query, "UTF-8")
        var url = "$baseUrl/v1/content/search/stream?q=$encodedQuery"
        if (excludeUnavailable) {
            url += "&exclude_unavailable=true"
        }

        val request = Request.Builder()
            .url(url)
            .header("Authorization", authToken)
            .header("Accept", "text/event-stream")
            .get()
            .build()

        val client = okHttpClientFactory.createBuilder(baseUrl).build()
        val call = client.newCall(request)
        // execute() and readLine() block and ignore coroutine cancellation, so a collector
        // that stops listening (e.g. the user typed another letter) would keep the request
        // open and the server would keep searching. Cancel the HTTP call instead, which
        // unblocks the read with an IOException.
        coroutineScope {
            val cancelCallOnCancellation = launch {
                try {
                    awaitCancellation()
                } finally {
                    call.cancel()
                }
            }
            try {
                readStreamingSearch(call, this@flow)
            } catch (e: java.io.IOException) {
                // The read fails with "Socket closed" when the call was cancelled above:
                // surface that as the cancellation it is, not as a search failure.
                ensureActive()
                throw e
            } finally {
                cancelCallOnCancellation.cancel()
            }
        }
    }.flowOn(Dispatchers.IO)

    private suspend fun readStreamingSearch(
        call: okhttp3.Call,
        collector: kotlinx.coroutines.flow.FlowCollector<SearchSection>,
    ) {
        val response = call.execute()

        if (!response.isSuccessful) {
            response.close()
            throw Exception("SSE request failed: ${response.code}")
        }

        val body = response.body ?: throw Exception("No response body")
        val reader = BufferedReader(InputStreamReader(body.byteStream()))

        try {
            var line: String?
            while (reader.readLine().also { line = it } != null) {
                val currentLine = line ?: continue

                // SSE format: "data: {json}\n\n"
                if (currentLine.startsWith("data: ")) {
                    val jsonData = currentLine.removePrefix("data: ").trim()
                    if (jsonData.isNotEmpty()) {
                        try {
                            val section = jsonConverter.decodeFromString<SearchSection>(jsonData)
                            collector.emit(section)

                            // Stop reading when done
                            if (section is SearchSection.Done) {
                                break
                            }
                        } catch (e: Exception) {
                            logger?.warn("SSE parsing error for data: $jsonData", e)
                        }
                    }
                }
                // Ignore other lines (empty lines, comments, etc.)
            }
        } finally {
            reader.close()
            body.close()
        }
    }

    private suspend fun <T> catchingNetworkError(block: suspend () -> RemoteApiResponse<T>): RemoteApiResponse<T> =
        try {
            block()
        } catch (t: Throwable) {
            if (t is kotlinx.coroutines.CancellationException) throw t
            // Distinguish between actual network errors and other errors (like JSON parsing)
            when (t) {
                is java.net.UnknownHostException,
                is java.net.ConnectException,
                is java.net.SocketTimeoutException,
                is java.net.SocketException,
                is javax.net.ssl.SSLException -> RemoteApiResponse.Error.Network
                else -> RemoteApiResponse.Error.Unknown(t.message ?: t.javaClass.simpleName)
            }
        }
}
