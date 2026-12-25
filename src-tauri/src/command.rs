//! Construction des lignes de commande FFmpeg. Rien n'est execute ici.

use crate::models::{AudioTrack, Project};
use crate::probe::MediaInfo;

const MAX_VOLUME: f64 = 1.1;
const MAX_FPS: f64 = 60.0;
const DEFAULT_FPS: (u32, u32) = (30, 1);
/// Morceaux ouverts en meme temps, au plus, pour repeter la musique.
const MAX_LOOPED_TRACKS: usize = 100;
/// Toutes les pistes passent dans ce format avant d'etre enchainees ou melangees.
const AUDIO_FORMAT: &str = "aresample=48000:async=1:first_pts=0,aformat=sample_fmts=fltp:channel_layouts=stereo";

/// Un clip ou un morceau pret a etre assemble.
#[derive(Debug, Clone)]
pub struct Input {
    pub path: String,
    pub volume: f64,
    pub info: MediaInfo,
}

#[derive(Debug, Clone, PartialEq)]
pub enum VideoEncoder {
    /// Image reprise telle quelle : immediat et sans perte.
    Copy,
    Gpu(String),
    Cpu,
    Vp9,
}

impl VideoEncoder {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Copy => "copy",
            Self::Gpu(gpu_type) => get_encoder_config(gpu_type).0,
            Self::Cpu => "libx264",
            Self::Vp9 => "libvpx-vp9",
        }
    }
}

/// Un montage dont tous les fichiers ont ete lus, avec ses durees reelles.
pub struct Montage {
    clips: Vec<Input>,
    music: Vec<Input>,
    video_crossfade: f64,
    /// Fondu avant chaque morceau, a partir du deuxieme.
    music_crossfades: Vec<f64>,
    video_volume: f64,
    include_video_audio: bool,
    cut_music_at_end: bool,
    music_fade_out: f64,
}

impl Montage {
    pub fn new(project: &Project, probe: impl Fn(&str) -> MediaInfo) -> Result<Self, String> {
        let settings = &project.settings;
        if project.videos.is_empty() {
            return Err("Ajoutez au moins une vidéo".to_string());
        }

        let mut clips = Vec::new();
        for video in &project.videos {
            let info = probe(&video.path);
            if info.duration <= 0.0 || info.video_stream.is_none() {
                return Err(format!("Vidéo introuvable ou illisible : {}", video.path));
            }
            clips.push(Input { path: video.path.clone(), volume: 1.0, info });
        }

        let active_tracks: Vec<&AudioTrack> =
            if settings.include_music { project.get_active_tracks() } else { Vec::new() };
        let mut music = Vec::new();
        for track in active_tracks {
            let info = probe(&track.path);
            if info.duration <= 0.0 || !info.has_audio {
                return Err(format!("Musique introuvable ou illisible : {}", track.path));
            }
            let volume = limit(track.volume, MAX_VOLUME) * limit(settings.music_volume / 100.0, MAX_VOLUME);
            music.push(Input { path: track.path.clone(), volume, info });
        }

        let video_crossfade = fit_video_crossfade(&durations(&clips), settings.video_crossfade);
        let mut audio_crossfade = settings.audio_crossfade;
        if settings.loop_music && !music.is_empty() {
            // Un fondu aussi long que le morceau empecherait la repetition d'avancer
            let shortest = durations(&music).into_iter().fold(f64::INFINITY, f64::min);
            audio_crossfade = limit(audio_crossfade, shortest / 2.0);
            let target = chain_duration(&durations(&clips), &vec![video_crossfade; clips.len() - 1]);
            music = repeat_music(&music, audio_crossfade, target)?;
        }

        Ok(Self {
            video_crossfade,
            music_crossfades: fit_music_crossfades(&durations(&music), audio_crossfade),
            video_volume: limit(settings.video_volume / 100.0, MAX_VOLUME),
            include_video_audio: settings.include_video_audio && clips.iter().any(|c| c.info.has_audio),
            cut_music_at_end: settings.cut_music_at_end || settings.loop_music,
            music_fade_out: settings.music_fade_out,
            clips,
            music,
        })
    }

