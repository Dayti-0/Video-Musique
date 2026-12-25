//! Exports reels sur de petits clips fabriques par ffmpeg (ignores s'il n'est pas installe).

use super::*;
use crate::models::VideoClip;

struct Folder(PathBuf);

impl Folder {
    /// Dossier temporaire du test, ou rien si ffmpeg manque.
    fn new(name: &str) -> Option<Self> {
        if !FFmpegProcessor::check_command_exists("ffmpeg") {
            eprintln!("ffmpeg absent : test ignore");
            return None;
        }
        let path = std::env::temp_dir().join(format!("video-musique-test-{}-{}", std::process::id(), name));
        fs::create_dir_all(&path).unwrap();
        Some(Self(path))
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    fn make(&self, name: &str, args: &str) -> String {
        let path = self.path(name);
        let status = tool("ffmpeg")
            .args(["-v", "error", "-nostdin", "-y"])
            .args(args.split_whitespace())
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success(), "fabrication de {name}");
        path.to_string_lossy().to_string()
    }

    fn clip(&self, name: &str, size: &str, fps: u32, seconds: u32) -> String {
        self.make(
            name,
            &format!(
                "-f lavfi -i testsrc2=s={size}:r={fps}:d={seconds} -f lavfi -i sine=440:d={seconds} \
                 -pix_fmt yuv420p -c:v libx264 -preset ultrafast -c:a aac"
            ),
        )
    }

    fn silent_clip(&self, name: &str, seconds: u32) -> String {
        self.make(
            name,
            &format!("-f lavfi -i testsrc2=s=160x120:r=25:d={seconds} -pix_fmt yuv420p -c:v libx264 -preset ultrafast"),
        )
    }

