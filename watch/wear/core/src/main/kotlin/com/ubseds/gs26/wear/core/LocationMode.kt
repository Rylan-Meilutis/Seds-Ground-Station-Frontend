package com.ubseds.gs26.wear.core

/**
 * How hard the watch's location runs (docs/native-map-and-gse.md "Location
 * modes"; WatchCore `LocationMode` is the same rule): off while no location
 * view (the compass/map page) is on screen; [Mode.MOVING] (about one fix a
 * second, high accuracy, so the watch dot moves smoothly) while the fixes say
 * the wearer is moving; [Mode.STILL] (a cheaper, still time-based fix, so a
 * held fix stays current) once they have said "slow" for [STILL_AFTER_MS].
 * Only the operating system's own fixes switch it (their speed): nothing
 * polls. A fix without a speed keeps the mode it had.
 */
object LocationMode {
    enum class Mode { OFF, STILL, MOVING }

    /** At or above this the wearer is moving (a slow walk is about 1 m/s). */
    const val MOVING_SPEED_MPS = 0.8

    /** Below this the wearer counts as slow; still after [STILL_AFTER_MS] of it. */
    const val STILL_SPEED_MPS = 0.4

    /** Slow this long before dropping to [Mode.STILL] (a pause at a crossing stays moving). */
    const val STILL_AFTER_MS = 20_000L

    /** The mode and since when the fixes have said "slow" while moving. */
    data class State(val mode: Mode = Mode.OFF, val slowSinceMs: Long? = null)

    fun next(state: State, visible: Boolean, speedMps: Double?, nowMs: Long): State {
        if (!visible) return State(Mode.OFF, null)
        val base = if (state.mode == Mode.OFF) State(Mode.STILL, null) else state
        val speed = speedMps?.takeIf { it.isFinite() && it >= 0.0 } ?: return base
        return when {
            speed >= MOVING_SPEED_MPS -> State(Mode.MOVING, null)
            speed < STILL_SPEED_MPS && base.mode == Mode.MOVING -> {
                val since = base.slowSinceMs ?: nowMs
                if (nowMs - since >= STILL_AFTER_MS) State(Mode.STILL, null) else State(Mode.MOVING, since)
            }
            // In between (or already still): keep the mode, the slow run ends.
            else -> State(base.mode, null)
        }
    }
}
