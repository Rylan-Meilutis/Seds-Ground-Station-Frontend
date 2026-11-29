//! Spawn helpers, the auth WebSocket URL and notification/message snapshots.
use super::*;

/// Runs `fut` without tying it to the owner of any component signal. On the
/// web it outlives the dashboard, so it must never touch a component signal;
/// use [`spawn_with_signal_owner`] for work that does.
#[cfg(target_arch = "wasm32")]
pub(in crate::telemetry_dashboard) fn spawn_detached<F>(fut: F)
where
    F: std::future::Future<Output = ()> + 'static,
{
    wasm_bindgen_futures::spawn_local(fut);
}

#[cfg(not(target_arch = "wasm32"))]
pub(in crate::telemetry_dashboard) fn spawn_detached<F>(fut: F)
where
    F: Future<Output = ()> + 'static,
{
    spawn(fut);
}

/// Runs `fut` for as long as the component that created `signal` is mounted,
/// whichever scope called this. A delayed task that reads or writes the signal
/// is cancelled with its owner instead of finding the value dropped.
pub(in crate::telemetry_dashboard) fn spawn_with_signal_owner<T: 'static>(
    signal: Signal<T>,
    fut: impl Future<Output = ()> + 'static,
) {
    dioxus::core::Runtime::current().in_scope(signal.origin_scope(), || {
        spawn(fut);
    });
}

pub(in crate::telemetry_dashboard) fn auth_ws_url(base_ws: &str) -> String {
    let mut url = format!("{}/ws", base_ws.trim_end_matches('/'));
    if let Some(token) = auth::current_token() {
        let sep = if url.contains('?') { '&' } else { '?' };
        url.push(sep);
        url.push_str("token=");
        url.push_str(&token);
    }
    url
}

pub(in crate::telemetry_dashboard) fn load_dismissed_notifications() -> Vec<DismissedNotification> {
    persist::get_string(NOTIFICATION_DISMISSED_STORAGE_KEY)
        .and_then(|raw| serde_json::from_str::<Vec<DismissedNotification>>(&raw).ok())
        .unwrap_or_default()
}

pub(in crate::telemetry_dashboard) fn persist_dismissed_notifications(
    items: &[DismissedNotification],
) {
    if let Ok(raw) = serde_json::to_string(items) {
        persist::set_string(NOTIFICATION_DISMISSED_STORAGE_KEY, &raw);
    }
}

pub(in crate::telemetry_dashboard) async fn cooperative_yield() {
    #[cfg(target_arch = "wasm32")]
    gloo_timers::future::TimeoutFuture::new(0).await;

    #[cfg(not(target_arch = "wasm32"))]
    tokio::task::yield_now().await;
}

pub(in crate::telemetry_dashboard) fn dismiss_all_active_notifications_local(
    notifications: Signal<Vec<PersistentNotification>>,
    dismissed_notifications: Signal<Vec<DismissedNotification>>,
    unread_notification_ids: Signal<Vec<u64>>,
) {
    let mut notifications = notifications;
    let mut dismissed_notifications = dismissed_notifications;
    let mut unread_notification_ids = unread_notification_ids;

    let active = { notifications.read().clone() };
    if active.is_empty() {
        unread_notification_ids.set(Vec::new());
        return;
    }

    notifications.set(Vec::new());
    unread_notification_ids.set(Vec::new());

    let mut ids = { dismissed_notifications.read().clone() };
    let mut changed = false;
    for n in &active {
        let item = DismissedNotification {
            id: n.id,
            timestamp_ms: n.timestamp_ms,
        };
        if !ids.contains(&item) {
            ids.push(item);
            changed = true;
        }
    }
    if changed {
        ids.sort_by_key(|x| (x.id, x.timestamp_ms));
        dismissed_notifications.set(ids.clone());
        persist_dismissed_notifications(&ids);
    }
}

