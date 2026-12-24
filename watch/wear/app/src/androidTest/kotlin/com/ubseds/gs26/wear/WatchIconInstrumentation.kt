package com.ubseds.gs26.wear

import android.app.Activity
import android.content.ComponentName
import android.content.Context
import android.content.ContextWrapper
import android.content.SharedPreferences
import android.content.pm.PackageManager
import android.os.Bundle
import com.ubseds.gs26.icons.LauncherIconInstrumentation
import com.ubseds.gs26.icons.LauncherIcons

/** On-device package manager and real private preferences. No phone or station connection. */
class WatchIconInstrumentation : LauncherIconInstrumentation() {
    private var prepareUnconfirmedDisplay = false

    override fun onCreate(arguments: Bundle?) {
        prepareUnconfirmedDisplay = arguments?.getString("displayFixture") == "unconfirmed"
        super.onCreate(arguments)
    }

    override fun onStart() {
        if (!prepareUnconfirmedDisplay) {
            super.onStart()
            return
        }
        // Only the instrumentation APK can set up this deliberately unresolved launcher.
        // The private emulator opens the permanently enabled real activity to verify recovery.
        val ctx = targetContext
        val prefsCleared = WatchAppIcons.prefs(ctx).edit().clear().commit()
        for (index in 0..5) {
            val name = LauncherIcons.id(index).replaceFirstChar { it.uppercase() }
            ctx.packageManager.setComponentEnabledSetting(
                ComponentName(ctx.packageName, "com.ubseds.gs26.launcher.$name"),
                PackageManager.COMPONENT_ENABLED_STATE_DISABLED, PackageManager.DONT_KILL_APP,
            )
        }
        val unconfirmed = prefsCleared && LauncherIcons.current(ctx) == -1
        finish(if (unconfirmed) Activity.RESULT_OK else Activity.RESULT_CANCELED,
            Bundle().apply { putBoolean("unconfirmed_display", unconfirmed) })
    }

    override fun appActivity(): String = MainActivity::class.java.name

    override fun verifyCompanion(ctx: Context, report: Bundle) {
        val prefs = WatchAppIcons.prefs(ctx)
        val saved = prefs.all.mapValues { it.value as String }
        try {
            expect(prefs.edit().clear().commit(), "Prepare isolated preferences")
            val initial = WatchAppIcons.read(ctx)
            expect(initial.mode == "follow" && initial.phone == null, "Default follow")
            expect(WatchAppIcons.choose(ctx, "follow") && WatchAppIcons.read(ctx).active == initial.active,
                "Waiting offline preserves current icon")
            WatchAppIcons.receive(ctx, "dish")
            expect(WatchAppIcons.read(ctx).active == "dish", "Phone applies while following")
            expect(WatchAppIcons.choose(ctx, "light"), "Choose a local override")
            WatchAppIcons.receive(ctx, "mono")
            val override = WatchAppIcons.read(ctx)
            expect(override.mode == "light" && override.phone == "mono" && override.active == "light",
                "Override survives a new phone choice")
            LauncherIcons.apply(ctx, 0)
            WatchAppIcons.restore(ctx)
            expect(WatchAppIcons.read(ctx).active == "light", "Restart restores the local override")
            expect(WatchAppIcons.choose(ctx, "follow") && WatchAppIcons.read(ctx).active == "mono",
                "Offline return to follow uses the most recent phone choice")
            WatchAppIcons.receive(ctx, "unknown")
            expect(WatchAppIcons.read(ctx).phone == "mono", "Ignore an unknown phone choice")
            expect(!WatchAppIcons.choose(ctx, "unknown") && WatchAppIcons.read(ctx).mode == "follow",
                "Reject an unknown local choice")
            LauncherIcons.apply(ctx, 0)
            WatchAppIcons.restore(ctx)
            expect(WatchAppIcons.read(ctx).active == "mono", "Restart while offline restores followed choice")
            verifyRetiredPreferences()
            report.putString("watch_retirement", "6 metadata and saved preference checks")
            report.putString("watch_preferences", "10 phone-follow, local override, offline and recovery checks")
        } finally {
            val restore = prefs.edit().clear()
            saved.forEach { (key, value) -> restore.putString(key, value) }
            expect(restore.commit(), "Restore preferences")
        }
    }
    private fun verifyRetiredPreferences() {
        // Metadata belongs to the synthetic test APK. Instrumentation runs as the target UID,
        // so its writable preference fixture uses a separate name inside that UID's sandbox.
        val testPackage = object : ContextWrapper(context) {
            override fun getSharedPreferences(name: String, mode: Int): SharedPreferences =
                targetContext.getSharedPreferences("retirement_fixture_$name", mode)
        }
        val preferences = WatchAppIcons.prefs(testPackage)
        try {
            expect(LauncherIcons.isRetired(testPackage, "former"), "Packaged retired alias")
            expect(!LauncherIcons.isRetired(testPackage, "unrecognized"), "Unknown alias is not retired")
            expect(preferences.edit().putString("mode", "former").putString("phone", "former").commit(),
                "Prepare historical preferences")
            val old = WatchAppIcons.read(testPackage)
            expect(old.mode == "station" && old.phone == "station", "Retired preferences use ground station")
            expect(preferences.getString("mode", null) == "station" && preferences.getString("phone", null) == "station",
                "Upgrade persists the fallback")
            WatchAppIcons.receive(testPackage, "unrecognized")
            expect(WatchAppIcons.read(testPackage).phone == "station", "Unknown incoming choice preserves the fallback")
        } finally {
            preferences.edit().clear().commit()
        }
    }
}
