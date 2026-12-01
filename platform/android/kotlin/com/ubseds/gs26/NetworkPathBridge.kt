package com.ubseds.gs26

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.util.Log

/**
 * OS network changes for the station link (Rust:
 * src/telemetry_dashboard/transport/link_resilience.rs).
 *
 * The default-network callback reports when the device's network (Wi-Fi,
 * cellular, VPN/WireGuard) becomes available or is lost. Rust wakes the
 * WebSocket reconnect wait at once and resets its backoff when the network
 * returns, instead of waiting out a long retry delay.
 */
object NetworkPathBridge {
    private const val TAG = "GsNetworkPath"
    private var callback: ConnectivityManager.NetworkCallback? = null

    /** 1 when a default network became available, 0 when it was lost. */
    @JvmStatic
    external fun nativeOnNetworkChanged(available: Int)

    private fun report(available: Boolean) {
        try {
            nativeOnNetworkChanged(if (available) 1 else 0)
        } catch (e: UnsatisfiedLinkError) {
            Log.w(TAG, "native side not loaded", e)
        }
    }

    /** Registers the callback once per process; later calls do nothing. */
    @JvmStatic
    @Synchronized
    fun start(context: Context) {
        if (callback != null) return
        val manager = context.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager ?: return
        val cb = object : ConnectivityManager.NetworkCallback() {
            override fun onAvailable(network: Network) = report(true)
            override fun onLost(network: Network) = report(false)
        }
        try {
            manager.registerDefaultNetworkCallback(cb)
            callback = cb
        } catch (e: RuntimeException) {
            Log.w(TAG, "network callback unavailable", e)
        }
    }
}
