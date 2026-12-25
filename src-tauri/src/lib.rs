mod command;
mod ffmpeg;
mod models;
mod probe;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{Manager, RunEvent};

#[derive(Default)]
pub struct AppState {
    pub ffmpeg: ffmpeg::FFmpegProcessor,
    /// Pris pendant un export ou un apercu.
    pub job: Mutex<()>,
    pub cancel: AtomicBool,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_shell::init())
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            ffmpeg::check_dependencies,
            ffmpeg::detect_gpu_encoder,
            ffmpeg::get_duration,
            ffmpeg::get_durations_parallel,
            ffmpeg::get_gpu_info,
            ffmpeg::export_project,
            ffmpeg::create_preview,
            ffmpeg::play_preview,
            ffmpeg::cancel_export,
            models::save_project,
            models::load_project,
            models::path_exists,
            models::get_config,
            models::set_config,
        ])
        .build(tauri::generate_context!())
        .expect("Erreur lors du lancement de l'application")
        .run(|app, event| {
            if let RunEvent::Exit = event {
                stop_current_job(&app.state::<AppState>());
            }
        });
}

/// Arrete ffmpeg avec l'application, sinon il continuerait seul en arriere-plan.
fn stop_current_job(state: &AppState) {
    state.cancel.store(true, Ordering::SeqCst);
    for _ in 0..30 {
        if state.job.try_lock().is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}
