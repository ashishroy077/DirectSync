use crate::error::{CoreError, CoreResult};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Controls how Apple high-efficiency formats (`.HEIC`, `.MOV`/`.HEVC`) are stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TranscodeMode {
    /// Store raw `.HEIC` and `.MOV`/`.HEVC` unmodified (default).
    #[default]
    KeepOriginal,
    /// Convert `.HEIC` -> `.JPG` and `.MOV`/`.HEVC` -> `.MP4` without keeping originals.
    ConvertOrRemux,
    /// Keep unmodified Apple originals and emit converted `.JPG`/`.MP4` copies under `converted/`.
    DualKeep,
}

/// Video conversion strategy for `.MOV` / `.HEVC` assets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum VideoConversionStrategy {
    /// Lossless instant container remux (`ffmpeg -c copy -map_metadata 0 -movflags +faststart`).
    #[default]
    LosslessRemuxMp4,
    /// Re-encode to H.264/AAC (`libx264` or hardware encoder) for legacy players.
    TranscodeH264,
}

/// Optional sidecar executable locator (`ffmpeg`).
#[derive(Debug, Clone, Default)]
pub struct SidecarTools {
    pub ffmpeg_path: Option<PathBuf>,
}

impl SidecarTools {
    /// Probes `PATH` (and optional custom bin directory) for `ffmpeg` / `ffmpeg.exe`.
    pub fn discover(extra_bin_dir: Option<&Path>) -> Self {
        let bin_name = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };

        if let Some(dir) = extra_bin_dir {
            let candidate = dir.join(bin_name);
            if candidate.is_file() {
                return Self {
                    ffmpeg_path: Some(candidate),
                };
            }
        }

        if let Some(path_var) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path_var) {
                let candidate = dir.join(bin_name);
                if candidate.is_file() {
                    return Self {
                        ffmpeg_path: Some(candidate),
                    };
                }
            }
        }

        Self { ffmpeg_path: None }
    }

    pub fn is_ffmpeg_available(&self) -> bool {
        self.ffmpeg_path.is_some()
    }
}

/// Computes the target relative path for a converted/remuxed copy.
pub fn converted_relative_path(
    original_relative: &str,
    mode: TranscodeMode,
    new_ext: &str,
) -> String {
    let swapped = replace_extension(original_relative, new_ext);
    match mode {
        TranscodeMode::DualKeep => format!("converted/{swapped}"),
        TranscodeMode::ConvertOrRemux | TranscodeMode::KeepOriginal => swapped,
    }
}

fn replace_extension(rel: &str, new_ext: &str) -> String {
    match rel.rsplit_once('.') {
        Some((stem, _)) => format!("{stem}.{new_ext}"),
        None => format!("{rel}.{new_ext}"),
    }
}

/// Builds `ffmpeg` CLI arguments for `.MOV`/`.HEVC` -> `.MP4` conversion,
/// preserving metadata and QuickTime atoms (`-map_metadata 0`).
pub fn build_video_ffmpeg_args(
    input: &Path,
    output: &Path,
    strategy: VideoConversionStrategy,
) -> Vec<String> {
    let mut args = vec![
        "-y".to_string(),
        "-i".to_string(),
        input.to_string_lossy().to_string(),
        "-map_metadata".to_string(),
        "0".to_string(),
    ];

    match strategy {
        VideoConversionStrategy::LosslessRemuxMp4 => {
            args.extend([
                "-c".to_string(),
                "copy".to_string(),
                "-movflags".to_string(),
                "+faststart".to_string(),
            ]);
        }
        VideoConversionStrategy::TranscodeH264 => {
            args.extend([
                "-c:v".to_string(),
                "libx264".to_string(),
                "-crf".to_string(),
                "18".to_string(),
                "-preset".to_string(),
                "medium".to_string(),
                "-pix_fmt".to_string(),
                "yuv420p".to_string(),
                "-c:a".to_string(),
                "aac".to_string(),
                "-b:a".to_string(),
                "192k".to_string(),
                "-movflags".to_string(),
                "+faststart".to_string(),
            ]);
        }
    }

    args.push(output.to_string_lossy().to_string());
    args
}

/// Builds `ffmpeg` CLI arguments for `.HEIC`/`.HEIF` -> `.JPG` conversion,
/// preserving EXIF metadata (`-map_metadata 0`) and high JPEG quality (`-q:v 2`).
pub fn build_heic_to_jpg_args(input: &Path, output: &Path) -> Vec<String> {
    vec![
        "-y".to_string(),
        "-i".to_string(),
        input.to_string_lossy().to_string(),
        "-map_metadata".to_string(),
        "0".to_string(),
        "-q:v".to_string(),
        "2".to_string(),
        output.to_string_lossy().to_string(),
    ]
}

/// Executes an `ffmpeg` sidecar conversion if `ffmpeg` is available and the asset extension
/// is `.heic`/`.heif` or `.mov`/`.hevc`. Returns `Ok(Some(transcoded_rel))` on conversion,
/// or `Ok(None)` if no conversion applies or `ffmpeg` is not installed.
pub fn maybe_convert_asset(
    tools: &SidecarTools,
    backup_root: &Path,
    original_relative: &str,
    mode: TranscodeMode,
    video_strategy: VideoConversionStrategy,
) -> CoreResult<Option<String>> {
    if mode == TranscodeMode::KeepOriginal {
        return Ok(None);
    }
    let Some(ffmpeg) = &tools.ffmpeg_path else {
        return Ok(None);
    };

    let lower = original_relative.to_ascii_lowercase();
    let (new_ext, args_fn): (&str, bool) = if lower.ends_with(".heic") || lower.ends_with(".heif") {
        ("jpg", false)
    } else if lower.ends_with(".mov") || lower.ends_with(".hevc") {
        ("mp4", true)
    } else {
        return Ok(None);
    };

    let out_rel = converted_relative_path(original_relative, mode, new_ext);
    let in_abs = backup_root.join(original_relative);
    let out_abs = backup_root.join(&out_rel);

    if let Some(parent) = out_abs.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let args = if args_fn {
        build_video_ffmpeg_args(&in_abs, &out_abs, video_strategy)
    } else {
        build_heic_to_jpg_args(&in_abs, &out_abs)
    };

    let status = Command::new(ffmpeg).args(&args).status()?;
    if !status.success() {
        return Err(CoreError::Config(format!(
            "ffmpeg conversion failed for {original_relative} with status {status}"
        )));
    }

    Ok(Some(out_rel))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_lossless_remux_and_dual_keep_paths() {
        let rel = converted_relative_path(
            "2025/04 - April/18/IMG_4210.MOV",
            TranscodeMode::DualKeep,
            "mp4",
        );
        assert_eq!(rel, "converted/2025/04 - April/18/IMG_4210.mp4");

        let args = build_video_ffmpeg_args(
            Path::new("in.mov"),
            Path::new("out.mp4"),
            VideoConversionStrategy::LosslessRemuxMp4,
        );
        assert!(args.windows(2).any(|w| w == ["-c", "copy"]));
        assert!(args.windows(2).any(|w| w == ["-map_metadata", "0"]));
    }
}
