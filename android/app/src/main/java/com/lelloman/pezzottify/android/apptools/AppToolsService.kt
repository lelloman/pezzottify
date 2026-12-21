package com.lelloman.pezzottify.android.apptools

import android.app.Service
import android.content.Intent
import android.os.Binder
import android.os.IBinder
import android.os.RemoteException
import com.lelloman.pezzottify.android.BuildConfig
import com.lelloman.pezzottify.android.domain.auth.AuthStore
import com.lelloman.pezzottify.android.domain.player.PezzottifyPlayer
import com.lelloman.simpleaiassistant.tool.ToolRegistry
import dagger.hilt.android.AndroidEntryPoint
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import javax.inject.Inject

/**
 * Lets one trusted app on this device (Ugo) find and play music here:
 * docs/app-tools.md. Every call checks who is asking, so the service can be
 * exported.
 */
@AndroidEntryPoint
class AppToolsService : Service() {

    @Inject
    lateinit var toolRegistry: ToolRegistry

    @Inject
    lateinit var authStore: AuthStore

    @Inject
    lateinit var player: PezzottifyPlayer

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main)
    private val tools by lazy { AppTools(toolRegistry, authStore, player) }
    private val trusted by lazy {
        TrustedCaller(applicationContext, BuildConfig.APP_TOOLS_CLIENT_PACKAGE, BuildConfig.APP_TOOLS_CLIENT_CERTIFICATE)
    }

    private val binder = object : IAppTools.Stub() {
        override fun tools(): String {
            checkCaller()
            return tools.describe()
        }

        override fun run(callId: String, tool: String, input: String, callback: IAppToolCallback) {
            checkCaller()
            AppToolsActivity.started()
            scope.launch {
                try {
                    val result = tools.run(tool, input)
                    try {
                        callback.onResult(callId, result)
                    } catch (_: RemoteException) {
                        // The app that asked is gone.
                    }
                } finally {
                    AppToolsActivity.finished()
                }
            }
        }
    }

    private fun checkCaller() {
        if (!trusted.isTrusted(Binder.getCallingUid())) throw SecurityException("This app may not use Pezzottify's tools")
    }

    override fun onBind(intent: Intent?): IBinder = binder

    override fun onDestroy() {
        scope.cancel()
        super.onDestroy()
    }
}
