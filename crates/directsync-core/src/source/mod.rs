pub mod adb;
pub mod afc;
#[cfg(any(test, feature = "mock"))]
pub mod mock;
pub mod mtp;

use crate::error::{CoreError, CoreResult};
use crate::models::{DevicePlatform, RemoteMediaEntry, ScanProgressEvent, TransportMode};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};

/// Basic identity and diagnostic status of a connected device.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteDeviceInfo {
    pub udid: String,
    pub display_name: String,
    pub transport_mode: TransportMode,
    #[serde(default)]
    pub platform: DevicePlatform,
    #[serde(default)]
    pub product_type: Option<String>,
    #[serde(default)]
    pub product_version: Option<String>,
}

/// Abstract media source implemented by USB/AFC, Wi-Fi LAN, and Mock test devices.
#[async_trait]
pub trait MediaSource: Send + Sync {
    /// Returns identity metadata for the active device.
    fn device_info(&self) -> &RemoteDeviceInfo;

    /// Verifies pairing, unlock state, and transport readiness before scanning.
    async fn preflight(&self) -> CoreResult<()>;

    /// Lists all discoverable media files (e.g. under `/DCIM` and `/PhotoData/Mutations`).
    async fn list_media(&self) -> CoreResult<Vec<RemoteMediaEntry>>;

    /// Lists media files while reporting scan progress and honoring `cancel_flag`.
    async fn list_media_with_progress(
        &self,
        cancel_flag: Option<&AtomicBool>,
        on_progress: &mut (dyn FnMut(ScanProgressEvent) + Send),
    ) -> CoreResult<Vec<RemoteMediaEntry>> {
        if cancel_flag.map_or(false, |f| f.load(Ordering::Relaxed)) {
            return Err(CoreError::Cancelled);
        }
        let entries = self.list_media().await?;
        on_progress(ScanProgressEvent {
            discovered_files: entries.len(),
            current_dir: "/DCIM".to_string(),
        });
        Ok(entries)
    }

    /// Reads up to `len` bytes from `remote_path` starting at `offset`.
    /// Returning an empty `Vec<u8>` indicates EOF.
    async fn read_chunk(&self, remote_path: &str, offset: u64, len: usize) -> CoreResult<Vec<u8>>;

    /// Streams `remote_path` sequentially from `start_offset` up to `expected_size`,
    /// invoking `on_chunk` for each received slice. Transports like `AfcSource` override
    /// this to keep a single file handle open across the entire file transfer.
    async fn stream_from_offset(
        &self,
        remote_path: &str,
        start_offset: u64,
        expected_size: u64,
        chunk_size: usize,
        on_chunk: &mut (dyn for<'a> FnMut(&'a [u8]) -> CoreResult<()> + Send),
    ) -> CoreResult<u64> {
        let mut offset = start_offset;
        while offset < expected_size {
            let to_read = ((expected_size - offset) as usize).min(chunk_size);
            let chunk = self.read_chunk(remote_path, offset, to_read).await?;
            if chunk.is_empty() {
                return Err(CoreError::TransferSizeMismatch {
                    remote_path: remote_path.to_string(),
                    expected_bytes: expected_size,
                    actual_bytes: offset,
                });
            }
            on_chunk(&chunk)?;
            offset += chunk.len() as u64;
        }
        Ok(offset)
    }
}
