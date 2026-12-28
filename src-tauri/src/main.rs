//! Boncuk: a screen and voice recorder that hangs from the notch.
// No black window behind the app on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(target_os = "macos")]
extern crate boncuk_mac as boncuk_host;
#[cfg(windows)]
extern crate boncuk_win as boncuk_host;

mod app;
mod commands;
mod count;
mod library;
mod queue;
mod render;
mod stage;
#[cfg(all(debug_assertions, target_os = "macos"))]
mod trial;
mod update;
mod voice;

fn main() {
    let builder = tauri::Builder::default();
    // It starts with the Mac, behind whatever the person is doing.
    #[cfg(target_os = "macos")]
    let builder = builder.activate_ignoring_other_apps(false);
    // Windows starts the app again for every file that is opened with it. The one that
    // already runs takes the file, and the new one ends.
    #[cfg(windows)]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|handle, args, _| {
        let files = app::files_in(args.into_iter().skip(1));
        if files.is_empty() { app::App::of(handle).open_from_icon() } else { app::App::open_files(handle, files) }
    }));
    builder
        .plugin(app::shortcuts())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(commands::all())
        .setup(|tauri| app::App::start(tauri).map_err(Into::into))
        .on_window_event(|window, event| match event {
            tauri::WindowEvent::Destroyed => commands::window_closed(window),
            tauri::WindowEvent::Focused(focused) => commands::window_focused(window, *focused),
            _ => {}
        })
        .build(tauri::generate_context!())
        .expect("Boncuk could not start")
        .run(|handle, event| match event {
            // The bead stays when the last ordinary window is closed.
            tauri::RunEvent::ExitRequested { api, code: None, .. } => api.prevent_exit(),
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Opened { urls } => {
                app::App::open_files(handle, urls.iter().filter_map(|url| url.to_file_path().ok()).collect())
            }
            tauri::RunEvent::Exit => app::App::of(handle).close(),
            _ => {}
        });
}
