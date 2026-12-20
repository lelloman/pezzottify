package com.lelloman.pezzottify.android.apptools;

interface IAppToolCallback {
    /** {"output": "..."} or {"error": "...", "code": "..."}: docs/app-tools.md. */
    oneway void onResult(String callId, String result) = 1;
}