    pub fn inputs(&self) -> impl Iterator<Item = &Input> {
        self.clips.iter().chain(&self.music)
    }

    fn video_duration(&self) -> f64 {
        chain_duration(&durations(&self.clips), &vec![self.video_crossfade; self.clips.len() - 1])
    }

    fn music_duration(&self) -> f64 {
        let total = chain_duration(&durations(&self.music), &self.music_crossfades);
        if self.cut_music_at_end {
            total.min(self.video_duration())
        } else {
            total
        }
    }

    /// Duree du fichier produit.
    pub fn duration(&self, preview_seconds: Option<u32>) -> f64 {
        let total = self.video_duration().max(self.music_duration());
        preview_seconds.map_or(total, |seconds| total.min(seconds as f64))
    }

    /// Encodeurs a essayer, du plus rapide au plus sur.
    pub fn encoders(&self, output: &str, gpu_type: Option<String>) -> Vec<VideoEncoder> {
        if has_extension(output, "webm") {
            return vec![VideoEncoder::Vp9];
        }
        let mut encoders = Vec::new();
        if let [clip] = self.clips.as_slice() {
            if clip.info.video_codec == "h264" && clip.info.pixel_format == "yuv420p" {
                encoders.push(VideoEncoder::Copy);
            }
        }
        encoders.extend(gpu_type.map(VideoEncoder::Gpu));
        encoders.push(VideoEncoder::Cpu);
        encoders
    }

    /// Arguments de ffmpeg pour produire `output`.
    pub fn command(
        &self,
        output: &str,
        encoder: &VideoEncoder,
        speed_preset: &str,
        preview_seconds: Option<u32>,
    ) -> Vec<String> {
        let mut cmd: Vec<String> = to_strings(&["-hide_banner", "-loglevel", "error", "-nostdin", "-y"]);
        cmd.extend(to_strings(&["-progress", "pipe:1", "-nostats"]));

        if let VideoEncoder::Gpu(gpu_type) = encoder {
            match gpu_type.as_str() {
                "nvidia" => cmd.extend(to_strings(&["-hwaccel", "cuda"])),
                "intel" => cmd.extend(to_strings(&["-hwaccel", "qsv"])),
                "vaapi" => cmd.extend(to_strings(&["-vaapi_device", "/dev/dri/renderD128"])),
                _ => {}
            }
        }

        for input in self.inputs() {
            cmd.extend(["-i".to_string(), input.path.clone()]);
        }

        let mut filters = Vec::new();
        let video_out = if *encoder == VideoEncoder::Copy {
            format!("0:v:{}", self.clips[0].info.video_stream.unwrap_or(0))
        } else {
            self.push_video_filters(&mut filters);
            "[video]".to_string()
        };
        let audio_out = self.push_audio_filters(&mut filters);

        if !filters.is_empty() {
            cmd.extend(["-filter_complex".to_string(), filters.join(";")]);
        }
        cmd.extend(["-map".to_string(), video_out]);
        match audio_out {
            Some(label) => cmd.extend(["-map".to_string(), label]),
            None => cmd.push("-an".to_string()),
        }

        let preset = if preview_seconds.is_some() { "ultrafast" } else { speed_preset };
        cmd.extend(video_codec_args(encoder, preset));
        if audio_out_is_vorbis(output) {
            cmd.extend(to_strings(&["-c:a", "libvorbis"]));
        } else {
            cmd.extend(to_strings(&["-c:a", "aac", "-b:a", "192k"]));
        }

        if let Some(seconds) = preview_seconds {
            cmd.extend(["-t".to_string(), seconds.to_string()]);
        }
        cmd.push(output.to_string());
        cmd
    }

