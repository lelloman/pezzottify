package com.lelloman.pezzottify.android.remoteapi.internal

import com.google.common.truth.Truth.assertThat
import com.lelloman.pezzottify.android.domain.remoteapi.RemoteApiClient
import com.lelloman.pezzottify.android.domain.remoteapi.RemoteApiCredentialsProvider
import com.lelloman.pezzottify.android.domain.remoteapi.response.RemoteApiResponse
import com.lelloman.pezzottify.android.domain.remoteapi.response.ResolvedSearchResult
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.MutableStateFlow
import okhttp3.*
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.ResponseBody.Companion.toResponseBody
import okio.Buffer
import org.junit.Test

class SearchResolvedApiTest {
    @Test fun `resolved search asks for names and reads each kind of result`() = runBlocking {
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
        var sent = ""
        // As the server's serde writes it: tagged by "type", artists as [id, name] pairs.
        val body = """[
            {"type":"Album","id":"6PzY","name":"Rasputin","artists_ids_names":[["b","Boney M."]],"image_id":"6PzY","year":1978,"availability":"complete"},
            {"type":"Track","id":"t1","name":"Rasputin","duration":266,"artists_ids_names":[["b","Boney M."]],"image_id":null,"album_id":"6PzY","availability":"available"},
            {"type":"Artist","id":"b","name":"Boney M.","image_id":"b","available":true}
        ]"""
        val factory = object : OkHttpClientFactory() {
            override fun createBuilder(baseUrl: String) = OkHttpClient.Builder().addInterceptor { chain ->
                assertThat(chain.request().url.encodedPath).isEqualTo("/v1/content/search")
                sent = Buffer().also { chain.request().body!!.writeTo(it) }.readUtf8()
                Response.Builder().request(chain.request()).protocol(Protocol.HTTP_1_1)
                    .code(200).message("").body(body.toResponseBody("application/json".toMediaType())).build()
            }
        }
        val api = RemoteApiClientImpl(
            object : RemoteApiClient.HostUrlProvider { override val hostUrl = MutableStateFlow("https://example.test/") },
            factory, object : RemoteApiCredentialsProvider { override val authToken = "token" }, scope)
        try {
            val results = api.searchResolved("Rasputin", listOf(RemoteApiClient.SearchFilter.Album), excludeUnavailable = true)

            assertThat(sent).contains("\"resolve\":true")
            assertThat(sent).contains("\"exclude_unavailable\":true")
            assertThat(sent).contains("\"filters\":[\"album\"]")
            assertThat((results as RemoteApiResponse.Success).data).containsExactly(
                ResolvedSearchResult.Album("6PzY", "Rasputin", listOf(listOf("b", "Boney M.")), "6PzY", 1978, "complete"),
                ResolvedSearchResult.Track("t1", "Rasputin", 266, listOf(listOf("b", "Boney M.")), null, "6PzY", "available"),
                ResolvedSearchResult.Artist("b", "Boney M.", "b"),
            ).inOrder()
        } finally { scope.cancel() }
    }
}
