//! NetworthDB for Linux: the shared shell (`packages/native`) in one window. A second start brings
//! the running window forward, since two processes must not write to one database.

use std::process::ExitCode;

#[cfg(target_os = "linux")]
use networthdb_statements::{STATEMENT_WORKER_ARG, enable_statement_worker, run_statement_worker};
use tauri::Manager;

fn main() -> ExitCode {
    #[cfg(target_os = "linux")]
    {
        if std::env::args_os()
            .nth(1)
            .is_some_and(|argument| argument == STATEMENT_WORKER_ARG)
        {
            return run_statement_worker();
        }
        enable_statement_worker("/proc/self/exe".into());
    }

    // First of all, so that a second start ends before it opens anything.
    let builder =
        tauri::Builder::default().plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("main") {
                // The window stays where it is when the system refuses.
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }));
    networthdb_native::configure(builder, "NetworthDB for Linux")
        .run(tauri::generate_context!())
        .expect("the Tauri runtime starts with the bundled configuration");
    ExitCode::SUCCESS
}
