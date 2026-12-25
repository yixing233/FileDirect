#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod catalog;
mod desktop;
mod organize;
#[cfg(windows)]
mod recovery;
mod service;
mod updates;
mod watcher;
use std::sync::Mutex;
use tauri::Manager;

fn main() {
    let context = tauri::generate_context!();
    // Native Messaging starts one short-lived process per request. It must not
    // reach the single-instance plugin or open another window.
    #[cfg(windows)]
    if service::browser::serve(&context.config().identifier) {
        return;
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if !desktop::background(args) {
                desktop::show(app);
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" && window.hide().is_ok() {
                    api.prevent_close();
                }
            }
        })
        .setup(|app| {
            let service = service::Service::open(&app.path().app_config_dir()?)
                .map_err(std::io::Error::other)?;
            app.manage(Mutex::new(service));
            app.state::<Mutex<service::Service>>()
                .lock()
                .expect("service setup")
                .restore(app.handle());
            desktop::setup(app)?;
            #[cfg(windows)]
            recovery::setup(app)?;
            service::start_updates(app.handle().clone());
            if !desktop::background(std::env::args()) {
                desktop::show(app.handle());
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            desktop::autostart,
            desktop::set_autostart,
            service::available_presets,
            service::check_rules,
            service::set_auto_update,
            service::library,
            service::list_subfolders,
            service::pick_folder,
            service::update_folder,
            service::browser::configure_browser,
            service::browser::browser_info,
            updates::check_version,
            updates::install_version,
            service::preview,
            service::organize
        ])
        .build(context)
        .expect("failed to launch FileDirect")
        .run(|_app, _event| {
            #[cfg(windows)]
            recovery::on_event(_app, _event);
        });
}
