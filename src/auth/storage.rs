//! Stored sessions per host.
use super::*;

#[cfg(target_arch = "wasm32")]
pub(super) fn read_storage_store() -> StoredAuthSessionStore {
    let raw = web_sys::window()
        .and_then(|window| window.local_storage().ok().flatten())
        .and_then(|storage| storage.get_item(AUTH_STORAGE_KEY).ok().flatten());
    parse_storage_store(raw.as_deref())
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn read_storage_store() -> StoredAuthSessionStore {
    let path = auth_storage_path();
    let raw = match std::fs::read_to_string(path) {
        Ok(raw) => Some(raw),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => {
            crate::native_storage::report_error("read remembered sessions", &error);
            None
        }
    };
    parse_storage_store(raw.as_deref())
}

#[cfg(target_arch = "wasm32")]
pub(super) fn write_storage_store(store: &StoredAuthSessionStore) {
    if let Some(window) = web_sys::window()
        && let Ok(Some(storage)) = window.local_storage()
    {
        if store.entries.is_empty() {
            let _ = storage.remove_item(AUTH_STORAGE_KEY);
        } else if let Ok(raw) = serde_json::to_string(store) {
            let _ = storage.set_item(AUTH_STORAGE_KEY, &raw);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn write_storage_store(store: &StoredAuthSessionStore) {
    let path = auth_storage_path();
    let result = if store.entries.is_empty() {
        crate::native_storage::remove_durable(&path)
    } else {
        serde_json::to_vec_pretty(store)
            .map_err(std::io::Error::other)
            .and_then(|raw| crate::native_storage::atomic_write(&path, &raw))
    };
    if let Err(error) = result {
        crate::native_storage::report_error("save remembered sessions", &error);
    }
}

pub(super) fn read_storage_session(host_scope: &str) -> Option<StoredAuthSession> {
    if host_scope.is_empty() {
        return None;
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _file_lock = match crate::native_storage::transaction_lock(&auth_storage_path()) {
        Ok(lock) => lock,
        Err(error) => {
            crate::native_storage::report_error("lock remembered sessions", &error);
            return None;
        }
    };
    let mut store = read_storage_store();
    if let Some(entry) = store
        .entries
        .iter_mut()
        .find(|entry| entry.host_scope == host_scope)
    {
        entry.updated_at_ms = now_ms();
        let session = entry.session.clone();
        prune_store(&mut store);
        write_storage_store(&store);
        return Some(session);
    }
    if let Some(entry) = store
        .entries
        .iter_mut()
        .find(|entry| entry.host_scope.is_empty())
    {
        entry.host_scope = host_scope.to_string();
        entry.updated_at_ms = now_ms();
        let session = entry.session.clone();
        prune_store(&mut store);
        write_storage_store(&store);
        return Some(session);
    }
    None
}

pub(super) fn write_storage_session(host_scope: &str, session: Option<&StoredAuthSession>) {
    if host_scope.is_empty() {
        return;
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _file_lock = match crate::native_storage::transaction_lock(&auth_storage_path()) {
        Ok(lock) => lock,
        Err(error) => {
            crate::native_storage::report_error("lock remembered sessions", &error);
            return;
        }
    };
    let mut store = read_storage_store();
    store.entries.retain(|entry| entry.host_scope != host_scope);
    if let Some(session) = session {
        store.entries.push(StoredAuthSessionEntry {
            host_scope: host_scope.to_string(),
            session: session.clone(),
            updated_at_ms: now_ms(),
        });
    }
    prune_store(&mut store);
    write_storage_store(&store);
}

pub(super) fn clear_storage_session_for_host(host_scope: &str) {
    if host_scope.is_empty() {
        return;
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _file_lock = match crate::native_storage::transaction_lock(&auth_storage_path()) {
        Ok(lock) => lock,
        Err(error) => {
            crate::native_storage::report_error("lock remembered sessions", &error);
            return;
        }
    };
    let mut store = read_storage_store();
    let original_len = store.entries.len();
    store.entries.retain(|entry| entry.host_scope != host_scope);
    if store.entries.len() != original_len {
        write_storage_store(&store);
    }
}

pub(super) fn prune_store(store: &mut StoredAuthSessionStore) {
    store.entries.sort_by_key(|entry| entry.updated_at_ms);
    if store.entries.len() > AUTH_STORAGE_LIMIT {
        let drop_count = store.entries.len() - AUTH_STORAGE_LIMIT;
        store.entries.drain(0..drop_count);
    }
}

pub(super) fn parse_storage_store(raw: Option<&str>) -> StoredAuthSessionStore {
    let Some(raw) = raw else {
        return StoredAuthSessionStore::default();
    };
    serde_json::from_str::<StoredAuthSessionStore>(raw)
        .or_else(|_| {
            serde_json::from_str::<StoredAuthSession>(raw).map(|session| StoredAuthSessionStore {
                entries: vec![StoredAuthSessionEntry {
                    host_scope: String::new(),
                    session,
                    updated_at_ms: now_ms(),
                }],
            })
        })
        .unwrap_or_default()
}

pub(super) fn current_host_scope() -> String {
    CURRENT_HOST_SCOPE
        .lock()
        .ok()
        .and_then(|scope| scope.clone())
        .unwrap_or_default()
}

#[cfg(target_arch = "wasm32")]
pub(super) fn host_scope_for_base(base: &str) -> String {
    let mut scope = base.trim().trim_end_matches('/').to_ascii_lowercase();
    if scope.is_empty()
        && let Some(window) = web_sys::window()
        && let Ok(origin) = window.location().origin()
    {
        scope = origin.trim().trim_end_matches('/').to_ascii_lowercase();
    }
    scope
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn host_scope_for_base(base: &str) -> String {
    base.trim().trim_end_matches('/').to_ascii_lowercase()
}

pub(super) fn now_ms() -> u64 {
    #[cfg(target_arch = "wasm32")]
    {
        js_sys::Date::now().max(0.0) as u64
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn auth_storage_path() -> std::path::PathBuf {
    auth_storage_dir().join("auth_session.json")
}

#[cfg(all(not(target_arch = "wasm32"), target_os = "android"))]
pub(super) fn auth_storage_dir() -> std::path::PathBuf {
    crate::native_storage::android_files_dir()
        .map(|path| path.join("gs26"))
        .unwrap_or_else(fallback_auth_storage_dir)
}

#[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
pub(super) fn auth_storage_dir() -> std::path::PathBuf {
    fallback_auth_storage_dir()
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn fallback_auth_storage_dir() -> std::path::PathBuf {
    crate::native_storage::fallback_data_dir().join("gs26")
}