    fn push_video_filters(&self, filters: &mut Vec<String>) {
        if let [clip] = self.clips.as_slice() {
            // H.264 en 4:2:0 refuse les tailles impaires
            filters.push(format!(
                "[0:v:{}]scale=trunc(iw/2)*2:trunc(ih/2)*2,setsar=1,format=yuv420p[video]",
                clip.info.video_stream.unwrap_or(0)
            ));
            return;
        }

        // Les fondus exigent des clips de meme taille et de meme cadence
        let (width, height) = self.frame_size();
        let (num, den) = self.frame_rate();
        for (i, clip) in self.clips.iter().enumerate() {
            filters.push(format!(
                "[{i}:v:{stream}]scale={width}:{height}:force_original_aspect_ratio=decrease,\
                 pad={width}:{height}:(ow-iw)/2:(oh-ih)/2,setsar=1,format=yuv420p,setpts=PTS-STARTPTS,\
                 fps={num}/{den},tpad=stop=-1:stop_mode=clone,trim=duration={duration}[v{i}]",
                stream = clip.info.video_stream.unwrap_or(0),
                duration = clip.info.duration,
            ));
        }

        if self.video_crossfade <= 0.0 {
            let labels: String = (0..self.clips.len()).map(|i| format!("[v{i}]")).collect();
            filters.push(format!("{labels}concat=n={}:v=1:a=0[video]", self.clips.len()));
            return;
        }

        let fade = self.video_crossfade;
        let mut previous = "v0".to_string();
        let mut elapsed = self.clips[0].info.duration;
        for (i, clip) in self.clips.iter().enumerate().skip(1) {
            let out = if i == self.clips.len() - 1 { "video".to_string() } else { format!("vx{i}") };
            filters.push(format!(
                "[{previous}][v{i}]xfade=transition=fade:duration={fade}:offset={}[{out}]",
                (elapsed - fade).max(0.0)
            ));
            elapsed += clip.info.duration - fade;
            previous = out;
        }
    }

    /// Ajoute les filtres audio et rend l'etiquette de la piste a exporter.
    fn push_audio_filters(&self, filters: &mut Vec<String>) -> Option<String> {
        let voice = self.include_video_audio.then(|| self.push_clips_audio(filters));
        let music = (!self.music.is_empty()).then(|| self.push_music(filters));

        match (voice, music) {
            (Some(voice), Some(music)) => {
                // normalize=0 : sinon le son des videos double quand la musique s'arrete.
                // Le limiteur evite la saturation quand les deux sont forts.
                filters.push(format!(
                    "{voice}{music}amix=inputs=2:duration=longest:dropout_transition=0:normalize=0,\
                     alimiter=limit=0.95:level=disabled[audio]"
                ));
                Some("[audio]".to_string())
            }
            (voice, music) => voice.or(music),
        }
    }

    fn push_clips_audio(&self, filters: &mut Vec<String>) -> String {
        let volume = self.video_volume;
        if self.clips.len() == 1 {
            filters.push(format!("[0:a:0]{AUDIO_FORMAT},volume={volume}[voice]"));
            return "[voice]".to_string();
        }

        for (i, clip) in self.clips.iter().enumerate() {
            let duration = clip.info.duration;
            // Un clip muet recoit un silence, pour que la suite reste synchronisee
            filters.push(if clip.info.has_audio {
                format!("[{i}:a:0]{AUDIO_FORMAT},apad,atrim=duration={duration}[va{i}]")
            } else {
                format!("anullsrc=r=48000:cl=stereo,atrim=duration={duration},aformat=sample_fmts=fltp[va{i}]")
            });
        }
        let crossfades = vec![self.video_crossfade; self.clips.len() - 1];
        let chained = push_audio_chain(filters, "va", &crossfades);
        filters.push(format!("{chained}volume={volume}[voice]"));
        "[voice]".to_string()
    }

