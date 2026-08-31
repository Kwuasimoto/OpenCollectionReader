mod collection;
mod logs;
mod models;
mod pipeline;
mod review;

use tauri_plugin_log::{RotationStrategy, Target, TargetKind, TimezoneStrategy};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(log::LevelFilter::Info)
                .level_for("opencollectionreader_lib", log::LevelFilter::Debug)
                .level_for("ocr_core", log::LevelFilter::Debug)
                .timezone_strategy(TimezoneStrategy::UseLocal)
                .max_file_size(5_000_000)
                .rotation_strategy(RotationStrategy::KeepOne)
                // `.targets()` replaces the plugin's defaults; `.target()` would
                // append to them and log every line twice.
                .targets([
                    Target::new(TargetKind::Stdout),
                    Target::new(TargetKind::LogDir {
                        file_name: Some(logs::FILE_STEM.into()),
                    }),
                ])
                .build(),
        )
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .on_window_event(|window, event| {
            // Minimize sends the app to the tray: hide the window, and
            // unminimize while hidden so Show restores it normally.
            // Scanning keeps running either way.
            if let tauri::WindowEvent::Resized(_) = event {
                if window.is_minimized().unwrap_or(false) {
                    let _ = window.unminimize();
                    let _ = window.hide();
                }
            }
        })
        .manage(pipeline::PipelineState::default())
        .manage(review::ReviewState::default())
        .invoke_handler(tauri::generate_handler![
            logs::log_tail,
            logs::log_path,
            logs::log_test,
            pipeline::pipeline_start,
            pipeline::pipeline_stop,
            pipeline::pipeline_running,
            pipeline::default_output_path,
            pipeline::rejects_dir,
            pipeline::samples_dir,
            review::samples_list,
            review::sample_draft,
            review::sample_label_save,
            review::sample_delete,
            review::review_vocab,
            collection::collection_load,
            models::models_status,
            models::model_install,
            models::model_remove,
            models::preselected_games,
        ])
        .setup(|app| {
            use tauri::Manager;
            if let Some(window) = app.get_webview_window("main") {
                remove_focus_border(&window);
            }
            setup_tray(app)?;
            log::info!("OpenCollectionReader started");
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

/// Tray icon with Show / Quit; double-click restores the window. The
/// minimize button hides to here (see `on_window_event`); the close
/// button still quits.
fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    use tauri::Manager;
    use tauri::menu::{Menu, MenuItem};
    use tauri::tray::{TrayIconBuilder, TrayIconEvent};

    fn show_window(app: &tauri::AppHandle) {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.show();
            let _ = window.set_focus();
        }
    }

    let show = MenuItem::with_id(app, "show", "Show", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &quit])?;
    let mut tray = TrayIconBuilder::with_id("main")
        .menu(&menu)
        .tooltip("OpenCollectionReader")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "show" => show_window(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if matches!(event, TrayIconEvent::DoubleClick { .. }) {
                show_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

/// Windows paints undecorated windows with an accent-coloured focus border
/// on focus (DWMWA_BORDER_COLOR follows the OS theme and fights the app
/// theme), so it is removed once at startup. The drop shadow stays.
fn remove_focus_border(window: &tauri::WebviewWindow) {
    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: *mut core::ffi::c_void,
            attr: u32,
            value: *const core::ffi::c_void,
            size: u32,
        ) -> i32;
    }
    const DWMWA_BORDER_COLOR: u32 = 34;
    /// COLORREF (0x00BBGGRR) of the app's surface-0 `#0a0e16`. Painting the
    /// border in the app's own ground beats COLOR_NONE: with NONE some
    /// Windows builds still draw the top resize hairline in the theme
    /// colour; an explicit colour covers every edge, focused or not.
    const SURFACE_0: u32 = 0x0016_0E0A;
    let Ok(hwnd) = window.hwnd() else {
        return;
    };
    let color = SURFACE_0;
    let rc = unsafe { DwmSetWindowAttribute(hwnd.0, DWMWA_BORDER_COLOR, (&raw const color).cast(), 4) };
    if rc != 0 {
        log::warn!("could not remove the window focus border (HRESULT {rc:#x})");
    }
}
