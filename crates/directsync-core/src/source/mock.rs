use crate::error::{CoreError, CoreResult};
use crate::models::{AssetType, DevicePlatform, RemoteMediaEntry, TransportMode};
use crate::source::{MediaSource, RemoteDeviceInfo};
use async_trait::async_trait;
use chrono::{DateTime, FixedOffset, TimeZone};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};

/// In-memory virtual iPhone file entry used for deterministic tests and CLI dry runs.
#[derive(Debug, Clone)]
pub struct MockFile {
    pub entry: RemoteMediaEntry,
    pub bytes: Vec<u8>,
}

/// Virtual iOS device implementing `MediaSource` with optional fault injection
/// to simulate mid-transfer USB disconnects.
pub struct MockDeviceSource {
    info: RemoteDeviceInfo,
    files: BTreeMap<String, MockFile>,
    fail_after_bytes: Option<u64>,
    bytes_served: AtomicU64,
}

impl MockDeviceSource {
    /// Creates an empty mock iOS device.
    pub fn new(udid: impl Into<String>, display_name: impl Into<String>) -> Self {
        Self {
            info: RemoteDeviceInfo {
                udid: udid.into(),
                display_name: display_name.into(),
                transport_mode: TransportMode::Mock,
                platform: DevicePlatform::Ios,
                product_type: Some("iPhone16,1".to_string()),
                product_version: Some("18.2".to_string()),
            },
            files: BTreeMap::new(),
            fail_after_bytes: None,
            bytes_served: AtomicU64::new(0),
        }
    }

    /// Creates a realistic sample iPhone library containing photos, a Live Photo pair,
    /// an edited render + `.AAE` sidecar, a large video, and a suspected iCloud stub.
    pub fn with_sample_library() -> Self {
        let mut dev = Self::new("00008130-MOCKIPHONE15", "Ashish's Mock iPhone");

        let tz = FixedOffset::east_opt(0).unwrap();
        let t1 = tz.with_ymd_and_hms(2025, 4, 18, 14, 30, 0).unwrap();
        let t2 = tz.with_ymd_and_hms(2025, 4, 18, 14, 31, 5).unwrap();
        let t3 = tz.with_ymd_and_hms(2025, 11, 3, 19, 15, 42).unwrap();

        dev.add_file(
            "/DCIM/100APPLE/IMG_4210.HEIC",
            b"MOCK-HEIC-STILL-IMG_4210-DATA".to_vec(),
            Some(t1),
            Some("CID-LIVE-4210".to_string()),
            AssetType::Photo,
        );
        dev.add_file(
            "/DCIM/100APPLE/IMG_4210.MOV",
            b"MOCK-MOV-LIVE-VIDEO-IMG_4210-DATA".to_vec(),
            Some(t1),
            Some("CID-LIVE-4210".to_string()),
            AssetType::LivePhotoVideo,
        );
        dev.add_file(
            "/DCIM/100APPLE/IMG_4211.HEIC",
            b"MOCK-HEIC-ORIGINAL-IMG_4211".to_vec(),
            Some(t2),
            None,
            AssetType::Photo,
        );
        dev.add_file(
            "/DCIM/100APPLE/IMG_E4211.HEIC",
            b"MOCK-HEIC-EDITED-IMG_E4211".to_vec(),
            Some(t2),
            None,
            AssetType::EditRender,
        );
        dev.add_file(
            "/DCIM/100APPLE/IMG_4211.AAE",
            b"<plist><dict><key>adjustmentFormatIdentifier</key><string>com.apple.photo</string></dict></plist>".to_vec(),
            Some(t2),
            None,
            AssetType::EditSidecar,
        );
        // Simulate a multi-megabyte 4K video for byte-range resume testing
        let video_payload = vec![0x5Au8; 3 * 1024 * 1024 + 512];
        dev.add_file(
            "/DCIM/101APPLE/IMG_5001.MOV",
            video_payload,
            Some(t3),
            None,
            AssetType::Video,
        );

        dev
    }

    /// Adds a virtual file to the mock device.
    pub fn add_file(
        &mut self,
        remote_path: impl Into<String>,
        bytes: Vec<u8>,
        captured_at: Option<DateTime<FixedOffset>>,
        content_identifier: Option<String>,
        asset_type: AssetType,
    ) {
        let remote_path = remote_path.into();
        let entry = RemoteMediaEntry {
            remote_path: remote_path.clone(),
            file_size: bytes.len() as u64,
            remote_mtime: captured_at.map(|dt| dt.timestamp()),
            captured_at,
            content_identifier,
            asset_type,
        };
        self.files.insert(remote_path, MockFile { entry, bytes });
    }

