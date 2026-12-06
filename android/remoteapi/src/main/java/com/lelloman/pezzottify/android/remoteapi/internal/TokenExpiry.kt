package com.lelloman.pezzottify.android.remoteapi.internal

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.longOrNull
import okio.ByteString.Companion.decodeBase64

/**
 * The `exp` claim of a JWT, in epoch seconds, or null when the token is not a JWT or has none.
 * Read without verifying the signature: only used to decide whether to refresh early.
 */
internal fun jwtExpiresAtEpochSeconds(token: String): Long? = runCatching {
    val parts = token.split(".")
    if (parts.size != 3) return null
    // Okio accepts both the standard and the URL-safe alphabet, with or without padding.
    val payload = parts[1].decodeBase64()?.utf8() ?: return null
    Json.parseToJsonElement(payload).jsonObject["exp"]?.jsonPrimitive?.longOrNull
}.getOrNull()

/**
 * Whether [token] is still valid for at least [marginSeconds]. Unknown expiry counts as not
 * valid, so callers refresh as before.
 */
internal fun isTokenFreshFor(token: String, marginSeconds: Long, nowEpochSeconds: Long): Boolean {
    val expiresAt = jwtExpiresAtEpochSeconds(token) ?: return false
    return expiresAt - nowEpochSeconds >= marginSeconds
}
