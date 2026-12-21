package com.lelloman.pezzottify.android.updates

/**
 * When a downloaded update may restart the app without anyone noticing: nothing on screen,
 * no music for a while, and no call from the assistant app in progress or recent. Times are
 * [android.os.SystemClock.elapsedRealtime] milliseconds.
 */
class IdleRestartRule(private val quietMillis: Long = QUIET_MILLIS) {

    fun mayRestart(
        now: Long,
        screensVisible: Int,
        playing: Boolean,
        lastPlayedAt: Long,
        toolCallsInFlight: Int,
        lastToolCallAt: Long,
    ): Boolean = screensVisible == 0 &&
        !playing &&
        quietSince(now, lastPlayedAt) &&
        toolCallsInFlight == 0 &&
        quietSince(now, lastToolCallAt)

    private fun quietSince(now: Long, at: Long) = at == Long.MIN_VALUE || now - at >= quietMillis

    companion object {
        const val QUIET_MILLIS = 5 * 60_000L
    }
}
