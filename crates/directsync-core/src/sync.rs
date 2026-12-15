use crate::db::{Database, UpsertAssetParams};
use crate::error::{CoreError, CoreResult};
use crate::media::grouping::{is_primary_asset, prepare_grouped_entries, BundleMetadataIndex};
use crate::media::transcode::{maybe_convert_asset, SidecarTools, TranscodeMode};
use crate::media::extract_metadata_from_file;
use crate::models::{
    AssetStatus, BackupRoot, RemoteMediaEntry, SafeToClearSummary, ScanProgressEvent, ScanReport,
    SessionStatus, SyncOptions, SyncProgressEvent, SyncReport, VerifyReport,
};
use crate::platform::SleepGuard;
use crate::source::MediaSource;
use crate::staging::{
    commit_staged_atomic, compute_file_blake3, ensure_staging_dir, format_relative_destination,
    prepare_resume_state, staging_part_path, write_staging_chunk,
};
use chrono::Local;
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;
use tracing::{info, warn};
use uuid::Uuid;

/// Cooperative cancellation and pause flags shared between UI/CLI callers and `SyncEngine`.
#[derive(Debug, Default)]
pub struct SyncControl {
    pub stop: AtomicBool,
    pub cancel: AtomicBool,
    pub pause: AtomicBool,
}

impl SyncControl {
    pub fn new() -> Self {
        Self::default()
    }

    /// Resets all stop/cancel/pause flags before starting or resuming a run.
    pub fn reset(&self) {
        self.stop.store(false, Ordering::Relaxed);
        self.cancel.store(false, Ordering::Relaxed);
        self.pause.store(false, Ordering::Relaxed);
    }

    /// Requests an immediate abort (`SessionStatus::Aborted`, `CoreError::Cancelled`).
    pub fn request_cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.stop.store(true, Ordering::Relaxed);
    }

    /// Requests a clean pause checkpoint (`SessionStatus::Paused`), keeping `.part` state intact.
    pub fn request_pause(&self) {
        self.pause.store(true, Ordering::Relaxed);
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    pub fn is_paused(&self) -> bool {
        self.pause.load(Ordering::Relaxed)
    }

    pub fn is_stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
}

/// Coordinates scanning, incremental diffing, staging, atomic commit, and integrity verification.
pub struct SyncEngine<'db> {
    db: &'db Database,
}

impl<'db> SyncEngine<'db> {
    pub fn new(db: &'db Database) -> Self {
        Self { db }
    }

    /// Scans `source` and evaluates which files are pending vs. already synced.
    pub async fn scan(&self, source: &dyn MediaSource, root: &BackupRoot) -> CoreResult<ScanReport> {
        self.scan_with_options(source, root, &SyncOptions::default())
            .await
    }

    /// Scans `source` using selective filters (`exclude_screenshots`, `after_date`) and
    /// evaluates which files are pending vs. already synced.
    pub async fn scan_with_options(
        &self,
        source: &dyn MediaSource,
        root: &BackupRoot,
        options: &SyncOptions,
    ) -> CoreResult<ScanReport> {
        self.scan_with_progress(source, root, options, None, |_| {})
            .await
    }

    /// Scans `source` while emitting live directory discovery progress and honoring cancellation.
    pub async fn scan_with_progress<F>(
        &self,
        source: &dyn MediaSource,
        root: &BackupRoot,
        options: &SyncOptions,
        cancel_flag: Option<&AtomicBool>,
        mut on_scan_progress: F,
    ) -> CoreResult<ScanReport>
    where
        F: FnMut(ScanProgressEvent) + Send,
    {
        if is_cancelled(cancel_flag) {
            return Err(CoreError::Cancelled);
        }
        source.preflight().await?;
        let entries = source
            .list_media_with_progress(cancel_flag, &mut on_scan_progress)
            .await?;
        let platform = source.device_info().platform;
        let udid = &source.device_info().udid;

        let mut pending_entries = Vec::new();
        let mut skipped_files = 0usize;
        let mut pending_bytes = 0u64;
        let mut suspected_offloaded_stubs = 0usize;

        for entry in entries {
            if !matches_sync_filters(&entry, platform, options) {
                continue;
            }
            if entry.file_size == 0 {
                suspected_offloaded_stubs += 1;
            }
            let already_synced = if options.force_full {
                false
            } else {
                self.db.is_fast_path_synced(
                    udid,
                    root.root_id,
                    &entry.remote_path,
                    entry.file_size,
                    entry.remote_mtime,
                )?
            };
            if already_synced {
                skipped_files += 1;
            } else {
                pending_bytes = pending_bytes.saturating_add(entry.file_size);
                pending_entries.push(entry);
            }
        }

        let total_remote_files = skipped_files + pending_entries.len();
        let pending_entries = prepare_grouped_entries(pending_entries);
        Ok(ScanReport {
            device_udid: udid.clone(),
            total_remote_files,
            pending_files: pending_entries.len(),
            skipped_files,
            pending_bytes,
            suspected_offloaded_stubs,
            pending_entries,
        })
    }

    /// Executes an incremental, crash-resumable sync from `source` into `root`.
    pub async fn sync(
        &self,
        source: &dyn MediaSource,
        root: &BackupRoot,
        options: &SyncOptions,
    ) -> CoreResult<SyncReport> {
        self.sync_cancellable(source, root, options, None, |_| {})
            .await
    }

    /// Executes an incremental, crash-resumable sync while emitting live progress snapshots
    /// and holding a Windows `SleepGuard` for the duration of the transfer.
    pub async fn sync_with_progress<F>(
        &self,
        source: &dyn MediaSource,
        root: &BackupRoot,
        options: &SyncOptions,
        on_progress: F,
    ) -> CoreResult<SyncReport>
    where
        F: FnMut(SyncProgressEvent) + Send,
    {
        self.sync_cancellable(source, root, options, None, on_progress)
            .await
    }

    /// Executes an incremental, crash-resumable, cancellable sync while streaming from
    /// sequential AFC/Wi-Fi handles and holding a Windows `SleepGuard`.
    pub async fn sync_cancellable<F>(
        &self,
        source: &dyn MediaSource,
        root: &BackupRoot,
        options: &SyncOptions,
        cancel_flag: Option<&AtomicBool>,
        on_progress: F,
    ) -> CoreResult<SyncReport>
    where
        F: FnMut(SyncProgressEvent) + Send,
    {
        self.sync_internal(source, root, options, cancel_flag, None, cancel_flag, on_progress)
            .await
    }

