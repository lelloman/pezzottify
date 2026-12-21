package com.lelloman.pezzottify.android.apptools

import android.os.SystemClock
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicLong

/**
 * What the app that uses Pezzottify's tools is doing: calls in progress and when the last
 * one came. A restart waits until it has been quiet for a while.
 */
object AppToolsActivity {
    private val inFlight = AtomicInteger()
    private val lastCall = AtomicLong(Long.MIN_VALUE)

    fun started() {
        inFlight.incrementAndGet()
        lastCall.set(SystemClock.elapsedRealtime())
    }

    fun finished() {
        inFlight.decrementAndGet()
        lastCall.set(SystemClock.elapsedRealtime())
    }

    val callsInFlight: Int get() = inFlight.get()

    /** [SystemClock.elapsedRealtime] of the last call starting or ending, or [Long.MIN_VALUE]. */
    val lastCallAt: Long get() = lastCall.get()
}
