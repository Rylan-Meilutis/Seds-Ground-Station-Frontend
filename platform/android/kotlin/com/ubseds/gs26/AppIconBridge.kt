package com.ubseds.gs26

import android.content.Context
import com.google.android.gms.wearable.PutDataMapRequest
import com.google.android.gms.wearable.Wearable
import com.ubseds.gs26.icons.LauncherIcons

/** JNI entry points. Wear synchronization is independent of the phone's launcher. */
object AppIconBridge {
    private const val PATH = "/gs26/app_icon"

    private var publishing = false
    private var pendingRead = false

    @JvmStatic
    fun current(context: Context): Int = LauncherIcons.current(context)

    @JvmStatic
    @Synchronized
    fun apply(context: Context, desired: Int): Int {
        val actual = LauncherIcons.apply(context, desired)
        if (actual >= 0) publishCurrent(context)
        return actual
    }

    @Synchronized
    fun publishCurrent(context: Context) {
        if (publishing) {
            pendingRead = true
            return
        }
        val ctx = context.applicationContext
        val id = LauncherIcons.id(current(ctx)) ?: return
        try {
            val item = PutDataMapRequest.create(PATH)
            item.dataMap.putString("icon", id)
            publishing = true
            Wearable.getDataClient(ctx).putDataItem(item.asPutDataRequest()).addOnCompleteListener {
                synchronized(this) {
                    publishing = false
                    if (pendingRead) {
                        pendingRead = false
                        publishCurrent(ctx)
                    }
                }
            }
        } catch (_: RuntimeException) {
            publishing = false
            // The next phone start or newly reachable watch publishes the installed choice again.
        }
    }
}
