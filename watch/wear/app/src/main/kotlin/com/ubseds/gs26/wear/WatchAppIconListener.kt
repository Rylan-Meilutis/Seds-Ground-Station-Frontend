package com.ubseds.gs26.wear

import android.content.Context
import android.net.Uri
import com.google.android.gms.wearable.DataEventBuffer
import com.google.android.gms.wearable.DataMapItem
import com.google.android.gms.wearable.Wearable
import com.google.android.gms.wearable.WearableListenerService
import com.ubseds.gs26.icons.LauncherIcons

/** Follows the paired phone's durable cosmetic preference, including after reconnect. */
class WatchAppIconListener : WearableListenerService() {
    override fun onDataChanged(events: DataEventBuffer) {
        if (events.any { it.dataItem.uri.path == PATH }) restore(applicationContext)
    }

    companion object {
        private const val PATH = "/gs26/app_icon"
        private var generation = 0L

        @Synchronized
        fun restore(context: Context) {
            val request = ++generation
            WatchAppIcons.restore(context)
            try {
                Wearable.getDataClient(context).getDataItems(Uri.parse("wear://*$PATH"))
                    .addOnSuccessListener { items ->
                        try {
                            val choices = items.map { item ->
                                try {
                                    LauncherIcons.index(DataMapItem.fromDataItem(item).dataMap.getString("icon"))
                                } catch (_: RuntimeException) {
                                    -1
                                }
                            }.distinct()
                            synchronized(this) {
                                val choice = choices.singleOrNull()
                                if (request == generation && choice != null && choice >= 0) {
                                    WatchAppIcons.receive(context, LauncherIcons.id(choice))
                                }
                            }
                        } finally {
                            items.release()
                        }
                    }
            } catch (_: RuntimeException) {
                // Keep the installed launcher choice while the data layer is unavailable.
            }
        }
    }
}
