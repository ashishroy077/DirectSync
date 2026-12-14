use crate::db::{Database, UpsertAssetParams};
use crate::error::{CoreError, CoreResult};
use crate::media::extract_metadata_from_file;
use crate::media::quicktime::parse_iso_datetime;
use crate::media::transcode::{maybe_convert_asset, SidecarTools, TranscodeMode, VideoConversionStrategy};
use crate::models::{
    AssetStatus, AssetType, BackupRoot, FolderPattern, RemoteMediaEntry, SessionStatus,
    TransportMode,
};
use crate::platform::SleepGuard;
use crate::staging::{
    commit_staged_atomic, compute_file_blake3, ensure_staging_dir, format_relative_destination,
    staging_part_path,
};
use crate::wifi::mdns::{detect_lan_ipv4, MdnsAdvertiser, DIRECTSYNC_MDNS_SERVICE_TYPE};
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::{Seek, SeekFrom, Write};
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tracing::{info, warn};
use uuid::Uuid;

const MAX_HEADER_BYTES: usize = 32 * 1024;
const MAX_JSON_BODY_BYTES: usize = 256 * 1024;
const SOCKET_READ_TIMEOUT: Duration = Duration::from_secs(60);

/// Configuration for starting the local Wi-Fi companion receiver.
#[derive(Debug, Clone)]
pub struct WifiServerConfig {
    pub bind_addr: SocketAddr,
    pub advertise_mdns: bool,
    pub folder_pattern: FolderPattern,
    pub transcode_mode: TranscodeMode,
    pub video_strategy: VideoConversionStrategy,
    pub auth_token: Option<String>,
}

impl Default for WifiServerConfig {
    fn default() -> Self {
        Self {
            bind_addr: SocketAddr::from(([0, 0, 0, 0], 0)),
            advertise_mdns: true,
            folder_pattern: FolderPattern::YearMonthNameDay,
            transcode_mode: TranscodeMode::KeepOriginal,
            video_strategy: VideoConversionStrategy::LosslessRemuxMp4,
            auth_token: None,
        }
    }
}

/// Live status snapshot exposed to CLI & Tauri UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WifiServerStatus {
    pub running: bool,
    pub lan_ip: String,
    pub port: u16,
    pub url: String,
    pub token: String,
    pub mdns_service: Option<String>,
    pub files_received: usize,
    pub bytes_received: u64,
}

/// Event emitted when a companion iOS Shortcut/app finishes uploading a media asset.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WifiUploadEvent {
    pub device_udid: String,
    pub remote_path: String,
    pub relative_local_path: String,
    pub file_size: u64,
    pub blake3_hash: String,
    pub deduplicated: bool,
}

/// Real-time byte-level progress snapshot emitted while a Wi-Fi asset is uploading.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WifiUploadProgressEvent {
    pub device_udid: String,
    pub remote_path: String,
    pub bytes_received: u64,
    pub total_bytes: u64,
    #[serde(default)]
    pub batch_index: usize,
    #[serde(default)]
    pub batch_total: usize,
}

#[derive(Debug, Deserialize)]
struct CheckRequest {
    device_udid: Option<String>,
    remote_path: String,
    file_size: u64,
    remote_mtime: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct OffsetRequest {
    device_udid: Option<String>,
    remote_path: String,
    total_size: u64,
    remote_mtime: Option<i64>,
}

/// Running Wi-Fi HTTP receiver + optional mDNS advertiser.
pub struct WifiSyncHandle {
    lan_ip: Ipv4Addr,
    port: u16,
    token: String,
    mdns_service: Option<String>,
    files_received: Arc<AtomicUsize>,
    bytes_received: Arc<AtomicU64>,
    shutdown_tx: watch::Sender<bool>,
    _mdns: Option<MdnsAdvertiser>,
    join_handle: Option<tokio::task::JoinHandle<()>>,
}

impl WifiSyncHandle {
    pub fn status(&self) -> WifiServerStatus {
        let running = !*self.shutdown_tx.borrow();
        WifiServerStatus {
            running,
            lan_ip: self.lan_ip.to_string(),
            port: self.port,
            url: format!("http://{}:{}", self.lan_ip, self.port),
            token: self.token.clone(),
            mdns_service: self.mdns_service.clone(),
            files_received: self.files_received.load(Ordering::Relaxed),
            bytes_received: self.bytes_received.load(Ordering::Relaxed),
        }
    }