pub(in crate::telemetry_dashboard) fn clear_all_notifications_local_and_remote(
    notifications: Signal<Vec<PersistentNotification>>,
    notification_history: Signal<Vec<PersistentNotification>>,
    dismissed_notifications: Signal<Vec<DismissedNotification>>,
    unread_notification_ids: Signal<Vec<u64>>,
) {
    dismiss_all_active_notifications_local(
        notifications,
        dismissed_notifications,
        unread_notification_ids,
    );
    let mut notification_history = notification_history;
    let history = notification_history.read().clone();
    notification_history.set(Vec::new());
    // Clearing the center is explicit; hiding/expiring a popup is only local.
    for notice in history {
        let request = dismiss_notification_remote(notice.id);
        spawn_detached(async move {
            let _ = request.await;
        });
    }
}

pub(in crate::telemetry_dashboard) fn merge_notification_history(
    history: &mut Vec<PersistentNotification>,
    incoming: &[PersistentNotification],
) {
    let mut seen: HashSet<(u64, i64)> = history.iter().map(|n| (n.id, n.timestamp_ms)).collect();
    for n in incoming {
        if seen.insert((n.id, n.timestamp_ms)) {
            history.push(n.clone());
        }
    }
    history.sort_by_key(|n| -n.timestamp_ms);
    if history.len() > MAX_NOTIFICATION_HISTORY {
        history.truncate(MAX_NOTIFICATION_HISTORY);
    }
}

pub(in crate::telemetry_dashboard) fn notification_identity(
    n: &PersistentNotification,
) -> DismissedNotification {
    DismissedNotification {
        id: n.id,
        timestamp_ms: n.timestamp_ms,
    }
}

#[cfg(test)]
mod notification_replay_tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod notification_owner_tests;

pub(in crate::telemetry_dashboard) fn notification_visible_on_snapshot(
    n: &PersistentNotification,
    seen: &HashSet<DismissedNotification>,
    dismissed: &HashSet<DismissedNotification>,
    live_event: bool,
) -> bool {
    let identity = notification_identity(n);
    live_event && !dismissed.contains(&identity) && !seen.contains(&identity)
}

