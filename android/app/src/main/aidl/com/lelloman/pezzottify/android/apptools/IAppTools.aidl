package com.lelloman.pezzottify.android.apptools;

import com.lelloman.pezzottify.android.apptools.IAppToolCallback;

/** Pezzottify's tools for one trusted app on the same device: docs/app-tools.md. */
interface IAppTools {
    /** {"version": 1, "tools": [{"name", "description", "input_schema"}]} */
    String tools() = 1;

    /** Runs a tool with a JSON object as input; the callback hears the result once. */
    oneway void run(String callId, String tool, String input, IAppToolCallback callback) = 2;
}
