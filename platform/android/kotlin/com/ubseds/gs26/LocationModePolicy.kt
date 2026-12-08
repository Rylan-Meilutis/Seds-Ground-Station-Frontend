package com.ubseds.gs26

/**
 * How hard the phone's map location runs (docs/native-map-and-gse.md "Location modes"; the same
 * rule as assets/LocationShim.m, WatchCore `LocationMode` and the Wear core
 * `LocationMode`). Pure (no Android types; unit-tested in
 * platform/android/unit-tests). Switched only by the app's view (Rust
 * `gps::LocationView` while the map, recovery search or another location
 * view is on screen) and by the fixes' own speed, never by polling.
 */
object LocationModePolicy {
    enum class Mode { HIDDEN, STILL, MOVING }

    /** At or above this the user is moving (a slow walk is about 1 m/s). */
    const val MOVING_SPEED_MPS = 0.8

    /** Below this the user counts as slow; still after [STILL_AFTER_MS] of it. */
    const val STILL_SPEED_MPS = 0.4

    /** Slow this long before dropping to [Mode.STILL] (a pause at a crossing stays moving). */
    const val STILL_AFTER_MS = 20_000L

    /**
     * Location request per mode: the min time (ms) of the continuous request.
     * Moving: about one fix a second from GPS and network (the dot moves
     * smoothly). Still: every 5 s, time-based (no minimum distance). Hidden
     * (no location view on screen, also in the background; other parts of the
     * app, the station link and the proximity lock's foreground fallback,
     * still read the device position): the network provider only (Wi-Fi and
     * cell, Android's balanced-power source; no GPS) with a [minDistanceM] of
     * 5 m, its min time only a hint, plus one fresh fix every [refreshMs]
     * (a single request, not a stream), so a held fix is never older than
     * 10 s or 5 m, whichever comes first. No heading sensor.
     */
    fun minTimeMs(mode: Mode): Long = when (mode) {
        Mode.MOVING -> 1_000L
        Mode.STILL -> 5_000L
        Mode.HIDDEN -> 2_000L
    }

    /** Hidden: the continuous request's distance filter; the other modes are time-based. */
    const val HIDDEN_MIN_DISTANCE_M = 5.0f

    fun minDistanceM(mode: Mode): Float = if (mode == Mode.HIDDEN) HIDDEN_MIN_DISTANCE_M else 0.0f

    /** Hidden: one fresh single fix this long after the last fix; null when the stream is time-based. */
    const val HIDDEN_REFRESH_MS = 10_000L

    fun refreshMs(mode: Mode): Long? = if (mode == Mode.HIDDEN) HIDDEN_REFRESH_MS else null

    /** GPS runs only with a view on screen; hidden uses the network provider (balanced power). */
    fun gps(mode: Mode): Boolean = mode != Mode.HIDDEN

    /** The rotation-vector (heading) sensor runs only while a view is on screen. */
    fun headingSensor(mode: Mode): Boolean = mode != Mode.HIDDEN

    /** The mode and since when the fixes have said "slow" while moving. */
    data class State(val mode: Mode = Mode.HIDDEN, val slowSinceMs: Long? = null)

    fun next(state: State, visible: Boolean, speedMps: Double?, nowMs: Long): State {
        if (!visible) return State(Mode.HIDDEN, null)
        val base = if (state.mode == Mode.HIDDEN) State(Mode.STILL, null) else state
        val speed = speedMps?.takeIf { it.isFinite() && it >= 0.0 } ?: return base
        return when {
            speed >= MOVING_SPEED_MPS -> State(Mode.MOVING, null)
            speed < STILL_SPEED_MPS && base.mode == Mode.MOVING -> {
                val since = base.slowSinceMs ?: nowMs
                if (nowMs - since >= STILL_AFTER_MS) State(Mode.STILL, null) else State(Mode.MOVING, since)
            }
            else -> State(base.mode, null)
        }
    }
}
