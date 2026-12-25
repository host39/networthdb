//! The commands of the shell get permissions like those of a plugin, so the capability grants each
//! one by name.

fn main() {
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(&["api", "save_file"])),
    )
    .expect("the Tauri build script runs");
}