    /// Executes an incremental, crash-resumable, pausable and cancellable sync using a
    /// shared `SyncControl`. When paused, flushes any active `.part` file to disk, records
    /// `SessionStatus::Paused`, and returns `Ok(SyncReport { status: SessionStatus::Paused, .. })`.
    pub async fn sync_with_control<F>(
        &self,
        source: &dyn MediaSource,
        root: &BackupRoot,
        options: &SyncOptions,
        control: Option<&SyncControl>,
        on_progress: F,
    ) -> CoreResult<SyncReport>
    where
        F: FnMut(SyncProgressEvent) + Send,
    {
        self.sync_internal(
            source,
            root,
            options,
            control.map(|c| &c.cancel),
            control.map(|c| &c.pause),
            control.map(|c| &c.stop),
            on_progress,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn sync_internal<F>(
        &self,
        source: &dyn MediaSource,
        root: &BackupRoot,
        options: &SyncOptions,
        cancel_flag: Option<&AtomicBool>,
        pause_flag: Option<&AtomicBool>,
        stop_flag: Option<&AtomicBool>,
        mut on_progress: F,
    ) -> CoreResult<SyncReport>
    where
        F: FnMut(SyncProgressEvent) + Send,
    {
        if is_cancelled(cancel_flag) {
            return Err(CoreError::Cancelled);
        }
        let udid = source.device_info().udid.clone();
        if is_paused(pause_flag) {
            return Ok(SyncReport {
                session_id: Uuid::new_v4().to_string(),
                device_udid: udid,
                status: SessionStatus::Paused,
                files_transferred: 0,
                files_skipped_fast_path: 0,
                files_deduped_by_hash: 0,
                files_failed: 0,
                bytes_transferred: 0,
                bytes_resumed: 0,
            });
        }
        let _sleep_guard = SleepGuard::acquire();
        let scan = match self
            .scan_with_progress(source, root, options, stop_flag, |_| {})
            .await
        {
            Ok(report) => report,
            Err(CoreError::Cancelled) if is_paused(pause_flag) && !is_cancelled(cancel_flag) => {
                return Ok(SyncReport {
                    session_id: Uuid::new_v4().to_string(),
                    device_udid: udid,
                    status: SessionStatus::Paused,
                    files_transferred: 0,
                    files_skipped_fast_path: 0,
                    files_deduped_by_hash: 0,
                    files_failed: 0,
                    bytes_transferred: 0,
                    bytes_resumed: 0,
                });
            }
            Err(err) => return Err(err),
        };
        if is_cancelled(cancel_flag) {
            return Err(CoreError::Cancelled);
        }
        if is_paused(pause_flag) {
            return Ok(SyncReport {
                session_id: Uuid::new_v4().to_string(),
                device_udid: udid,
                status: SessionStatus::Paused,
                files_transferred: 0,
                files_skipped_fast_path: scan.skipped_files,
                files_deduped_by_hash: 0,
                files_failed: 0,
                bytes_transferred: 0,
                bytes_resumed: 0,
            });
        }
        let session_id = Uuid::new_v4().to_string();

        if options.dry_run {
            return Ok(SyncReport {
                session_id,
                device_udid: udid,
                status: SessionStatus::Completed,
                files_transferred: 0,
                files_skipped_fast_path: scan.skipped_files,
                files_deduped_by_hash: 0,
                files_failed: 0,
                bytes_transferred: 0,
                bytes_resumed: 0,
            });
        }

        let staging_dir = ensure_staging_dir(&root.base_path)?;
        let sidecar_tools = if options.transcode_mode == TranscodeMode::KeepOriginal {
            SidecarTools::default()
        } else {
            SidecarTools::discover(None)
        };
        let mut bundle_index = BundleMetadataIndex::default();
        self.db.start_session_with_platform(
            &session_id,
            &udid,
            root.root_id,
            source.device_info().transport_mode,
            source.device_info().platform,
        )?;

        let started = Instant::now();
        let total_files = scan.pending_entries.len();
        let total_bytes = scan.pending_bytes;
        let mut files_transferred = 0usize;
        let files_skipped_fast_path = scan.skipped_files;
        let mut files_deduped_by_hash = 0usize;
        let mut files_failed = 0usize;
        let mut bytes_transferred = 0u64;
        let mut bytes_resumed = 0u64;

        for (file_idx, entry) in scan.pending_entries.iter().enumerate() {
            if is_cancelled(cancel_flag) {
                self.db.finish_session(
                    &session_id,
                    files_transferred,
                    files_skipped_fast_path + files_deduped_by_hash,
                    files_failed,
                    bytes_transferred,
                    SessionStatus::Aborted,
                )?;
                return Err(CoreError::Cancelled);
            }
            if is_paused(pause_flag) {
                self.db.finish_session(
                    &session_id,
                    files_transferred,
                    files_skipped_fast_path + files_deduped_by_hash,
                    files_failed,
                    bytes_transferred,
                    SessionStatus::Paused,
                )?;
                return Ok(SyncReport {
                    session_id,
                    device_udid: udid,
                    status: SessionStatus::Paused,
                    files_transferred,
                    files_skipped_fast_path,
                    files_deduped_by_hash,
                    files_failed,
                    bytes_transferred,
                    bytes_resumed,
                });
            }

            let mut resolved_entry = entry.clone();
            let part_path = staging_part_path(&staging_dir, &udid, &entry.remote_path);
            let allow_resume = entry.file_size >= options.resume_threshold_bytes;

            let (mut part_file, mut hasher, mut offset) =
                prepare_resume_state(&part_path, entry.file_size, allow_resume)?;

            if offset > 0 {
                info!(
                    remote_path = %entry.remote_path,
                    resume_offset = offset,
                    "Resuming staged transfer from existing .part offset"
                );
                bytes_resumed = bytes_resumed.saturating_add(offset);
            }

            let stream_res = source
                .stream_from_offset(
                    &entry.remote_path,
                    offset,
                    entry.file_size,
                    options.stream_chunk_size,
                    &mut |chunk| {
                        if is_cancelled(cancel_flag) {
                            return Err(CoreError::Cancelled);
                        }
                        write_staging_chunk(&mut part_file, &mut hasher, chunk)?;
                        offset += chunk.len() as u64;
                        bytes_transferred = bytes_transferred.saturating_add(chunk.len() as u64);

                        let elapsed_secs = started.elapsed().as_secs_f64().max(0.001);
                        let throughput_mbps =
                            (bytes_transferred as f64 / (1024.0 * 1024.0)) / elapsed_secs;
                        let completed_total = bytes_transferred.saturating_add(bytes_resumed);
                        let eta_seconds = if throughput_mbps > 0.01 && total_bytes > completed_total
                        {
                            let remaining_mb =
                                (total_bytes - completed_total) as f64 / (1024.0 * 1024.0);
                            Some((remaining_mb / throughput_mbps).ceil() as u64)
                        } else {
                            Some(0)
                        };
                        on_progress(SyncProgressEvent {
                            session_id: session_id.clone(),
                            file_index: file_idx + 1,
                            total_files,
                            current_file: entry.remote_path.clone(),
                            bytes_transferred: completed_total,
                            total_bytes,
                            throughput_mbps,
                            eta_seconds,
                        });
                        if is_cancelled(cancel_flag) {
                            return Err(CoreError::Cancelled);
                        }
                        if is_paused(pause_flag) {
                            return Err(CoreError::Paused);
                        }
                        Ok(())
                    },
                )
                .await;
            part_file.flush()?;
            drop(part_file);

            if let Err(err) = stream_res {
                if matches!(err, CoreError::Paused) {
                    info!(remote_path = %entry.remote_path, "Asset transfer paused; preserving staged .part state");
                    self.db.finish_session(
                        &session_id,
                        files_transferred,
                        files_skipped_fast_path + files_deduped_by_hash,
                        files_failed,
                        bytes_transferred,
                        SessionStatus::Paused,
                    )?;
                    return Ok(SyncReport {
                        session_id,
                        device_udid: udid,
                        status: SessionStatus::Paused,
                        files_transferred,
                        files_skipped_fast_path,
                        files_deduped_by_hash,
                        files_failed,
                        bytes_transferred,
                        bytes_resumed,
                    });
                }
                let is_disconnect = matches!(
                    err,
                    CoreError::SimulatedDisconnect(_)
                        | CoreError::Device(_)
                        | CoreError::DeviceLockedOrUntrusted(_)
                        | CoreError::Cancelled
                );
                warn!(remote_path = %entry.remote_path, error = %err, "Asset transfer interrupted");
                if !matches!(err, CoreError::Cancelled) {
                    files_failed += 1;
                }

                if is_disconnect {
                    // Abort session gracefully while leaving `.part` intact for byte-range resume.
                    self.db.finish_session(
                        &session_id,
                        files_transferred,
                        files_skipped_fast_path + files_deduped_by_hash,
                        files_failed,
                        bytes_transferred,
                        SessionStatus::Aborted,
                    )?;
                    return Err(err);
                }

                let captured_str = entry.captured_at.map(|d| d.to_rfc3339());
                let err_str = err.to_string();
                self.db.upsert_asset(UpsertAssetParams {
                    device_udid: &udid,
                    root_id: root.root_id,
                    session_id: &session_id,
                    remote_path: &entry.remote_path,
                    relative_local_path: "",
                    transcoded_relative_path: None,
                    blake3_hash: &format!("failed_{}", Uuid::new_v4()),
                    file_size: entry.file_size,
                    remote_mtime: entry.remote_mtime,
                    captured_at: captured_str.as_deref(),
                    content_identifier: entry.content_identifier.as_deref(),
                    asset_type: entry.asset_type,
                    status: AssetStatus::Failed,
                    error_message: Some(&err_str),
                })?;
                continue;
            }

            if offset != entry.file_size {
                let err = CoreError::TransferSizeMismatch {
                    remote_path: entry.remote_path.clone(),
                    expected_bytes: entry.file_size,
                    actual_bytes: offset,
                };
                files_failed += 1;
                self.db.finish_session(
                    &session_id,
                    files_transferred,
                    files_skipped_fast_path + files_deduped_by_hash,
                    files_failed,
                    bytes_transferred,
                    SessionStatus::Failed,
                )?;
                return Err(err);
            }

            let digest = hasher.finalize().to_hex().to_string();

            // Extract embedded EXIF/QuickTime metadata from staged bytes and merge with
            // Live Photo / edit bundle context so dependent companions stay anchored to capture date.
            let embedded = extract_metadata_from_file(&part_path, &resolved_entry.remote_path);
            let mut resolved_cid = embedded
                .content_identifier
                .or_else(|| resolved_entry.content_identifier.clone());
            let mut resolved_dt = embedded.captured_at.or(resolved_entry.captured_at);

            if is_primary_asset(resolved_entry.asset_type) {
                bundle_index.record(
                    &resolved_entry.remote_path,
                    resolved_dt,
                    resolved_cid.as_deref(),
                );
            } else {
                let (anchor_dt, anchor_cid) =
                    bundle_index.lookup(&resolved_entry.remote_path, resolved_cid.as_deref());
                if anchor_dt.is_some() {
                    resolved_dt = anchor_dt;
                }
                if resolved_cid.is_none() {
                    resolved_cid = anchor_cid;
                }
            }

            resolved_entry.captured_at = resolved_dt;
            resolved_entry.content_identifier = resolved_cid;
            let captured_str = resolved_entry.captured_at.map(|d| d.to_rfc3339());

            // Check global hash dedupe before moving into the dated backup hierarchy.
            if options.global_hash_dedupe && !options.force_full {
                if let Some(existing_rel) =
                    self.db.find_completed_by_hash(root.root_id, &digest)?
                {
                    let existing_abs = root.base_path.join(&existing_rel);
                    if existing_abs.exists() {
                        let _ = std::fs::remove_file(&part_path);
                        files_deduped_by_hash += 1;
                        self.db.upsert_asset(UpsertAssetParams {
                            device_udid: &udid,
                            root_id: root.root_id,
                            session_id: &session_id,
                            remote_path: &resolved_entry.remote_path,
                            relative_local_path: &existing_rel,
                            transcoded_relative_path: None,
                            blake3_hash: &digest,
                            file_size: resolved_entry.file_size,
                            remote_mtime: resolved_entry.remote_mtime,
                            captured_at: captured_str.as_deref(),
                            content_identifier: resolved_entry.content_identifier.as_deref(),
                            asset_type: resolved_entry.asset_type,
                            status: AssetStatus::Completed,
                            error_message: None,
                        })?;
                        continue;
                    }
                }
            }

            let desired_rel = format_relative_destination(
                &resolved_entry,
                options.folder_pattern,
                Local::now().fixed_offset(),
            );
            let mut committed_rel =
                commit_staged_atomic(&part_path, &root.base_path, &desired_rel, &digest)?;
            let mut stored_hash = digest;
            let mut transcoded_rel: Option<String> = None;

            if options.extract_motion_photos
                && resolved_entry.asset_type == crate::models::AssetType::Photo
            {
                match crate::media::android::extract_motion_photo_mp4(
                    &root.base_path.join(&committed_rel),
                ) {
                    Ok(Some(mp4_path)) => {
                        info!(
                            remote_path = %resolved_entry.remote_path,
                            extracted_mp4 = %mp4_path.display(),
                            "Extracted embedded Motion Photo MP4 clip"
                        );
                        if let Ok(rel_mp4) = mp4_path.strip_prefix(&root.base_path) {
                            let rel_mp4_str = rel_mp4.to_string_lossy().replace('\\', "/");
                            if let (Ok(mp4_hash), Ok(mp4_meta)) = (
                                compute_file_blake3(&mp4_path),
                                std::fs::metadata(&mp4_path),
                            ) {
                                let companion_remote =
                                    format!("{}#motion.mp4", resolved_entry.remote_path);
                                self.db.upsert_asset(UpsertAssetParams {
                                    device_udid: &udid,
                                    root_id: root.root_id,
                                    session_id: &session_id,
                                    remote_path: &companion_remote,
                                    relative_local_path: &rel_mp4_str,
                                    transcoded_relative_path: None,
                                    blake3_hash: &mp4_hash,
                                    file_size: mp4_meta.len(),
                                    remote_mtime: resolved_entry.remote_mtime,
                                    captured_at: captured_str.as_deref(),
                                    content_identifier: resolved_entry
                                        .content_identifier
                                        .as_deref(),
                                    asset_type: crate::models::AssetType::LivePhotoVideo,
                                    status: AssetStatus::Completed,
                                    error_message: None,
                                })?;
                                if let Some(ref mirror_root) = options.mirror_dest_path {
                                    mirror_file_atomically(
                                        mirror_root,
                                        &root.base_path,
                                        &rel_mp4_str,
                                    )?;
                                }
                            }
                        }
                    }
                    Ok(None) => {}
                    Err(err) => {
                        warn!(
                            remote_path = %resolved_entry.remote_path,
                            error = %err,
                            "Motion Photo extraction skipped after I/O warning"
                        );
                    }
                }
            }

            if let Some(conv_rel) = maybe_convert_asset(
                &sidecar_tools,
                &root.base_path,
                &committed_rel,
                options.transcode_mode,
                options.video_strategy,
            )? {
                if options.transcode_mode == TranscodeMode::ConvertOrRemux && conv_rel != committed_rel {
                    let _ = std::fs::remove_file(root.base_path.join(&committed_rel));
                    stored_hash = compute_file_blake3(&root.base_path.join(&conv_rel))?;
                    committed_rel = conv_rel.clone();
                }
                if let Some(ref mirror_root) = options.mirror_dest_path {
                    if conv_rel != committed_rel {
                        mirror_file_atomically(mirror_root, &root.base_path, &conv_rel)?;
                    }
                }
                transcoded_rel = Some(conv_rel);
            }

            if let Some(ref mirror_root) = options.mirror_dest_path {
                mirror_file_atomically(mirror_root, &root.base_path, &committed_rel)?;
            }

            self.db.upsert_asset(UpsertAssetParams {
                device_udid: &udid,
                root_id: root.root_id,
                session_id: &session_id,
                remote_path: &resolved_entry.remote_path,
                relative_local_path: &committed_rel,
                transcoded_relative_path: transcoded_rel.as_deref(),
                blake3_hash: &stored_hash,
                file_size: resolved_entry.file_size,
                remote_mtime: resolved_entry.remote_mtime,
                captured_at: captured_str.as_deref(),
                content_identifier: resolved_entry.content_identifier.as_deref(),
                asset_type: resolved_entry.asset_type,
                status: AssetStatus::Completed,
                error_message: None,
            })?;
            files_transferred += 1;
        }

        let terminal_status = if files_failed > 0 {
            SessionStatus::Failed
        } else {
            SessionStatus::Completed
        };
        self.db.finish_session(
            &session_id,
            files_transferred,
            files_skipped_fast_path + files_deduped_by_hash,
            files_failed,
            bytes_transferred,
            terminal_status,
        )?;

        Ok(SyncReport {
            session_id,
            device_udid: udid,
            status: terminal_status,
            files_transferred,
            files_skipped_fast_path,
            files_deduped_by_hash,
            files_failed,
            bytes_transferred,
            bytes_resumed,
        })
    }

    /// Verifies that every `COMPLETED` asset under `root` exists on disk and matches its BLAKE3 hash.
    pub fn verify_backup(&self, root: &BackupRoot) -> CoreResult<VerifyReport> {
        let assets = self.db.list_completed_assets(root.root_id)?;
        let mut valid_files = 0usize;
        let mut missing_files = Vec::new();
        let mut corrupted_files = Vec::new();

        for asset in &assets {
            let abs_path = root.base_path.join(&asset.relative_local_path);
            if !abs_path.exists() {
                missing_files.push(asset.relative_local_path.clone());
                continue;
            }
            let actual = compute_file_blake3(&abs_path)?;
            if actual == asset.blake3_hash {
                valid_files += 1;
            } else {
                corrupted_files.push(asset.relative_local_path.clone());
            }
        }

        Ok(VerifyReport {
            total_checked: assets.len(),
            valid_files,
            missing_files,
            corrupted_files,
        })
    }

    /// Runs full BLAKE3 integrity verification and summarizes safe-to-clear coverage.
    pub fn verify_and_summarize(
        &self,
        root: &BackupRoot,
    ) -> CoreResult<(VerifyReport, SafeToClearSummary)> {
        let verify = self.verify_backup(root)?;
        let clean = verify.missing_files.is_empty() && verify.corrupted_files.is_empty();
        let safe = self.db.compute_safe_to_clear_summary(root.root_id, clean)?;
        Ok((verify, safe))
    }
}

fn mirror_file_atomically(mirror_root: &Path, src_base: &Path, rel_path: &str) -> CoreResult<()> {
    let src = src_base.join(rel_path);
    let dst = mirror_root.join(rel_path);
    if !src.is_file() {
        return Ok(());
    }
    if let (Ok(smeta), Ok(dmeta)) = (std::fs::metadata(&src), std::fs::metadata(&dst)) {
        if dmeta.is_file() && dmeta.len() == smeta.len() {
            return Ok(());
        }
    }
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = dst.with_extension("mirror.tmp");
    std::fs::copy(&src, &tmp)?;
    if dst.exists() {
        let _ = std::fs::remove_file(&dst);
    }
    std::fs::rename(&tmp, &dst)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{AssetType, FolderPattern};
    use crate::source::mock::MockDeviceSource;
    use chrono::{FixedOffset, TimeZone};
    use tempfile::TempDir;

    #[tokio::test]
    async fn incremental_sync_and_verify_succeed() {
        let dir = TempDir::new().unwrap();
        let db = Database::open(&dir.path().join("directsync.db")).unwrap();
        let root = db
            .ensure_backup_root("primary", dir.path(), "YYYY/MM - Month/DD")
            .unwrap();
        let source = MockDeviceSource::with_sample_library();
        let engine = SyncEngine::new(&db);
        let opts = SyncOptions::default();

        // First sync transfers all 6 sample assets.
        let r1 = engine.sync(&source, &root, &opts).await.unwrap();
        assert_eq!(r1.files_transferred, 6);
        assert_eq!(r1.files_skipped_fast_path, 0);

        // Second sync skips everything via fast-path delta detection.
        let r2 = engine.sync(&source, &root, &opts).await.unwrap();
        assert_eq!(r2.files_transferred, 0);
        assert_eq!(r2.files_skipped_fast_path, 6);

        // Integrity verification confirms 0 missing and 0 corrupted files.
        let verify = engine.verify_backup(&root).unwrap();
        assert_eq!(verify.total_checked, 6);
        assert_eq!(verify.valid_files, 6);
        assert!(verify.missing_files.is_empty());
        assert!(verify.corrupted_files.is_empty());
    }

    #[tokio::test]
    async fn cable_disconnect_resumes_large_file_from_part_offset() {
        let dir = TempDir::new().unwrap();
        let db = Database::open(&dir.path().join("directsync.db")).unwrap();
        let root = db
            .ensure_backup_root("primary", dir.path(), "YYYY/MM - Month/DD")
            .unwrap();

        let mut source = MockDeviceSource::new("udid-resume", "Resume Test iPhone");
        let dt = FixedOffset::east_opt(0)
            .unwrap()
            .with_ymd_and_hms(2025, 8, 12, 16, 0, 0)
            .unwrap();
        let big_video = (0..(2 * 1024 * 1024))
            .map(|i| (i % 251) as u8)
            .collect::<Vec<_>>();
        source.add_file(
            "/DCIM/100APPLE/IMG_9000.MOV",
            big_video.clone(),
            Some(dt),
            None,
            AssetType::Video,
        );
        // Disconnect after 768 KiB with 256 KiB chunks.
        source.set_fail_after_bytes(Some(768 * 1024));

        let engine = SyncEngine::new(&db);
        let opts = SyncOptions {
            folder_pattern: FolderPattern::YearMonthNameDay,
            resume_threshold_bytes: 512 * 1024,
            stream_chunk_size: 256 * 1024,
            ..Default::default()
        };

        let err = engine.sync(&source, &root, &opts).await.unwrap_err();
        assert!(matches!(err, CoreError::SimulatedDisconnect(_)));

        // Reconnect without fault injection and resume.
        source.set_fail_after_bytes(None);
        let resumed = engine.sync(&source, &root, &opts).await.unwrap();
        assert_eq!(resumed.files_transferred, 1);
        assert_eq!(resumed.bytes_resumed, 768 * 1024);
        assert_eq!(resumed.bytes_transferred, (2 * 1024 * 1024 - 768 * 1024) as u64);

        let verify = engine.verify_backup(&root).unwrap();
        assert_eq!(verify.valid_files, 1);

        let saved = std::fs::read(dir.path().join("2025/08 - August/12/IMG_9000.MOV")).unwrap();
        assert_eq!(saved, big_video);
    }

    #[tokio::test]
    async fn verify_detects_bit_rot_corruption() {
        let dir = TempDir::new().unwrap();
        let db = Database::open(&dir.path().join("directsync.db")).unwrap();
        let root = db
            .ensure_backup_root("primary", dir.path(), "YYYY/YYYY-MM-DD")
            .unwrap();

        let mut source = MockDeviceSource::new("udid-verify", "Verify iPhone");
        let dt = FixedOffset::east_opt(0)
            .unwrap()
            .with_ymd_and_hms(2025, 1, 5, 10, 0, 0)
            .unwrap();
        source.add_file(
            "/DCIM/100APPLE/IMG_0001.HEIC",
            b"original-bytes".to_vec(),
            Some(dt),
            None,
            AssetType::Photo,
        );

        let engine = SyncEngine::new(&db);
        let opts = SyncOptions {
            folder_pattern: FolderPattern::YearIsoDate,
            ..Default::default()
        };
        engine.sync(&source, &root, &opts).await.unwrap();

        // Corrupt the destination file on disk.
        let target = dir.path().join("2025/2025-01-05/IMG_0001.HEIC");
        std::fs::write(&target, b"corrupted-byte").unwrap();

        let report = engine.verify_backup(&root).unwrap();
        assert_eq!(report.valid_files, 0);
        assert_eq!(report.corrupted_files, vec!["2025/2025-01-05/IMG_0001.HEIC"]);
    }

    #[tokio::test]
    async fn sync_extracts_quicktime_and_anchors_edits_to_capture_date() {
        let dir = TempDir::new().unwrap();
        let db = Database::open(&dir.path().join("directsync.db")).unwrap();
        let root = db
            .ensure_backup_root("primary", dir.path(), "YYYY/MM - Month/DD")
            .unwrap();

        let ist = FixedOffset::east_opt(5 * 3600 + 1800).unwrap();
        let capture_dt = ist.with_ymd_and_hms(2025, 6, 10, 23, 50, 0).unwrap();
        // Edit happened 14 days later!
        let edit_dt = ist.with_ymd_and_hms(2025, 6, 24, 10, 0, 0).unwrap();

        let mut source = MockDeviceSource::new("udid-phase3", "Phase 3 iPhone");
        // Add edit & sidecar BEFORE primary to verify grouping reorders & anchors them.
        source.add_file(
            "/DCIM/100APPLE/IMG_E7777.HEIC",
            b"edited-bytes".to_vec(),
            Some(edit_dt),
            None,
            AssetType::EditRender,
        );
        source.add_file(
            "/DCIM/100APPLE/IMG_7777.AAE",
            b"<plist></plist>".to_vec(),
            Some(edit_dt),
            None,
            AssetType::EditSidecar,
        );
        source.add_file(
            "/DCIM/100APPLE/IMG_7777.MOV",
            b"live-video-bytes".to_vec(),
            Some(capture_dt),
            Some("CID-7777".into()),
            AssetType::Video,
        );
        source.add_file(
            "/DCIM/100APPLE/IMG_7777.HEIC",
            b"still-bytes".to_vec(),
            Some(capture_dt),
            Some("CID-7777".into()),
            AssetType::Photo,
        );

        let engine = SyncEngine::new(&db);
        let report = engine
            .sync(&source, &root, &SyncOptions::default())
            .await
            .unwrap();
        assert_eq!(report.files_transferred, 4);

        // All 4 files—including the edit made 14 days later—must land in 2025/06 - June/10/!
        assert!(dir.path().join("2025/06 - June/10/IMG_7777.HEIC").exists());
        assert!(dir.path().join("2025/06 - June/10/IMG_7777.MOV").exists());
        assert!(dir.path().join("2025/06 - June/10/IMG_E7777.HEIC").exists());
        assert!(dir.path().join("2025/06 - June/10/IMG_7777.AAE").exists());

        let assets = db.list_completed_assets(root.root_id).unwrap();
        let mov = assets
            .iter()
            .find(|a| a.remote_path == "/DCIM/100APPLE/IMG_7777.MOV")
            .unwrap();
        assert_eq!(mov.asset_type, AssetType::LivePhotoVideo);
        assert_eq!(mov.content_identifier.as_deref(), Some("CID-7777"));
    }

    #[tokio::test]
    async fn scan_filters_screenshots_and_after_date() {
        let dir = TempDir::new().unwrap();
        let db = Database::open(&dir.path().join("directsync.db")).unwrap();
        let root = db
            .ensure_backup_root("primary", dir.path(), "YYYY/MM - Month/DD")
            .unwrap();

        let mut source = MockDeviceSource::new("udid-filter", "Filter iPhone");
        let old_dt = FixedOffset::east_opt(0)
            .unwrap()
            .with_ymd_and_hms(2024, 5, 1, 10, 0, 0)
            .unwrap();
        let new_dt = FixedOffset::east_opt(0)
            .unwrap()
            .with_ymd_and_hms(2025, 3, 10, 12, 0, 0)
            .unwrap();

        source.add_file(
            "/DCIM/100APPLE/IMG_0001.HEIC",
            b"old-photo".to_vec(),
            Some(old_dt),
            None,
            AssetType::Photo,
        );
        source.add_file(
            "/DCIM/100APPLE/IMG_0002.PNG",
            b"screenshot-png".to_vec(),
            Some(new_dt),
            None,
            AssetType::Photo,
        );
        source.add_file(
            "/DCIM/100APPLE/IMG_0003.HEIC",
            b"new-photo".to_vec(),
            Some(new_dt),
            None,
            AssetType::Photo,
        );

        let engine = SyncEngine::new(&db);
        let opts = SyncOptions {
            exclude_screenshots: true,
            after_date: chrono::NaiveDate::from_ymd_opt(2025, 1, 1),
            ..Default::default()
        };
        let report = engine.scan_with_options(&source, &root, &opts).await.unwrap();
        assert_eq!(report.pending_files, 1);
        assert_eq!(
            report.pending_entries[0].remote_path,
            "/DCIM/100APPLE/IMG_0003.HEIC"
        );
    }

    #[tokio::test]
    async fn sync_respects_cancel_flag_and_resumes_cleanly() {
        let dir = TempDir::new().unwrap();
        let db = Database::open(&dir.path().join("directsync.db")).unwrap();
        let root = db
            .ensure_backup_root("primary", dir.path(), "YYYY/MM - Month/DD")
            .unwrap();

        let mut source = MockDeviceSource::new("udid-cancel", "Cancel iPhone");
        let dt = FixedOffset::east_opt(0)
            .unwrap()
            .with_ymd_and_hms(2025, 4, 15, 9, 0, 0)
            .unwrap();
        let payload = vec![0x5Au8; 64];
        source.add_file(
            "/DCIM/100APPLE/IMG_CANCEL.MOV",
            payload.clone(),
            Some(dt),
            None,
            AssetType::Video,
        );

        let engine = SyncEngine::new(&db);
        let opts = SyncOptions {
            stream_chunk_size: 16,
            resume_threshold_bytes: 32,
            ..Default::default()
        };
        let cancel_flag = AtomicBool::new(false);
        let err = engine
            .sync_cancellable(&source, &root, &opts, Some(&cancel_flag), |_| {
                cancel_flag.store(true, Ordering::Relaxed);
            })
            .await
            .unwrap_err();
        assert!(matches!(err, CoreError::Cancelled));

        let part_path = staging_part_path(
            &ensure_staging_dir(dir.path()).unwrap(),
            "udid-cancel",
            "/DCIM/100APPLE/IMG_CANCEL.MOV",
        );
        assert_eq!(std::fs::metadata(&part_path).unwrap().len(), 16);

        // Resume from the preserved .part offset without cancellation.
        let report = engine.sync(&source, &root, &opts).await.unwrap();
        assert_eq!(report.files_transferred, 1);
        assert_eq!(report.bytes_resumed, 16);
        assert_eq!(report.bytes_transferred, 48);
        assert!(!part_path.exists());
        assert_eq!(
            std::fs::read(dir.path().join("2025/04 - April/15/IMG_CANCEL.MOV")).unwrap(),
            payload
        );
    }

    #[tokio::test]
    async fn scan_after_date_uses_remote_mtime_when_captured_at_absent() {
        let dir = TempDir::new().unwrap();
        let db = Database::open(&dir.path().join("directsync.db")).unwrap();
        let root = db
            .ensure_backup_root("primary", dir.path(), "YYYY/MM - Month/DD")
            .unwrap();

        let mut source = MockDeviceSource::new("udid-mtime", "USB Mtime iPhone");
        source.add_file(
            "/DCIM/100APPLE/IMG_OLD.HEIC",
            b"old".to_vec(),
            None,
            None,
            AssetType::Photo,
        );
        // Force a 2023 mtime via a captured_at-less entry using a custom Mock/file helper or
        // verify through SyncEngine with explicit remote_mtime:
        let new_dt = FixedOffset::east_opt(0)
            .unwrap()
            .with_ymd_and_hms(2025, 6, 1, 12, 0, 0)
            .unwrap();
        source.add_file(
            "/DCIM/100APPLE/IMG_NEW.HEIC",
            b"new".to_vec(),
            Some(new_dt),
            None,
            AssetType::Photo,
        );
        // Direct filter check on captured_at=None + remote_mtime in 2023 vs after_date=2025-01-01
        let old_usb_entry = RemoteMediaEntry {
            remote_path: "/DCIM/100APPLE/IMG_USB_2023.HEIC".to_string(),
            file_size: 100,
            remote_mtime: Some(1_672_531_200), // 2023-01-01T00:00:00Z
            captured_at: None,
            content_identifier: None,
            asset_type: AssetType::Photo,
        };
        let opts = SyncOptions {
            after_date: chrono::NaiveDate::from_ymd_opt(2025, 1, 1),
            ..Default::default()
        };
        assert!(!matches_sync_filters(
            &old_usb_entry,
            crate::models::DevicePlatform::Ios,
            &opts
        ));

        let new_usb_entry = RemoteMediaEntry {
            remote_path: "/DCIM/100APPLE/IMG_USB_2025.HEIC".to_string(),
            file_size: 100,
            remote_mtime: Some(new_dt.timestamp()),
            captured_at: None,
            content_identifier: None,
            asset_type: AssetType::Photo,
        };
        assert!(matches_sync_filters(
            &new_usb_entry,
            crate::models::DevicePlatform::Ios,
            &opts
        ));
        let _ = root;
    }

    #[tokio::test]
    async fn sync_force_full_retransfers_already_synced_assets() {
        let dir = TempDir::new().unwrap();
        let db = Database::open(&dir.path().join("directsync.db")).unwrap();
        let root = db
            .ensure_backup_root("primary", dir.path(), "YYYY/MM - Month/DD")
            .unwrap();
        let source = MockDeviceSource::with_sample_library();
        let engine = SyncEngine::new(&db);

        let r1 = engine
            .sync(&source, &root, &SyncOptions::default())
            .await
            .unwrap();
        assert_eq!(r1.files_transferred, 6);

        // Delta mode skips all 6.
        let r_delta = engine
            .sync(&source, &root, &SyncOptions::default())
            .await
            .unwrap();
        assert_eq!(r_delta.files_transferred, 0);
        assert_eq!(r_delta.files_skipped_fast_path, 6);

        // force_full re-transfers all 6 assets without skipping.
        let full_opts = SyncOptions {
            force_full: true,
            ..Default::default()
        };
        let r_full = engine.sync(&source, &root, &full_opts).await.unwrap();
        assert_eq!(r_full.files_transferred, 6);
        assert_eq!(r_full.files_skipped_fast_path, 0);
    }

    #[tokio::test]
    async fn android_library_excludes_screenshots_filters_roots_and_extracts_motion_photos() {
        let dir = TempDir::new().unwrap();
        let db = Database::open(&dir.path().join("directsync.db")).unwrap();
        let root = db
            .ensure_backup_root("primary", dir.path(), "YYYY/MM - Month/DD")
            .unwrap();

        let mut source = crate::source::mock::MockAndroidSource::with_sample_library();
        let mp4_clip = b"\x00\x00\x00\x14ftypmp42\0\0\0\0mp42isomMOCKCLIP".to_vec();
        let xmp_header = format!(
            concat!(
                "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">",
                "<rdf:RDF><rdf:Description GCamera:MotionPhoto=\"1\">",
                "<Container:Directory><rdf:Seq>",
                "<rdf:li><Container:Item Item:Semantic=\"Primary\" Item:Mime=\"image/jpeg\"/></rdf:li>",
                "<rdf:li><Container:Item Item:Semantic=\"MotionPhoto\" Item:Mime=\"video/mp4\" Item:Length=\"{}\"/>",
                "</rdf:li></rdf:Seq></Container:Directory></rdf:Description></rdf:RDF></x:xmpmeta>RAWJPG"
            ),
            mp4_clip.len()
        );
        let mut motion_bytes = b"\xff\xd8\xff\xe1".to_vec();
        motion_bytes.extend_from_slice(xmp_header.as_bytes());
        motion_bytes.extend_from_slice(&mp4_clip);
        source.add_file(
            "/DCIM/Camera/PXL_20250615_093000123.MP.jpg",
            motion_bytes,
            None,
            None,
            AssetType::Photo,
        );

        let engine = SyncEngine::new(&db);
        let opts = SyncOptions {
            folder_pattern: FolderPattern::YearMonthNameDay,
            exclude_screenshots: true,
            extract_motion_photos: true,
            android_roots: vec!["/DCIM".to_string(), "/Pictures".to_string()],
            ..Default::default()
        };

        let report = engine.sync(&source, &root, &opts).await.unwrap();
        // Sample library has /DCIM photo + RAW DNG, /Pictures/Screenshots PNG (excluded),
        // /Movies MP4 (root excluded by android_roots), plus injected Motion Photo => 3 synced.
        assert_eq!(report.files_transferred, 3);

        let jpg_dest = dir.path().join("2025/06 - June/15/PXL_20250615_093000123.MP.jpg");
        let mp4_dest = dir.path().join("2025/06 - June/15/PXL_20250615_093000123.MP.mp4");
        assert!(jpg_dest.is_file());
        assert!(mp4_dest.is_file());
        assert_eq!(std::fs::read(&mp4_dest).unwrap(), mp4_clip);

        let verify = engine.verify_backup(&root).unwrap();
        // 3 primary remote assets + 1 extracted Motion Photo .mp4 clip tracked in SQLite.
        assert_eq!(verify.valid_files, 4);
    }

    #[tokio::test]
    async fn mirror_dest_path_creates_verified_secondary_copy() {
        let dir = TempDir::new().unwrap();
        let mirror_dir = TempDir::new().unwrap();
        let db = Database::open(&dir.path().join("directsync.db")).unwrap();
        let root = db
            .ensure_backup_root("primary", dir.path(), "YYYY/MM - Month/DD")
            .unwrap();

        let mut source = MockDeviceSource::new("udid-mirror", "Mirror iPhone");
        let dt = FixedOffset::east_opt(0)
            .unwrap()
            .with_ymd_and_hms(2025, 3, 9, 11, 0, 0)
            .unwrap();
        let bytes = b"MIRROR-PHOTO-BYTES-123".to_vec();
        source.add_file("/DCIM/100APPLE/IMG_7777.HEIC", bytes.clone(), Some(dt), None, AssetType::Photo);

        let engine = SyncEngine::new(&db);
        let opts = SyncOptions {
            mirror_dest_path: Some(mirror_dir.path().to_path_buf()),
            ..Default::default()
        };
        let report = engine.sync(&source, &root, &opts).await.unwrap();
        assert_eq!(report.files_transferred, 1);

        let mirrored = mirror_dir.path().join("2025/03 - March/09/IMG_7777.HEIC");
        assert!(mirrored.is_file());
        assert_eq!(std::fs::read(&mirrored).unwrap(), bytes);

        let (verify, safe) = engine.verify_and_summarize(&root).unwrap();
        assert!(safe.integrity_clean);
        assert_eq!(verify.valid_files, 1);
        assert_eq!(safe.verified_files, 1);
        assert_eq!(safe.earliest_captured_date.as_deref(), Some("2025-03-09"));
    }

    #[tokio::test]
    async fn sync_pauses_cleanly_and_resumes_after_device_reconnect() {
        let dir = TempDir::new().unwrap();
        let db = Database::open(&dir.path().join("directsync.db")).unwrap();
        let root = db
            .ensure_backup_root("primary", dir.path(), "YYYY/MM - Month/DD")
            .unwrap();

        let dt = FixedOffset::east_opt(0)
            .unwrap()
            .with_ymd_and_hms(2025, 7, 20, 14, 0, 0)
            .unwrap();
        let photo1 = b"photo-one-bytes".to_vec();
        let big_video: Vec<u8> = (0..128).map(|i| (i * 3) as u8).collect();

        let mut source_before_unplug = MockDeviceSource::new("udid-pause", "Pause Test Phone");
        source_before_unplug.add_file(
            "/DCIM/100APPLE/IMG_0001.HEIC",
            photo1.clone(),
            Some(dt),
            None,
            AssetType::Photo,
        );
        source_before_unplug.add_file(
            "/DCIM/100APPLE/IMG_0002.MOV",
            big_video.clone(),
            Some(dt),
            None,
            AssetType::Video,
        );

        let engine = SyncEngine::new(&db);
        let opts = SyncOptions {
            stream_chunk_size: 32,
            resume_threshold_bytes: 64,
            ..Default::default()
        };
        let control = SyncControl::new();
        let paused_report = engine
            .sync_with_control(&source_before_unplug, &root, &opts, Some(&control), |ev| {
                // Pause mid-way through the second file (IMG_0002.MOV).
                if ev.current_file == "/DCIM/100APPLE/IMG_0002.MOV" {
                    control.request_pause();
                }
            })
            .await
            .unwrap();

        assert_eq!(paused_report.status, SessionStatus::Paused);
        assert_eq!(paused_report.files_transferred, 1);
        assert_eq!(paused_report.files_failed, 0);

        let part_path = staging_part_path(
            &ensure_staging_dir(dir.path()).unwrap(),
            "udid-pause",
            "/DCIM/100APPLE/IMG_0002.MOV",
        );
        assert_eq!(std::fs::metadata(&part_path).unwrap().len(), 32);

        // Simulate unplugging the phone (drop old MediaSource) and reconnecting a brand-new source.
        drop(source_before_unplug);
        let mut reconnected_source = MockDeviceSource::new("udid-pause", "Pause Test Phone");
        reconnected_source.add_file(
            "/DCIM/100APPLE/IMG_0001.HEIC",
            photo1,
            Some(dt),
            None,
            AssetType::Photo,
        );
        reconnected_source.add_file(
            "/DCIM/100APPLE/IMG_0002.MOV",
            big_video.clone(),
            Some(dt),
            None,
            AssetType::Video,
        );

        control.reset();
        let resumed = engine
            .sync_with_control(&reconnected_source, &root, &opts, Some(&control), |_| {})
            .await
            .unwrap();

        assert_eq!(resumed.status, SessionStatus::Completed);
        assert_eq!(resumed.files_skipped_fast_path, 1);
        assert_eq!(resumed.files_transferred, 1);
        assert_eq!(resumed.bytes_resumed, 32);
        assert_eq!(resumed.bytes_transferred, 96);
        assert!(!part_path.exists());
        assert_eq!(
            std::fs::read(dir.path().join("2025/07 - July/20/IMG_0002.MOV")).unwrap(),
            big_video
        );

        let verify = engine.verify_backup(&root).unwrap();
        assert_eq!(verify.total_checked, 2);
        assert_eq!(verify.valid_files, 2);
    }
}

fn is_cancelled(cancel_flag: Option<&AtomicBool>) -> bool {
    cancel_flag.map_or(false, |flag| flag.load(Ordering::Relaxed))
}

fn is_paused(pause_flag: Option<&AtomicBool>) -> bool {
    pause_flag.map_or(false, |flag| flag.load(Ordering::Relaxed))
}

fn is_screenshot(entry: &RemoteMediaEntry) -> bool {
    let lower = entry.remote_path.to_ascii_lowercase();
    lower.ends_with(".png") || lower.contains("screenshot") || lower.contains("screen_shot")
}

fn matches_android_roots(entry: &RemoteMediaEntry, roots: &[String]) -> bool {
    if roots.is_empty() {
        return true;
    }
    let normalized_path = if entry.remote_path.starts_with('/') {
        entry.remote_path.to_ascii_lowercase()
    } else {
        format!("/{}", entry.remote_path.to_ascii_lowercase())
    };
    roots.iter().any(|root| {
        let trimmed = root.trim().trim_matches('/').to_ascii_lowercase();
        if trimmed.is_empty() {
            return true;
        }
        let prefix = format!("/{trimmed}/");
        normalized_path.starts_with(&prefix) || normalized_path == format!("/{trimmed}")
    })
}

fn matches_sync_filters(
    entry: &RemoteMediaEntry,
    platform: crate::models::DevicePlatform,
    options: &SyncOptions,
) -> bool {
    if platform == crate::models::DevicePlatform::Android
        && !matches_android_roots(entry, &options.android_roots)
    {
        return false;
    }
    if options.exclude_screenshots && is_screenshot(entry) {
        return false;
    }
    if let Some(after_date) = options.after_date {
        let resolved_dt = entry
            .captured_at
            .or_else(|| {
                crate::media::android::parse_android_filename_timestamp(&entry.remote_path)
                    .map(|(dt, _)| dt)
            })
            .or_else(|| {
                entry
                    .remote_mtime
                    .and_then(|ts| chrono::DateTime::from_timestamp(ts, 0))
                    .map(|utc| utc.fixed_offset())
            });
        if let Some(captured) = resolved_dt {
            if captured.with_timezone(&Local).date_naive() < after_date {
                return false;
            }
        }
    }
    // Note: keep non-primary sidecar/edit extensions coherent when primaries pass.
    true
}
