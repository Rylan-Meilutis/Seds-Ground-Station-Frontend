package com.ubseds.gs26

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.util.Log

/**
 * A foreground service of type microphone while the user is in a voice call
 * ([VoiceCallBridge]), with an ongoing "In a voice call" notification that
 * opens the app. It records nothing itself: the voice page in the web view
 * keeps its microphone and connection with the app in the background, and
 * rejoins after a drop. Swiping the app away stops it; it is never restarted
 * (START_NOT_STICKY), and nothing starts it but a call the user joined.
 */
class VoiceCallService : Service() {
    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                startForeground(NOTIFICATION_ID, notification(this), ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE)
            } else {
                startForeground(NOTIFICATION_ID, notification(this))
            }
        } catch (t: Throwable) {
            // From the background, or without the microphone permission (Android 14+).
            Log.w(TAG, "voice call foreground service refused", t)
            // Android 8-11 end the app if a service started with
            // startForegroundService stops before it reached the foreground:
            // reach it with a plain notification first, then stop.
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && Build.VERSION.SDK_INT < Build.VERSION_CODES.S) {
                try {
                    startForeground(NOTIFICATION_ID, notification(this))
                } catch (inner: Throwable) {
                    Log.w(TAG, "voice call service could not reach the foreground", inner)
                }
            }
            starting = false
            leaveForeground()
            stopSelf()
            return START_NOT_STICKY
        }
        instance = this
        starting = false
        // The call ended while this was starting ([VoiceCallBridge.stop]):
        // now in the foreground, it may stop.
        if (!wanted) {
            stopSelf()
        }
        return START_NOT_STICKY
    }

    private fun leaveForeground() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
            stopForeground(Service.STOP_FOREGROUND_REMOVE)
        } else {
            @Suppress("DEPRECATION")
            stopForeground(true)
        }
    }

    /** The user swiped the app away: closing it ends the call's background work. */
    override fun onTaskRemoved(rootIntent: Intent?) {
        stopSelf()
        super.onTaskRemoved(rootIntent)
    }

    override fun onDestroy() {
        instance = null
        super.onDestroy()
    }

    companion object {
        private const val TAG = "GsVoiceCall"
        private const val CHANNEL_ID = "gs26_voice_call"
        private const val NOTIFICATION_ID = 2629
        const val NOTIFICATION_TITLE = "In a voice call"
        const val NOTIFICATION_TEXT = "Voice chat keeps your microphone while the app is in the background. Leave voice in the app to end it."

        @Volatile
        var instance: VoiceCallService? = null
            private set

        /** A call is on (set by [VoiceCallBridge]). */
        @Volatile
        var wanted = false

        /** Asked to start and not yet in the foreground. */
        @Volatile
        var starting = false

        private fun notification(context: Context): Notification {
            val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                val manager = context.getSystemService(NotificationManager::class.java)
                manager?.createNotificationChannel(
                    NotificationChannel(CHANNEL_ID, "Voice call", NotificationManager.IMPORTANCE_LOW).apply {
                        description = "Shown while you are in a voice chat call"
                        setShowBadge(false)
                    },
                )
                Notification.Builder(context, CHANNEL_ID)
            } else {
                @Suppress("DEPRECATION")
                Notification.Builder(context)
            }
            val open = PendingIntent.getActivity(
                context, 0, PhoneAppIntent.open(context),
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
            builder
                .setContentTitle(NOTIFICATION_TITLE)
                .setContentText(NOTIFICATION_TEXT)
                .setStyle(Notification.BigTextStyle().bigText(NOTIFICATION_TEXT))
                .setSmallIcon(android.R.drawable.ic_btn_speak_now)
                .setOngoing(true)
                .setContentIntent(open)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                builder.setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE)
            }
            return builder.build()
        }
    }
}
