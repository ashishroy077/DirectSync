use directsync_core::db::Database;
use directsync_core::media::transcode::{SidecarTools, TranscodeMode};
use directsync_core::models::{
    default_android_roots, parse_filter_date, BackedUpAsset, FolderPattern, SafeToClearSummary,
    ScanReport, SessionStatus, SessionSummary, StorageAnalyticsSummary, SyncOptions, SyncReport,
    VerifyReport,
};
use directsync_core::platform::extract_thumbnail_data_url;
use directsync_core::source::afc::{diagnose_usb_environment_async, UsbEnvironmentStatus};
use directsync_core::source::mtp::{diagnose_android_environment_async, AndroidEnvironmentStatus};
use directsync_core::source::{MediaSource, RemoteDeviceInfo};
use directsync_core::staging::{cleanup_staging_parts, StagingCleanupReport};
use directsync_core::sync::{SyncControl, SyncEngine};
use directsync_core::wifi::server::{
    start_wifi_server_with_progress, WifiServerConfig, WifiServerStatus, WifiSyncHandle,
};
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Debug, Clone, Serialize)]
pub struct EnvironmentDiagnostics {
    pub usb: UsbEnvironmentStatus,
    pub android: AndroidEnvironmentStatus,
    pub ffmpeg_available: bool,
    pub ffmpeg_path: Option<String>,
    pub running_in_tauri: bool,
}

