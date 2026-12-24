package com.ubseds.gs26.wear

import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.runtime.getValue
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.lifecycleScope
import androidx.wear.ambient.AmbientLifecycleObserver
import com.ubseds.gs26.icons.LauncherIcons
import com.ubseds.gs26.wear.ui.WatchApp
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.launch

/**
 * The app on screen. The phone link ([PhoneLink]) is kept up from onStart
 * to onStop, which with ambient support includes the wrist-down always-on
 * screen ([AmbientLifecycleObserver]): the activity stays started, the
 * phone keeps its live rate and the watch keeps reading the station when
 * the phone's data is not fresh. A voice call or a shared search track keeps
 * it up in the background (their foreground services hold the link too).
 */
class MainActivity : ComponentActivity() {
    private val link by lazy { PhoneLink.get(this) }
    private val ambient = MutableStateFlow(false)

    private val ambientObserver = AmbientLifecycleObserver(
        this,
        object : AmbientLifecycleObserver.AmbientLifecycleCallback {
            override fun onEnterAmbient(ambientDetails: AmbientLifecycleObserver.AmbientDetails) {
                ambient.value = true
            }

            override fun onExitAmbient() {
                ambient.value = false
                // Back from the dim screen: say "Updating" while fresh data arrives.
                link.onScreen(false)
                link.onScreen(true)
                lifecycleScope.launch { link.sendActivity(foreground = true) }
            }
        },
    )

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        WatchAppIconListener.restore(applicationContext)
        LauncherIcons.describeTask(this)
        lifecycle.addObserver(ambientObserver)
        takeOpenPage(intent)
        setContent {
            val dim by ambient.collectAsStateWithLifecycle()
            WatchApp(link, ambient = dim)
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        takeOpenPage(intent)
    }

    /** The push-to-talk tile and the voice notification open a page (`voice`: and join). */
    private fun takeOpenPage(intent: Intent?) {
        val page = intent?.getStringExtra(EXTRA_OPEN_PAGE) ?: return
        intent.removeExtra(EXTRA_OPEN_PAGE)
        openPage.value = page
    }

    override fun onStart() {
        super.onStart()
        link.onScreen(true)
        link.start()
    }

    override fun onStop() {
        // Leaving the screen locks the watch's actions (core `ActionsLock`).
        link.direct.lockActions()
        link.onScreen(false)
        link.stop()
        super.onStop()
    }

    companion object {
        const val EXTRA_OPEN_PAGE = "open_page"

        /** A page to select once (set by the tile / notification, consumed by the pager). */
        val openPage = MutableStateFlow<String?>(null)
    }
}
