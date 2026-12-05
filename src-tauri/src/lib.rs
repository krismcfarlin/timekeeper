mod cloud;
mod db;
mod sync;
use tauri::{
    image::Image,
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::TrayIconBuilder,
    AppHandle, Emitter, Manager,
};
use tauri_plugin_shell::ShellExt;

const TRAY_ICON: &[u8] = include_bytes!("../icons/tray-icon.png");

#[cfg(test)]
mod tray_icon_tests {
    use super::*;

    #[test]
    fn menu_bar_clock_fills_the_icon_without_an_outer_frame() {
        let source = include_str!("../icons/tray-icon.svg");
        assert!(!source.contains("<rect"), "do not frame the clock");
        let image = Image::from_bytes(TRAY_ICON).expect("valid tray PNG");
        let middle = &image.rgba()[22 * 44 * 4..23 * 44 * 4];
        let visible: Vec<_> = middle
            .chunks_exact(4)
            .enumerate()
            .filter(|(_, pixel)| pixel[3] > 128)
            .map(|(x, _)| x)
            .collect();
        assert!(visible.last().unwrap() - visible.first().unwrap() >= 34);
    }

    #[test]
    fn menu_bar_mark_has_transparent_background_and_monochrome_strokes() {
        let image = Image::from_bytes(TRAY_ICON).expect("valid tray PNG");
        assert_eq!((image.width(), image.height()), (44, 44));
        let pixels = image.rgba();
        assert_eq!(pixels[3], 0, "background must be transparent");
        assert!(
            pixels.chunks_exact(4).any(|p| p[3] > 0),
            "mark must be visible"
        );
        assert!(
            pixels
                .chunks_exact(4)
                .all(|p| p[3] == 0 || p[..3] == [0, 0, 0]),
            "template strokes must be black"
        );
        let transparent = pixels.chunks_exact(4).filter(|p| p[3] == 0).count();
        assert!(transparent > 44 * 44 / 2, "do not fill the logo background");
    }
}

fn build_tray_menu(
    app: &AppHandle,
    running: bool,
    paused: bool,
) -> tauri::Result<Menu<tauri::Wry>> {
    let toggle_label = if running && !paused {
        "⏸  Pause"
    } else {
        "▶  Resume"
    };
    let toggle_enabled = running || paused;
    let toggle = MenuItem::with_id(app, "toggle", toggle_label, toggle_enabled, None::<&str>)?;
    let stop = MenuItem::with_id(app, "stop", "⏹  Stop", running || paused, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let show = MenuItem::with_id(app, "show", "Show Timekeeper", true, None::<&str>)?;
    let quit = PredefinedMenuItem::quit(app, Some("Quit"))?;
    Menu::with_items(app, &[&toggle, &stop, &sep, &show, &quit])
}

#[tauri::command]
fn update_tray_title(
    app: AppHandle,
    client: String,
    elapsed: String,
    running: bool,
    paused: bool,
) -> tauri::Result<()> {
    if let Some(tray) = app.tray_by_id("main") {
        let title = if running || paused {
            let icon = if paused { "⏸" } else { "⏱" };
            format!("{}  {}  {}", client, elapsed, icon)
        } else {
            String::new()
        };
        tray.set_title(Some(&title))?;
    }
    Ok(())
}

#[tauri::command]
fn update_tray_menu(app: AppHandle, running: bool, paused: bool) -> tauri::Result<()> {
    if let Some(tray) = app.tray_by_id("main") {
        let menu = build_tray_menu(&app, running, paused)?;
        tray.set_menu(Some(menu))?;
    }
    Ok(())
}

#[tauri::command]
fn open_print_preview(app: AppHandle, html: String) -> Result<(), String> {
    let tmp = std::env::temp_dir().join("timekeeper_invoice.html");
    std::fs::write(&tmp, html).map_err(|e| e.to_string())?;
    app.shell()
        .open(tmp.to_str().unwrap(), None)
        .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .invoke_handler(tauri::generate_handler![
            cloud::cloud_command,
            update_tray_title,
            update_tray_menu,
            open_print_preview,
            db::auth_status,
            db::setup_owner_password,
            db::login,
            db::logout,
            db::list_clients,
            db::create_client,
            db::update_client,
            db::set_client_archived,
            db::list_projects,
            db::create_project,
            db::update_project,
            db::set_project_active,
            db::list_tasks,
            db::create_task,
            db::delete_task,
            db::list_time_entries,
            db::create_time_entry,
            db::update_time_entry,
            db::delete_time_entry,
            db::list_invoices,
            db::update_invoice_status,
            db::delete_invoice,
            db::get_last_invoice_number,
            db::get_invoice_detail,
            db::list_uninvoiced_time,
            db::save_invoice
        ])
        .setup(|app| {
            let app_data_dir = app
                .path()
                .app_data_dir()
                .expect("Failed to get app data dir");
            let db_path = app_data_dir.join("traildepot/data/main.db");
            db::ensure_db_ready(&db_path).expect("Failed to prepare local database");
            app.manage(db::AppState::new(db_path));
            app.manage(cloud::CloudState::default());

            // Set up menu bar tray
            let menu = build_tray_menu(app.handle(), false, false)?;
            let icon = Image::from_bytes(TRAY_ICON)?;

            let app_handle = app.handle().clone();
            TrayIconBuilder::with_id("main")
                .icon(icon)
                .icon_as_template(cfg!(target_os = "macos"))
                .menu(&menu)
                .on_menu_event(move |_tray, event| match event.id.as_ref() {
                    "toggle" => {
                        let _ = app_handle.emit("tray-action", "toggle");
                    }
                    "stop" => {
                        let _ = app_handle.emit("tray-action", "stop");
                    }
                    "show" => {
                        if let Some(w) = app_handle.get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }
                    _ => {}
                })
                .build(app)?;

            // Hide to tray on window close instead of quitting
            if let Some(window) = app.get_webview_window("main") {
                let w = window.clone();
                window.on_window_event(move |event| {
                    if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        let _ = w.emit("sync-before-hide", ());
                        let _ = w.hide();
                    }
                });
            }

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("Error running Timekeeper");
}