    fn sound(&self, name: &str, seconds: u32) -> String {
        self.make(name, &format!("-f lavfi -i sine=330:d={seconds}"))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn project(videos: &[&String], tracks: &[&String]) -> Project {
    let mut project = Project::default();
    project.settings.use_gpu = false;
    project.videos =
        videos.iter().map(|p| VideoClip { path: p.to_string(), name: String::new(), duration: 0.0 }).collect();
    project.audio_tracks =
        tracks.iter().map(|p| serde_json::from_value(serde_json::json!({ "path": p })).unwrap()).collect();
    project
}

fn options() -> RenderOptions {
    RenderOptions { use_gpu: false, speed_preset: "ultrafast".to_string(), preview_seconds: None }
}

fn export(project: &Project, output: &Path) -> (ExportResult, MediaInfo) {
    let result =
        FFmpegProcessor::default().render(project, output, &options(), &AtomicBool::new(false), &|_| {}).unwrap();
    assert!(result.success, "{:?}", result.error);
    (result, probe(&output.to_string_lossy()))
}

fn assert_duration(info: &MediaInfo, expected: f64) {
    assert!((info.duration - expected).abs() < 0.2, "{} s au lieu de {} s", info.duration, expected);
}

/// Volume moyen d'un passage, en decibels.
fn volume(path: &Path, start: f64) -> f64 {
    let output = tool("ffmpeg")
        .args(["-hide_banner", "-nostdin", "-ss", &start.to_string(), "-t", "0.8", "-i"])
        .arg(path)
        .args(["-map", "0:a", "-af", "volumedetect", "-f", "null", "-"])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stderr).to_string();
    let value = text.split("mean_volume: ").nth(1).unwrap().split(' ').next().unwrap();
    value.parse().unwrap()
}

#[test]
fn assemble_des_clips_differents_avec_une_musique() {
    let Some(folder) = Folder::new("assemble") else { return };
    let wide = folder.clip("large.mp4", "320x180", 25, 3);
    let tall = folder.clip("haut.mp4", "120x200", 30, 3);
    let silent = folder.silent_clip("muet.mp4", 3);
    let music = folder.sound("musique.mp3", 4);

    let (result, info) = export(&project(&[&wide, &tall, &silent], &[&music]), &folder.path("film.mkv"));
    assert_duration(&info, 7.0);
    assert_eq!((info.width, info.height), (320, 180));
    assert!(info.has_audio);
    assert_eq!(result.encoder.as_deref(), Some("libx264"));
}

#[test]
fn enchaine_sans_fondu() {
    let Some(folder) = Folder::new("sans-fondu") else { return };
    let clip = folder.clip("a.mp4", "160x120", 25, 2);
    let mut project = project(&[&clip, &clip], &[]);
    project.settings.video_crossfade = 0.0;
    assert_duration(&export(&project, &folder.path("film.mp4")).1, 4.0);
}

#[test]
fn remplace_le_son_des_videos() {
    let Some(folder) = Folder::new("remplace") else { return };
    let clip = folder.clip("a.mp4", "160x120", 25, 3);
    let music = folder.sound("m.wav", 10);
    let mut project = project(&[&clip], &[&music]);
    project.settings.include_video_audio = false;
    assert_duration(&export(&project, &folder.path("long.mkv")).1, 10.0);

    project.settings.cut_music_at_end = true;
    let (result, info) = export(&project, &folder.path("court.mkv"));
    assert_duration(&info, 3.0);
    assert_eq!(result.encoder.as_deref(), Some("copy"));

    project.settings.include_music = false;
    assert!(!export(&project, &folder.path("muet.mkv")).1.has_audio);
}

#[test]
fn repete_la_musique_puis_l_eteint() {
    let Some(folder) = Folder::new("repete") else { return };
    let clip = folder.silent_clip("a.mp4", 8);
    let music = folder.sound("m.wav", 3);
    let mut project = project(&[&clip], &[&music]);
    project.settings.audio_crossfade = 1.0;
    project.settings.loop_music = true;
    project.settings.music_fade_out = 2.0;
    let output = folder.path("film.mkv");
    assert_duration(&export(&project, &output).1, 8.0);
    let (start, repeated, end) = (volume(&output, 0.5), volume(&output, 5.0), volume(&output, 7.1));
    assert!((start - repeated).abs() < 1.0, "{start} dB puis {repeated} dB");
    assert!(end < repeated - 5.0, "{repeated} dB puis {end} dB");
}

#[test]
fn exporte_en_webm() {
    let Some(folder) = Folder::new("webm") else { return };
    let clip = folder.clip("a.mp4", "160x120", 25, 1);
    let (result, info) = export(&project(&[&clip], &[]), &folder.path("film.webm"));
    assert_eq!(info.video_codec, "vp9");
    assert_eq!(result.encoder.as_deref(), Some("libvpx-vp9"));
}

#[test]
fn le_son_des_videos_garde_son_volume_quand_la_musique_s_arrete() {
    let Some(folder) = Folder::new("volume") else { return };
    let clip = folder.clip("a.mp4", "160x120", 25, 4);
    let music = folder.sound("m.wav", 2);
    let mut project = project(&[&clip], &[&music]);
    project.settings.music_volume = 0.0;
    let output = folder.path("film.mkv");
    export(&project, &output);
    let difference = volume(&output, 0.6) - volume(&output, 2.8);
    assert!(difference.abs() < 0.5, "ecart de {difference} dB");
}

#[test]
fn mesure_un_webm_sans_duree() {
    let Some(folder) = Folder::new("sans-duree") else { return };
    let path = folder.path("capture.webm");
    let output = tool("ffmpeg")
        .args("-v error -f lavfi -i testsrc2=s=160x120:r=25:d=2 -c:v libvpx -f webm pipe:1".split(' '))
        .output()
        .unwrap();
    fs::write(&path, output.stdout).unwrap();
    assert_duration(&probe(&path.to_string_lossy()), 2.0);
}

#[test]
fn passe_au_processeur_si_le_gpu_echoue() {
    let Some(folder) = Folder::new("gpu") else { return };
    let clip = folder.clip("a.mp4", "160x120", 25, 2);
    let processor = FFmpegProcessor::default();
    // Encodeur qui n'existe nulle part : la premiere tentative echoue a coup sur
    processor.gpu_type.set(Some("vaapi".to_string())).unwrap();
    let options = RenderOptions { use_gpu: true, ..options() };
    let output = folder.path("film.mkv");
    let result = processor
        .render(&project(&[&clip, &clip], &[]), &output, &options, &AtomicBool::new(false), &|_| {})
        .unwrap();
    assert!(result.success && output.exists());
    assert_eq!(result.encoder.as_deref(), Some("libx264"));
    assert!(!result.gpu_accelerated);
}

#[test]
fn la_progression_avance_jusqu_a_la_fin() {
    let Some(folder) = Folder::new("progression") else { return };
    let clip = folder.clip("a.mp4", "640x360", 25, 4);
    let seen = Mutex::new(Vec::new());
    let result = FFmpegProcessor::default().render(
        &project(&[&clip, &clip], &[]),
        &folder.path("film.mkv"),
        &options(),
        &AtomicBool::new(false),
        &|progress| seen.lock().unwrap().push(progress),
    );
    assert!(result.unwrap().success);
    let seen = seen.into_inner().unwrap();
    assert!(seen.last().is_some_and(|last| *last > 95.0 && *last <= 100.0), "{seen:?}");
}

#[test]
fn une_annulation_garde_l_ancien_fichier() {
    let Some(folder) = Folder::new("annulation") else { return };
    let clip = folder.clip("a.mp4", "160x120", 25, 2);
    let output = folder.path("film.mkv");
    fs::write(&output, "ancien").unwrap();
    let result = FFmpegProcessor::default()
        .render(&project(&[&clip, &clip], &[]), &output, &options(), &AtomicBool::new(true), &|_| {})
        .unwrap();
    assert!(result.cancelled && !result.success);
    assert_eq!(fs::read_to_string(&output).unwrap(), "ancien");
    assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 2, "fichier partiel oublie");
}

#[test]
fn un_echec_explique_pourquoi() {
    let Some(folder) = Folder::new("echec") else { return };
    let clip = folder.clip("a.mp4", "160x120", 25, 1);
    let output = folder.path("absent").join("film.mkv");
    let result = FFmpegProcessor::default()
        .render(&project(&[&clip], &[]), &output, &options(), &AtomicBool::new(false), &|_| {})
        .unwrap();
    assert!(!result.success);
    assert!(result.error.unwrap().contains("No such file"));
}

#[test]
fn refuse_d_ecraser_un_fichier_du_projet() {
    let Some(folder) = Folder::new("ecraser") else { return };
    let clip = folder.clip("a.mp4", "160x120", 25, 1);
    let render = |output: &Path| {
        FFmpegProcessor::default().render(&project(&[&clip], &[]), output, &options(), &AtomicBool::new(false), &|_| {})
    };
    assert!(render(Path::new(&clip)).is_err());
    assert!(render(&folder.path("film.txt")).is_err());
}

#[test]
fn seuls_les_apercus_peuvent_etre_lus_puis_effaces() {
    assert!(is_preview_path(&preview_path()));
    assert!(!is_preview_path(&std::env::temp_dir().join("photo.jpg")));
    assert!(!is_preview_path(&std::env::temp_dir().join("../video-musique-preview-1.mkv")));
    assert!(!is_preview_path(Path::new("/home/moi/film.mkv")));
}

#[test]
fn garde_les_dernieres_lignes_d_erreur() {
    assert_eq!(last_lines("a\n\nb\nc\nd\ne\n".as_bytes(), 3), "c / d / e");
}
