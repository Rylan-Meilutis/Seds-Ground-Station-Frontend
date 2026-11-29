package com.ubseds.gs26.wear

import android.app.Notification
import android.app.PendingIntent
import android.content.Context
import androidx.annotation.DrawableRes
import androidx.core.app.NotificationCompat
import androidx.wear.ongoing.OngoingActivity
import androidx.wear.ongoing.Status

/**
 * Wear OS Ongoing Activity for a foreground service's notification: an icon
 * on the watch face and in the recents/launcher, tapping back into the app,
 * while voice chat or a shared search track keeps the app (and its phone
 * link) running in the background.
 */
object Ongoing {
    fun notification(
        context: Context,
        notificationId: Int,
        builder: NotificationCompat.Builder,
        @DrawableRes icon: Int,
        status: String,
        touch: PendingIntent,
    ): Notification {
        OngoingActivity.Builder(context, notificationId, builder)
            .setStaticIcon(icon)
            .setTouchIntent(touch)
            .setStatus(Status.Builder().addTemplate(status).build())
            .build()
            .apply(context)
        return builder.build()
    }
}
