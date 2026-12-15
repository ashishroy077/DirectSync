use crate::media::transcode::{TranscodeMode, VideoConversionStrategy};
use chrono::{DateTime, FixedOffset, NaiveDate};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Media classification stored in SQLite and emitted in reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AssetType {
    Photo,
    RawPhoto,
    Video,
    LivePhotoVideo,
    EditRender,
    EditSidecar,
}

impl AssetType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Photo => "PHOTO",
            Self::RawPhoto => "RAW_PHOTO",
            Self::Video => "VIDEO",
            Self::LivePhotoVideo => "LIVE_PHOTO_VIDEO",
            Self::EditRender => "EDIT_RENDER",
            Self::EditSidecar => "EDIT_SIDECAR",
        }
    }

    pub fn from_str(value: &str) -> Self {
        match value {
            "RAW_PHOTO" => Self::RawPhoto,
            "VIDEO" => Self::Video,
            "LIVE_PHOTO_VIDEO" => Self::LivePhotoVideo,
            "EDIT_RENDER" => Self::EditRender,
            "EDIT_SIDECAR" => Self::EditSidecar,
            _ => Self::Photo,
        }
    }

    /// Infers an asset type from its device remote path and extension.
    pub fn infer_from_path(remote_path: &str) -> Self {
        let lower = remote_path.to_ascii_lowercase();
        let file_name = lower.rsplit('/').next().unwrap_or(&lower);

        if lower.ends_with(".aae") {
            Self::EditSidecar
        } else if lower.contains("/photodata/mutations/") || file_name.starts_with("img_e") {
            Self::EditRender
        } else if lower.ends_with(".dng") {
            Self::RawPhoto
        } else if lower.ends_with(".mov")
            || lower.ends_with(".mp4")
            || lower.ends_with(".m4v")
            || lower.ends_with(".3gp")
        {
            Self::Video
        } else {
            Self::Photo
        }
    }
}

/// Persistence state of an ingested asset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AssetStatus {
    Staged,
    Completed,
    Failed,
}

impl AssetStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Staged => "STAGED",
            Self::Completed => "COMPLETED",
            Self::Failed => "FAILED",
        }
    }

    pub fn from_str(value: &str) -> Self {
        match value {
            "STAGED" => Self::Staged,
            "FAILED" => Self::Failed,
            _ => Self::Completed,
        }
    }
}

/// Source device platform recorded in diagnostics and SQLite session history.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DevicePlatform {
    Ios,
    Android,
    #[default]
    Unknown,
}

impl DevicePlatform {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Ios => "IOS",
            Self::Android => "ANDROID",
            Self::Unknown => "UNKNOWN",
        }
    }

    pub fn from_str(value: &str) -> Self {
        match value.trim().to_ascii_uppercase().as_str() {
            "IOS" => Self::Ios,
            "ANDROID" => Self::Android,
            _ => Self::Unknown,
        }
    }

    pub fn from_transport(mode: TransportMode) -> Self {
        match mode {
            TransportMode::Usb => Self::Ios,
            TransportMode::AndroidMtp | TransportMode::AndroidAdb => Self::Android,
            TransportMode::Wifi | TransportMode::Mock => Self::Unknown,
        }
    }
}

/// Transport mode used for a sync session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TransportMode {
    Usb,
    AndroidMtp,
    AndroidAdb,
    Wifi,
    Mock,
}

impl TransportMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Usb => "USB",
            Self::AndroidMtp => "ANDROID_MTP",
            Self::AndroidAdb => "ANDROID_ADB",
            Self::Wifi => "WIFI",
            Self::Mock => "MOCK",
        }
    }
}

/// Lifecycle state of a sync session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SessionStatus {
    InProgress,
    Paused,
    Completed,
    Aborted,
    Failed,
}

impl SessionStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::InProgress => "IN_PROGRESS",
            Self::Paused => "PAUSED",
            Self::Completed => "COMPLETED",
            Self::Aborted => "ABORTED",
            Self::Failed => "FAILED",
        }
    }
}

