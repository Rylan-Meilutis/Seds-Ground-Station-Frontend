#[cfg(all(not(target_arch = "wasm32"), target_os = "android"))]
/// Resolves the Android app-private files directory through JNI.
pub(crate) fn android_files_dir() -> Option<std::path::PathBuf> {
    android_context_dir(false)
}

#[cfg(all(not(target_arch = "wasm32"), target_os = "android"))]
/// Resolves the Android app-private cache directory through JNI.
pub(crate) fn android_cache_dir() -> Option<std::path::PathBuf> {
    android_context_dir(true)
}

#[cfg(all(not(target_arch = "wasm32"), target_os = "android"))]
fn android_context_dir(cache: bool) -> Option<std::path::PathBuf> {
    use ::jni::objects::{JObject, JString};
    use ::jni::{JavaVM, jni_sig, jni_str};
    use ndk_context::android_context;

    let ctx = android_context();
    let vm = unsafe { JavaVM::from_raw(ctx.vm().cast()) };
    vm.attach_current_thread(|env| -> ::jni::errors::Result<std::path::PathBuf> {
        let context = unsafe { JObject::from_raw(env, ctx.context().cast()) };

        let method = if cache {
            jni_str!("getCacheDir")
        } else {
            jni_str!("getFilesDir")
        };
        let files_dir = env
            .call_method(&context, method, jni_sig!("()Ljava/io/File;"), &[])?
            .l()?;
        let path_obj = env
            .call_method(
                &files_dir,
                jni_str!("getAbsolutePath"),
                jni_sig!("()Ljava/lang/String;"),
                &[],
            )?
            .l()?;
        let path = env.as_cast::<JString>(&path_obj)?.try_to_string(env)?;

        let _ = context.into_raw();
        Ok(std::path::PathBuf::from(path))
    })
    .ok()
}

#[cfg(not(target_arch = "wasm32"))]
mod file;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use file::{atomic_write, remove_durable, transaction_lock};

/// Desktop data root when the platform gives no app-private directory.
/// Unit tests never use the operator's real one: they persist fixture station
/// addresses and sessions, and concurrent test processes must not see each
/// other's. A test child that was handed its own temporary `XDG_DATA_HOME`
/// keeps it (restart tests share one across children); otherwise each test
/// process gets a private directory under `<temp>/gs26-frontend-tests/`.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn fallback_data_dir() -> std::path::PathBuf {
    #[cfg(test)]
    {
        let temp = std::env::temp_dir();
        std::env::var_os("XDG_DATA_HOME")
            .map(std::path::PathBuf::from)
            .filter(|dir| dir.starts_with(&temp))
            .unwrap_or_else(|| {
                temp.join("gs26-frontend-tests")
                    .join(std::process::id().to_string())
            })
    }
    #[cfg(not(test))]
    {
        dirs::data_local_dir()
            .or_else(dirs::data_dir)
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| ".".into()))
    }
}

/// Where the native apps keep the station's map tiles: the platform's cache
/// directory, which survives app restarts and reboots (the OS may empty it
/// when storage runs low). `~/.cache/gs26/tile-cache` on Linux,
/// `~/Library/Caches/gs26/tile-cache` on macOS and iOS (the app container's),
/// `%LOCALAPPDATA%\gs26\tile-cache` on Windows and the app's cache directory
/// on Android. Unit tests use a private temporary directory.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn tile_cache_root() -> std::path::PathBuf {
    #[cfg(test)]
    {
        std::env::temp_dir()
            .join("gs26-frontend-tests")
            .join(std::process::id().to_string())
            .join("tile-cache")
    }
    #[cfg(all(not(test), target_os = "android"))]
    {
        android_cache_dir()
            .map(|dir| dir.join("gs26-tile-cache"))
            .unwrap_or_else(legacy_tile_cache_root)
    }
    #[cfg(all(not(test), not(target_os = "android")))]
    {
        dirs::cache_dir()
            .map(|dir| dir.join("gs26").join("tile-cache"))
            .unwrap_or_else(legacy_tile_cache_root)
    }
}

/// The tile cache of earlier builds, in the temporary directory (emptied on
/// reboot on many systems). Cleared together with the current one.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn legacy_tile_cache_root() -> std::path::PathBuf {
    std::env::temp_dir().join("gs26-tile-cache")
}

/// Report the operation and OS error category only, never stored values/tokens.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn report_error(operation: &'static str, error: &std::io::Error) {
    crate::debug_log::append(&format!("[storage] {operation} failed: {:?}", error.kind()));
}