    pub async fn stop(mut self) {
        let _ = self.shutdown_tx.send(true);
        if let Some(handle) = self.join_handle.take() {
            let _ = handle.await;
        }
    }
}

impl Drop for WifiSyncHandle {
    fn drop(&mut self) {
        let _ = self.shutdown_tx.send(true);
    }
}

struct SharedWifiState {
    db: Arc<Database>,
    root: BackupRoot,
    staging_dir: std::path::PathBuf,
    token: String,
    folder_pattern: FolderPattern,
    transcode_mode: TranscodeMode,
    video_strategy: VideoConversionStrategy,
    sidecar_tools: SidecarTools,
    files_received: Arc<AtomicUsize>,
    files_skipped: Arc<AtomicUsize>,
    bytes_received: Arc<AtomicU64>,
    session_id: tokio::sync::Mutex<Option<String>>,
    on_upload: Arc<dyn Fn(WifiUploadEvent) + Send + Sync>,
    on_progress: Arc<dyn Fn(WifiUploadProgressEvent) + Send + Sync>,
}

async fn ensure_wifi_session(state: &SharedWifiState, device_udid: &str) -> CoreResult<String> {
    let mut guard = state.session_id.lock().await;
    if let Some(id) = guard.as_ref() {
        return Ok(id.clone());
    }
    let session_id = format!("wifi-{}", Uuid::new_v4());
    state.db.start_session(
        &session_id,
        device_udid,
        state.root.root_id,
        TransportMode::Wifi,
    )?;
    *guard = Some(session_id.clone());
    Ok(session_id)
}

async fn sync_wifi_session_counts(state: &SharedWifiState) -> CoreResult<()> {
    let guard = state.session_id.lock().await;
    if let Some(session_id) = guard.as_ref() {
        state.db.update_session_counts(
            session_id,
            state.files_received.load(Ordering::Relaxed),
            state.files_skipped.load(Ordering::Relaxed),
            0,
            state.bytes_received.load(Ordering::Relaxed),
        )?;
    }
    Ok(())
}

/// Starts the local LAN Wi-Fi HTTP streaming receiver and optional mDNS advertisement.
pub async fn start_wifi_server<F>(
    db: Arc<Database>,
    root: BackupRoot,
    config: WifiServerConfig,
    on_upload: F,
) -> CoreResult<WifiSyncHandle>
where
    F: Fn(WifiUploadEvent) + Send + Sync + 'static,
{
    start_wifi_server_with_progress(db, root, config, on_upload, |_| {}).await
}

/// Starts the local LAN Wi-Fi HTTP streaming receiver while emitting live byte progress
/// snapshots in addition to completion events.
pub async fn start_wifi_server_with_progress<F, P>(
    db: Arc<Database>,
    root: BackupRoot,
    config: WifiServerConfig,
    on_upload: F,
    on_progress: P,
) -> CoreResult<WifiSyncHandle>
where
    F: Fn(WifiUploadEvent) + Send + Sync + 'static,
    P: Fn(WifiUploadProgressEvent) + Send + Sync + 'static,
{
    let staging_dir = ensure_staging_dir(&root.base_path)?;
    let listener = TcpListener::bind(config.bind_addr)
        .await
        .map_err(|e| CoreError::Config(format!("failed to bind Wi-Fi receiver: {e}")))?;
    let local_addr = listener.local_addr()?;
    let port = local_addr.port();
    let lan_ip = if local_addr.ip().is_loopback() {
        Ipv4Addr::LOCALHOST
    } else {
        detect_lan_ipv4()
    };

    let token = config
        .auth_token
        .unwrap_or_else(|| Uuid::new_v4().simple().to_string()[..16].to_string());

    let mdns = if config.advertise_mdns {
        match MdnsAdvertiser::register("DirectSync", lan_ip, port) {
            Ok(adv) => Some(adv),
            Err(err) => {
                warn!(%err, "Continuing Wi-Fi server without mDNS advertisement");
                None
            }
        }
    } else {
        None
    };
    let mdns_service = mdns
        .as_ref()
        .map(|m| format!("{} ({})", m.fullname(), DIRECTSYNC_MDNS_SERVICE_TYPE));

    let files_received = Arc::new(AtomicUsize::new(0));
    let files_skipped = Arc::new(AtomicUsize::new(0));
    let bytes_received = Arc::new(AtomicU64::new(0));
    let sidecar_tools = if config.transcode_mode == TranscodeMode::KeepOriginal {
        SidecarTools::default()
    } else {
        SidecarTools::discover(None)
    };

    let state = Arc::new(SharedWifiState {
        db,
        root,
        staging_dir,
        token: token.clone(),
        folder_pattern: config.folder_pattern,
        transcode_mode: config.transcode_mode,
        video_strategy: config.video_strategy,
        sidecar_tools,
        files_received: Arc::clone(&files_received),
        files_skipped: Arc::clone(&files_skipped),
        bytes_received: Arc::clone(&bytes_received),
        session_id: tokio::sync::Mutex::new(None),
        on_upload: Arc::new(on_upload),
        on_progress: Arc::new(on_progress),
    });

    let (shutdown_tx, mut shutdown_rx) = watch::channel(false);

    let join_handle = tokio::spawn(async move {
        info!(ip = %lan_ip, port, "DirectSync Wi-Fi sync receiver listening");
        loop {
            tokio::select! {
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        let guard = state.session_id.lock().await;
                        if let Some(session_id) = guard.as_ref() {
                            let _ = state.db.finish_session(
                                session_id,
                                state.files_received.load(Ordering::Relaxed),
                                state.files_skipped.load(Ordering::Relaxed),
                                0,
                                state.bytes_received.load(Ordering::Relaxed),
                                SessionStatus::Completed,
                            );
                        }
                        break;
                    }
                }
                accept_res = listener.accept() => {
                    match accept_res {
                        Ok((stream, _peer)) => {
                            let st = Arc::clone(&state);
                            tokio::spawn(async move {
                                if let Err(err) = handle_connection(stream, st).await {
                                    warn!(error = %err, "Wi-Fi client connection error");
                                }
                            });
                        }
                        Err(err) => {
                            warn!(error = %err, "Wi-Fi accept failed");
                        }
                    }
                }
            }
        }
    });

    Ok(WifiSyncHandle {
        lan_ip,
        port,
        token,
        mdns_service,
        files_received,
        bytes_received,
        shutdown_tx,
        _mdns: mdns,
        join_handle: Some(join_handle),
    })
}

