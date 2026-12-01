"""OS network-change events reach the station link's reconnect wait.

Static wiring checks for the Apple path monitor, the Android default-network
callback and the browser online/offline events. No SDK or device is used;
the reconnect policy itself is unit tested in Rust (link_resilience_tests).
"""
from pathlib import Path
import unittest

ROOT = Path(__file__).resolve().parents[1]
RUST = ROOT / "src/telemetry_dashboard/transport/link_resilience.rs"


class NetworkPathMonitor(unittest.TestCase):
    def test_apple_shim_is_built_for_ios_and_macos(self):
        build_rs = (ROOT / "build.rs").read_text()
        self.assertIn('"assets/NetworkPathShim.m"', build_rs)
        sources = build_rs[build_rs.index("let mut sources = vec!["):]
        always = sources[: sources.index("];")]
        self.assertIn('out_dir.join("NetworkPathShim.o")', always, "not inside the iOS-only block")
        self.assertIn("cargo:rustc-link-lib=framework=Network", build_rs)
        shim = (ROOT / "assets/NetworkPathShim.m").read_text()
        for call in ["nw_path_monitor_create", "nw_path_monitor_set_update_handler",
                     "nw_path_status_satisfied", "nw_path_monitor_start"]:
            self.assertIn(call, shim)
        self.assertIn("void gs26_network_path_start(GS26NetworkPathCallback cb)", shim)
        self.assertIn("fn gs26_network_path_start(cb: extern \"C\" fn(i32));", RUST.read_text())

    def test_android_bridge_reports_default_network_changes_and_is_kept(self):
        bridge = (ROOT / "platform/android/kotlin/com/ubseds/gs26/NetworkPathBridge.kt").read_text()
        for call in ["registerDefaultNetworkCallback", "override fun onAvailable",
                     "override fun onLost", "external fun nativeOnNetworkChanged(available: Int)",
                     "fun start(context: Context)"]:
            self.assertIn(call, bridge)
        rules = (ROOT / "platform/android/proguard-rules.pro").read_text()
        self.assertIn("-keep class com.ubseds.gs26.NetworkPathBridge { *; }", rules)
        manifest = (ROOT / "platform/android/AndroidManifest.xml").read_text()
        self.assertIn("android.permission.ACCESS_NETWORK_STATE", manifest)
        rust = RUST.read_text()
        self.assertIn("Java_com_ubseds_gs26_NetworkPathBridge_nativeOnNetworkChanged", rust)
        self.assertIn('"com.ubseds.gs26.NetworkPathBridge"', rust)
        self.assertIn('"(Landroid/content/Context;)V"', rust)

    def test_browser_online_and_offline_events_feed_the_same_path(self):
        rust = RUST.read_text()
        self.assertIn("set_ononline", rust)
        self.assertIn("set_onoffline", rust)

    def test_supervisor_waits_on_network_change_not_a_fixed_poll(self):
        supervisor = (ROOT / "src/telemetry_dashboard/dashboard_transport/ws_connect.rs").read_text()
        self.assertIn("link_resilience::start_network_monitor()", supervisor)
        self.assertIn("link_resilience::sleep_or_network_change(", supervisor)
        self.assertNotIn("if dashboard_page_visible() { 250 } else { 1_500 }", supervisor)


if __name__ == "__main__":
    unittest.main()
