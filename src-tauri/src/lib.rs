mod collection;
mod logs;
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
        ])
        .setup(|app| {
            use tauri::Manager;
            if let Some(window) = app.get_webview_window("main") {
                remove_focus_border(&window);
            }
            log::info!("OpenCollectionReader started");
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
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