async fn handle_connection(stream: TcpStream, state: Arc<SharedWifiState>) -> CoreResult<()> {
    let mut reader = BufReader::new(stream);
    let mut header_buf = Vec::with_capacity(1024);

    // Read HTTP request headers up to `\r\n\r\n` with idle timeout
    loop {
        let mut line = String::new();
        let read_res = tokio::time::timeout(SOCKET_READ_TIMEOUT, reader.read_line(&mut line)).await;
        let n = match read_res {
            Ok(Ok(n)) => n,
            Ok(Err(e)) => return Err(e.into()),
            Err(_) => {
                return write_json_response(
                    reader.get_mut(),
                    408,
                    "Request Timeout",
                    r#"{"error":"request header read timed out"}"#,
                )
                .await;
            }
        };
        if n == 0 {
            return Ok(());
        }
        header_buf.extend_from_slice(line.as_bytes());
        if header_buf.len() > MAX_HEADER_BYTES {
            return write_json_response(reader.get_mut(), 431, "Header Too Large", r#"{"error":"headers too large"}"#).await;
        }
        if line == "\r\n" || line == "\n" {
            break;
        }
    }

    let header_str = String::from_utf8_lossy(&header_buf);
    let mut lines = header_str.lines();
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("");

    let mut headers: HashMap<String, String> = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }

    if method == "GET" && (path == "/" || path.starts_with("/?")) {
        return write_html_response(reader.get_mut(), 200, "OK", SAFARI_UPLOAD_HTML).await;
    }

    if method == "GET" && path == "/api/v1/health" {
        return write_json_response(
            reader.get_mut(),
            200,
            "OK",
            r#"{"app":"DirectSync","api":"v1","status":"ready"}"#,
        )
        .await;
    }

    if !is_authorized(&headers, &state.token) {
        return write_json_response(
            reader.get_mut(),
            401,
            "Unauthorized",
            r#"{"error":"invalid or missing X-DirectSync-Token"}"#,
        )
        .await;
    }

    let content_length: usize = headers
        .get("content-length")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0);

    if method == "POST" && path == "/api/v1/check" {
        if content_length == 0 || content_length > MAX_JSON_BODY_BYTES {
            return write_json_response(
                reader.get_mut(),
                400,
                "Bad Request",
                r#"{"error":"invalid JSON payload length"}"#,
            )
            .await;
        }
        let mut body = vec![0u8; content_length];
        reader.read_exact(&mut body).await?;
        let Ok(req) = serde_json::from_slice::<CheckRequest>(&body) else {
            return write_json_response(
                reader.get_mut(),
                400,
                "Bad Request",
                r#"{"error":"invalid JSON body"}"#,
            )
            .await;
        };
        let udid = req.device_udid.as_deref().unwrap_or("wifi-companion");
        let synced = state.db.is_fast_path_synced(
            udid,
            state.root.root_id,
            &req.remote_path,
            req.file_size,
            req.remote_mtime,
        )?;
        let resp = serde_json::json!({ "already_backed_up": synced }).to_string();
        return write_json_response(reader.get_mut(), 200, "OK", &resp).await;
    }

    if method == "POST" && path == "/api/v1/upload/offset" {
        if content_length == 0 || content_length > MAX_JSON_BODY_BYTES {
            return write_json_response(
                reader.get_mut(),
                400,
                "Bad Request",
                r#"{"error":"invalid JSON payload length"}"#,
            )
            .await;
        }
        let mut body = vec![0u8; content_length];
        reader.read_exact(&mut body).await?;
        let Ok(req) = serde_json::from_slice::<OffsetRequest>(&body) else {
            return write_json_response(
                reader.get_mut(),
                400,
                "Bad Request",
                r#"{"error":"invalid JSON body"}"#,
            )
            .await;
        };
        let udid = req.device_udid.as_deref().unwrap_or("wifi-companion");
        let synced = state.db.is_fast_path_synced(
            udid,
            state.root.root_id,
            &req.remote_path,
            req.total_size,
            req.remote_mtime,
        )?;
        let part_path = staging_part_path(&state.staging_dir, udid, &req.remote_path);
        let existing = std::fs::metadata(&part_path)
            .map(|m| m.len())
            .unwrap_or(0);
        let offset = if existing <= req.total_size { existing } else { 0 };
        let resp = serde_json::json!({
            "already_backed_up": synced,
            "offset": if synced { req.total_size } else { offset }
        })
        .to_string();
        return write_json_response(reader.get_mut(), 200, "OK", &resp).await;
    }

    if method == "POST" && path == "/api/v1/upload" {
        if content_length == 0 {
            return write_json_response(
                reader.get_mut(),
                411,
                "Length Required",
                r#"{"error":"Content-Length header is required"}"#,
            )
            .await;
        }

        let _sleep_guard = SleepGuard::acquire();
        let device_udid = headers
            .get("x-device-udid")
            .cloned()
            .unwrap_or_else(|| "wifi-companion".to_string());
        let remote_path = headers
            .get("x-remote-path")
            .cloned()
            .unwrap_or_else(|| format!("/WIFI/{}.bin", Uuid::new_v4().simple()));
        let content_id = headers.get("x-content-id").cloned();
        let captured_header = headers
            .get("x-captured-at")
            .and_then(|s| parse_iso_datetime(s));

        let upload_offset: u64 = headers
            .get("x-upload-offset")
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(0);
        let total_size: u64 = headers
            .get("x-total-size")
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(content_length as u64);
        let batch_index: usize = headers
            .get("x-batch-index")
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(1);
        let batch_total: usize = headers
            .get("x-batch-total")
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(1);

        if upload_offset.saturating_add(content_length as u64) > total_size {
            return write_json_response(
                reader.get_mut(),
                400,
                "Bad Request",
                r#"{"error":"X-Upload-Offset + Content-Length exceeds X-Total-Size"}"#,
            )
            .await;
        }

        let part_path = staging_part_path(&state.staging_dir, &device_udid, &remote_path);
        let mut part_file = if upload_offset == 0 {
            OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .open(&part_path)?
        } else {
            let existing_len = std::fs::metadata(&part_path)
                .map(|m| m.len())
                .unwrap_or(0);
            if existing_len < upload_offset {
                return write_json_response(
                    reader.get_mut(),
                    409,
                    "Conflict",
                    r#"{"error":"staged .part file is shorter than X-Upload-Offset"}"#,
                )
                .await;
            }
            let mut f = OpenOptions::new()
                .create(true)
                .write(true)
                .open(&part_path)?;
            f.set_len(upload_offset)?;
            f.seek(SeekFrom::Start(upload_offset))?;
            f
        };

        let mut remaining = content_length;
        let mut written_this_req = 0u64;
        let mut last_reported = 0u64;
        let mut chunk = vec![0u8; 64 * 1024];
        while remaining > 0 {
            let to_read = remaining.min(chunk.len());
            let read_res =
                tokio::time::timeout(SOCKET_READ_TIMEOUT, reader.read(&mut chunk[..to_read])).await;
            let n = match read_res {
                Ok(Ok(n)) => n,
                Ok(Err(e)) => {
                    let _ = part_file.flush();
                    return Err(e.into());
                }
                Err(_) => {
                    let _ = part_file.flush();
                    return write_json_response(
                        reader.get_mut(),
                        408,
                        "Request Timeout",
                        r#"{"error":"upload stalled and timed out; partial progress preserved"}"#,
                    )
                    .await;
                }
            };
            if n == 0 {
                let _ = part_file.flush();
                return write_json_response(
                    reader.get_mut(),
                    400,
                    "Bad Request",
                    r#"{"error":"unexpected EOF before Content-Length bytes received; partial progress preserved"}"#,
                )
                .await;
            }
            part_file.write_all(&chunk[..n])?;
            written_this_req += n as u64;
            remaining -= n;

            let total_received = upload_offset + written_this_req;
            if total_received.saturating_sub(last_reported) >= 128 * 1024 || remaining == 0 {
                last_reported = total_received;
                (state.on_progress)(WifiUploadProgressEvent {
                    device_udid: device_udid.clone(),
                    remote_path: remote_path.clone(),
                    bytes_received: total_received,
                    total_bytes: total_size,
                    batch_index,
                    batch_total,
                });
            }
        }
        part_file.flush()?;
        drop(part_file);

        let received_so_far = upload_offset + written_this_req;
        if received_so_far < total_size {
            let resp = serde_json::json!({
                "complete": false,
                "bytes_received": received_so_far,
                "total_bytes": total_size
            })
            .to_string();
            return write_json_response(reader.get_mut(), 200, "OK", &resp).await;
        }

        let digest = compute_file_blake3(&part_path)?;
        let session_id = ensure_wifi_session(&state, &device_udid).await?;

        let embedded = extract_metadata_from_file(&part_path, &remote_path);
        let captured_at = embedded.captured_at.or(captured_header);
        let final_cid = embedded.content_identifier.or(content_id);
        let captured_str = captured_at.map(|d| d.to_rfc3339());
        let asset_type = AssetType::infer_from_path(&remote_path);

        // Global BLAKE3 dedupe check
        if let Some(existing_rel) = state.db.find_completed_by_hash(state.root.root_id, &digest)? {
            if state.root.base_path.join(&existing_rel).exists() {
                let _ = std::fs::remove_file(&part_path);
                state.db.upsert_asset(UpsertAssetParams {
                    device_udid: &device_udid,
                    root_id: state.root.root_id,
                    session_id: &session_id,
                    remote_path: &remote_path,
                    relative_local_path: &existing_rel,
                    transcoded_relative_path: None,
                    blake3_hash: &digest,
                    file_size: total_size,
                    remote_mtime: captured_at.map(|d| d.timestamp()),
                    captured_at: captured_str.as_deref(),
                    content_identifier: final_cid.as_deref(),
                    asset_type,
                    status: AssetStatus::Completed,
                    error_message: None,
                })?;
                state.files_skipped.fetch_add(1, Ordering::Relaxed);
                sync_wifi_session_counts(&state).await?;
                let ev = WifiUploadEvent {
                    device_udid,
                    remote_path,
                    relative_local_path: existing_rel.clone(),
                    file_size: total_size,
                    blake3_hash: digest.clone(),
                    deduplicated: true,
                };
                (state.on_upload)(ev.clone());
                let resp = serde_json::to_string(&ev).unwrap_or_else(|_| "{}".to_string());
                return write_json_response(reader.get_mut(), 200, "OK", &resp).await;
            }
        }

        let entry = RemoteMediaEntry {
            remote_path: remote_path.clone(),
            file_size: total_size,
            remote_mtime: captured_at.map(|d| d.timestamp()),
            captured_at,
            content_identifier: final_cid.clone(),
            asset_type,
        };
        let desired_rel =
            format_relative_destination(&entry, state.folder_pattern, Local::now().fixed_offset());
        let mut committed_rel =
            commit_staged_atomic(&part_path, &state.root.base_path, &desired_rel, &digest)?;
        let mut stored_hash = digest;
        let mut transcoded_rel = None;

        if let Some(conv_rel) = maybe_convert_asset(
            &state.sidecar_tools,
            &state.root.base_path,
            &committed_rel,
            state.transcode_mode,
            state.video_strategy,
        )? {
            if state.transcode_mode == TranscodeMode::ConvertOrRemux && conv_rel != committed_rel {
                let _ = std::fs::remove_file(state.root.base_path.join(&committed_rel));
                stored_hash = compute_file_blake3(&state.root.base_path.join(&conv_rel))?;
                committed_rel = conv_rel.clone();
            }
            transcoded_rel = Some(conv_rel);
        }

        state.db.upsert_asset(UpsertAssetParams {
            device_udid: &device_udid,
            root_id: state.root.root_id,
            session_id: &session_id,
            remote_path: &remote_path,
            relative_local_path: &committed_rel,
            transcoded_relative_path: transcoded_rel.as_deref(),
            blake3_hash: &stored_hash,
            file_size: total_size,
            remote_mtime: entry.remote_mtime,
            captured_at: captured_str.as_deref(),
            content_identifier: final_cid.as_deref(),
            asset_type,
            status: AssetStatus::Completed,
            error_message: None,
        })?;

        state.files_received.fetch_add(1, Ordering::Relaxed);
        state
            .bytes_received
            .fetch_add(total_size, Ordering::Relaxed);
        sync_wifi_session_counts(&state).await?;

        let ev = WifiUploadEvent {
            device_udid,
            remote_path,
            relative_local_path: committed_rel,
            file_size: total_size,
            blake3_hash: stored_hash,
            deduplicated: false,
        };
        (state.on_upload)(ev.clone());
        let resp = serde_json::to_string(&ev).unwrap_or_else(|_| "{}".to_string());
        return write_json_response(reader.get_mut(), 200, "OK", &resp).await;
    }

    write_json_response(
        reader.get_mut(),
        404,
        "Not Found",
        r#"{"error":"unknown endpoint"}"#,
    )
    .await
}