/// Supported folder organization schemes for destination files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FolderPattern {
    YearMonthNameDay, // YYYY/MM - Month/DD/
    YearIsoDate,      // YYYY/YYYY-MM-DD/
    FlatTimestamp,    // YYYYMMDD_HHMMSS_OriginalName.ext
}

impl FolderPattern {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::YearMonthNameDay => "YYYY/MM - Month/DD",
            Self::YearIsoDate => "YYYY/YYYY-MM-DD",
            Self::FlatTimestamp => "YYYYMMDD_HHMMSS_OriginalName",
        }
    }

    pub fn from_str_lossy(value: &str) -> Self {
        match value.trim() {
            "YYYY/YYYY-MM-DD" | "iso" => Self::YearIsoDate,
            "YYYYMMDD_HHMMSS_OriginalName" | "flat" => Self::FlatTimestamp,
            _ => Self::YearMonthNameDay,
        }
    }
}

/// Represents a media file discovered on the iOS device (or mock source).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteMediaEntry {
    pub remote_path: String,
    pub file_size: u64,
    pub remote_mtime: Option<i64>,
    pub captured_at: Option<DateTime<FixedOffset>>,
    pub content_identifier: Option<String>,
    pub asset_type: AssetType,
}

impl RemoteMediaEntry {
    pub fn file_name(&self) -> &str {
        self.remote_path
            .rsplit('/')
            .next()
            .unwrap_or(&self.remote_path)
    }
}

/// Stored backup destination profile.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupRoot {
    pub root_id: i64,
    pub label: String,
    pub base_path: PathBuf,
    pub folder_pattern: String,
}

/// Stored asset record in SQLite.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackedUpAsset {
    pub id: i64,
    pub device_udid: String,
    pub root_id: i64,
    pub session_id: Option<String>,
    pub remote_path: String,
    pub relative_local_path: String,
    pub transcoded_relative_path: Option<String>,
    pub blake3_hash: String,
    pub file_size: u64,
    pub remote_mtime: Option<i64>,
    pub captured_at: Option<String>,
    pub content_identifier: Option<String>,
    pub asset_type: AssetType,
    pub status: AssetStatus,
    pub error_message: Option<String>,
    pub retry_count: i64,
}

/// Sync configuration options.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncOptions {
    pub folder_pattern: FolderPattern,
    /// When true, skip files whose BLAKE3 digest already exists in `backed_up_assets`
    /// even if transferred from another path or device reset.
    pub global_hash_dedupe: bool,
    /// Threshold in bytes above which byte-range `.part` resume is enabled.
    pub resume_threshold_bytes: u64,
    /// Chunk size used while streaming from the MediaSource.
    pub stream_chunk_size: usize,
    /// When true, compute scan/diff only without copying bytes.
    pub dry_run: bool,
    /// Apple format conversion mode (`KEEP_ORIGINAL`, `CONVERT_OR_REMUX`, `DUAL_KEEP`).
    pub transcode_mode: TranscodeMode,
    /// Video conversion strategy when `transcode_mode` is not `KEEP_ORIGINAL`.
    pub video_strategy: VideoConversionStrategy,
    /// When true, skip `.PNG` screenshots during scan and sync.
    pub exclude_screenshots: bool,
    /// When set, skip assets captured before this date (UTC/local date comparison).
    pub after_date: Option<NaiveDate>,
    /// When true, ignore SQLite delta fast-path and re-transfer all discovered assets.
    #[serde(default)]
    pub force_full: bool,
    /// Android directories to scan when syncing over MTP/ADB (e.g. `/DCIM`, `/Pictures`, `/Movies`).
    #[serde(default = "default_android_roots")]
    pub android_roots: Vec<String>,
    /// When true, extract embedded Pixel/Samsung Motion Photo `.mp4` clips alongside still `.jpg`s.
    #[serde(default)]
    pub extract_motion_photos: bool,
    /// Optional secondary drive or mapped NAS mirror folder (`3-2-1` redundancy).
    #[serde(default)]
    pub mirror_dest_path: Option<PathBuf>,
}

