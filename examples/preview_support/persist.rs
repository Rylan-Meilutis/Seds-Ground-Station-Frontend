//! Preview stand-in for the dashboard's `persist`: browser `localStorage` on
//! the web (so a preview remembers like the app does), memory elsewhere.
#![allow(dead_code)]
use std::sync::atomic::{AtomicU64, Ordering};

static GENERATION: AtomicU64 = AtomicU64::new(0);

pub(crate) fn generation() -> u64 {
    GENERATION.load(Ordering::Acquire)
}

#[cfg(target_arch = "wasm32")]
fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

#[cfg(not(target_arch = "wasm32"))]
thread_local! {
    static MEMORY: std::cell::RefCell<std::collections::HashMap<String, String>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

pub fn get_string(key: &str) -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        storage()?.get_item(key).ok().flatten()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        MEMORY.with(|m| m.borrow().get(key).cloned())
    }
}

pub fn set_string(key: &str, value: &str) {
    #[cfg(target_arch = "wasm32")]
    if let Some(storage) = storage() {
        let _ = storage.set_item(key, value);
    }
    #[cfg(not(target_arch = "wasm32"))]
    MEMORY.with(|m| {
        m.borrow_mut().insert(key.to_owned(), value.to_owned());
    });
}

pub fn remove_prefix(prefix: &str) {
    GENERATION.fetch_add(1, Ordering::AcqRel);
    #[cfg(target_arch = "wasm32")]
    if let Some(storage) = storage() {
        let len = storage.length().unwrap_or(0);
        let keys: Vec<String> = (0..len)
            .filter_map(|i| storage.key(i).ok().flatten())
            .filter(|key| key.starts_with(prefix))
            .collect();
        for key in keys {
            let _ = storage.remove_item(&key);
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    MEMORY.with(|m| m.borrow_mut().retain(|key, _| !key.starts_with(prefix)));
}
