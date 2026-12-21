package com.lelloman.pezzottify.android.updates

import com.google.common.truth.Truth.assertThat
import org.junit.Test

class IdleRestartRuleTest {
    private val rule = IdleRestartRule(quietMillis = 1_000)
    private val never = Long.MIN_VALUE

    private fun may(
        screens: Int = 0,
        playing: Boolean = false,
        lastPlayed: Long = never,
        calls: Int = 0,
        lastCall: Long = never,
    ) = rule.mayRestart(now = 10_000, screens, playing, lastPlayed, calls, lastCall)

    @Test
    fun `restarts only when nothing is going on`() {
        assertThat(may()).isTrue()
        assertThat(may(lastPlayed = 9_000, lastCall = 8_000)).isTrue()
    }

    @Test
    fun `waits for screens, music and the assistant`() {
        assertThat(may(screens = 1)).isFalse()
        assertThat(may(playing = true)).isFalse()
        assertThat(may(lastPlayed = 9_500)).isFalse()
        assertThat(may(calls = 1)).isFalse()
        assertThat(may(lastCall = 9_500)).isFalse()
    }
}
