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
        .setup(|_app| {
            log::info!("OpenCollectionReader started");
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
