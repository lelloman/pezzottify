package com.lelloman.pezzottify.android.remoteapi.internal

import com.google.common.truth.Truth.assertThat
import okio.ByteString.Companion.encodeUtf8
import org.junit.Test

fun jwtExpiringAt(expEpochSeconds: Long): String {
    fun part(json: String) = json.encodeUtf8().base64Url().trimEnd('=')
    return part("""{"alg":"RS256"}""") + "." + part("""{"sub":"u","exp":$expEpochSeconds}""") + ".sig"
}

class TokenExpiryTest {

    @Test
    fun `reads the exp claim of a JWT`() {
        assertThat(jwtExpiresAtEpochSeconds(jwtExpiringAt(1_800_000_000))).isEqualTo(1_800_000_000)
    }

    @Test
    fun `non JWT tokens have no expiry`() {
        assertThat(jwtExpiresAtEpochSeconds("test-token")).isNull()
        assertThat(jwtExpiresAtEpochSeconds("a.!!!.c")).isNull()
    }

    @Test
    fun `a token is fresh only with the margin left`() {
        val token = jwtExpiringAt(1_000)
        assertThat(isTokenFreshFor(token, marginSeconds = 120, nowEpochSeconds = 800)).isTrue()
        assertThat(isTokenFreshFor(token, marginSeconds = 120, nowEpochSeconds = 900)).isFalse()
        assertThat(isTokenFreshFor("test-token", marginSeconds = 120, nowEpochSeconds = 0)).isFalse()
    }
}