    fn push_music(&self, filters: &mut Vec<String>) -> String {
        let first_input = self.clips.len();
        for (i, track) in self.music.iter().enumerate() {
            filters.push(format!("[{}:a:0]{AUDIO_FORMAT},volume={}[ma{i}]", first_input + i, track.volume));
        }
        let chained = push_audio_chain(filters, "ma", &self.music_crossfades);

        let end = self.music_duration();
        let fade_out = limit(self.music_fade_out, end);
        let mut ending = Vec::new();
        if self.cut_music_at_end {
            ending.push(format!("atrim=duration={end}"));
        }
        if fade_out > 0.0 {
            ending.push(format!("afade=t=out:st={}:d={fade_out}", end - fade_out));
        }
        if ending.is_empty() {
            return chained;
        }
        filters.push(format!("{chained}{}[music]", ending.join(",")));
        "[music]".to_string()
    }

    /// Taille du plus grand clip, pour ne perdre de details sur aucun.
    fn frame_size(&self) -> (u32, u32) {
        let mut size = (0, 0);
        for MediaInfo { width, height, .. } in self.clips.iter().map(|c| &c.info) {
            if u64::from(*width) * u64::from(*height) > u64::from(size.0) * u64::from(size.1) {
                size = (*width, *height);
            }
        }
        (size.0.max(2) / 2 * 2, size.1.max(2) / 2 * 2)
    }

    /// Cadence du clip le plus fluide, 60 images par seconde au plus.
    fn frame_rate(&self) -> (u32, u32) {
        let value = |(num, den): (u32, u32)| f64::from(num) / f64::from(den);
        self.clips
            .iter()
            .filter_map(|c| c.info.fps)
            .max_by(|a, b| value(*a).total_cmp(&value(*b)))
            .map_or(DEFAULT_FPS, |fps| if value(fps) > MAX_FPS { (MAX_FPS as u32, 1) } else { fps })
    }
}

/// Enchaine les pistes `{prefix}0`, `{prefix}1`... et rend l'etiquette du resultat.
fn push_audio_chain(filters: &mut Vec<String>, prefix: &str, crossfades: &[f64]) -> String {
    let mut previous = format!("[{prefix}0]");
    for (i, fade) in crossfades.iter().enumerate() {
        let next = i + 1;
        let out = format!("[{prefix}x{next}]");
        // acrossfade=d=0 ferait quand meme un fondu d'une seconde
        let join = if *fade > 0.0 {
            format!("acrossfade=d={fade}:c1=qsin:c2=qsin")
        } else {
            "concat=n=2:v=0:a=1".to_string()
        };
        filters.push(format!("{previous}[{prefix}{next}]{join}{out}"));
        previous = out;
    }
    previous
}

/// Raccourcit le fondu si un clip est trop court pour lui : un clip du milieu
/// doit contenir celui de son debut et celui de sa fin.
/// Meme calcul que `getVideoCrossfade` dans `src/types/index.ts`.
fn fit_video_crossfade(durations: &[f64], wanted: f64) -> f64 {
    if durations.len() < 2 {
        return 0.0;
    }
    let last = durations.len() - 1;
    let longest_possible = durations
        .iter()
        .enumerate()
        .map(|(i, duration)| if i == 0 || i == last { *duration } else { duration / 2.0 })
        .fold(f64::INFINITY, f64::min);
    limit(wanted, longest_possible)
}

/// Meme calcul que `getMusicDuration` dans `src/types/index.ts`.
fn fit_music_crossfades(durations: &[f64], wanted: f64) -> Vec<f64> {
    let mut elapsed = durations.first().copied().unwrap_or(0.0);
    durations
        .iter()
        .skip(1)
        .map(|duration| {
            let fade = limit(wanted, elapsed.min(*duration));
            elapsed += duration - fade;
            fade
        })
        .collect()
}

