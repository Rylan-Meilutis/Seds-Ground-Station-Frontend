package com.ubseds.gs26

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.pm.PackageManager
import android.graphics.Color
import android.os.Build
import android.os.Bundle
import android.util.Log
import org.json.JSONObject

/**
 * Rust's entry points for the lock-screen live status
 * (src/telemetry_dashboard/live_activity/native.rs): an ongoing, silent, low
 * priority notification with the flight state, a chronometer for the T-clock,
 * the abort state and the station's key readings. On Android 16+ it asks to
 * be promoted to a Live Update (status-bar chip with the T-clock, abort or
 * state; expanded on the lock screen); the user can turn that off per app,
 * and then it stays the plain ongoing notification. The app keeps running in
 * the background while connected, so Rust updates it directly; nothing here
 * talks to the station.
 */
object LiveStatusBridge {
    private const val TAG = "GsLiveStatus"

    private var posted = false
    private var lastKey: String? = null

    private fun notificationsGranted(context: Context): Boolean =
        Build.VERSION.SDK_INT < LiveStatusPolicy.SDK_NOTIFICATION_PERMISSION ||
            context.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED

    private fun manager(context: Context): NotificationManager? =
        context.getSystemService(NotificationManager::class.java)

    private fun enabled(context: Context): Boolean {
        val manager = manager(context) ?: return false
        return notificationsGranted(context) && (Build.VERSION.SDK_INT < 24 || manager.areNotificationsEnabled())
    }

    /** 2: shown, 1: notifications are off for this app. */
    @JvmStatic
    fun availability(context: Context): Int = LiveStatusPolicy.availability(enabled(context))

    /** 2: Live Updates available, 1: turned off for this app, 0: before Android 16. */
    @JvmStatic
    fun liveUpdates(context: Context): Int {
        val sdk = Build.VERSION.SDK_INT
        val canPromote = Build.VERSION.SDK_INT >= Build.VERSION_CODES.BAKLAVA &&
            try {
                manager(context)?.canPostPromotedNotifications() ?: false
            } catch (t: Throwable) {
                Log.w(TAG, "could not read the Live Updates setting", t)
                false
            }
        return LiveStatusPolicy.liveUpdates(sdk, canPromote)
    }

    /** The Android version shown in Settings ("14"). */
    @JvmStatic
    fun osVersion(): String = Build.VERSION.RELEASE ?: ""

    /** Posts or updates the notification. 1 when shown, 0 when not allowed (yet), -1 on error. */
    @JvmStatic
    fun update(context: Context, json: String): Int {
        val status = try {
            parse(json)
        } catch (t: Throwable) {
            Log.w(TAG, "unreadable live status", t)
            return -1
        }
        if (!notificationsGranted(context)) {
            // Asked once, shared with the recovery search and proximity lock
            // notices; the status shows on the next update once allowed.
            SearchTrackBridge.askForNotifications(context)
            return 0
        }
        val manager = manager(context) ?: return -1
        if (Build.VERSION.SDK_INT >= 24 && !manager.areNotificationsEnabled()) return 0
        val key = LiveStatusPolicy.key(status)
        val visible = Build.VERSION.SDK_INT < 23 ||
            manager.activeNotifications.any { it.id == LiveStatusPolicy.NOTIFICATION_ID }
        if (!LiveStatusPolicy.repost(posted, visible, lastKey, key)) {
            // Swiped away (Android 14+) and nothing new: keep it hidden.
            return 1
        }
        return try {
            manager.notify(LiveStatusPolicy.NOTIFICATION_ID, notification(context, status))
            posted = true
            lastKey = key
            1
        } catch (t: Throwable) {
            Log.w(TAG, "could not post the live status", t)
            -1
        }
    }

    @JvmStatic
    fun end(context: Context) {
        posted = false
        lastKey = null
        try {
            manager(context)?.cancel(LiveStatusPolicy.NOTIFICATION_ID)
        } catch (t: Throwable) {
            Log.w(TAG, "could not remove the live status", t)
        }
    }