#[derive(Debug, Serialize)]
pub struct UsbSetupResult {
    pub ok: bool,
    pub method: String,
    pub message: String,
    pub diagnostics: EnvironmentDiagnostics,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncRequest {
    pub dest_path: String,
    pub folder_pattern: String,
    pub transcode_mode: String,
    pub dry_run: bool,
    #[serde(default)]
    pub exclude_screenshots: bool,
    #[serde(default)]
    pub after_date: Option<String>,
    #[serde(default)]
    pub force_full: bool,
    #[serde(default = "default_android_roots")]
    pub android_roots: Vec<String>,
    #[serde(default)]
    pub extract_motion_photos: bool,
    #[serde(default)]
    pub preferred_platform: Option<String>,
    #[serde(default)]
    pub mirror_dest_path: Option<String>,
    #[serde(default)]
    pub is_resume: bool,
    #[serde(default)]
    pub use_device_subfolder: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VerifyDetailedReport {
    pub verify: VerifyReport,
    pub safe_to_clear: SafeToClearSummary,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FirewallStatus {
    pub allowed: bool,
    pub rule_name: String,
    pub port: u16,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct DeviceProfile {
    pub display_name: String,
    pub custom_dest_path: Option<String>,
    pub folder_pattern: Option<String>,
    pub exclude_screenshots: Option<bool>,
    pub extract_motion_photos: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub dest_path: String,
    pub folder_pattern: String,
    pub transcode_mode: String,
    pub exclude_screenshots: bool,
    pub extract_motion_photos: bool,
    pub android_roots: Vec<String>,
    pub after_date: String,
    pub minimize_to_tray: bool,
    pub launch_at_login: bool,
    pub auto_sync_on_usb: bool,
    pub auto_start_wifi: bool,
    pub use_device_subfolder: bool,
    pub theme: String,
    pub mirror_dest_path: String,
    pub weekly_verify_enabled: bool,
    pub windows_toasts_enabled: bool,
    pub last_verify_at: Option<String>,
    pub device_profiles: std::collections::HashMap<String, DeviceProfile>,
    #[serde(default)]
    pub settings_version: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskSpaceStatus {
    pub available_bytes: u64,
    pub total_bytes: u64,
    pub target_path: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            dest_path: r"D:\DirectSyncBackup".to_string(),
            folder_pattern: "YYYY/MM - Month/DD".to_string(),
            transcode_mode: "KEEP_ORIGINAL".to_string(),
            exclude_screenshots: false,
            extract_motion_photos: false,
            android_roots: default_android_roots(),
            after_date: String::new(),
            minimize_to_tray: true,
            launch_at_login: false,
            auto_sync_on_usb: false,
            auto_start_wifi: false,
            use_device_subfolder: true,
            theme: "light".to_string(),
            mirror_dest_path: String::new(),
            weekly_verify_enabled: false,
            windows_toasts_enabled: true,
            last_verify_at: None,
            device_profiles: std::collections::HashMap::new(),
            settings_version: 2,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WifiStartRequest {
    pub dest_path: String,
    pub folder_pattern: String,
    pub transcode_mode: String,
    pub port: Option<u16>,
}

struct AppState {
    wifi_handle: tokio::sync::Mutex<Option<WifiSyncHandle>>,
    connected_device: tokio::sync::Mutex<Option<RemoteDeviceInfo>>,
    minimize_to_tray: AtomicBool,
    sync_control: Arc<SyncControl>,
}

impl Default for AppState {
    fn default() -> Self {
        let initial_settings = read_persisted_settings();
        Self {
            wifi_handle: tokio::sync::Mutex::new(None),
            connected_device: tokio::sync::Mutex::new(None),
            minimize_to_tray: AtomicBool::new(initial_settings.minimize_to_tray),
            sync_control: Arc::new(SyncControl::new()),
        }
    }
}

fn settings_file_path() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("APPDATA"))
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("DirectSync").join("settings.json")
}

fn read_persisted_settings() -> AppSettings {
    let path = settings_file_path();
    let Ok(bytes) = std::fs::read(&path) else {
        return AppSettings::default();
    };
    let mut settings = serde_json::from_slice::<AppSettings>(&bytes).unwrap_or_default();
    if settings.settings_version < 2 {
        settings.use_device_subfolder = true;
        settings.settings_version = 2;
        let _ = write_persisted_settings(&settings);
    }
    settings
}

fn write_persisted_settings(settings: &AppSettings) -> Result<(), String> {
    let path = settings_file_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_vec_pretty(settings).map_err(|e| e.to_string())?;
    std::fs::write(&path, json).map_err(|e| e.to_string())
}

fn sanitize_device_folder_name(raw: &str) -> String {
    let stripped = raw
        .trim()
        .strip_suffix(" (Embedded rusbmux)")
        .or_else(|| raw.trim().strip_suffix(" (USB AFC via usbmuxd)"))
        .unwrap_or(raw.trim());
    let mut cleaned: String = stripped
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    cleaned = cleaned.trim().trim_end_matches(['.', ' ']).to_string();
    if cleaned.is_empty() {
        "Device".to_string()
    } else {
        cleaned
    }
}

fn resolve_effective_dest_path(
    base_dest: &Path,
    device: &RemoteDeviceInfo,
    use_device_subfolder: bool,
    settings: &AppSettings,
) -> PathBuf {
    if let Some(profile) = settings.device_profiles.get(&device.udid) {
        if let Some(custom) = profile
            .custom_dest_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return PathBuf::from(custom);
        }
    }
    if use_device_subfolder {
        let folder = sanitize_device_folder_name(&device.display_name);
        let already_suffixed = base_dest
            .file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.eq_ignore_ascii_case(&folder))
            .unwrap_or(false);
        if already_suffixed {
            return base_dest.to_path_buf();
        }
        return base_dest.join(folder);
    }
    base_dest.to_path_buf()
}

fn db_path_for(dest: &Path) -> PathBuf {
    dest.join("directsync.db")
}

fn parse_transcode_mode(mode: &str) -> TranscodeMode {
    match mode {
        "CONVERT_OR_REMUX" => TranscodeMode::ConvertOrRemux,
        "DUAL_KEEP" => TranscodeMode::DualKeep,
        _ => TranscodeMode::KeepOriginal,
    }
}

async fn open_media_source(
    preferred_platform: Option<&str>,
    android_roots: &[String],
) -> Result<Box<dyn MediaSource>, String> {
    let pref = preferred_platform
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_else(|| "auto".to_string());

    if pref == "android_adb" {
        #[cfg(feature = "usb")]
        {
            let adb_src = directsync_core::source::adb::live::AdbSource::connect_first_with_roots(
                android_roots.to_vec(),
            )
            .await
            .map_err(|e| e.to_string())?;
            return Ok(Box::new(adb_src));
        }
        #[cfg(not(feature = "usb"))]
        {
            let _ = android_roots;
            return Err("USB/ADB feature not enabled in this build.".into());
        }
    }

    if pref == "android" {
        #[cfg(windows)]
        {
            if let Ok(mtp) =
                directsync_core::source::mtp::live::WpdMtpSource::connect_first_with_roots(
                    android_roots.to_vec(),
                )
                .await
            {
                return Ok(Box::new(mtp));
            }
        }
        #[cfg(feature = "usb")]
        {
            if !directsync_core::source::adb::discover_usb_adb_devices().is_empty() {
                let adb_src =
                    directsync_core::source::adb::live::AdbSource::connect_first_with_roots(
                        android_roots.to_vec(),
                    )
                    .await
                    .map_err(|e| e.to_string())?;
                return Ok(Box::new(adb_src));
            }
        }
        #[cfg(windows)]
        {
            let mtp = directsync_core::source::mtp::live::WpdMtpSource::connect_first_with_roots(
                android_roots.to_vec(),
            )
            .await
            .map_err(|e| e.to_string())?;
            return Ok(Box::new(mtp));
        }
        #[cfg(not(windows))]
        {
            let _ = android_roots;
            return Err("Android USB MTP requires Windows WPD. Use Wi-Fi Drop on this host.".into());
        }
    }

    if pref == "ios" {
        #[cfg(feature = "usb")]
        {
            let afc = directsync_core::source::afc::live::AfcSource::connect_first()
                .await
                .map_err(|e| e.to_string())?;
            return Ok(Box::new(afc));
        }
        #[cfg(not(feature = "usb"))]
        {
            return Err("iOS USB transport not enabled in this build.".into());
        }
    }

    // Auto mode: prefer iOS if an iOS USB device is actually attached (via usbmuxd or embedded rusbmux);
    // otherwise fall through to Android MTP, then ADB fallback.
    #[cfg(feature = "usb")]
    {
        let ios_env = diagnose_usb_environment_async().await;
        if ios_env.usbmuxd_usb_devices > 0 || ios_env.embedded_usb_devices > 0 {
            let afc = directsync_core::source::afc::live::AfcSource::connect_first()
                .await
                .map_err(|e| e.to_string())?;
            return Ok(Box::new(afc));
        }
    }

    let android_env = diagnose_android_environment_async().await;
    #[cfg(windows)]
    if android_env.ready_device_count > 0 {
        let mtp = directsync_core::source::mtp::live::WpdMtpSource::connect_first_with_roots(
            android_roots.to_vec(),
        )
        .await
        .map_err(|e| e.to_string())?;
        return Ok(Box::new(mtp));
    }
    #[cfg(feature = "usb")]
    if android_env.adb_device_count > 0 {
        let adb_src = directsync_core::source::adb::live::AdbSource::connect_first_with_roots(
            android_roots.to_vec(),
        )
        .await
        .map_err(|e| e.to_string())?;
        return Ok(Box::new(adb_src));
    }
    #[cfg(windows)]
    if android_env.mtp_device_count > 0 {
        let mtp = directsync_core::source::mtp::live::WpdMtpSource::connect_first_with_roots(
            android_roots.to_vec(),
        )
        .await
        .map_err(|e| e.to_string())?;
        return Ok(Box::new(mtp));
    }
    #[cfg(not(windows))]
    let _ = android_roots;

    Err("No USB phone detected. For iPhone: plug in an unlocked iPhone and tap 'Trust This Computer'. For Android: plug in an unlocked phone and tap 'File transfer' (MTP) or enable USB Debugging (ADB), or use Wi-Fi Drop.".to_string())
}

async fn collect_diagnostics() -> EnvironmentDiagnostics {
    let (usb, android) = tokio::join!(
        diagnose_usb_environment_async(),
        diagnose_android_environment_async(),
    );
    let tools = SidecarTools::discover(None);
    EnvironmentDiagnostics {
        usb,
        android,
        ffmpeg_available: tools.is_ffmpeg_available(),
        ffmpeg_path: tools
            .ffmpeg_path
            .map(|p| p.to_string_lossy().to_string()),
        running_in_tauri: true,
    }
}

#[tauri::command]
async fn diagnose_environment() -> EnvironmentDiagnostics {
    collect_diagnostics().await
}

async fn record_connected_device(app: &AppHandle, state: &AppState, info: RemoteDeviceInfo) {
    let mut guard = state.connected_device.lock().await;
    *guard = Some(info.clone());
    let _ = app.emit("device-info-updated", &info);
}

#[tauri::command]
async fn get_connected_device_info(state: State<'_, AppState>) -> Result<Option<RemoteDeviceInfo>, String> {
    Ok(state.connected_device.lock().await.clone())
}

#[tauri::command]
async fn pair_usb_device(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<RemoteDeviceInfo, String> {
    #[cfg(feature = "usb")]
    {
        let dev = directsync_core::source::afc::live::pair_first_device()
            .await
            .map_err(|e| e.to_string())?;
        record_connected_device(&app, &state, dev.clone()).await;
        Ok(dev)
    }
    #[cfg(not(feature = "usb"))]
    {
        let _ = (app, state);
        Err("USB feature not compiled in this build.".to_string())
    }
}

#[cfg(feature = "usb")]
fn ios_backend_method(usb: &UsbEnvironmentStatus) -> &'static str {
    if usb.usbmuxd_usb_devices > 0 {
        "usbmuxd"
    } else {
        "embedded_rusbmux"
    }
}

#[cfg(feature = "usb")]
fn has_ios_usb_device(usb: &UsbEnvironmentStatus) -> bool {
    usb.usbmuxd_usb_devices > 0 || usb.embedded_usb_devices > 0
}

#[cfg(feature = "usb")]
async fn try_pair_ios_device(
    app: &AppHandle,
    state: &AppState,
    after_pnp_scan: bool,
) -> Option<UsbSetupResult> {
    let diag = collect_diagnostics().await;
    if !has_ios_usb_device(&diag.usb) {
        return None;
    }
    match directsync_core::source::afc::live::pair_first_device().await {
        Ok(dev) => {
            record_connected_device(app, state, dev.clone()).await;
            let updated = collect_diagnostics().await;
            let method = ios_backend_method(&updated.usb);
            let message = if after_pnp_scan {
                let note = if method == "embedded_rusbmux" {
                    "via embedded rusbmux (zero external Apple software)"
                } else {
                    "via system usbmuxd"
                };
                format!("Connected & paired '{}' ({}) {note}.", dev.display_name, dev.udid)
            } else {
                format!("Connected & paired '{}' ({}).", dev.display_name, dev.udid)
            };
            Some(UsbSetupResult {
                ok: true,
                method: method.to_string(),
                message,
                diagnostics: updated,
            })
        }
        Err(err) => {
            let refreshed = collect_diagnostics().await;
            if !has_ios_usb_device(&refreshed.usb) {
                return None;
            }
            let method = ios_backend_method(&refreshed.usb);
            Some(UsbSetupResult {
                ok: false,
                method: method.to_string(),
                message: format!(
                    "iPhone USB device detected via {method}, but pairing could not complete (unlock your iPhone and tap 'Trust This Computer'): {err}"
                ),
                diagnostics: refreshed,
            })
        }
    }
}

#[tauri::command]
async fn setup_usb_driver(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<UsbSetupResult, String> {
    #[cfg(feature = "usb")]
    if let Some(res) = try_pair_ios_device(&app, &state, false).await {
        return Ok(res);
    }

    #[cfg(windows)]
    {
        // Trigger built-in Windows PnP device/driver rescan without installing Apple Devices or iTunes.
        let _ = tokio::process::Command::new("pnputil")
            .arg("/scan-devices")
            .output()
            .await;

        #[cfg(feature = "usb")]
        if let Some(res) = try_pair_ios_device(&app, &state, true).await {
            return Ok(res);
        }

        let updated = collect_diagnostics().await;
        if updated.usb.usbmuxd_usb_devices > 0 || updated.usb.embedded_usb_devices > 0 {
            return Ok(UsbSetupResult {
                ok: true,
                method: updated.usb.active_backend.clone(),
                message: "iPhone USB device detected. Unlock your iPhone and tap 'Trust This Computer', then click Scan.".to_string(),
                diagnostics: updated,
            });
        }

        if updated.android.ready_device_count > 0 {
            if let Ok(mtp) = directsync_core::source::mtp::live::WpdMtpSource::connect_first().await
            {
                let info = mtp.device_info().clone();
                record_connected_device(&app, &state, info.clone()).await;
                let final_diag = collect_diagnostics().await;
                return Ok(UsbSetupResult {
                    ok: true,
                    method: "android_wpd_mtp".to_string(),
                    message: format!(
                        "Connected Android phone '{}' via native Windows MTP (no ADB/drivers needed).",
                        info.display_name
                    ),
                    diagnostics: final_diag,
                });
            }
        }

        #[cfg(feature = "usb")]
        if updated.android.adb_device_count > 0 {
            match directsync_core::source::adb::live::AdbSource::connect_first().await {
                Ok(adb) => {
                    let info = adb.device_info().clone();
                    record_connected_device(&app, &state, info.clone()).await;
                    let final_diag = collect_diagnostics().await;
                    return Ok(UsbSetupResult {
                        ok: true,
                        method: "android_adb".to_string(),
                        message: format!(
                            "Connected Android phone '{}' via pure-Rust USB ADB (WinUSB).",
                            info.display_name
                        ),
                        diagnostics: final_diag,
                    });
                }
                Err(err) => {
                    return Ok(UsbSetupResult {
                        ok: false,
                        method: "android_adb_auth".to_string(),
                        message: format!(
                            "Android ADB USB interface detected, but connection could not complete (unlock phone and tap 'Allow USB debugging'): {err}"
                        ),
                        diagnostics: updated,
                    });
                }
            }
        }

        if updated.android.needs_file_transfer_mode {
            return Ok(UsbSetupResult {
                ok: false,
                method: "android_charging_only".to_string(),
                message: updated.android.guidance.clone(),
                diagnostics: updated,
            });
        }

        Ok(UsbSetupResult {
            ok: false,
            method: "pnp_scan_only".to_string(),
            message: "Windows PnP scan completed; no iPhone or Android MTP/ADB device was detected. For iPhone: plug in with a data cable, unlock, and tap 'Trust This Computer'. For Android: unlock, swipe down the USB notification, and tap 'File transfer'. Or use Wi-Fi Drop.".to_string(),
            diagnostics: updated,
        })
    }

    #[cfg(not(windows))]
    {
        let _ = (&app, &state);
        let initial = collect_diagnostics().await;
        Ok(UsbSetupResult {
            ok: !initial.usb.needs_setup || initial.android.adb_device_count > 0,
            method: "non_windows".to_string(),
            message: initial.usb.guidance.clone(),
            diagnostics: initial,
        })
    }
}

#[tauri::command]
async fn install_ffmpeg_sidecar() -> Result<UsbSetupResult, String> {
    let initial = collect_diagnostics().await;
    if initial.ffmpeg_available {
        return Ok(UsbSetupResult {
            ok: true,
            method: "already_installed".to_string(),
            message: format!(
                "ffmpeg is already installed ({}).",
                initial.ffmpeg_path.as_deref().unwrap_or("PATH")
            ),
            diagnostics: initial,
        });
    }

    #[cfg(windows)]
    {
        let output = tokio::process::Command::new("winget")
            .args([
                "install",
                "--id",
                "Gyan.FFmpeg",
                "-e",
                "--accept-package-agreements",
                "--accept-source-agreements",
            ])
            .output()
            .await;

        let updated = collect_diagnostics().await;
        match output {
            Ok(out) if out.status.success() => Ok(UsbSetupResult {
                ok: updated.ffmpeg_available,
                method: "winget_ffmpeg".to_string(),
                message: if updated.ffmpeg_available {
                    "ffmpeg sidecar installed and detected cleanly.".to_string()
                } else {
                    "ffmpeg installed via winget. Click Refresh (or restart DirectSync) if PATH needs reloading.".to_string()
                },
                diagnostics: updated,
            }),
            Ok(out) => {
                let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
                let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
                let detail = if !stderr.is_empty() { stderr } else { stdout };
                Ok(UsbSetupResult {
                    ok: updated.ffmpeg_available,
                    method: "winget_attempted".to_string(),
                    message: if detail.is_empty() {
                        "winget ffmpeg installation did not finish cleanly.".to_string()
                    } else {
                        detail
                    },
                    diagnostics: updated,
                })
            }
            Err(err) => Ok(UsbSetupResult {
                ok: false,
                method: "manual_needed".to_string(),
                message: format!("Could not launch winget: {err}. Place ffmpeg.exe next to DirectSync or on PATH."),
                diagnostics: updated,
            }),
        }
    }

    #[cfg(not(windows))]
    {
        Ok(UsbSetupResult {
            ok: false,
            method: "manual_needed".to_string(),
            message: "Install ffmpeg via your OS package manager and ensure it is on PATH.".to_string(),
            diagnostics: initial,
        })
    }
}

#[tauri::command]
fn load_settings() -> AppSettings {
    read_persisted_settings()
}

#[tauri::command]
fn save_settings(
    state: State<'_, AppState>,
    mut settings: AppSettings,
) -> Result<AppSettings, String> {
    settings.settings_version = settings.settings_version.max(2);
    write_persisted_settings(&settings)?;
    state
        .minimize_to_tray
        .store(settings.minimize_to_tray, Ordering::Relaxed);
    Ok(settings)
}

#[tauri::command]
fn list_device_subfolders(dest_path: String) -> Vec<String> {
    let root = PathBuf::from(&dest_path);
    let Ok(entries) = std::fs::read_dir(&root) else {
        return Vec::new();
    };
    let mut folders: Vec<String> = entries
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let path = e.path();
            if path.is_dir() && db_path_for(&path).is_file() {
                e.file_name().to_str().map(|s| s.to_string())
            } else {
                None
            }
        })
        .collect();
    folders.sort_by_key(|a| a.to_ascii_lowercase());
    folders
}

async fn clear_connected_device(app: &AppHandle, state: &AppState) {
    let mut guard = state.connected_device.lock().await;
    if guard.is_some() {
        *guard = None;
        let _ = app.emit("device-info-updated", Option::<RemoteDeviceInfo>::None);
    }
}

async fn open_media_source_for_sync(
    preferred_platform: Option<&str>,
    android_roots: &[String],
    is_resume: bool,
    control: &SyncControl,
) -> Result<Box<dyn MediaSource>, String> {
    let max_attempts = if is_resume { 5 } else { 1 };
    let mut last_err = String::new();
    for attempt in 0..max_attempts {
        if control.is_cancelled() {
            return Err("sync cancelled by user".to_string());
        }
        if control.is_paused() {
            return Err("sync paused by user".to_string());
        }
        match open_media_source(preferred_platform, android_roots).await {
            Ok(source) => return Ok(source),
            Err(err) => {
                let lower = err.to_ascii_lowercase();
                let is_needs_unlock = lower.contains("trust")
                    || lower.contains("unlock")
                    || lower.contains("file transfer")
                    || lower.contains("usb debugging");
                last_err = err;
                if is_needs_unlock || attempt + 1 >= max_attempts {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(800)).await;
            }
        }
    }
    Err(last_err)
}

#[tauri::command]
async fn scan_library(
    app: AppHandle,
    state: State<'_, AppState>,
    dest_path: String,
    exclude_screenshots: Option<bool>,
    after_date: Option<String>,
    force_full: Option<bool>,
    android_roots: Option<Vec<String>>,
    extract_motion_photos: Option<bool>,
    preferred_platform: Option<String>,
    use_device_subfolder: Option<bool>,
) -> Result<ScanReport, String> {
    state.sync_control.reset();
    let settings = read_persisted_settings();
    let resolved_roots = android_roots.unwrap_or_else(default_android_roots);
    let source = open_media_source(preferred_platform.as_deref(), &resolved_roots).await?;
    record_connected_device(&app, &state, source.device_info().clone()).await;
    let subfolder_enabled = use_device_subfolder.unwrap_or(settings.use_device_subfolder);
    let dest = resolve_effective_dest_path(
        Path::new(&dest_path),
        source.device_info(),
        subfolder_enabled,
        &settings,
    );
    std::fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
    let db = Database::open(&db_path_for(&dest)).map_err(|e| e.to_string())?;
    let root = db
        .ensure_backup_root("default", &dest, "YYYY/MM - Month/DD")
        .map_err(|e| e.to_string())?;
    let engine = SyncEngine::new(&db);
    let options = SyncOptions {
        exclude_screenshots: exclude_screenshots.unwrap_or(false),
        after_date: parse_filter_date(after_date.as_deref()).map_err(|e| e.to_string())?,
        force_full: force_full.unwrap_or(false),
        android_roots: resolved_roots,
        extract_motion_photos: extract_motion_photos.unwrap_or(false),
        ..Default::default()
    };
    engine
        .scan_with_progress(
            source.as_ref(),
            &root,
            &options,
            Some(&state.sync_control.stop),
            |ev| {
                let _ = app.emit("scan-progress", &ev);
            },
        )
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn pause_sync(state: State<'_, AppState>) -> bool {
    state.sync_control.request_pause();
    true
}

#[tauri::command]
fn cancel_sync(state: State<'_, AppState>) -> bool {
    state.sync_control.request_cancel();
    true
}

#[tauri::command]
async fn start_sync(
    app: AppHandle,
    state: State<'_, AppState>,
    request: SyncRequest,
) -> Result<SyncReport, String> {
    state.sync_control.reset();
    let settings = read_persisted_settings();
    let pattern = FolderPattern::from_str_lossy(&request.folder_pattern);
    let transcode_mode = parse_transcode_mode(&request.transcode_mode);
    let source = match open_media_source_for_sync(
        request.preferred_platform.as_deref(),
        &request.android_roots,
        request.is_resume,
        state.sync_control.as_ref(),
    )
    .await
    {
        Ok(src) => src,
        Err(_) if state.sync_control.is_paused() && !state.sync_control.is_cancelled() => {
            return Ok(SyncReport {
                session_id: String::new(),
                device_udid: String::new(),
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
    record_connected_device(&app, &state, source.device_info().clone()).await;
    let subfolder_enabled = request
        .use_device_subfolder
        .unwrap_or(settings.use_device_subfolder);
    let dest = resolve_effective_dest_path(
        Path::new(&request.dest_path),
        source.device_info(),
        subfolder_enabled,
        &settings,
    );
    std::fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
    let db = Database::open(&db_path_for(&dest)).map_err(|e| e.to_string())?;
    let root = db
        .ensure_backup_root("default", &dest, pattern.as_str())
        .map_err(|e| e.to_string())?;
    let mirror_path = request
        .mirror_dest_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    let engine = SyncEngine::new(&db);
    let options = SyncOptions {
        folder_pattern: pattern,
        resume_threshold_bytes: 512 * 1024,
        dry_run: request.dry_run,
        transcode_mode,
        exclude_screenshots: request.exclude_screenshots,
        after_date: parse_filter_date(request.after_date.as_deref()).map_err(|e| e.to_string())?,
        force_full: request.force_full,
        android_roots: request.android_roots,
        extract_motion_photos: request.extract_motion_photos,
        mirror_dest_path: mirror_path,
        ..Default::default()
    };

    let result = engine
        .sync_with_control(
            source.as_ref(),
            &root,
            &options,
            Some(state.sync_control.as_ref()),
            |ev| {
                let _ = app.emit("sync-progress", &ev);
            },
        )
        .await;
    match &result {
        Ok(report) if report.status == SessionStatus::Paused => {
            send_desktop_notification(
                &app,
                "DirectSync Backup Paused",
                &format!(
                    "{}: paused after {} transferred. Safe to unplug or resume anytime.",
                    source.device_info().display_name,
                    report.files_transferred,
                ),
            );
        }
        Ok(report) => {
            send_desktop_notification(
                &app,
                "DirectSync Backup Complete",
                &format!(
                    "{}: {} transferred, {} skipped.",
                    source.device_info().display_name,
                    report.files_transferred,
                    report.files_skipped_fast_path + report.files_deduped_by_hash
                ),
            );
        }
        Err(err) => {
            let msg = err.to_string().to_ascii_lowercase();
            if !msg.contains("cancelled") && !msg.contains("paused") {
                send_desktop_notification(&app, "DirectSync Backup Interrupted", &err.to_string());
            }
        }
    }
    result.map_err(|e| e.to_string())
}

#[tauri::command]
fn cleanup_staging(dest_path: String) -> Result<StagingCleanupReport, String> {
    cleanup_staging_parts(&PathBuf::from(&dest_path), None).map_err(|e| e.to_string())
}

#[tauri::command]
fn verify_backup(dest_path: String) -> Result<VerifyReport, String> {
    let dest = PathBuf::from(&dest_path);
    let db = Database::open(&db_path_for(&dest)).map_err(|e| e.to_string())?;
    let root = db
        .ensure_backup_root("default", &dest, "YYYY/MM - Month/DD")
        .map_err(|e| e.to_string())?;
    let engine = SyncEngine::new(&db);
    engine.verify_backup(&root).map_err(|e| e.to_string())
}

#[tauri::command]
fn verify_backup_detailed(app: AppHandle, dest_path: String) -> Result<VerifyDetailedReport, String> {
    let dest = PathBuf::from(&dest_path);
    let db = Database::open(&db_path_for(&dest)).map_err(|e| e.to_string())?;
    let root = db
        .ensure_backup_root("default", &dest, "YYYY/MM - Month/DD")
        .map_err(|e| e.to_string())?;
    let engine = SyncEngine::new(&db);
    let (verify, safe_to_clear) = engine.verify_and_summarize(&root).map_err(|e| e.to_string())?;
    let mut settings = read_persisted_settings();
    settings.last_verify_at = Some(chrono::Utc::now().to_rfc3339());
    let _ = write_persisted_settings(&settings);
    send_desktop_notification(
        &app,
        "DirectSync Integrity Audit Complete",
        &format!(
            "{}/{} files verified valid ({} missing, {} corrupted).",
            verify.valid_files,
            verify.total_checked,
            verify.missing_files.len(),
            verify.corrupted_files.len()
        ),
    );
    Ok(VerifyDetailedReport {
        verify,
        safe_to_clear,
    })
}

#[tauri::command]
fn get_storage_analytics(dest_path: String) -> Result<StorageAnalyticsSummary, String> {
    let dest = PathBuf::from(&dest_path);
    let db_path = db_path_for(&dest);
    if !db_path.exists() {
        return Ok(StorageAnalyticsSummary::default());
    }
    let db = Database::open(&db_path).map_err(|e| e.to_string())?;
    let root = db
        .ensure_backup_root("default", &dest, "YYYY/MM - Month/DD")
        .map_err(|e| e.to_string())?;
    db.compute_storage_analytics(root.root_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_asset_thumbnail(
    dest_path: String,
    relative_local_path: String,
    size_px: Option<i32>,
) -> Result<Option<String>, String> {
    let base = std::fs::canonicalize(&dest_path).map_err(|e| e.to_string())?;
    let candidate = base.join(&relative_local_path);
    let Ok(resolved) = std::fs::canonicalize(&candidate) else {
        return Ok(None);
    };
    if !resolved.starts_with(&base) || !resolved.is_file() {
        return Ok(None);
    }
    let dim = size_px.unwrap_or(192);
    let res = tokio::task::spawn_blocking(move || extract_thumbnail_data_url(&resolved, dim))
        .await
        .ok()
        .flatten();
    Ok(res)
}

#[tauri::command]
fn get_sync_history(dest_path: String, limit: Option<usize>) -> Result<Vec<SessionSummary>, String> {
    let dest = PathBuf::from(&dest_path);
    let db_path = db_path_for(&dest);
    if !db_path.exists() {
        return Ok(Vec::new());
    }
    let db = Database::open(&db_path).map_err(|e| e.to_string())?;
    db.list_recent_sessions(limit.unwrap_or(20))
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn list_backed_up_assets(
    dest_path: String,
    limit: Option<usize>,
    search: Option<String>,
    asset_type: Option<String>,
) -> Result<Vec<BackedUpAsset>, String> {
    let dest = PathBuf::from(&dest_path);
    let db_path = db_path_for(&dest);
    if !db_path.exists() {
        return Ok(Vec::new());
    }
    let db = Database::open(&db_path).map_err(|e| e.to_string())?;
    let root = db
        .ensure_backup_root("default", &dest, "YYYY/MM - Month/DD")
        .map_err(|e| e.to_string())?;
    let mut assets = db.list_completed_assets(root.root_id).map_err(|e| e.to_string())?;
    let q = search.unwrap_or_default().trim().to_ascii_lowercase();
    let kind_filter = asset_type
        .unwrap_or_else(|| "ALL".to_string())
        .trim()
        .to_ascii_uppercase();

    assets.retain(|a| {
        if kind_filter != "ALL" && !kind_filter.is_empty() && a.asset_type.as_str() != kind_filter {
            return false;
        }
        if !q.is_empty() {
            let hay = format!(
                "{} {} {}",
                a.remote_path.to_ascii_lowercase(),
                a.relative_local_path.to_ascii_lowercase(),
                a.blake3_hash.to_ascii_lowercase()
            );
            if !hay.contains(&q) {
                return false;
            }
        }
        true
    });
    assets.reverse();
    assets.truncate(limit.unwrap_or(400));
    Ok(assets)
}

#[tauri::command]
fn reveal_in_explorer(dest_path: String, relative_local_path: String) -> Result<(), String> {
    let base = std::fs::canonicalize(&dest_path).map_err(|e| e.to_string())?;
    let candidate = base.join(&relative_local_path);
    let resolved = std::fs::canonicalize(&candidate).map_err(|e| {
        format!("File not found on disk ({}): {e}", candidate.display())
    })?;
    if !resolved.starts_with(&base) {
        return Err("Refusing to reveal path outside backup root.".to_string());
    }
    #[cfg(windows)]
    {
        std::process::Command::new("explorer")
            .arg(format!("/select,{}", resolved.display()))
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let parent = resolved.parent().unwrap_or(&base);
        std::process::Command::new("xdg-open")
            .arg(parent)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}


#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportReport {
    pub exported_files: usize,
    pub failed_files: usize,
    pub exported_bytes: u64,
    pub export_path: String,
    pub manifest_path: String,
    pub failures: Vec<String>,
}

fn unique_export_path(path: &Path) -> PathBuf {
    if !path.exists() { return path.to_path_buf(); }
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("file");
    let ext = path.extension().and_then(|s| s.to_str());
    for n in 1..10000 {
        let name = match ext { Some(e) => format!("{stem} ({n}).{e}"), None => format!("{stem} ({n})") };
        let candidate = parent.join(name);
        if !candidate.exists() { return candidate; }
    }
    parent.join(format!("{stem} (copy)"))
}

/// Restore/export selected backed-up files to a folder the user chooses.
/// Copies are atomic (.part then rename), never overwrite an existing file,
/// and a manifest + plain-English phone-import instructions are written
/// alongside. Directly writing into an iPhone photo library is not offered:
/// iOS does not import files dropped into DCIM via AFC, so pretending to
/// "restore to iPhone" would silently fail. The export folder is the
/// restore package for Photos/Finder (iPhone) or DCIM/File Transfer (Android).
#[tauri::command]
fn export_assets(dest_path: String, relative_paths: Vec<String>, export_path: String, preserve_structure: bool) -> Result<ExportReport, String> {
    if relative_paths.is_empty() { return Err("Select at least one photo or video to export.".into()); }
    let base = std::fs::canonicalize(&dest_path).map_err(|e| format!("Backup folder not found: {e}"))?;
    let stamp = chrono::Local::now().format("%Y-%m-%d %H%M%S").to_string();
    let package = PathBuf::from(&export_path).join(format!("DirectSync Restore {stamp}"));
    std::fs::create_dir_all(&package).map_err(|e| e.to_string())?;
    let mut exported = 0usize; let mut bytes = 0u64; let mut failures = Vec::new(); let mut entries = Vec::new();
    for rel in &relative_paths {
        let result = (|| -> Result<(u64, PathBuf), String> {
            let source = std::fs::canonicalize(base.join(rel)).map_err(|e| format!("{rel}: {e}"))?;
            if !source.starts_with(&base) || !source.is_file() { return Err(format!("{rel}: outside backup folder")); }
            let wanted = if preserve_structure { package.join(rel) } else { package.join(source.file_name().ok_or("missing file name")?) };
            if let Some(parent) = wanted.parent() { std::fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
            let target = unique_export_path(&wanted);
            let part = target.with_extension(format!("{}.part", target.extension().and_then(|s| s.to_str()).unwrap_or("file")));
            let copied = std::fs::copy(&source, &part).map_err(|e| e.to_string())?;
            if copied != std::fs::metadata(&source).map_err(|e| e.to_string())?.len() {
                let _ = std::fs::remove_file(&part);
                return Err(format!("{rel}: copy size mismatch"));
            }
            std::fs::rename(&part, &target).map_err(|e| e.to_string())?;
            Ok((copied, target))
        })();
        match result {
            Ok((copied, target)) => { exported += 1; bytes += copied; entries.push(serde_json::json!({"source": rel, "exported": target.strip_prefix(&package).unwrap_or(&target).to_string_lossy(), "bytes": copied})); }
            Err(e) => failures.push(e),
        }
    }
    let manifest = package.join("directsync-restore-manifest.json");
    let manifest_body = serde_json::json!({"app":"DirectSync","version":"1.0.0","createdAt":chrono::Local::now().to_rfc3339(),"backupFolder":dest_path,"exportedFiles":exported,"exportedBytes":bytes,"files":entries,"failures":failures});
    std::fs::write(&manifest, serde_json::to_string_pretty(&manifest_body).unwrap_or_default()).map_err(|e| e.to_string())?;
    std::fs::write(package.join("HOW TO RESTORE.txt"), "DirectSync restore package\n\nYour original backup was not changed and nothing was overwritten.\n\niPhone: open this folder on your PC, then import the photos/videos with the Windows Photos app or Finder/Apple Devices. iOS does not add files to Photos when they are merely copied into DCIM, so use Import.\n\nAndroid: connect the phone in File Transfer mode and copy these files into DCIM or Pictures, or import them with your gallery app.\n\nKeep directsync-restore-manifest.json with the export; it lists every copied file and its size.\n").map_err(|e| e.to_string())?;
    Ok(ExportReport { exported_files: exported, failed_files: failures.len(), exported_bytes: bytes, export_path: package.to_string_lossy().to_string(), manifest_path: manifest.to_string_lossy().to_string(), failures })
}

#[tauri::command]
fn requeue_broken_assets(dest_path: String, relative_paths: Vec<String>) -> Result<usize, String> {
    let dest = PathBuf::from(&dest_path);
    let db = Database::open(&db_path_for(&dest)).map_err(|e| e.to_string())?;
    let root = db
        .ensure_backup_root("default", &dest, "YYYY/MM - Month/DD")
        .map_err(|e| e.to_string())?;
    db.invalidate_assets_by_relative_paths(root.root_id, &relative_paths)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn save_diagnostic_log(dest_path: String, contents: String) -> Result<String, String> {
    let dest = PathBuf::from(&dest_path);
    std::fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
    let log_path = dest.join("directsync-diagnostics.log");
    std::fs::write(&log_path, contents.as_bytes()).map_err(|e| e.to_string())?;
    Ok(log_path.to_string_lossy().to_string())
}

const WIFI_FIREWALL_RULE_NAME: &str = "DirectSync Wi-Fi Sync";

fn inspect_firewall_rule(port: u16) -> FirewallStatus {
    #[cfg(windows)]
    {
        let out = std::process::Command::new("netsh")
            .args([
                "advfirewall",
                "firewall",
                "show",
                "rule",
                &format!("name={WIFI_FIREWALL_RULE_NAME}"),
            ])
            .output();
        match out {
            Ok(res) if res.status.success() => {
                let text = String::from_utf8_lossy(&res.stdout).to_string();
                let port_str = port.to_string();
                let has_port = text.contains(&port_str);
                let enabled = text.lines().any(|l| l.contains("Enabled:") && l.contains("Yes"));
                if enabled && has_port {
                    return FirewallStatus {
                        allowed: true,
                        rule_name: WIFI_FIREWALL_RULE_NAME.to_string(),
                        port,
                        message: format!("Inbound TCP port {port} allowed via '{WIFI_FIREWALL_RULE_NAME}'."),
                    };
                }
            }
            _ => {}
        }
        FirewallStatus {
            allowed: false,
            rule_name: WIFI_FIREWALL_RULE_NAME.to_string(),
            port,
            message: format!("No active Windows Firewall rule found for TCP port {port}."),
        }
    }

    #[cfg(not(windows))]
    {
        FirewallStatus {
            allowed: true,
            rule_name: WIFI_FIREWALL_RULE_NAME.to_string(),
            port,
            message: "Firewall rule check only applies on Windows.".to_string(),
        }
    }
}

#[tauri::command]
async fn check_wifi_firewall_rule(port: Option<u16>) -> FirewallStatus {
    let target_port = port.unwrap_or(58420);
    tokio::task::spawn_blocking(move || inspect_firewall_rule(target_port))
        .await
        .unwrap_or_else(|_| FirewallStatus {
            allowed: false,
            rule_name: WIFI_FIREWALL_RULE_NAME.to_string(),
            port: target_port,
            message: "Firewall check interrupted.".to_string(),
        })
}

#[tauri::command]
async fn allow_wifi_firewall_port(port: Option<u16>) -> Result<FirewallStatus, String> {
    let target_port = port.unwrap_or(58420);
    #[cfg(windows)]
    {
        let add_args = format!(
            "advfirewall firewall add rule name=\"{WIFI_FIREWALL_RULE_NAME}\" dir=in action=allow protocol=TCP localport={target_port} profile=private,domain"
        );
        let _ = tokio::process::Command::new("netsh")
            .args([
                "advfirewall",
                "firewall",
                "delete",
                "rule",
                &format!("name={WIFI_FIREWALL_RULE_NAME}"),
            ])
            .output()
            .await;

        let direct = tokio::process::Command::new("netsh")
            .args([
                "advfirewall",
                "firewall",
                "add",
                "rule",
                &format!("name={WIFI_FIREWALL_RULE_NAME}"),
                "dir=in",
                "action=allow",
                "protocol=TCP",
                &format!("localport={target_port}"),
                "profile=private,domain",
            ])
            .output()
            .await;

        let needs_elevation = match &direct {
            Ok(out) => !out.status.success(),
            Err(_) => true,
        };

        if needs_elevation {
            let cmd_args = format!(
                "/c netsh advfirewall firewall delete rule name=\"{WIFI_FIREWALL_RULE_NAME}\" >nul 2>&1 & netsh {add_args}"
            );
            let ps_cmd = format!(
                "Start-Process -FilePath 'cmd.exe' -ArgumentList '{cmd_args}' -Verb RunAs -Wait"
            );
            let _ = tokio::process::Command::new("powershell")
                .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps_cmd])
                .output()
                .await;
        }
    }
    Ok(inspect_firewall_rule(target_port))
}

#[tauri::command]
fn set_autostart(enabled: bool) -> Result<bool, String> {
    #[cfg(windows)]
    {
        const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
        if enabled {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let val = format!("\"{}\" --minimized", exe.display());
            let out = std::process::Command::new("reg")
                .args(["add", RUN_KEY, "/v", "DirectSync", "/t", "REG_SZ", "/d", &val, "/f"])
                .output()
                .map_err(|e| e.to_string())?;
            if !out.status.success() {
                return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
            }
        } else {
            let _ = std::process::Command::new("reg")
                .args(["delete", RUN_KEY, "/v", "DirectSync", "/f"])
                .output();
        }
        Ok(enabled)
    }
    #[cfg(not(windows))]
    {
        let _ = enabled;
        Ok(false)
    }
}

#[tauri::command]
fn get_destination_free_space(dest_path: String) -> Result<DiskSpaceStatus, String> {
    let mut probe = PathBuf::from(&dest_path);
    while !probe.exists() {
        if !probe.pop() {
            break;
        }
    }
    if !probe.exists() {
        return Err(format!("Destination drive/root does not exist: {dest_path}"));
    }

    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "kernel32")]
        extern "system" {
            fn GetDiskFreeSpaceExW(
                lp_directory_name: *const u16,
                lp_free_bytes_available_to_caller: *mut u64,
                lp_total_number_of_bytes: *mut u64,
                lp_total_number_of_free_bytes: *mut u64,
            ) -> i32;
        }
        let wide: Vec<u16> = probe
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let mut avail: u64 = 0;
        let mut total: u64 = 0;
        let mut free: u64 = 0;
        let ok = unsafe {
            GetDiskFreeSpaceExW(
                wide.as_ptr(),
                &mut avail as *mut u64,
                &mut total as *mut u64,
                &mut free as *mut u64,
            )
        };
        if ok == 0 {
            return Err("Could not query destination free disk space.".to_string());
        }
        Ok(DiskSpaceStatus {
            available_bytes: avail,
            total_bytes: total,
            target_path: probe.to_string_lossy().to_string(),
        })
    }

    #[cfg(not(windows))]
    {
        Ok(DiskSpaceStatus {
            available_bytes: u64::MAX,
            total_bytes: u64::MAX,
            target_path: probe.to_string_lossy().to_string(),
        })
    }
}

#[tauri::command]
fn open_backup_folder(dest_path: String) -> Result<(), String> {
    let dest = PathBuf::from(&dest_path);
    std::fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
    #[cfg(windows)]
    {
        std::process::Command::new("explorer")
            .arg(&dest)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&dest)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(&dest)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

async fn bind_wifi_on_port(
    app: &AppHandle,
    db: Arc<Database>,
    root: directsync_core::models::BackupRoot,
    folder_pattern: FolderPattern,
    transcode_mode: TranscodeMode,
    port: u16,
) -> Result<WifiSyncHandle, String> {
    let app_upload = app.clone();
    let app_prog = app.clone();
    start_wifi_server_with_progress(
        db,
        root,
        WifiServerConfig {
            bind_addr: SocketAddr::from(([0, 0, 0, 0], port)),
            advertise_mdns: true,
            folder_pattern,
            transcode_mode,
            ..Default::default()
        },
        move |ev| {
            let _ = app_upload.emit("wifi-upload", &ev);
        },
        move |prog| {
            let _ = app_prog.emit("wifi-upload-progress", &prog);
        },
    )
    .await
    .map_err(|e| e.to_string())
}

async fn launch_wifi_server(
    app: &AppHandle,
    state: &AppState,
    request: WifiStartRequest,
) -> Result<WifiServerStatus, String> {
    let mut guard = state.wifi_handle.lock().await;
    if let Some(existing) = guard.take() {
        existing.stop().await;
    }

    let dest = PathBuf::from(&request.dest_path);
    std::fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
    let db = Arc::new(Database::open(&db_path_for(&dest)).map_err(|e| e.to_string())?);
    let pattern = FolderPattern::from_str_lossy(&request.folder_pattern);
    let transcode_mode = parse_transcode_mode(&request.transcode_mode);
    let root = db
        .ensure_backup_root("default", &dest, pattern.as_str())
        .map_err(|e| e.to_string())?;

    let port = request.port.unwrap_or(58420);
    let handle = match bind_wifi_on_port(
        app,
        Arc::clone(&db),
        root.clone(),
        pattern,
        transcode_mode,
        port,
    )
    .await
    {
        Ok(h) => h,
        Err(_err) if port != 0 => {
            bind_wifi_on_port(app, db, root, pattern, transcode_mode, 0).await?
        }
        Err(err) => return Err(err),
    };

    let status = handle.status();
    *guard = Some(handle);
    Ok(status)
}

#[tauri::command]
async fn start_wifi_receiver(
    app: AppHandle,
    state: State<'_, AppState>,
    request: WifiStartRequest,
) -> Result<WifiServerStatus, String> {
    launch_wifi_server(&app, &state, request).await
}

#[tauri::command]
async fn rotate_wifi_token(
    app: AppHandle,
    state: State<'_, AppState>,
    mut request: WifiStartRequest,
) -> Result<WifiServerStatus, String> {
    {
        let guard = state.wifi_handle.lock().await;
        if let Some(existing) = guard.as_ref() {
            request.port = Some(existing.status().port);
        }
    }
    launch_wifi_server(&app, &state, request).await
}

#[tauri::command]
async fn stop_wifi_receiver(state: State<'_, AppState>) -> Result<WifiServerStatus, String> {
    let mut guard = state.wifi_handle.lock().await;
    if let Some(existing) = guard.take() {
        existing.stop().await;
    }
    Ok(WifiServerStatus {
        running: false,
        lan_ip: "0.0.0.0".to_string(),
        port: 0,
        url: String::new(),
        token: String::new(),
        mdns_service: None,
        files_received: 0,
        bytes_received: 0,
    })
}

#[tauri::command]
async fn get_wifi_receiver_status(state: State<'_, AppState>) -> Result<WifiServerStatus, String> {
    let guard = state.wifi_handle.lock().await;
    if let Some(handle) = guard.as_ref() {
        Ok(handle.status())
    } else {
        Ok(WifiServerStatus {
            running: false,
            lan_ip: "0.0.0.0".to_string(),
            port: 0,
            url: String::new(),
            token: String::new(),
            mdns_service: None,
            files_received: 0,
            bytes_received: 0,
        })
    }
}

#[tauri::command]
fn set_tray_behavior(state: State<'_, AppState>, minimize_to_tray: bool) -> bool {
    state
        .minimize_to_tray
        .store(minimize_to_tray, Ordering::Relaxed);
    minimize_to_tray
}

fn send_desktop_notification(app: &AppHandle, title: &str, body: &str) {
    let _ = app.emit(
        "desktop-toast",
        serde_json::json!({ "title": title, "body": body }),
    );
    let settings = read_persisted_settings();
    if !settings.windows_toasts_enabled {
        return;
    }
    #[cfg(windows)]
    {
        let title_owned = title.replace('\'', "''");
        let body_owned = body.replace('\'', "''");
        tauri::async_runtime::spawn_blocking(move || {
            let ps = format!(
                "[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null; \
                 [Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime] | Out-Null; \
                 $xml = [Windows.Data.Xml.Dom.XmlDocument]::new(); \
                 $xml.LoadXml('<toast><visual><binding template=\"ToastText02\"><text id=\"1\">' + [System.Security.SecurityElement]::Escape('{title_owned}') + '</text><text id=\"2\">' + [System.Security.SecurityElement]::Escape('{body_owned}') + '</text></binding></visual></toast>'); \
                 $toast = [Windows.UI.Notifications.ToastNotification]::new($xml); \
                 [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('{{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}}\\WindowsPowerShell\\v1.0\\powershell.exe').Show($toast)"
            );
            let _ = std::process::Command::new("powershell")
                .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps])
                .output();
        });
    }
}

fn spawn_scheduled_audit_watcher(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(1800)).await;
            let settings = read_persisted_settings();
            if !settings.weekly_verify_enabled {
                continue;
            }
            let due = match settings
                .last_verify_at
                .as_deref()
                .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
            {
                Some(dt) => chrono::Utc::now().signed_duration_since(dt).num_days() >= 7,
                None => true,
            };
            if !due {
                continue;
            }
            let dest = PathBuf::from(&settings.dest_path);
            if !db_path_for(&dest).exists() {
                continue;
            }
            let app_copy = app.clone();
            let _ = tokio::task::spawn_blocking(move || {
                if let Ok(db) = Database::open(&db_path_for(&dest)) {
                    if let Ok(root) = db.ensure_backup_root("default", &dest, "YYYY/MM - Month/DD") {
                        let engine = SyncEngine::new(&db);
                        if let Ok(rep) = engine.verify_backup(&root) {
                            let mut cur = read_persisted_settings();
                            cur.last_verify_at = Some(chrono::Utc::now().to_rfc3339());
                            let _ = write_persisted_settings(&cur);
                            send_desktop_notification(
                                &app_copy,
                                "Weekly Integrity Audit",
                                &format!(
                                    "{}/{} files valid ({} missing, {} corrupted).",
                                    rep.valid_files,
                                    rep.total_checked,
                                    rep.missing_files.len(),
                                    rep.corrupted_files.len()
                                ),
                            );
                        }
                    }
                }
            })
            .await;
        }
    });
}

fn spawn_usb_hotplug_watcher(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut last_key: Option<(bool, usize, usize, usize, String, usize, usize, usize, bool)> = None;
        loop {
            let diag = collect_diagnostics().await;
            let key = (
                diag.usb.usbmuxd_reachable,
                diag.usb.usbmuxd_usb_devices,
                diag.usb.embedded_usb_devices,
                diag.usb.pair_record_count,
                diag.usb.active_backend.clone(),
                diag.android.mtp_device_count,
                diag.android.ready_device_count,
                diag.android.adb_device_count,
                diag.android.needs_file_transfer_mode,
            );
            if last_key.as_ref() != Some(&key) {
                let any_ready = diag.usb.usbmuxd_usb_devices > 0
                    || diag.usb.embedded_usb_devices > 0
                    || diag.android.ready_device_count > 0
                    || diag.android.adb_device_count > 0;
                if !any_ready {
                    let st = app.state::<AppState>();
                    clear_connected_device(&app, &st).await;
                }
                if last_key.is_some() {
                    let _ = app.emit("usb-device-changed", &diag);
                }
                last_key = Some(key);
            }
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        }
    });
}