/// Reprend les morceaux dans l'ordre jusqu'a couvrir `target` secondes.
fn repeat_music(music: &[Input], crossfade: f64, target: f64) -> Result<Vec<Input>, String> {
    let mut repeated = music.to_vec();
    loop {
        let lengths = durations(&repeated);
        if chain_duration(&lengths, &fit_music_crossfades(&lengths, crossfade)) >= target {
            return Ok(repeated);
        }
        if repeated.len() >= MAX_LOOPED_TRACKS {
            return Err("La musique est trop courte pour être répétée sur toute la vidéo".to_string());
        }
        repeated.push(music[repeated.len() % music.len()].clone());
    }
}

/// Duree totale de pistes enchainees, fondus deduits.
fn chain_duration(durations: &[f64], crossfades: &[f64]) -> f64 {
    durations.iter().sum::<f64>() - crossfades.iter().sum::<f64>()
}

fn durations(inputs: &[Input]) -> Vec<f64> {
    inputs.iter().map(|input| input.info.duration).collect()
}

fn limit(value: f64, max: f64) -> f64 {
    value.max(0.0).min(max)
}

pub fn has_extension(path: &str, extension: &str) -> bool {
    path.to_lowercase().ends_with(&format!(".{extension}"))
}

fn audio_out_is_vorbis(output: &str) -> bool {
    has_extension(output, "webm")
}

fn to_strings(args: &[&str]) -> Vec<String> {
    args.iter().map(|arg| arg.to_string()).collect()
}