fn is_authorized(headers: &HashMap<String, String>, expected: &str) -> bool {
    if let Some(val) = headers.get("x-directsync-token") {
        if val == expected {
            return true;
        }
    }
    if let Some(auth) = headers.get("authorization") {
        if let Some(bearer) = auth.strip_prefix("Bearer ") {
            if bearer.trim() == expected {
                return true;
            }
        }
    }
    false
}

async fn write_json_response(
    stream: &mut TcpStream,
    code: u16,
    reason: &str,
    json_body: &str,
) -> CoreResult<()> {
    let response = format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        json_body.len(),
        json_body
    );
    stream.write_all(response.as_bytes()).await?;
    stream.flush().await?;
    Ok(())
}

async fn write_html_response(
    stream: &mut TcpStream,
    code: u16,
    reason: &str,
    html_body: &str,
) -> CoreResult<()> {
    let response = format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        html_body.len(),
        html_body
    );
    stream.write_all(response.as_bytes()).await?;
    stream.flush().await?;
    Ok(())
}

const SAFARI_UPLOAD_HTML: &str = r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover" />
<title>DirectSync — Phone Wi-Fi Drop</title>
<style>
  :root { --bg:#FAF9F6; --ink:#18181B; --rose:#E11D48; --taupe:#57534E; --muted:#A8A29E; }
  * { box-sizing:border-box; font-family:-apple-system,BlinkMacSystemFont,"Segoe UI",sans-serif; }
  body { margin:0; background:var(--bg); color:var(--ink); padding:20px 16px 40px; }
  .card { max-width:520px; margin:0 auto; background:#fff; border:1px solid #E7E5E4; border-radius:18px; padding:20px; box-shadow:0 2px 10px rgba(24,24,27,.04); }
  h1 { margin:0 0 4px; font-size:20px; }
  p.sub { margin:0 0 18px; font-size:13px; color:var(--taupe); }
  label { display:block; font-size:11px; font-weight:700; text-transform:uppercase; letter-spacing:.06em; color:var(--taupe); margin-bottom:6px; }
  input[type=text] { width:100%; padding:10px 12px; border:1px solid #D6D3D1; border-radius:10px; font-family:monospace; font-size:13px; margin-bottom:14px; background:var(--bg); }
  .tip { margin:0 0 12px; padding:10px 12px; border-radius:10px; background:var(--bg); border:1px solid #E7E5E4; font-size:12px; color:var(--taupe); line-height:1.4; }
  .picker-grid { display:grid; grid-template-columns:1fr 1fr; gap:10px; }
  .picker { display:block; width:100%; text-align:center; padding:13px 10px; border-radius:12px; background:var(--ink); color:#fff; font-weight:600; font-size:13px; cursor:pointer; }
  .picker.sec { background:var(--bg); color:var(--ink); border:1px solid #D6D3D1; }
  input[type=file] { display:none; }
  .actions { display:flex; gap:10px; margin-top:10px; }
  button.send { flex:1; padding:14px; border:0; border-radius:12px; background:var(--rose); color:#fff; font-weight:600; font-size:14px; cursor:pointer; }
  button.send:disabled { opacity:.45; cursor:not-allowed; }
  button.cancel { padding:14px 16px; border:1px solid #D6D3D1; border-radius:12px; background:var(--bg); color:var(--ink); font-weight:600; font-size:14px; cursor:pointer; display:none; }
  .summary { margin-top:14px; font-size:13px; color:var(--taupe); }
  ul { list-style:none; padding:0; margin:12px 0 0; max-height:320px; overflow-y:auto; }
  li { display:flex; justify-content:space-between; gap:10px; padding:8px 0; border-bottom:1px solid #F5F5F4; font-size:12px; }
  .name { overflow:hidden; text-overflow:ellipsis; white-space:nowrap; font-family:monospace; }
  .st { flex-shrink:0; font-weight:600; color:var(--muted); }
  .ok { color:#047857; }
  .err { color:var(--rose); }
</style>
</head>
<body>
<div class="card">
  <h1>DirectSync Wi-Fi Drop</h1>
  <p class="sub">Send full-resolution iPhone &amp; Android photos &amp; videos directly to your Windows PC over local Wi-Fi.</p>
  <label for="tok">Pair Token</label>
  <input id="tok" type="text" placeholder="Enter 6-8 digit token from DirectSync" autocomplete="off" />
  <div class="tip"><strong>iPhone:</strong> Tap <strong>Options &rarr; Format: Current</strong> for original HEIC &amp; Live Photos.<br/><strong>Android:</strong> Choose media files or pick an entire <strong>DCIM / Camera folder</strong>; already backed-up items skip automatically.</div>
  <div class="picker-grid">
    <label class="picker" for="files">Choose Photos &amp; Videos</label>
    <label class="picker sec" for="dirFiles">Choose Folder</label>
  </div>
  <input id="files" type="file" multiple accept="image/*,video/*" />
  <input id="dirFiles" type="file" multiple webkitdirectory directory />
  <div class="actions">
    <button id="send" class="send" disabled>Upload Selected Media</button>
    <button id="cancelBtn" class="cancel" type="button">Cancel</button>
  </div>
  <div id="summary" class="summary">Select photos, videos, or a camera folder.</div>
  <ul id="list"></ul>
</div>
<script>
  const tokEl = document.getElementById('tok');
  const filesEl = document.getElementById('files');
  const dirFilesEl = document.getElementById('dirFiles');
  const sendBtn = document.getElementById('send');
  const cancelBtn = document.getElementById('cancelBtn');
  const summaryEl = document.getElementById('summary');
  const listEl = document.getElementById('list');
  const qTok = new URLSearchParams(location.search).get('token');
  if (qTok) tokEl.value = qTok;

  const MEDIA_EXT = /\.(jpe?g|heic|heif|dng|png|webp|tiff?|mov|mp4|m4v|3gp|aae|raw|arw|cr2|cr3|nef|raf)$/i;
  let selected = [];
  let cancelRequested = false;
  const activeXhrs = new Set();
  function buildRemotePath(f) {
    const rel = (f.webkitRelativePath || f.name || `IMG_${Date.now()}.HEIC`)
      .replace(/\\/g, '/')
      .replace(/^\/+/, '')
      .replace(/[^\x20-\x7E]/g, '_');
    return '/WIFI/' + rel;
  }
  function renderList() {
    listEl.innerHTML = '';
    selected.forEach((item, idx) => {
      const li = document.createElement('li');
      li.innerHTML = `<span class="name">${item.remotePath}</span><span id="st-${idx}" class="st ${item.skip ? 'ok' : ''}">${item.status}</span>`;
      listEl.appendChild(li);
    });
    const pendingCount = selected.filter(s => !s.skip).length;
    sendBtn.disabled = pendingCount === 0 || !tokEl.value.trim();
  }
  async function precheckSelected() {
    const token = tokEl.value.trim();
    if (!token || selected.length === 0) return;
    let skipped = 0;
    summaryEl.textContent = `Checking ${selected.length} file(s) against backup database...`;
    for (let i = 0; i < selected.length; i++) {
      const item = selected[i];
      try {
        const res = await fetch('/api/v1/check', {
          method: 'POST',
          headers: { 'X-DirectSync-Token': token, 'Content-Type': 'application/json' },
          body: JSON.stringify({ device_udid: 'phone-wifi-drop', remote_path: item.remotePath, file_size: item.file.size })
        });
        if (res.ok) {
          const data = await res.json();
          if (data.already_backed_up) {
            item.skip = true;
            item.status = 'Already Backed Up';
            skipped++;
          }
        }
      } catch (_) {}
    }
    const pending = selected.length - skipped;
    summaryEl.textContent = `${pending} pending upload, ${skipped} already backed up.`;
    renderList();
  }
  function ingestSelection(fileList, filterFolder) {
    const raw = Array.from(fileList || []).filter(f => {
      const rp = (f.webkitRelativePath || f.name || '').toLowerCase();
      if (rp.includes('/.thumbnails/') || rp.includes('/.trashed-')) return false;
      return !filterFolder || MEDIA_EXT.test(f.name || '');
    });
    selected = raw.map(f => ({ file: f, remotePath: buildRemotePath(f), status: 'Queued', skip: false }));
    summaryEl.textContent = `${selected.length} media file(s) selected.`;
    renderList();
    void precheckSelected();
  }
  tokEl.addEventListener('input', () => {
    const pendingCount = selected.filter(s => !s.skip).length;
    sendBtn.disabled = pendingCount === 0 || !tokEl.value.trim();
  });
  filesEl.addEventListener('change', () => ingestSelection(filesEl.files, false));
  dirFilesEl.addEventListener('change', () => ingestSelection(dirFilesEl.files, true));
  cancelBtn.addEventListener('click', () => {
    cancelRequested = true;
    cancelBtn.disabled = true;
    activeXhrs.forEach((xhr) => { try { xhr.abort(); } catch (_) {} });
    activeXhrs.clear();
  });
  sendBtn.addEventListener('click', async () => {
    const token = tokEl.value.trim();
    if (!token || selected.length === 0) return;
    cancelRequested = false;
    sendBtn.disabled = true;
    cancelBtn.disabled = false;
    cancelBtn.style.display = 'inline-block';
    const CHUNK = 2 * 1024 * 1024;
    const CONCURRENCY = 3;
    let cursor = 0, done = 0, failed = 0;

    async function uploadOne(i) {
      const item = selected[i];
      const f = item.file;
      const st = document.getElementById(`st-${i}`);
      if (item.skip) { done++; return; }
      const remotePath = item.remotePath;
      const capturedAt = f.lastModified ? new Date(f.lastModified).toISOString() : '';
      try {
        const offRes = await fetch('/api/v1/upload/offset', {
          method: 'POST',
          headers: { 'X-DirectSync-Token': token, 'Content-Type': 'application/json' },
          body: JSON.stringify({ device_udid: 'phone-wifi-drop', remote_path: remotePath, total_size: f.size })
        });
        const offData = await offRes.json();
        if (offData.already_backed_up) {
          done++; item.skip = true; st.className = 'st ok'; st.textContent = 'Already Backed Up'; return;
        }
        let offset = offData.offset || 0;
        let finalData = null;
        while (offset < f.size) {
          if (cancelRequested) throw new Error('Paused (tap Upload to resume)');
          const end = Math.min(f.size, offset + CHUNK);
          const slice = f.slice(offset, end);
          finalData = await new Promise((resolve, reject) => {
            const xhr = new XMLHttpRequest();
            activeXhrs.add(xhr);
            xhr.open('POST', '/api/v1/upload');
            xhr.setRequestHeader('X-DirectSync-Token', token);
            xhr.setRequestHeader('X-Device-Udid', 'phone-wifi-drop');
            xhr.setRequestHeader('X-Remote-Path', remotePath);
            xhr.setRequestHeader('X-Upload-Offset', String(offset));
            xhr.setRequestHeader('X-Total-Size', String(f.size));
            xhr.setRequestHeader('X-Batch-Index', String(i + 1));
            xhr.setRequestHeader('X-Batch-Total', String(selected.length));
            if (capturedAt) xhr.setRequestHeader('X-Captured-At', capturedAt);
            xhr.upload.onprogress = (ev) => {
              const pct = f.size > 0 ? Math.min(99, Math.round(((offset + ev.loaded) / f.size) * 100)) : 0;
              st.textContent = `Uploading ${pct}%`;
            };
            xhr.onload = () => {
              activeXhrs.delete(xhr);
              try {
                const parsed = JSON.parse(xhr.responseText || '{}');
                if (xhr.status >= 200 && xhr.status < 300) resolve(parsed);
                else reject(new Error(parsed.error || `HTTP ${xhr.status}`));
              } catch (err) { reject(err); }
            };
            xhr.onabort = () => { activeXhrs.delete(xhr); reject(new Error('Paused (tap Upload to resume)')); };
            xhr.onerror = () => { activeXhrs.delete(xhr); reject(new Error('Wi-Fi dropped — tap Upload again to resume')); };
            xhr.send(slice);
          });
          offset = end;
        }
        done++;
        item.skip = true;
        st.className = 'st ok';
        st.textContent = finalData && finalData.deduplicated ? 'Already Backed Up' : 'Saved';
      } catch (e) {
        if (!cancelRequested) failed++;
        st.className = 'st err';
        st.textContent = e.message || 'Failed';
      }
      summaryEl.textContent = `Processed ${done}/${selected.length}` + (failed ? ` (${failed} failed)` : '');
    }

    async function worker() {
      while (!cancelRequested) {
        const idx = cursor++;
        if (idx >= selected.length) break;
        await uploadOne(idx);
      }
    }

    await Promise.all(Array.from({ length: Math.min(CONCURRENCY, selected.length) }, () => worker()));
    if (cancelRequested) {
      summaryEl.textContent = `Paused at ${done}/${selected.length}. Tap Upload Selected Media to resume.`;
    }
    activeXhrs.clear();
    cancelBtn.style.display = 'none';
    const pendingLeft = selected.filter(s => !s.skip).length;
    sendBtn.disabled = pendingLeft === 0;
  });
</script>
</body>
</html>
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::SyncEngine;
    use std::sync::Mutex;
    use tempfile::TempDir;

    async fn send_http(addr: SocketAddr, raw_req: &[u8]) -> String {
        let mut stream = TcpStream::connect(addr).await.unwrap();
        stream.write_all(raw_req).await.unwrap();
        stream.flush().await.unwrap();
        let mut resp = Vec::new();
        stream.read_to_end(&mut resp).await.unwrap();
        String::from_utf8_lossy(&resp).to_string()
    }

    #[tokio::test]
    async fn wifi_receiver_enforces_token_and_commits_verified_upload() {
        let dir = TempDir::new().unwrap();
        let db = Arc::new(Database::open(&dir.path().join("directsync.db")).unwrap());
        let root = db
            .ensure_backup_root("wifi", dir.path(), "YYYY/MM - Month/DD")
            .unwrap();

        let captured_events = Arc::new(Mutex::new(Vec::<WifiUploadEvent>::new()));
        let ev_clone = Arc::clone(&captured_events);

        let handle = start_wifi_server(
            Arc::clone(&db),
            root.clone(),
            WifiServerConfig {
                bind_addr: SocketAddr::from(([127, 0, 0, 1], 0)),
                advertise_mdns: false,
                auth_token: Some("secret-token-123".to_string()),
                ..Default::default()
            },
            move |ev| {
                ev_clone.lock().unwrap().push(ev);
            },
        )
        .await
        .unwrap();

        let status = handle.status();
        let addr: SocketAddr = format!("127.0.0.1:{}", status.port).parse().unwrap();

        // 1. Unauthenticated upload must return 401 Unauthorized
        let unauth_req = b"POST /api/v1/upload HTTP/1.1\r\nHost: localhost\r\nContent-Length: 4\r\n\r\ntest";
        let unauth_resp = send_http(addr, unauth_req).await;
        assert!(unauth_resp.starts_with("HTTP/1.1 401"));

        // 2. Check endpoint reports not backed up yet
        let check_body = r#"{"device_udid":"iphone-wifi","remote_path":"/DCIM/100APPLE/IMG_8888.HEIC","file_size":18}"#;
        let check_req = format!(
            "POST /api/v1/check HTTP/1.1\r\nHost: localhost\r\nX-DirectSync-Token: secret-token-123\r\nContent-Length: {}\r\n\r\n{}",
            check_body.len(),
            check_body
        );
        let check_resp = send_http(addr, check_req.as_bytes()).await;
        assert!(check_resp.contains(r#""already_backed_up":false"#));

        // 3. Authenticated upload commits atomically to 2025/07 - July/20/IMG_8888.HEIC
        let payload = b"WIFI-HEIC-BYTES-01";
        let upload_req = format!(
            "POST /api/v1/upload HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer secret-token-123\r\nX-Device-Udid: iphone-wifi\r\nX-Remote-Path: /DCIM/100APPLE/IMG_8888.HEIC\r\nX-Captured-At: 2025-07-20T23:45:00+05:30\r\nContent-Length: {}\r\n\r\n",
            payload.len()
        );
        let mut full_req = upload_req.into_bytes();
        full_req.extend_from_slice(payload);
        let upload_resp = send_http(addr, &full_req).await;
        assert!(upload_resp.starts_with("HTTP/1.1 200"));
        assert!(dir.path().join("2025/07 - July/20/IMG_8888.HEIC").exists());

        // 4. Subsequent check returns true & BLAKE3 verify passes
        let check_resp2 = send_http(addr, check_req.as_bytes()).await;
        assert!(check_resp2.contains(r#""already_backed_up":true"#));
        let verify = SyncEngine::new(&db).verify_backup(&root).unwrap();
        assert_eq!(verify.valid_files, 1);
        assert_eq!(captured_events.lock().unwrap().len(), 1);

        // 5. GET /?token=... serves Safari HTML upload page without requiring token headers
        let html_req = b"GET /?token=secret-token-123 HTTP/1.1\r\nHost: localhost\r\n\r\n";
        let html_resp = send_http(addr, html_req).await;
        assert!(html_resp.starts_with("HTTP/1.1 200"));
        assert!(html_resp.contains("text/html"));
        assert!(html_resp.contains("DirectSync Wi-Fi Drop"));

        handle.stop().await;

        let sessions = db.list_recent_sessions(10).unwrap();
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].status, "COMPLETED");
        assert_eq!(sessions[0].files_transferred, 1);
    }

    #[tokio::test]
    async fn wifi_chunked_resumable_upload_and_progress() {
        let dir = TempDir::new().unwrap();
        let db = Arc::new(Database::open(&dir.path().join("directsync.db")).unwrap());
        let root = db
            .ensure_backup_root("wifi", dir.path(), "YYYY/MM - Month/DD")
            .unwrap();

        let progress_events = Arc::new(Mutex::new(Vec::<WifiUploadProgressEvent>::new()));
        let prog_clone = Arc::clone(&progress_events);

        let handle = start_wifi_server_with_progress(
            Arc::clone(&db),
            root.clone(),
            WifiServerConfig {
                bind_addr: SocketAddr::from(([127, 0, 0, 1], 0)),
                advertise_mdns: false,
                auth_token: Some("chunk-tok".to_string()),
                ..Default::default()
            },
            |_| {},
            move |p| {
                prog_clone.lock().unwrap().push(p);
            },
        )
        .await
        .unwrap();

        let addr: SocketAddr = format!("127.0.0.1:{}", handle.status().port).parse().unwrap();
        let full_payload = b"PART-ONE-BYTES!!PART-TWO-BYTES!!";
        let (part1, part2) = full_payload.split_at(16);

        // Chunk 1: offset 0..16 of 32
        let req1_hdr = format!(
            "POST /api/v1/upload HTTP/1.1\r\nHost: localhost\r\nX-DirectSync-Token: chunk-tok\r\nX-Device-Udid: iphone-safari\r\nX-Remote-Path: /WIFI/CLIP.MOV\r\nX-Upload-Offset: 0\r\nX-Total-Size: {}\r\nX-Captured-At: 2025-08-01T12:00:00Z\r\nContent-Length: {}\r\n\r\n",
            full_payload.len(),
            part1.len()
        );
        let mut req1 = req1_hdr.into_bytes();
        req1.extend_from_slice(part1);
        let resp1 = send_http(addr, &req1).await;
        assert!(resp1.contains(r#""complete":false"#));
        assert!(resp1.contains(r#""bytes_received":16"#));

        // Query resume offset via /api/v1/upload/offset
        let off_body = format!(
            r#"{{"device_udid":"iphone-safari","remote_path":"/WIFI/CLIP.MOV","total_size":{}}}"#,
            full_payload.len()
        );
        let off_req = format!(
            "POST /api/v1/upload/offset HTTP/1.1\r\nHost: localhost\r\nX-DirectSync-Token: chunk-tok\r\nContent-Length: {}\r\n\r\n{}",
            off_body.len(),
            off_body
        );
        let off_resp = send_http(addr, off_req.as_bytes()).await;
        assert!(off_resp.contains(r#""offset":16"#));

        // Chunk 2: offset 16..32 of 32
        let req2_hdr = format!(
            "POST /api/v1/upload HTTP/1.1\r\nHost: localhost\r\nX-DirectSync-Token: chunk-tok\r\nX-Device-Udid: iphone-safari\r\nX-Remote-Path: /WIFI/CLIP.MOV\r\nX-Upload-Offset: 16\r\nX-Total-Size: {}\r\nX-Captured-At: 2025-08-01T12:00:00Z\r\nContent-Length: {}\r\n\r\n",
            full_payload.len(),
            part2.len()
        );
        let mut req2 = req2_hdr.into_bytes();
        req2.extend_from_slice(part2);
        let resp2 = send_http(addr, &req2).await;
        assert!(resp2.starts_with("HTTP/1.1 200"));
        assert!(resp2.contains("CLIP.MOV"));

        let verify = SyncEngine::new(&db).verify_backup(&root).unwrap();
        assert_eq!(verify.valid_files, 1);
        assert!(progress_events.lock().unwrap().len() >= 2);

        handle.stop().await;
    }
}
