package com.lelloman.pezzottify.android.remoteapi.internal

import com.google.common.truth.Truth.assertThat
import com.lelloman.pezzottify.android.domain.remoteapi.RemoteApiClient
import com.lelloman.pezzottify.android.domain.remoteapi.RemoteApiCredentialsProvider
import com.lelloman.pezzottify.android.domain.remoteapi.response.LibraryFindRequest
import com.lelloman.pezzottify.android.domain.remoteapi.response.RemoteApiResponse
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.MutableStateFlow
import okhttp3.*
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.ResponseBody.Companion.toResponseBody
import okio.Buffer
import org.junit.Test

class LibraryFindApiTest {
    private fun api(code: Int, body: String, sent: (String) -> Unit): Pair<RemoteApiClientImpl, CoroutineScope> {
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
        val factory = object : OkHttpClientFactory() {
            override fun createBuilder(baseUrl: String) = OkHttpClient.Builder().addInterceptor { chain ->
                assertThat(chain.request().url.encodedPath).isEqualTo("/v1/content/library/find")
                sent(Buffer().also { chain.request().body!!.writeTo(it) }.readUtf8())
                Response.Builder().request(chain.request()).protocol(Protocol.HTTP_1_1)
                    .code(code).message("status").body(body.toResponseBody("application/json".toMediaType())).build()
            }
        }
        return RemoteApiClientImpl(
            object : RemoteApiClient.HostUrlProvider { override val hostUrl = MutableStateFlow("https://example.test/") },
            factory, object : RemoteApiCredentialsProvider { override val authToken = "token" }, scope,
        ) to scope
    }

    @Test fun `sends the fields in the server's names and reads tracks`() = runBlocking {
        var sent = ""
        val (api, scope) = api(200, """{
            "matched_artists":{"performer":[{"id":"h","name":"Vladimir Horowitz"}]},
            "total":1,"offset":0,"has_more":false,
            "tracks":[{"id":"t","name":"Etude","disc_number":1,"track_number":5,"duration_ms":150000,"popularity":3,
                "album":{"id":"a","name":"Horowitz Plays Scriabin","year":1951},
                "artists":[{"id":"h","name":"Vladimir Horowitz","role":"main"}]}]
        }""") { sent = it }
        try {
            val found = api.findInLibrary(LibraryFindRequest(performer = listOf("Horowitz"), yearFrom = 1950, groupBy = "tracks"))

            assertThat(sent).contains("\"performer\":[\"Horowitz\"]")
            assertThat(sent).contains("\"year_from\":1950")
            assertThat(sent).contains("\"group_by\":\"tracks\"")
            val data = (found as RemoteApiResponse.Success).data
            assertThat(data.matchedArtists["performer"]!!.single().name).isEqualTo("Vladimir Horowitz")
            assertThat(data.tracks!!.single().album.year).isEqualTo(1951)
        } finally { scope.cancel() }
    }

    @Test fun `a refusal carries the server's explanation`() = runBlocking {
        val (api, scope) = api(400, """{"code":"library_find_refused","message":"No artist in the library matches composer \"X\".","request_id":"r"}""") {}
        try {
            val found = api.findInLibrary(LibraryFindRequest(composer = listOf("X")))

            assertThat(found).isEqualTo(RemoteApiResponse.Error.Unknown("No artist in the library matches composer \"X\".", 400))
        } finally { scope.cancel() }
    }
}
