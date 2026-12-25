use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock, TryLockError};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::command::{has_extension, Montage, VideoEncoder};
use crate::models::Project;
use crate::probe::{parse_progress, probe, tool, MediaInfo};
use crate::AppState;

const OUTPUT_FORMATS: [&str; 3] = ["mkv", "mp4", "webm"];
const PREVIEW_PREFIX: &str = "video-musique-preview-";
const PREVIEW_SECONDS: u32 = 60;
/// Lignes d'erreur de ffmpeg gardees pour expliquer un echec.
const ERROR_LINES: usize = 4;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuInfo {
    pub available: bool,
    pub gpu_type: Option<String>,
    pub encoder: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportResult {
    pub success: bool,
    pub cancelled: bool,
    pub error: Option<String>,
    pub encoder: Option<String>,
    pub gpu_accelerated: bool,
    pub duration_seconds: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Dependencies {
    pub has_ffmpeg: bool,
    pub has_ffprobe: bool,
    pub has_ffplay: bool,
}

#[derive(Default)]
pub struct FFmpegProcessor {
    media_cache: Mutex<HashMap<String, MediaInfo>>,
    gpu_type: OnceLock<Option<String>>,
}

impl FFmpegProcessor {
    fn check_command_exists(cmd: &str) -> bool {
        tool(cmd)
            .arg("-version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|status| status.success())
            .unwrap_or(false)
    }

    pub fn check_dependencies(&self) -> Dependencies {
        Dependencies {
            has_ffmpeg: Self::check_command_exists("ffmpeg"),
            has_ffprobe: Self::check_command_exists("ffprobe"),
            has_ffplay: Self::check_command_exists("ffplay"),
        }
    }

    fn test_gpu_encoder(encoder: &str, gpu_type: &str) -> bool {
        let mut cmd = tool("ffmpeg");
        cmd.args(["-hide_banner", "-f", "lavfi", "-i", "color=black:s=256x256:d=0.1"]);

        if gpu_type == "vaapi" {
            cmd.args(["-vaapi_device", "/dev/dri/renderD128"]);
            cmd.args(["-vf", "format=nv12,hwupload"]);
        }

        cmd.args(["-c:v", encoder, "-f", "null", "-"]);
        cmd.stdout(Stdio::null()).stderr(Stdio::null());

        cmd.status().map(|s| s.success()).unwrap_or(false)
    }

    pub fn detect_gpu_encoder(&self) -> Option<String> {
        self.gpu_type.get_or_init(Self::find_gpu_encoder).clone()
    }

    fn find_gpu_encoder() -> Option<String> {
        let output = tool("ffmpeg").args(["-hide_banner", "-encoders"]).output().ok()?;
        let encoders_output = String::from_utf8_lossy(&output.stdout);

        ["nvidia", "intel", "amd", "vaapi"]
            .into_iter()
            .find(|gpu_type| {
                let encoder = VideoEncoder::Gpu(gpu_type.to_string()).name();
                encoders_output.contains(encoder) && Self::test_gpu_encoder(encoder, gpu_type)
            })
            .map(String::from)
    }

    pub fn get_gpu_info(&self) -> GpuInfo {
        let gpu_type = self.detect_gpu_encoder();
        GpuInfo {
            available: gpu_type.is_some(),
            encoder: gpu_type.clone().map(|g| VideoEncoder::Gpu(g).name().to_string()),
            gpu_type,
        }
    }

    fn get_cache_key(path: &str) -> String {
        let mtime = fs::metadata(path)
            .and_then(|m| m.modified())
            .map(|t| t.duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs())
            .unwrap_or(0);
        format!("{}:{}", path, mtime)
    }

    pub fn get_media_info(&self, path: &str) -> MediaInfo {
        let cache_key = Self::get_cache_key(path);
        if let Some(info) = self.media_cache.lock().unwrap().get(&cache_key) {
            return info.clone();
        }

        let info = probe(path);
        if info.duration > 0.0 {
            self.media_cache.lock().unwrap().insert(cache_key, info.clone());
        }
        info
    }

    pub fn get_durations_parallel(&self, paths: &[String]) -> Vec<f64> {
        let workers = thread::available_parallelism().map_or(4, |n| n.get()).min(8);
        let mut durations = Vec::with_capacity(paths.len());
        for group in paths.chunks(workers) {
            thread::scope(|scope| {
                let jobs: Vec<_> =
                    group.iter().map(|path| scope.spawn(|| self.get_media_info(path).duration)).collect();
                durations.extend(jobs.into_iter().map(|job| job.join().unwrap_or(0.0)));
            });
        }
        durations
    }

    /// Produit `output` a partir du projet. Le fichier n'apparait sous son nom
    /// qu'une fois termine : un echec ou une annulation ne touche pas a l'ancien.
    pub fn render(
        &self,
        project: &Project,
        output: &Path,
        options: &RenderOptions,
        cancel: &AtomicBool,
        on_progress: &(dyn Fn(f64) + Sync),
    ) -> Result<ExportResult, String> {
        let start_time = Instant::now();
        let format = OUTPUT_FORMATS
            .into_iter()
            .find(|format| has_extension(&output.to_string_lossy(), format))
            .ok_or("Format de sortie inconnu : choisissez MKV, MP4 ou WebM")?;

        let montage = Montage::new(project, |path| self.get_media_info(path))?;
        if montage.inputs().any(|input| is_same_file(Path::new(&input.path), output)) {
            return Err("Le fichier choisi fait partie du projet : choisissez un autre nom".to_string());
        }

        let partial = partial_path(output, format);
        let partial_name = partial.to_string_lossy().to_string();
        let total = montage.duration(options.preview_seconds);
        let gpu_type = if options.use_gpu { self.detect_gpu_encoder() } else { None };

        let mut result = ExportResult {
            success: false,
            cancelled: false,
            error: None,
            encoder: None,
            gpu_accelerated: false,
            duration_seconds: 0.0,
        };

        for encoder in montage.encoders(&partial_name, gpu_type) {
            let args = montage.command(&partial_name, &encoder, &options.speed_preset, options.preview_seconds);
            result.encoder = Some(encoder.name().to_string());
            result.gpu_accelerated = matches!(encoder, VideoEncoder::Gpu(_));

            match run_ffmpeg(&args, cancel, &|position| on_progress((position / total * 100.0).min(100.0)))? {
                Outcome::Success => {
                    fs::rename(&partial, output).map_err(|e| {
                        let _ = fs::remove_file(&partial);
                        format!("Impossible d'écrire le fichier : {}", e)
                    })?;
                    result.success = true;
                    result.error = None;
                    break;
                }
                Outcome::Cancelled => {
                    let _ = fs::remove_file(&partial);
                    result.cancelled = true;
                    result.error = None;
                    break;
                }
                Outcome::Failed(message) => {
                    let _ = fs::remove_file(&partial);
                    result.error = Some(message);
                }
            }
        }

        result.duration_seconds = start_time.elapsed().as_secs_f64();
        Ok(result)
    }
}

pub struct RenderOptions {
    pub use_gpu: bool,
    pub speed_preset: String,
    pub preview_seconds: Option<u32>,
}

enum Outcome {
    Success,
    Cancelled,
    Failed(String),
}

fn run_ffmpeg(args: &[String], cancel: &AtomicBool, on_position: &(dyn Fn(f64) + Sync)) -> Result<Outcome, String> {
    let mut child = tool("ffmpeg")
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Impossible de lancer ffmpeg: {}", e))?;

    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();

    thread::scope(|scope| {
        scope.spawn(move || {
            for position in BufReader::new(stdout).lines().map_while(Result::ok).filter_map(|l| parse_progress(&l)) {
                on_position(position);
            }
        });
        // Lu au fur et a mesure : un tuyau plein bloquerait ffmpeg
        let errors = scope.spawn(move || last_lines(stderr, ERROR_LINES));

        let status = loop {
            if cancel.load(Ordering::SeqCst) {
                let _ = child.kill();
                let _ = child.wait();
                return Ok(Outcome::Cancelled);
            }
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => thread::sleep(Duration::from_millis(50)),
                Err(e) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(e.to_string());
                }
            }
        };

        if status.success() {
            return Ok(Outcome::Success);
        }
        let details = errors.join().unwrap_or_default();
        Ok(Outcome::Failed(if details.is_empty() {
            format!("FFmpeg s'est arrêté avec le code {}", status.code().unwrap_or(-1))
        } else {
            format!("FFmpeg a échoué : {}", details)
        }))
    })
}

fn last_lines(source: impl Read, count: usize) -> String {
    let mut reader = BufReader::new(source);
    let mut kept: VecDeque<String> = VecDeque::new();
    let mut line = Vec::new();
    while matches!(reader.read_until(b'\n', &mut line), Ok(read) if read > 0) {
        let text = String::from_utf8_lossy(&line).trim().to_string();
        line.clear();
        if !text.is_empty() {
            if kept.len() == count {
                kept.pop_front();
            }
            kept.push_back(text);
        }
    }
    Vec::from(kept).join(" / ")
}

fn is_same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

fn partial_path(output: &Path, format: &str) -> PathBuf {
    let stem = output.file_stem().unwrap_or_default().to_string_lossy();
    output.with_file_name(format!("{}.partiel-{}.{}", stem, std::process::id(), format))
}

fn preview_path() -> PathBuf {
    static NEXT_PREVIEW: AtomicU32 = AtomicU32::new(0);
    let number = NEXT_PREVIEW.fetch_add(1, Ordering::SeqCst);
    std::env::temp_dir().join(format!("{}{}-{}.mkv", PREVIEW_PREFIX, std::process::id(), number))
}

/// Seules les previsualisations creees ici peuvent etre lues, car elles sont ensuite effacees.
fn is_preview_path(path: &Path) -> bool {
    path.parent() == Some(std::env::temp_dir().as_path())
        && path.file_name().is_some_and(|name| name.to_string_lossy().starts_with(PREVIEW_PREFIX))
}

/// Lance un seul traitement a la fois, hors du fil de l'interface.
async fn run_job(
    app: AppHandle,
    project: Project,
    output: PathBuf,
    options: RenderOptions,
) -> Result<ExportResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let _job = match state.job.try_lock() {
            Ok(job) => job,
            Err(TryLockError::Poisoned(job)) => job.into_inner(),
            Err(TryLockError::WouldBlock) => return Err("Un traitement est déjà en cours".to_string()),
        };
        state.cancel.store(false, Ordering::SeqCst);
        state.ffmpeg.render(&project, &output, &options, &state.cancel, &|progress| {
            let _ = app.emit("export-progress", progress);
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

// Tauri commands. `async` les sort du fil de l'interface, qui resterait figee sinon.

#[tauri::command(async)]
pub fn check_dependencies(state: State<'_, AppState>) -> Dependencies {
    state.ffmpeg.check_dependencies()
}

#[tauri::command(async)]
pub fn detect_gpu_encoder(state: State<'_, AppState>) -> Option<String> {
    state.ffmpeg.detect_gpu_encoder()
}

#[tauri::command(async)]
pub fn get_duration(state: State<'_, AppState>, path: String) -> f64 {
    state.ffmpeg.get_media_info(&path).duration
}

#[tauri::command(async)]
pub fn get_durations_parallel(state: State<'_, AppState>, paths: Vec<String>) -> Vec<f64> {
    state.ffmpeg.get_durations_parallel(&paths)
}

#[tauri::command(async)]
pub fn get_gpu_info(state: State<'_, AppState>) -> GpuInfo {
    state.ffmpeg.get_gpu_info()
}

#[tauri::command]
pub async fn export_project(
    app: AppHandle,
    project: Project,
    output_path: String,
    use_gpu: bool,
    speed_preset: String,
) -> Result<ExportResult, String> {
    let options = RenderOptions { use_gpu, speed_preset, preview_seconds: None };
    run_job(app, project, PathBuf::from(output_path), options).await
}

#[tauri::command]
pub fn cancel_export(state: State<'_, AppState>) {
    state.cancel.store(true, Ordering::SeqCst);
}

/// Rend le chemin de la previsualisation, ou rien si elle a ete annulee.
#[tauri::command]
pub async fn create_preview(app: AppHandle, project: Project, full_length: bool) -> Result<Option<String>, String> {
    let output = preview_path();
    let options = RenderOptions {
        use_gpu: project.settings.use_gpu,
        speed_preset: "ultrafast".to_string(),
        preview_seconds: (!full_length).then_some(PREVIEW_SECONDS),
    };
    let result = run_job(app, project, output.clone(), options).await?;

    if result.success {
        Ok(Some(output.to_string_lossy().to_string()))
    } else if result.cancelled {
        Ok(None)
    } else {
        Err(result.error.unwrap_or_else(|| "La génération de l'aperçu a échoué".to_string()))
    }
}

#[tauri::command(async)]
pub fn play_preview(path: String) -> Result<(), String> {
    let path = PathBuf::from(path);
    if !is_preview_path(&path) {
        return Err("Ce fichier n'est pas un aperçu".to_string());
    }

    let player = tool("ffplay")
        .args(["-autoexit", "-loglevel", "quiet", "-window_title", "Aperçu"])
        .arg(&path)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    match player {
        Ok(mut player) => {
            thread::spawn(move || {
                let _ = player.wait();
                let _ = fs::remove_file(&path);
            });
            Ok(())
        }
        Err(e) => {
            let _ = fs::remove_file(&path);
            Err(format!("Impossible de lancer ffplay: {}", e))
        }
    }
}

#[cfg(test)]
mod tests;
