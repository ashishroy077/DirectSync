pub mod android;
pub mod exif_meta;
pub mod grouping;
pub mod quicktime;
pub mod transcode;

use chrono::{DateTime, FixedOffset, Local};
use std::path::Path;

/// Unified metadata extracted from a staged image, video, or `.AAE` adjustment sidecar.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExtractedMetadata {
    pub captured_at: Option<DateTime<FixedOffset>>,
    pub content_identifier: Option<String>,
    pub source_tag: Option<&'static str>,
}

/// Extracts capture timestamp (with timezone offset) and Live Photo `ContentIdentifier`
/// from a staged media file on disk based on its filename extension.
pub fn extract_metadata_from_file(path: &Path, remote_path: &str) -> ExtractedMetadata {
    let ext = remote_path
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();

    let mut meta = match ext.as_str() {
        "jpg" | "jpeg" | "heic" | "heif" | "dng" | "tif" | "tiff" | "png" | "webp" => {
            let ex = exif_meta::parse_exif_from_file(path);
            ExtractedMetadata {
                captured_at: ex.captured_at,
                content_identifier: ex.content_identifier,
                source_tag: ex.source_tag,
            }
        }
        "mov" | "mp4" | "m4v" | "3gp" => {
            let local_offset = *Local::now().offset();
            let qt = quicktime::parse_quicktime_from_file(path, local_offset);
            ExtractedMetadata {
                captured_at: qt.captured_at,
                content_identifier: qt.content_identifier,
                source_tag: qt.source_tag,
            }
        }
        "aae" => parse_aae_metadata(path),
        _ => ExtractedMetadata::default(),
    };

    if meta.captured_at.is_none() {
        if let Some((dt, tag)) = android::parse_android_filename_timestamp(remote_path) {
            meta.captured_at = Some(dt);
            meta.source_tag = Some(tag);
        }
    }

    meta
}

/// Reads an Apple `.AAE` XML property list for `adjustmentTimestamp` if needed as a fallback.
pub fn parse_aae_metadata(path: &Path) -> ExtractedMetadata {
    let Ok(val) = plist::Value::from_file(path) else {
        return ExtractedMetadata::default();
    };
    let Some(dict) = val.as_dictionary() else {
        return ExtractedMetadata::default();
    };
    let captured_at = dict
        .get("adjustmentTimestamp")
        .and_then(|v| v.as_date())
        .and_then(|d| {
            let st: std::time::SystemTime = d.into();
            let dt: DateTime<chrono::Utc> = st.into();
            Some(dt.with_timezone(&FixedOffset::east_opt(0)?))
        });

    ExtractedMetadata {
        captured_at,
        content_identifier: None,
        source_tag: captured_at.map(|_| "AAE:adjustmentTimestamp"),
    }
}