pub fn default_android_roots() -> Vec<String> {
    vec![
        "/DCIM".to_string(),
        "/Pictures".to_string(),
        "/Movies".to_string(),
    ]
}

impl Default for SyncOptions {
    fn default() -> Self {
        Self {
            folder_pattern: FolderPattern::YearMonthNameDay,
            global_hash_dedupe: true,
            resume_threshold_bytes: 100 * 1024 * 1024, // 100 MiB
            stream_chunk_size: 1024 * 1024,           // 1 MiB
            dry_run: false,
            transcode_mode: TranscodeMode::KeepOriginal,
            video_strategy: VideoConversionStrategy::LosslessRemuxMp4,
            exclude_screenshots: false,
            after_date: None,
            force_full: false,
            android_roots: default_android_roots(),
            extract_motion_photos: false,
            mirror_dest_path: None,
        }
    }
}

/// Real-time progress snapshot emitted while scanning a device library.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanProgressEvent {
    pub discovered_files: usize,
    pub current_dir: String,
}

/// Output of a dry-run scan/triage pass.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanReport {
    pub device_udid: String,
    pub total_remote_files: usize,
    pub pending_files: usize,
    pub skipped_files: usize,
    pub pending_bytes: u64,
    pub suspected_offloaded_stubs: usize,
    pub pending_entries: Vec<RemoteMediaEntry>,
}

/// Output summary of a completed or interrupted sync session.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncReport {
    pub session_id: String,
    pub device_udid: String,
    pub status: SessionStatus,
    pub files_transferred: usize,
    pub files_skipped_fast_path: usize,
    pub files_deduped_by_hash: usize,
    pub files_failed: usize,
    pub bytes_transferred: u64,
    pub bytes_resumed: u64,
}

/// Output summary of a local backup integrity verification run.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerifyReport {
    pub total_checked: usize,
    pub valid_files: usize,
    pub missing_files: Vec<String>,
    pub corrupted_files: Vec<String>,
}

/// Real-time progress snapshot emitted during a sync session.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncProgressEvent {
    pub session_id: String,
    pub file_index: usize,
    pub total_files: usize,
    pub current_file: String,
    pub bytes_transferred: u64,
    pub total_bytes: u64,
    pub throughput_mbps: f64,
    pub eta_seconds: Option<u64>,
}

/// Historical sync session record exposed to CLI and UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionSummary {
    pub session_id: String,
    pub device_udid: String,
    pub transport_mode: String,
    #[serde(default)]
    pub platform: DevicePlatform,
    pub status: String,
    pub started_at: String,
    pub completed_at: Option<String>,
    pub files_transferred: i64,
    pub files_skipped: i64,
    pub files_failed: i64,
    pub bytes_transferred: i64,
}

/// Parses an optional `YYYY-MM-DD` date filter string into a `NaiveDate`.
pub fn parse_filter_date(raw: Option<&str>) -> crate::error::CoreResult<Option<NaiveDate>> {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        Some(text) => NaiveDate::parse_from_str(text, "%Y-%m-%d")
            .map(Some)
            .map_err(|e| crate::error::CoreError::Config(format!("Invalid after_date '{text}': {e}"))),
        None => Ok(None),
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BucketStorageStat {
    pub key: String,
    pub files: usize,
    pub bytes: u64,
}

/// Aggregated analytics across a backup root stored in SQLite.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StorageAnalyticsSummary {
    pub total_asset_rows: usize,
    pub unique_stored_files: usize,
    pub total_stored_bytes: u64,
    pub deduped_files: usize,
    pub deduped_bytes_saved: u64,
    pub by_device: Vec<BucketStorageStat>,
    pub by_year: Vec<BucketStorageStat>,
    pub by_type: Vec<BucketStorageStat>,
}

/// Summary generated after full BLAKE3 integrity audit showing what is verified safe to clear from phones.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SafeToClearSummary {
    pub verified_files: usize,
    pub verified_bytes: u64,
    pub earliest_captured_date: Option<String>,
    pub latest_captured_date: Option<String>,
    pub integrity_clean: bool,
    pub by_device: Vec<BucketStorageStat>,
}
