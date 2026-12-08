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
     * Location request per mode: GPS min time (ms); the minimum distance is
     * always 0, so every mode is time-based and a phone that stays put keeps a
     * current fix. Moving: about one fix a second (the dot moves smoothly).
     * Still: every 5 s. Hidden: every 60 s (other parts of the app, the
     * station link and the proximity lock's foreground fallback, still read
     * the device position), and no heading sensor.
     */
    fun minTimeMs(mode: Mode): Long = when (mode) {
        Mode.MOVING -> 1_000L
        Mode.STILL -> 5_000L
        Mode.HIDDEN -> 60_000L
    }

    const val MIN_DISTANCE_M = 0.0f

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
