package com.ubseds.gs26

import android.Manifest
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.util.Log

/**
 * Voice chat in the background (Rust: src/native_voice_call.rs). Rust calls
 * [start] when the voice page says the call is on (joined, or rejoining after
 * a drop) and [stop] when it ends: Leave voice, a kick, a disable, signing
 * out. [VoiceCallService] then keeps the web view's microphone and this
 * process running with the app in the background (Android 14+ requires a
 * microphone foreground service for that), with its ongoing notification.
 */
object VoiceCallBridge {
    private const val TAG = "GsVoiceCall"

    /** Starts the service (no-op while it runs or without the microphone permission). */
    @JvmStatic
    fun start(context: Context) {
        if (VoiceCallService.instance != null) return
        if (context.checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) return
        SearchTrackBridge.askForNotifications(context)
        val intent = Intent(context, VoiceCallService::class.java)
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                context.startForegroundService(intent)
            } else {
                context.startService(intent)
            }
        } catch (t: Throwable) {
            // Not allowed from the background (the call started while the app
            // was not in front): voice runs while the app is open.
            Log.w(TAG, "voice call service refused", t)
        }
    }

    @JvmStatic
    fun stop(context: Context) {
        try {
            context.stopService(Intent(context, VoiceCallService::class.java))
        } catch (t: Throwable) {
            Log.w(TAG, "could not stop the voice call service", t)
        }
    }
}
