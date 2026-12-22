//! NetworthDB for Android: the shared shell (`packages/native`) in the app's activity.

/// The activity starts the app through the JNI entry point that Tauri generates.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    networthdb_native::configure(tauri::Builder::default(), "NetworthDB for Android")
        .run(tauri::generate_context!())
        .expect("the Tauri runtime starts with the bundled configuration");
}
