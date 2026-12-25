//! Boncuk: a screen and voice recorder that hangs from the notch.

mod app;
mod commands;
mod library;
mod render;
mod stage;
#[cfg(debug_assertions)]
mod trial;
mod update;
mod voice;

fn main() {
    tauri::Builder::default()
        // It starts with the Mac, behind whatever the person is doing.
        .activate_ignoring_other_apps(false)
        .plugin(app::shortcuts())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(commands::all())
        .setup(|tauri| app::App::start(tauri).map_err(Into::into))
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Destroyed = event {
                commands::window_closed(window);
            }
        })
        .build(tauri::generate_context!())
        .expect("Boncuk could not start")
        .run(|handle, event| match event {
            // The bead stays when the last ordinary window is closed.
            tauri::RunEvent::ExitRequested { api, code: None, .. } => api.prevent_exit(),
            tauri::RunEvent::Opened { urls } => {
                app::App::open_files(handle, urls.iter().filter_map(|url| url.to_file_path().ok()).collect())
            }
            tauri::RunEvent::Exit => app::App::of(handle).close(),
            _ => {}
        });
}