    private fun parse(json: String): LiveStatusPolicy.Status {
        val root = JSONObject(json)
        val clock = root.optJSONObject("clock") ?: JSONObject()
        val readings = root.optJSONArray("readings")
        val list = mutableListOf<LiveStatusPolicy.Reading>()
        if (readings != null) {
            for (i in 0 until readings.length()) {
                val r = readings.optJSONObject(i) ?: continue
                list += LiveStatusPolicy.Reading(r.optString("label"), r.optString("value"), r.optString("unit"))
            }
        }
        return LiveStatusPolicy.Status(
            station = root.optString("station"),
            title = root.optString("title"),
            clockKind = clock.optString("kind", "idle"),
            clockTargetMs = if (clock.isNull("target_ms")) null else clock.optLong("target_ms"),
            clockText = clock.optString("text"),
            abort = if (root.isNull("abort")) null else root.optString("abort").ifBlank { null },
            link = root.optString("link"),
            readings = list,
        )
    }

    private fun notification(context: Context, status: LiveStatusPolicy.Status): Notification {
        val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            manager(context)?.createNotificationChannel(
                NotificationChannel(
                    LiveStatusPolicy.CHANNEL_ID,
                    LiveStatusPolicy.CHANNEL_NAME,
                    NotificationManager.IMPORTANCE_LOW,
                ).apply {
                    description = LiveStatusPolicy.CHANNEL_DESCRIPTION
                    setShowBadge(false)
                    setSound(null, null)
                    enableVibration(false)
                    lockscreenVisibility = Notification.VISIBILITY_PUBLIC
                },
            )
            Notification.Builder(context, LiveStatusPolicy.CHANNEL_ID)
        } else {
            @Suppress("DEPRECATION")
            Notification.Builder(context).setPriority(Notification.PRIORITY_LOW)
        }
        val text = LiveStatusPolicy.text(status)
        builder
            .setSmallIcon(android.R.drawable.stat_notify_sync_noanim)
            .setContentTitle(LiveStatusPolicy.title(status))
            .setContentText(text)
            .setStyle(Notification.BigTextStyle().bigText(text))
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setCategory(Notification.CATEGORY_STATUS)
            .setVisibility(Notification.VISIBILITY_PUBLIC)
            .setLocalOnly(true)
        if (status.station.isNotBlank()) builder.setSubText(status.station)
        if (!status.abort.isNullOrBlank()) builder.setColor(Color.RED)
        val chronometer = LiveStatusPolicy.chronometer(status)
        if (chronometer != null) {
            builder.setShowWhen(true).setWhen(chronometer.first).setUsesChronometer(true)
            if (Build.VERSION.SDK_INT >= 24) builder.setChronometerCountDown(chronometer.second)
            LiveStatusPolicy.clockLabel(status)?.let { label ->
                if (status.station.isBlank()) builder.setSubText(label) else builder.setSubText("$label · ${status.station}")
            }
        } else {
            builder.setShowWhen(false)
        }
        if (LiveStatusPolicy.requestPromotion(Build.VERSION.SDK_INT)) promote(builder, status)
        context.packageManager.getLaunchIntentForPackage(context.packageName)?.let { launch ->
            builder.setContentIntent(
                PendingIntent.getActivity(
                    context,
                    0,
                    launch,
                    PendingIntent.FLAG_UPDATE_CURRENT or
                        (if (Build.VERSION.SDK_INT >= 23) PendingIntent.FLAG_IMMUTABLE else 0),
                ),
            )
        }
        return builder.build()
    }

    /**
     * Android 16 Live Update: ask for promotion and give the chip its text.
     * The notification already meets the rules (ongoing, a title, BigTextStyle,
     * not colorized, no custom views, a LOW channel); the system decides, and
     * a user who turned Live Updates off for the app keeps the plain one.
     */
    private fun promote(builder: Notification.Builder, status: LiveStatusPolicy.Status) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.BAKLAVA) return
        builder.addExtras(Bundle().apply { putBoolean(LiveStatusPolicy.EXTRA_REQUEST_PROMOTED_ONGOING, true) })
        LiveStatusPolicy.chipText(status)?.let(builder::setShortCriticalText)
    }
}
