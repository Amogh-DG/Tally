pub mod client;
pub mod commands;
pub mod dates;
pub mod export;

pub use commands::*;

pub fn run() {
    tauri::Builder::default()
        // Two windows would overwrite each other's to-do list, so a second start shows the first one.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            use tauri::Manager;
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { .. } | tauri::WindowEvent::Destroyed = event {
                use tauri::Manager;
                window.app_handle().exit(0);
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_day,
            get_range_hours,
            get_category_times,
            get_sites,
            search,
            export_json,
            get_settings,
            set_settings,
            get_todos,
            save_todos,
            get_focus,
            start_focus,
            stop_focus,
            get_focus_stats,
            server_status
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