    /// Configures the mock device to simulate a USB disconnect after `limit` bytes are read.
    pub fn set_fail_after_bytes(&mut self, limit: Option<u64>) {
        self.fail_after_bytes = limit;
        self.bytes_served.store(0, Ordering::SeqCst);
    }
}

#[async_trait]
impl MediaSource for MockDeviceSource {
    fn device_info(&self) -> &RemoteDeviceInfo {
        &self.info
    }

    async fn preflight(&self) -> CoreResult<()> {
        Ok(())
    }

    async fn list_media(&self) -> CoreResult<Vec<RemoteMediaEntry>> {
        Ok(self.files.values().map(|f| f.entry.clone()).collect())
    }

    async fn read_chunk(&self, remote_path: &str, offset: u64, len: usize) -> CoreResult<Vec<u8>> {
        let file = self.files.get(remote_path).ok_or_else(|| {
            CoreError::Device(format!("mock file not found: {remote_path}"))
        })?;

        let start = offset as usize;
        if start >= file.bytes.len() {
            return Ok(Vec::new());
        }

        let end = (start.saturating_add(len)).min(file.bytes.len());
        let chunk = &file.bytes[start..end];

        if let Some(limit) = self.fail_after_bytes {
            let prev = self.bytes_served.fetch_add(chunk.len() as u64, Ordering::SeqCst);
            if prev.saturating_add(chunk.len() as u64) > limit {
                return Err(CoreError::SimulatedDisconnect(format!(
                    "{remote_path} at offset {offset} (limit {limit} bytes)"
                )));
            }
        }

        Ok(chunk.to_vec())
    }
}

/// Virtual Android phone implementing `MediaSource` (gated behind `cfg(any(test, feature = "mock"))`).
/// Simulates `/DCIM`, `/Pictures/Screenshots`, `/Movies`, RAW `.dng`, and Motion Photos.
pub struct MockAndroidSource {
    inner: MockDeviceSource,
}

impl MockAndroidSource {
    pub fn new(udid: impl Into<String>, display_name: impl Into<String>) -> Self {
        let mut inner = MockDeviceSource::new(udid, display_name);
        inner.info.transport_mode = TransportMode::AndroidMtp;
        inner.info.platform = DevicePlatform::Android;
        inner.info.product_type = Some("Pixel 9 Pro".to_string());
        inner.info.product_version = Some("Android 15".to_string());
        Self { inner }
    }

    /// Creates a realistic mock Android camera + multi-root library for CLI E2E and unit tests.
    pub fn with_sample_library() -> Self {
        let mut dev = Self::new("MOCK-ANDROID-MTP-PIXEL9", "Mock Pixel 9 Pro");
        let tz = FixedOffset::east_opt(0).unwrap();
        let t1 = tz.with_ymd_and_hms(2025, 5, 12, 10, 15, 0).unwrap();
        let t2 = tz.with_ymd_and_hms(2025, 5, 13, 18, 40, 0).unwrap();

        dev.add_file(
            "/DCIM/Camera/PXL_20250512_101500001.jpg",
            b"MOCK-ANDROID-JPEG-PIXEL".to_vec(),
            Some(t1),
            None,
            AssetType::Photo,
        );
        dev.add_file(
            "/DCIM/Camera/PXL_20250512_101500001.dng",
            b"MOCK-ANDROID-RAW-DNG-PIXEL".to_vec(),
            Some(t1),
            None,
            AssetType::RawPhoto,
        );
        dev.add_file(
            "/Pictures/Screenshots/Screenshot_20250513-184000.png",
            b"MOCK-ANDROID-SCREENSHOT-PNG".to_vec(),
            Some(t2),
            None,
            AssetType::Photo,
        );
        dev.add_file(
            "/Movies/Instagram/VID_20250513_184000.mp4",
            b"MOCK-ANDROID-MP4-CLIP".to_vec(),
            Some(t2),
            None,
            AssetType::Video,
        );
        dev
    }

    pub fn add_file(
        &mut self,
        remote_path: impl Into<String>,
        bytes: Vec<u8>,
        captured_at: Option<DateTime<FixedOffset>>,
        content_identifier: Option<String>,
        asset_type: AssetType,
    ) {
        self.inner
            .add_file(remote_path, bytes, captured_at, content_identifier, asset_type);
    }
}

#[async_trait]
impl MediaSource for MockAndroidSource {
    fn device_info(&self) -> &RemoteDeviceInfo {
        self.inner.device_info()
    }

    async fn preflight(&self) -> CoreResult<()> {
        self.inner.preflight().await
    }

    async fn list_media(&self) -> CoreResult<Vec<RemoteMediaEntry>> {
        self.inner.list_media().await
    }

    async fn read_chunk(&self, remote_path: &str, offset: u64, len: usize) -> CoreResult<Vec<u8>> {
        self.inner.read_chunk(remote_path, offset, len).await
    }
}
