package com.ubseds.gs26.wear

import android.content.Context
import android.content.SharedPreferences
import com.ubseds.gs26.icons.LauncherIcons

object WatchAppIcons {
    const val FOLLOW = "follow"
    private const val MODE = "mode"
    private const val PHONE = "phone"
    fun prefs(context: Context): SharedPreferences =
        context.getSharedPreferences("watch_launcher_icon", Context.MODE_PRIVATE)

    data class State(val mode: String, val phone: String?, val active: String?)

    @Synchronized
    fun read(context: Context): State {
        val prefs = prefs(context)
        val mode = savedChoice(context, prefs, MODE) ?: FOLLOW
        val phone = savedChoice(context, prefs, PHONE)
        return State(mode, phone, LauncherIcons.id(LauncherIcons.current(context)))
    }

    private fun savedChoice(context: Context, prefs: SharedPreferences, key: String): String? {
        val saved = prefs.getString(key, null) ?: return null
        if (saved == FOLLOW || !LauncherIcons.isRetired(context, saved)) return saved
        // Only an alias explicitly retired by the installed package qualifies for migration.
        prefs.edit().putString(key, "station").apply()
        return "station"
    }

    /** Writes the preference atomically; a failed package-manager change restores the previous mode. */
    @Synchronized
    fun choose(context: Context, mode: String): Boolean {
        if (mode != FOLLOW && (LauncherIcons.index(mode) < 0 || LauncherIcons.isRetired(context, mode))) return false
        val old = read(context)
        val desired = if (mode == FOLLOW) old.phone else mode
        val prefs = prefs(context)
        if (!prefs.edit().putString(MODE, mode).commit()) return false
        if (desired == null || apply(context, desired)) return true
        prefs.edit().putString(MODE, old.mode).commit()
        old.active?.let { apply(context, it) }
        return false
    }

    @Synchronized
    fun receive(context: Context, id: String) {
        if (LauncherIcons.index(id) < 0 || LauncherIcons.isRetired(context, id)) return
        val prefs = prefs(context)
        if (prefs.edit().putString(PHONE, id).commit() && prefs.getString(MODE, FOLLOW) == FOLLOW) {
            apply(context, id)
        }
    }

    @Synchronized
    fun restore(context: Context) {
        val state = read(context)
        val desired = if (state.mode == FOLLOW) state.phone else state.mode
        if (desired != null && state.active != desired) apply(context, desired)
    }

    private fun apply(context: Context, id: String): Boolean {
        val index = LauncherIcons.index(id)
        return index >= 0 && LauncherIcons.apply(context, index) == index
    }
}
