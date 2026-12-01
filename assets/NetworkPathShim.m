// OS network-path changes for the station link (Rust:
// src/telemetry_dashboard/transport/link_resilience.rs).
//
// nw_path_monitor reports every change of the device's network path (Wi-Fi,
// cellular, VPN/WireGuard interface up or down). Rust wakes the WebSocket
// reconnect wait at once and resets its backoff when the path comes back,
// instead of waiting out a long retry delay. 1 = satisfied, 0 = no path.

#import <Foundation/Foundation.h>
#import <Network/Network.h>

typedef void (*GS26NetworkPathCallback)(int satisfied);

static nw_path_monitor_t g_network_path_monitor;

void gs26_network_path_start(GS26NetworkPathCallback cb) {
    if (cb == NULL || g_network_path_monitor != nil) {
        return;
    }
    nw_path_monitor_t monitor = nw_path_monitor_create();
    dispatch_queue_t queue =
        dispatch_queue_create("com.ubseds.gs26.network-path", DISPATCH_QUEUE_SERIAL);
    nw_path_monitor_set_queue(monitor, queue);
    nw_path_monitor_set_update_handler(monitor, ^(nw_path_t path) {
        cb(nw_path_get_status(path) == nw_path_status_satisfied ? 1 : 0);
    });
    nw_path_monitor_start(monitor);
    g_network_path_monitor = monitor;
}
