//! The Tauri shell both apps share: Linux (`apps/dap`) and Android (`apps/apk`).
//!
//! Each app is one window with the production build of the web app. The page makes no network
//! requests of its own: every API call comes through [`api`] to `networthdb-device`, which answers
//! it or sends it to the server. The window only ever shows the bundled app (`navigation.rs`), and
//! downloads go through the system's save dialog (`files.rs`).

mod api;
mod files;
mod ipc;
mod navigation;
mod secrets;

use std::path::PathBuf;
use std::sync::Arc;

use networthdb_device::{Device, Options};
use tauri::Manager;

use crate::secrets::SystemSecrets;

/// Where Thunderbird keeps its mails. Android apps cannot read each other's.
fn mail_folder(app: &tauri::App) -> Option<PathBuf> {
    let home = app.path().home_dir().ok()?;
    ["snap/thunderbird/common/.thunderbird", ".thunderbird"]
        .map(|folder| home.join(folder))
        .into_iter()
        .find(|folder| cfg!(target_os = "linux") && folder.is_dir())
}

/// Adds what both apps share. `name` is how the app shows in the list of sessions.
pub fn configure(
    builder: tauri::Builder<tauri::Wry>,
    name: &'static str,
) -> tauri::Builder<tauri::Wry> {
    builder
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(navigation::init())
        .setup(move |app| {
            let folder = app.path().app_local_data_dir()?;
            // Its tasks run on the runtime of the app.
            let options = Options {
                folder,
                name,
                secrets: Arc::new(SystemSecrets::new()),
                mail_folder: mail_folder(app),
            };
            let device = tauri::async_runtime::block_on(async { Device::open(options) })?;
            app.manage(device);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![api::api, files::save_file])
}
