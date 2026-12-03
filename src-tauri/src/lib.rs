//! Thin Tauri shell: one `call` command forwards to aim-core's `Session`,
//! the same entry point the dev server uses.

use std::sync::Arc;

use aim_core::{Paths, Session};
use serde_json::Value;
use tauri::Manager;

/// Async so Tauri keeps it off the main thread; downloads and extraction take seconds.
#[tauri::command]
async fn call(
    session: tauri::State<'_, Arc<Session>>,
    command: String,
    args: Value,
) -> Result<Value, String> {
    let session = Arc::clone(&session);
    tauri::async_runtime::spawn_blocking(move || {
        session
            .handle(&command, args)
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("command failed: {error}"))?
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let paths = Paths::from_environment(app.path().app_data_dir()?)?;
            app.manage(Arc::new(Session::open(paths)));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![call])
        .run(tauri::generate_context!())
        .expect("error while running the Tauri application");
}
