package com.lelloman.pezzottify.android.apptools

import android.content.Context
import android.content.pm.PackageInfo
import android.content.pm.PackageManager
import android.content.pm.Signature
import android.content.pm.SigningInfo
import com.google.common.truth.Truth.assertThat
import io.mockk.every
import io.mockk.mockk
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.security.MessageDigest

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], application = android.app.Application::class)
class TrustedCallerTest {
    private val packages = mockk<PackageManager>()
    private val context = mockk<Context> { every { packageManager } returns packages }

    private fun install(uid: Int, vararg names: String, certificate: ByteArray) {
        every { packages.getPackagesForUid(uid) } returns names.toList().toTypedArray()
        val signing = mockk<SigningInfo> {
            every { hasMultipleSigners() } returns false
            every { apkContentsSigners } returns arrayOf(Signature(certificate))
        }
        names.forEach { name ->
            every { packages.getPackageInfo(name, any<Int>()) } returns PackageInfo().apply { signingInfo = signing }
        }
    }

    private fun sha256(bytes: ByteArray) = MessageDigest.getInstance("SHA-256").digest(bytes).joinToString("") { "%02x".format(it) }

    private val ugo = byteArrayOf(1, 2)
    private val tv = byteArrayOf(3, 4)
    private val caller = TrustedCaller(context, "com.example.ugo=${sha256(ugo)}, com.example.tv=${sha256(tv).uppercase()}")

    @Test
    fun `without a configured app nobody is trusted`() {
        install(1, "com.example.ugo", certificate = ugo)
        assertThat(TrustedCaller(context, "").isTrusted(1)).isFalse()
        assertThat(TrustedCaller(context, "com.example.ugo=not a certificate").isTrusted(1)).isFalse()
    }

    @Test
    fun `every configured app is trusted`() {
        install(1, "com.example.ugo", certificate = ugo)
        install(2, "com.example.tv", certificate = tv)
        assertThat(caller.isTrusted(1)).isTrue()
        assertThat(caller.isTrusted(2)).isTrue()
    }

    @Test
    fun `an app with another's certificate, an unknown one and a shared UID are not`() {
        install(1, "com.example.ugo", certificate = tv)
        assertThat(caller.isTrusted(1)).isFalse()
        install(2, "com.example.other", certificate = ugo)
        assertThat(caller.isTrusted(2)).isFalse()
        install(3, "com.example.ugo", "com.example.rider", certificate = ugo)
        assertThat(caller.isTrusted(3)).isFalse()
    }
}
