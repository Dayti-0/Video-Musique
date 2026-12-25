//! Lecture des informations d'un fichier video ou audio avec ffprobe.

use serde_json::Value;
use std::path::Path;
use std::process::{Command, Stdio};

/// Ce que l'application a besoin de savoir d'un fichier pour l'assembler.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MediaInfo {
    /// Duree en secondes, 0 si le fichier est illisible.
    pub duration: f64,
    /// Rang de la vraie piste video (une pochette d'album ne compte pas).
    pub video_stream: Option<usize>,
    /// Taille telle qu'elle est affichee, rotation du telephone comprise.
    pub width: u32,
    pub height: u32,
    /// Images par seconde, en fraction (30000/1001 par exemple).
    pub fps: Option<(u32, u32)>,
    pub video_codec: String,
    pub pixel_format: String,
    pub has_audio: bool,
}

/// Prepare un outil FFmpeg, sans ouvrir de fenetre de console sous Windows.
pub fn tool(name: &str) -> Command {
    #[allow(unused_mut)]
    let mut command = Command::new(name);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command.stdin(Stdio::null());
    command
}

pub fn probe(path: &str) -> MediaInfo {
    if !Path::new(path).is_file() {
        return MediaInfo::default();
    }

    let output = tool("ffprobe")
        .args(["-v", "error", "-print_format", "json", "-show_format", "-show_streams", "-i", path])
        .output();
    let Ok(output) = output else {
        return MediaInfo::default();
    };
    let Ok(json) = serde_json::from_slice::<Value>(&output.stdout) else {
        return MediaInfo::default();
    };

    let mut info = parse_media_info(&json);
    if info.duration <= 0.0 && (info.video_stream.is_some() || info.has_audio) {
        info.duration = measure_duration(path);
    }
    info
}

fn parse_media_info(json: &Value) -> MediaInfo {
    let mut info = MediaInfo::default();
    let mut video_rank = 0;
    let mut longest_stream: f64 = 0.0;

    for stream in json["streams"].as_array().into_iter().flatten() {
        longest_stream = longest_stream.max(parse_seconds(&stream["duration"]));
        match stream["codec_type"].as_str() {
            Some("audio") => info.has_audio = true,
            Some("video") => {
                let is_cover = stream["disposition"]["attached_pic"].as_i64() == Some(1);
                if !is_cover && info.video_stream.is_none() {
                    info.video_stream = Some(video_rank);
                    read_video_stream(stream, &mut info);
                }
                video_rank += 1;
            }
            _ => {}
        }
    }

    info.duration = parse_seconds(&json["format"]["duration"]);
    if info.duration <= 0.0 {
        info.duration = longest_stream;
    }
    info
}

fn read_video_stream(stream: &Value, info: &mut MediaInfo) {
    let width = stream["width"].as_u64().unwrap_or(0) as u32;
    let height = stream["height"].as_u64().unwrap_or(0) as u32;
    let rotation = stream["side_data_list"]
        .as_array()
        .into_iter()
        .flatten()
        .find_map(|data| data["rotation"].as_f64())
        .unwrap_or(0.0);
    let is_sideways = (rotation.abs() / 90.0).round() as i64 % 2 == 1;

    (info.width, info.height) = if is_sideways { (height, width) } else { (width, height) };
    info.fps = parse_fraction(&stream["avg_frame_rate"]).or_else(|| parse_fraction(&stream["r_frame_rate"]));
    info.video_codec = stream["codec_name"].as_str().unwrap_or("").to_string();
    info.pixel_format = stream["pix_fmt"].as_str().unwrap_or("").to_string();
}

fn parse_seconds(value: &Value) -> f64 {
    value
        .as_str()
        .and_then(|text| text.parse::<f64>().ok())
        .filter(|seconds| seconds.is_finite() && *seconds > 0.0)
        .unwrap_or(0.0)
}

fn parse_fraction(value: &Value) -> Option<(u32, u32)> {
    let (num, den) = value.as_str()?.split_once('/')?;
    let (num, den) = (num.parse().ok()?, den.parse().ok()?);
    (num > 0 && den > 0).then_some((num, den))
}

/// Certains fichiers (captures d'un navigateur) n'annoncent pas leur duree :
/// on les parcourt sans les decoder pour la mesurer.
fn measure_duration(path: &str) -> f64 {
    let output = tool("ffmpeg")
        .args(["-v", "error", "-nostdin", "-i", path, "-c", "copy", "-f", "null", "-progress", "pipe:1", "-"])
        .output();
    output
        .map(|o| String::from_utf8_lossy(&o.stdout).lines().filter_map(parse_progress).last().unwrap_or(0.0))
        .unwrap_or(0.0)
}

/// Lit la position atteinte, en secondes, dans une ligne de `-progress`.
/// `out_time_ms` est en microsecondes malgre son nom, comme `out_time_us`.
pub fn parse_progress(line: &str) -> Option<f64> {
    let value = line.trim().strip_prefix("out_time_us=").or_else(|| line.trim().strip_prefix("out_time_ms="))?;
    value.parse::<f64>().ok().map(|micros| (micros / 1_000_000.0).max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn lit_un_clip_de_telephone_filme_debout() {
        let info = parse_media_info(&json!({
            "format": { "duration": "12.5" },
            "streams": [
                { "codec_type": "video", "codec_name": "h264", "pix_fmt": "yuv420p", "width": 1920, "height": 1080,
                  "avg_frame_rate": "30000/1001", "side_data_list": [{ "rotation": -90 }] },
                { "codec_type": "audio" }
            ]
        }));
        assert_eq!((info.width, info.height), (1080, 1920));
        assert_eq!(info.fps, Some((30000, 1001)));
        assert_eq!(info.duration, 12.5);
        assert_eq!(info.video_codec, "h264");
        assert!(info.has_audio);
    }

    #[test]
    fn ignore_la_pochette_d_un_morceau() {
        let info = parse_media_info(&json!({
            "format": { "duration": "200" },
            "streams": [
                { "codec_type": "audio" },
                { "codec_type": "video", "width": 600, "height": 600, "disposition": { "attached_pic": 1 } }
            ]
        }));
        assert_eq!(info.video_stream, None);
        assert!(info.has_audio);
    }

    #[test]
    fn prend_la_duree_des_pistes_a_defaut_de_celle_du_fichier() {
        let info = parse_media_info(&json!({
            "format": {},
            "streams": [{ "codec_type": "audio", "duration": "3.5" }, { "codec_type": "audio", "duration": "N/A" }]
        }));
        assert_eq!(info.duration, 3.5);
    }

    #[test]
    fn lit_la_progression_en_microsecondes() {
        assert_eq!(parse_progress("out_time_us=3500000"), Some(3.5));
        assert_eq!(parse_progress("out_time_ms=3500000"), Some(3.5));
        assert_eq!(parse_progress("out_time_ms=N/A"), None);
        assert_eq!(parse_progress("frame=12"), None);
    }

    #[test]
    fn un_fichier_absent_n_a_pas_de_duree() {
        assert_eq!(probe("/chemin/qui/n/existe/pas.mp4"), MediaInfo::default());
    }
}
