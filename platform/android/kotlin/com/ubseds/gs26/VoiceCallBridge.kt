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

    /**
     * Starts the service (no-op while it runs or is starting, or without the
     * microphone permission). Rust calls [start] and [stop] in order on one
     * thread, and [start] again when the app comes back to the foreground, so
     * a start refused in the background is retried then.
     */
    @JvmStatic
    fun start(context: Context) {
        VoiceCallService.wanted = true
        if (VoiceCallService.instance != null || VoiceCallService.starting) return
        if (context.checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) return
        SearchTrackBridge.askForNotifications(context)
        val intent = Intent(context, VoiceCallService::class.java)
        VoiceCallService.starting = true
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                context.startForegroundService(intent)
            } else {
                context.startService(intent)
            }
        } catch (t: Throwable) {
            // Not allowed from the background (the call started while the app
            // was not in front): voice runs while the app is open, and the
            // start is asked again when it comes to the front.
            VoiceCallService.starting = false
            Log.w(TAG, "voice call service refused", t)
        }
    }

    /**
     * Stops the service. One still starting is not stopped here (stopping it
     * before it calls startForeground crashes the app): it sees [VoiceCallService.wanted]
     * false once in the foreground and stops itself.
     */
    @JvmStatic
    fun stop(context: Context) {
        VoiceCallService.wanted = false
        if (VoiceCallService.instance == null) return
        try {
            context.stopService(Intent(context, VoiceCallService::class.java))
        } catch (t: Throwable) {
            Log.w(TAG, "could not stop the voice call service", t)
        }
    }
}
