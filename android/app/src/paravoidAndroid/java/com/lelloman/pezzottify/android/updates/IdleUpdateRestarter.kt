package com.lelloman.pezzottify.android.updates

import android.app.Activity
import android.app.ActivityManager
import android.app.Application
import android.content.Context
import android.os.Bundle
import android.os.FileObserver
import android.os.Process
import android.os.SystemClock
import android.util.Log
import com.lelloman.paravoidandroid.runtime.ParavoidUpdates
import com.lelloman.pezzottify.android.apptools.AppToolsActivity
import com.lelloman.pezzottify.android.domain.app.AppInitializer
import com.lelloman.pezzottify.android.domain.player.PlatformPlayer
import dagger.Binds
import dagger.Module
import dagger.hilt.InstallIn
import dagger.hilt.android.qualifiers.ApplicationContext
import dagger.hilt.components.SingletonComponent
import dagger.multibindings.IntoSet
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withTimeoutOrNull
import java.io.File
import javax.inject.Inject
import javax.inject.Singleton
import kotlin.coroutines.resume

/**
 * Restarts the app into a downloaded update when nobody would notice.
 *
 * The shell starts an update only at a cold start, and offers a restart only while one of the
 * app's screens is showing. Pezzottify is often used from another app (Ugo, through the app
 * tools) and plays music in the background, so its process can live for days without a screen:
 * an update would wait all that time. Here, once an update is staged and the app has been idle
 * ([IdleRestartRule]) with no screen open, the app's processes stop. The next use (Ugo binds
 * the app tools again) starts the new version. Paused playback is restored after the restart.
 *
 * Each release is restarted into at most once, so an update that fails to start can't loop.
 */
@Singleton
class IdleUpdateRestarter @Inject constructor(
    @ApplicationContext private val context: Context,
    private val platformPlayer: PlatformPlayer,
    private val scope: CoroutineScope,
) : AppInitializer {

    private val rule = IdleRestartRule()
    private val preferences by lazy { context.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE) }
    private var screensVisible = 0
    private var lastPlayedAt = Long.MIN_VALUE

    /** Set when the shell may have staged something since the last look. */
    @Volatile
    private var mayBeStaged = false
    private var lastLookAt = Long.MIN_VALUE
    private var journal: FileObserver? = null

    override fun initialize() {
        // The shell keeps the update state in the main app process only.
        if (Application.getProcessName() != context.packageName) return
        (context.applicationContext as Application).registerActivityLifecycleCallbacks(ScreenCounter())
        watchSelection()
        // Everything here runs on the main thread, as the lifecycle callbacks do.
        scope.launch(Dispatchers.Main) {
            platformPlayer.isPlaying.collect { playing ->
                if (playing || lastPlayedAt != Long.MIN_VALUE) lastPlayedAt = SystemClock.elapsedRealtime()
            }
        }
        scope.launch(Dispatchers.Main) {
            while (true) {
                delay(CHECK_EVERY_MILLIS)
                runCatching { maybeRestart() }.onFailure { Log.w(TAG, "Idle update check failed", it) }
            }
        }
    }

    private suspend fun maybeRestart() {
        val now = SystemClock.elapsedRealtime()
        val idle = rule.mayRestart(
            now = now,
            screensVisible = screensVisible,
            playing = platformPlayer.isPlaying.value,
            lastPlayedAt = lastPlayedAt,
            toolCallsInFlight = AppToolsActivity.callsInFlight,
            lastToolCallAt = AppToolsActivity.lastCallAt,
        )
        if (!idle) return
        // Asking the shell binds its update process: only when the journal moved, or now and then.
        val due = lastLookAt == Long.MIN_VALUE || now - lastLookAt >= LOOK_ANYWAY_MILLIS
        if (!mayBeStaged && !due) return
        mayBeStaged = false
        lastLookAt = now
        val pending = pendingRelease() ?: return
        if (preferences.getString(KEY_RESTARTED_INTO, null) == pending.id) return
        // Still idle after asking?
        if (!rule.mayRestart(
                SystemClock.elapsedRealtime(), screensVisible, platformPlayer.isPlaying.value,
                lastPlayedAt, AppToolsActivity.callsInFlight, AppToolsActivity.lastCallAt,
            )
        ) return
        preferences.edit().putString(KEY_RESTARTED_INTO, pending.id).commit()
        Log.i(TAG, "Restarting into update ${pending.version}, staged while idle in the background")
        stopAllProcesses()
    }

    /** The staged release, or null; asks the shell's update process for a moment. */
    private suspend fun pendingRelease(): ParavoidUpdates.Release? =
        withTimeoutOrNull(STATE_TIMEOUT_MILLIS) {
            suspendCancellableCoroutine { continuation ->
                var subscription: ParavoidUpdates.Subscription? = null
                subscription = ParavoidUpdates.get().observe { state ->
                    if (state.phase == ParavoidUpdates.Phase.UNAVAILABLE || !continuation.isActive) return@observe
                    subscription?.close()
                    continuation.resume(state.pending)
                }
                continuation.invokeOnCancellation { subscription?.close() }
            }
        }

    private fun stopAllProcesses() {
        val manager = context.getSystemService(ActivityManager::class.java)
        val myPid = Process.myPid()
        manager.runningAppProcesses.orEmpty()
            .filter { it.uid == Process.myUid() && it.pid != myPid }
            .forEach { Process.killProcess(it.pid) }
        Process.killProcess(myPid)
    }

    /** The shell publishes a staged update by replacing its selection journal. */
    private fun watchSelection() {
        val store = File(context.noBackupFilesDir, "paravoid-v1")
        journal = object : FileObserver(store, MOVED_TO) {
            override fun onEvent(event: Int, path: String?) {
                if (path == "selection") mayBeStaged = true
            }
        }.also { it.startWatching() }
    }

    private inner class ScreenCounter : Application.ActivityLifecycleCallbacks {
        override fun onActivityStarted(activity: Activity) { screensVisible++ }
        override fun onActivityStopped(activity: Activity) { screensVisible = (screensVisible - 1).coerceAtLeast(0) }
        override fun onActivityCreated(activity: Activity, savedInstanceState: Bundle?) {}
        override fun onActivityResumed(activity: Activity) {}
        override fun onActivityPaused(activity: Activity) {}
        override fun onActivitySaveInstanceState(activity: Activity, outState: Bundle) {}
        override fun onActivityDestroyed(activity: Activity) {}
    }

    private companion object {
        const val TAG = "IdleUpdateRestarter"
        const val PREFERENCES = "idle_update_restarter"
        const val KEY_RESTARTED_INTO = "restarted_into"
        const val CHECK_EVERY_MILLIS = 60_000L
        const val LOOK_ANYWAY_MILLIS = 6 * 60 * 60_000L
        const val STATE_TIMEOUT_MILLIS = 15_000L
    }
}

@Module
@InstallIn(SingletonComponent::class)
abstract class IdleUpdateRestarterModule {

    @Binds
    @IntoSet
    internal abstract fun bindIdleUpdateRestarter(restarter: IdleUpdateRestarter): AppInitializer
}
