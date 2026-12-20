package com.lelloman.pezzottify.android.apptools

import android.content.Context
import android.content.pm.PackageManager
import android.content.pm.Signature
import android.os.Build
import java.security.MessageDigest

/**
 * The one app that may use [AppToolsService], named by deployment
 * configuration with the SHA-256 of its signing certificate. Without it, or
 * before Android 9, nobody may.
 */
class TrustedCaller(
    private val context: Context,
    private val packageName: String,
    private val certificate: String,
) {
    fun isTrusted(uid: Int): Boolean = runCatching {
        if (packageName.isEmpty() || Build.VERSION.SDK_INT < 28 || !certificate.matches(Regex("[a-fA-F0-9]{64}"))) return false
        val packages = context.packageManager
        // Packages sharing a UID are one app to Android: none may ride along.
        if (packages.getPackagesForUid(uid)?.toList() != listOf(packageName)) return false
        val signing = packages.getPackageInfo(packageName, PackageManager.GET_SIGNING_CERTIFICATES).signingInfo ?: return false
        val signers = signing.apkContentsSigners.orEmpty()
        if (signing.hasMultipleSigners()) signers.all(::matches) else signers.singleOrNull()?.let(::matches) == true
    }.getOrDefault(false)

    private fun matches(signature: Signature): Boolean =
        MessageDigest.getInstance("SHA-256").digest(signature.toByteArray())
            .joinToString("") { "%02x".format(it) }.equals(certificate, ignoreCase = true)
}