fn show_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}

fn graceful_shutdown(app: &AppHandle) {
    let app_handle = app.clone();
    let state = app.state::<AppState>();
    state.sync_control.request_cancel();
    tauri::async_runtime::spawn(async move {
        let st = app_handle.state::<AppState>();
        let mut guard = st.wifi_handle.lock().await;
        if let Some(existing) = guard.take() {
            existing.stop().await;
        }
        drop(guard);
        app_handle.exit(0);
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main_window(app);
        }))
        .manage(AppState::default())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let show_item = MenuItem::with_id(app, "show", "Show DirectSync", true, None::<&str>)?;
            let scan_item =
                MenuItem::with_id(app, "scan", "Scan Connected Phone", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit DirectSync", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_item, &scan_item, &quit_item])?;

            let mut tray_builder = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("DirectSync — Phone to PC Backup")
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => show_main_window(app),
                    "scan" => {
                        show_main_window(app);
                        let _ = app.emit("tray-scan-requested", ());
                    }
                    "quit" => graceful_shutdown(app),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main_window(tray.app_handle());
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }
            let _tray = tray_builder.build(app)?;

            if std::env::args().any(|a| a == "--minimized") {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.hide();
                }
            }

            spawn_usb_hotplug_watcher(app.handle().clone());
            spawn_scheduled_audit_watcher(app.handle().clone());

            let initial = read_persisted_settings();
            let prune_dest = PathBuf::from(&initial.dest_path);
            tauri::async_runtime::spawn_blocking(move || {
                let _ = cleanup_staging_parts(&prune_dest, Some(14));
            });
            if initial.auto_start_wifi {
                let app_handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    let st = app_handle.state::<AppState>();
                    let _ = launch_wifi_server(
                        &app_handle,
                        &st,
                        WifiStartRequest {
                            dest_path: initial.dest_path,
                            folder_pattern: initial.folder_pattern,
                            transcode_mode: initial.transcode_mode,
                            port: Some(58420),
                        },
                    )
                    .await;
                });
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let state = window.app_handle().state::<AppState>();
                api.prevent_close();
                if state.minimize_to_tray.load(Ordering::Relaxed) {
                    let _ = window.hide();
                } else {
                    graceful_shutdown(window.app_handle());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            diagnose_environment,
            get_connected_device_info,
            pair_usb_device,
            setup_usb_driver,
            install_ffmpeg_sidecar,
            load_settings,
            save_settings,
            list_device_subfolders,
            get_destination_free_space,
            open_backup_folder,
            scan_library,
            start_sync,
            pause_sync,
            cancel_sync,
            verify_backup,
            verify_backup_detailed,
            get_storage_analytics,
            get_asset_thumbnail,
            cleanup_staging,
            requeue_broken_assets,
            save_diagnostic_log,
            get_sync_history,
            list_backed_up_assets,
            reveal_in_explorer,
            export_assets,
            start_wifi_receiver,
            rotate_wifi_token,
            stop_wifi_receiver,
            get_wifi_receiver_status,
            check_wifi_firewall_rule,
            allow_wifi_firewall_port,
            set_tray_behavior,
            set_autostart,
        ])
        .run(tauri::generate_context!())
        .expect("error while running DirectSync desktop application");
}

#[cfg(test)]
mod tests {
    use super::*;
    use directsync_core::models::{DevicePlatform, TransportMode};

    #[test]
    fn resolves_device_subfolder_automatically_without_double_nesting() {
        let settings = AppSettings::default();
        let dev = RemoteDeviceInfo {
            udid: "udid-1".into(),
            display_name: "Ashish's iPhone: Pro (Embedded rusbmux)".into(),
            transport_mode: TransportMode::Usb,
            platform: DevicePlatform::Ios,
            product_type: None,
            product_version: None,
        };
        let base = PathBuf::from(r"D:\DirectSyncBackup");
        let resolved = resolve_effective_dest_path(&base, &dev, true, &settings);
        assert_eq!(resolved, PathBuf::from(r"D:\DirectSyncBackup\Ashish's iPhone_ Pro"));

        // Passing the already-resolved subfolder must not double-nest it.
        let already = resolve_effective_dest_path(&resolved, &dev, true, &settings);
        assert_eq!(already, PathBuf::from(r"D:\DirectSyncBackup\Ashish's iPhone_ Pro"));

        // When disabled, returns base root directly.
        let disabled = resolve_effective_dest_path(&base, &dev, false, &settings);
        assert_eq!(disabled, base);
    }
}
