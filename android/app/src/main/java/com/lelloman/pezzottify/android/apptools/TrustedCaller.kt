package com.lelloman.pezzottify.android.apptools

import android.content.Context
import android.content.pm.PackageManager
import android.content.pm.Signature
import android.os.Build
import java.security.MessageDigest

/**
 * The apps that may use [AppToolsService], named by deployment configuration as
 * `package=<SHA-256 of its signing certificate>` pairs, separated by commas.
 * Without any, or before Android 9, nobody may.
 */
class TrustedCaller(
    private val context: Context,
    clients: String,
) {
    private val certificates: Map<String, String> = clients.split(',')
        .map { it.trim().split('=') }
        .filter { it.size == 2 && it[1].matches(Regex("[a-fA-F0-9]{64}")) }
        .associate { (packageName, certificate) -> packageName to certificate }

    fun isTrusted(uid: Int): Boolean = runCatching {
        if (certificates.isEmpty() || Build.VERSION.SDK_INT < 28) return false
        val packages = context.packageManager
        // Packages sharing a UID are one app to Android: none may ride along.
        val packageName = packages.getPackagesForUid(uid)?.singleOrNull() ?: return false
        val certificate = certificates[packageName] ?: return false
        val signing = packages.getPackageInfo(packageName, PackageManager.GET_SIGNING_CERTIFICATES).signingInfo ?: return false
        val signers = signing.apkContentsSigners.orEmpty()
        if (signing.hasMultipleSigners()) signers.all { matches(it, certificate) } else signers.singleOrNull()?.let { matches(it, certificate) } == true
    }.getOrDefault(false)

    private fun matches(signature: Signature, certificate: String): Boolean =
        MessageDigest.getInstance("SHA-256").digest(signature.toByteArray())
            .joinToString("") { "%02x".format(it) }.equals(certificate, ignoreCase = true)
}
