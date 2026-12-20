package com.lelloman.pezzottify.android.apptools

import android.content.Context
import com.google.common.truth.Truth.assertThat
import io.mockk.mockk
import org.junit.Test

class TrustedCallerTest {
    private val context = mockk<Context>()

    @Test
    fun `without a configured app nobody is trusted`() {
        assertThat(TrustedCaller(context, "", "").isTrusted(10_001)).isFalse()
        assertThat(TrustedCaller(context, "com.example.app", "not a certificate").isTrusted(10_001)).isFalse()
    }
}