pub(in crate::telemetry_dashboard) fn apply_notifications_snapshot(
    incoming: Vec<PersistentNotification>,
    notifications: Signal<Vec<PersistentNotification>>,
    notification_history: Signal<Vec<PersistentNotification>>,
    dismissed_notifications: Signal<Vec<DismissedNotification>>,
    unread_notification_ids: Signal<Vec<u64>>,
    live_event: bool,
) {
    let mut notification_history = notification_history;
    let mut notifications = notifications;
    let mut dismissed_notifications = dismissed_notifications;
    let mut unread_notification_ids = unread_notification_ids;

    // Always keep local history of all notifications (active + dismissed).
    let mut history = { notification_history.read().clone() };
    merge_notification_history(&mut history, &incoming);
    notification_history.set(history);

    // Snapshots restore state; they are not new events. Scope replay tracking to
    // the backend and include the timestamp because IDs restart with the server.
    let seen_key = format!("gs_notification_seen_v1:{}", UrlConfig::base_http());
    let seen: HashSet<DismissedNotification> = persist::get_string(&seen_key)
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    let dismissed: HashSet<_> = dismissed_notifications.read().iter().copied().collect();
    let mut unique = HashSet::new();
    let mut active: Vec<PersistentNotification> = notifications
        .read()
        .iter()
        .filter(|n| !dismissed.contains(&notification_identity(n)))
        .cloned()
        .collect();
    active.extend(
        incoming
            .iter()
            .filter(|n| unique.insert(notification_identity(n)))
            .filter(|n| notification_visible_on_snapshot(n, &seen, &dismissed, live_event))
            .cloned(),
    );
    let mut remembered = seen.clone();
    remembered.extend(incoming.iter().map(notification_identity));
    if remembered != seen {
        let mut remembered: Vec<_> = remembered.into_iter().collect();
        remembered.sort_by_key(|n| std::cmp::Reverse(n.timestamp_ms));
        remembered.truncate(MAX_NOTIFICATION_HISTORY);
        if let Ok(raw) = serde_json::to_string(&remembered) {
            persist::set_string(&seen_key, &raw);
        }
    }
    active.sort_by_key(|n| n.timestamp_ms);
    let mut dismissed_ids = dismissed_notifications.read().clone();
    let mut dismissed_changed = false;

    // Keep only latest N active notifications and auto-dismiss oldest overflow.
    if active.len() > MAX_ACTIVE_NOTIFICATIONS {
        let overflow = active.len() - MAX_ACTIVE_NOTIFICATIONS;
        let overflow_items: Vec<DismissedNotification> = active
            .iter()
            .take(overflow)
            .map(|n| DismissedNotification {
                id: n.id,
                timestamp_ms: n.timestamp_ms,
            })
            .collect();
        for item in overflow_items {
            if !dismissed_ids.contains(&item) {
                dismissed_ids.push(item);
                dismissed_changed = true;
            }
        }
        active = active.split_off(overflow);
    }
    if dismissed_changed {
        dismissed_ids.sort_by_key(|x| (x.id, x.timestamp_ms));
        dismissed_notifications.set(dismissed_ids.clone());
        persist_dismissed_notifications(&dismissed_ids);
    }

    let prev_ids: HashSet<u64> = { notifications.read().iter().map(|n| n.id).collect() };
    notifications.set(active.clone());

    let mut unread: HashSet<u64> = unread_notification_ids.read().iter().copied().collect();
    let active_ids: HashSet<u64> = active.iter().map(|n| n.id).collect();
    unread.retain(|id| active_ids.contains(id));
    for n in &active {
        if !prev_ids.contains(&n.id) && !seen.contains(&notification_identity(n)) {
            unread.insert(n.id);
        }
    }
    let mut unread_vec: Vec<u64> = unread.into_iter().collect();
    unread_vec.sort_unstable();
    let unread_snapshot = unread_notification_ids.read().clone();
    if unread_snapshot != unread_vec {
        unread_notification_ids.set(unread_vec);
    }

    // Auto-dismiss new visible notifications after timeout.
    for n in active {
        if prev_ids.contains(&n.id) {
            continue;
        }
        let id = n.id;
        let ts = n.timestamp_ms;
        let mut notifications = notifications;
        let mut dismissed_notifications = dismissed_notifications;
        spawn_with_signal_owner(notifications, async move {
            #[cfg(target_arch = "wasm32")]
            gloo_timers::future::TimeoutFuture::new(NOTIFICATION_AUTO_DISMISS_MS).await;

            #[cfg(not(target_arch = "wasm32"))]
            tokio::time::sleep(std::time::Duration::from_millis(
                NOTIFICATION_AUTO_DISMISS_MS as u64,
            ))
            .await;

            let still_visible = { notifications.read().iter().any(|x| x.id == id) };
            if !still_visible {
                return;
            }

            let mut v = { notifications.read().clone() };
            v.retain(|x| x.id != id);
            notifications.set(v);

            let mut ids = { dismissed_notifications.read().clone() };
            let item = DismissedNotification {
                id,
                timestamp_ms: ts,
            };
            if !ids.contains(&item) {
                ids.push(item);
                ids.sort_by_key(|x| (x.id, x.timestamp_ms));
                dismissed_notifications.set(ids.clone());
                persist_dismissed_notifications(&ids);
            }
        });
    }
}

pub(in crate::telemetry_dashboard) fn apply_messages_snapshot(
    incoming: Vec<PersistentNotification>,
    message_history: Signal<Vec<PersistentNotification>>,
) {
    let mut message_history = message_history;
    let mut history = incoming;
    history.sort_by_key(|n| -n.timestamp_ms);
    if history.len() > MAX_MESSAGE_HISTORY {
        history.truncate(MAX_MESSAGE_HISTORY);
    }
    message_history.set(history);
}