/// Encodeur, option de vitesse et valeur de cette option pour chaque prereglage.
fn get_encoder_config(gpu_type: &str) -> (&'static str, Option<&'static str>, [&'static str; 4]) {
    match gpu_type {
        "nvidia" => ("h264_nvenc", Some("-preset"), ["p1", "p4", "p5", "p7"]),
        "amd" => ("h264_amf", Some("-quality"), ["speed", "balanced", "balanced", "quality"]),
        "intel" => ("h264_qsv", Some("-preset"), ["veryfast", "fast", "medium", "veryslow"]),
        "vaapi" => ("h264_vaapi", None, [""; 4]),
        _ => ("libx264", Some("-preset"), ["ultrafast", "veryfast", "medium", "slow"]),
    }
}

fn video_codec_args(encoder: &VideoEncoder, speed_preset: &str) -> Vec<String> {
    let speed = match speed_preset {
        "ultrafast" => 0,
        "fast" => 1,
        "quality" => 3,
        _ => 2,
    };

    let gpu_type = match encoder {
        VideoEncoder::Copy => return to_strings(&["-c:v", "copy"]),
        VideoEncoder::Vp9 => {
            let cpu_used = ["5", "4", "2", "1"][speed];
            return to_strings(&[
                "-c:v", "libvpx-vp9", "-b:v", "0", "-crf", "30", "-row-mt", "1", "-cpu-used", cpu_used,
            ]);
        }
        VideoEncoder::Gpu(gpu_type) => gpu_type.as_str(),
        VideoEncoder::Cpu => "cpu",
    };

    let (codec, preset_flag, presets) = get_encoder_config(gpu_type);
    let mut args = to_strings(&["-c:v", codec]);
    if let Some(flag) = preset_flag {
        args.extend(to_strings(&[flag, presets[speed]]));
    }
    args.extend(to_strings(match gpu_type {
        "nvidia" => &["-rc", "vbr", "-cq", "20", "-b:v", "0"],
        "amd" => &["-rc", "vbr_latency", "-qp_p", "20", "-qp_i", "20"],
        "intel" => &["-global_quality", "20", "-look_ahead", "1"],
        "vaapi" => &["-qp", "20"],
        _ => &["-crf", "20"],
    }));
    args
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::VideoClip;

    fn video(duration: f64) -> MediaInfo {
        MediaInfo {
            duration,
            video_stream: Some(0),
            width: 1280,
            height: 720,
            fps: Some((25, 1)),
            video_codec: "h264".to_string(),
            pixel_format: "yuv420p".to_string(),
            has_audio: true,
        }
    }

    fn project(videos: &[&str], tracks: &[&str]) -> Project {
        let mut project = Project::default();
        project.videos = videos
            .iter()
            .map(|path| VideoClip { path: path.to_string(), name: String::new(), duration: 0.0 })
            .collect();
        project.audio_tracks = tracks
            .iter()
            .map(|path| serde_json::from_str(&format!(r#"{{ "path": "{path}" }}"#)).unwrap())
            .collect();
        project
    }

    fn filters(cmd: &[String]) -> String {
        let position = cmd.iter().position(|arg| arg == "-filter_complex");
        position.map(|i| cmd[i + 1].clone()).unwrap_or_default()
    }

    fn cpu_command(project: &Project, info: impl Fn(&str) -> MediaInfo) -> Vec<String> {
        Montage::new(project, info).unwrap().command("sortie.mkv", &VideoEncoder::Cpu, "balanced", None)
    }

    #[test]
    fn le_fondu_ne_depasse_pas_un_clip_court() {
        assert_eq!(fit_video_crossfade(&[10.0, 10.0], 1.0), 1.0);
        assert_eq!(fit_video_crossfade(&[10.0, 2.0, 10.0], 5.0), 1.0);
        assert_eq!(fit_video_crossfade(&[3.0, 10.0], 5.0), 3.0);
        assert_eq!(fit_video_crossfade(&[10.0], 5.0), 0.0);
        assert_eq!(fit_video_crossfade(&[10.0, 10.0], -2.0), 0.0);
        assert_eq!(fit_music_crossfades(&[30.0, 4.0, 60.0], 10.0), vec![4.0, 10.0]);
    }

    #[test]
    fn les_durees_tiennent_compte_des_fondus() {
        let project = project(&["a.mp4", "b.mp4"], &["m.mp3", "n.mp3"]);
        let montage = Montage::new(&project, |_| video(30.0)).unwrap();
        assert_eq!(montage.video_duration(), 59.0);
        assert_eq!(montage.music_duration(), 50.0);
        assert_eq!(montage.duration(None), 59.0);
        assert_eq!(montage.duration(Some(20)), 20.0);
    }

    #[test]
    fn le_volume_de_la_musique_est_applique() {
        let mut project = project(&["a.mp4"], &["m.mp3"]);
        project.settings.music_volume = 50.0;
        project.audio_tracks[0].volume = 0.5;
        assert!(filters(&cpu_command(&project, |_| video(10.0))).contains("volume=0.25[ma0]"));
    }

    #[test]
    fn solo_et_muet_choisissent_les_musiques() {
        let mut project = project(&["a.mp4"], &["m.mp3", "n.mp3", "o.mp3"]);
        project.audio_tracks[0].mute = true;
        assert!(!cpu_command(&project, |_| video(30.0)).contains(&"m.mp3".to_string()));
        project.audio_tracks[2].solo = true;
        let cmd = cpu_command(&project, |_| video(30.0));
        assert!(cmd.contains(&"o.mp3".to_string()) && !cmd.contains(&"n.mp3".to_string()));
    }

    #[test]
    fn la_musique_se_repete_jusqu_a_la_fin_de_la_video() {
        let mut project = project(&["a.mp4"], &["m.mp3", "n.mp3"]);
        project.settings.loop_music = true;
        project.settings.audio_crossfade = 2.0;
        let montage =
            Montage::new(&project, |path| video(if path == "a.mp4" { 60.0 } else { 12.0 })).unwrap();
        let order: Vec<_> = montage.music.iter().map(|track| track.path.as_str()).collect();
        assert_eq!(order, ["m.mp3", "n.mp3", "m.mp3", "n.mp3", "m.mp3", "n.mp3"]);
        assert_eq!(montage.duration(None), 60.0);
    }

    #[test]
    fn une_musique_trop_courte_ne_se_repete_pas_sans_fin() {
        let mut project = project(&["a.mp4"], &["m.mp3"]);
        project.settings.loop_music = true;
        let montage = |seconds| Montage::new(&project, move |path| video(if path == "a.mp4" { 60.0 } else { seconds }));
        // Fondu de 10 s par defaut, ramene a la moitie du morceau
        assert_eq!(montage(5.0).unwrap().music.len(), 23);
        assert!(montage(0.5).is_err());
    }

    #[test]
    fn la_musique_s_eteint_a_la_fin() {
        let mut project = project(&["a.mp4"], &["m.mp3"]);
        project.settings.music_fade_out = 4.0;
        let ending = |project: &Project| {
            filters(&cpu_command(project, |path| video(if path == "a.mp4" { 20.0 } else { 30.0 })))
        };
        assert!(ending(&project).contains("[ma0]afade=t=out:st=26:d=4[music]"));
        project.settings.cut_music_at_end = true;
        assert!(ending(&project).contains("[ma0]atrim=duration=20,afade=t=out:st=16:d=4[music]"));
    }

    #[test]
    fn un_clip_h264_seul_est_copie_sans_perte() {
        let montage = Montage::new(&project(&["a.mp4"], &[]), |_| video(10.0)).unwrap();
        assert_eq!(montage.encoders("s.mkv", None), [VideoEncoder::Copy, VideoEncoder::Cpu]);
        assert_eq!(montage.encoders("s.WEBM", Some("nvidia".into())), [VideoEncoder::Vp9]);
        let cmd = montage.command("s.mkv", &VideoEncoder::Copy, "balanced", None);
        assert!(!filters(&cmd).contains("[video]"));
    }

    #[test]
    fn plusieurs_clips_essaient_le_gpu_puis_le_processeur() {
        let montage = Montage::new(&project(&["a.mp4", "b.mp4"], &[]), |_| video(10.0)).unwrap();
        let gpu = VideoEncoder::Gpu("nvidia".to_string());
        assert_eq!(montage.encoders("s.mp4", Some("nvidia".into())), [gpu, VideoEncoder::Cpu]);
    }

    #[test]
    fn les_clips_sont_mis_a_la_taille_du_plus_grand() {
        let project = project(&["petit.mp4", "grand.mp4"], &[]);
        let cmd = cpu_command(&project, |path| {
            let mut info = video(10.0);
            if path == "petit.mp4" {
                (info.width, info.height, info.fps) = (641, 361, Some((240, 1)));
            }
            info
        });
        assert_eq!(filters(&cmd).matches("scale=1280:720").count(), 2);
        assert_eq!(filters(&cmd).matches("fps=60/1").count(), 2);
    }

    #[test]
    fn un_fichier_illisible_est_nomme() {
        let project = project(&["a.mp4"], &["perdu.mp3"]);
        let error = Montage::new(&project, |path| if path == "a.mp4" { video(5.0) } else { MediaInfo::default() });
        assert!(error.err().unwrap().contains("perdu.mp3"));
        assert!(Montage::new(&Project::default(), |_| video(5.0)).is_err());
    }

    #[test]
    fn chaque_encodeur_a_son_prereglage() {
        let args = |gpu: &str, preset| video_codec_args(&VideoEncoder::Gpu(gpu.to_string()), preset).join(" ");
        assert!(args("nvidia", "quality").starts_with("-c:v h264_nvenc -preset p7"));
        assert!(args("intel", "fast").starts_with("-c:v h264_qsv -preset fast"));
        assert_eq!(args("vaapi", "fast"), "-c:v h264_vaapi -qp 20");
        assert!(video_codec_args(&VideoEncoder::Cpu, "inconnu").join(" ").contains("-preset medium"));
    }
}
