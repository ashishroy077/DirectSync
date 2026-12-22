import type {
  AppSettings,
  BackedUpAsset,
  DiskSpaceStatus,
  EnvironmentDiagnostics,
  ExportReport,
  FirewallStatus,
  FolderPattern,
  PreferredPlatform,
  RemoteDeviceInfo,
  ScanProgressEvent,
  ScanReport,
  SessionSummary,
  StagingCleanupReport,
  StorageAnalyticsSummary,
  SyncProgressEvent,
  SyncReport,
  SyncRequest,
  TranscodeMode,
  UsbSetupResult,
  VerifyDetailedReport,
  VerifyReport,
  WifiServerStatus,
} from "./types";

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && Boolean(window.__TAURI_INTERNALS__);
}

export async function pickDestinationFolder(currentPath: string): Promise<string | null> {
  if (!isTauriRuntime()) {
    return currentPath;
  }
  const { open } = await import("@tauri-apps/plugin-dialog");
  const selected = await open({
    directory: true,
    multiple: false,
    defaultPath: currentPath || undefined,
    title: "Choose DirectSync Backup Destination",
  });
  return typeof selected === "string" ? selected : null;
}

export async function diagnoseEnvironment(): Promise<EnvironmentDiagnostics> {
  if (!isTauriRuntime()) {
    return {
      usb: {
        usbmuxd_reachable: false,
        usbmuxd_endpoint: "127.0.0.1:27015",
        usbmuxd_usb_devices: 0,
        embedded_rusbmux_enabled: true,
        embedded_usb_devices: 0,
        active_backend: "embedded_rusbmux_idle",
        lockdown_dir_exists: true,
        lockdown_dir: "C:\\ProgramData\\Apple\\Lockdown",
        pair_record_count: 0,
        usb_feature_compiled: true,
        needs_setup: true,
        guidance:
          "Browser preview mode — open via Tauri desktop app for live usbmuxd / embedded rusbmux inspection.",
      },
      android: {
        mtp_supported: true,
        mtp_device_count: 0,
        ready_device_count: 0,
        adb_device_count: 0,
        needs_file_transfer_mode: false,
        devices: [],
        guidance:
          "Browser preview mode — open via Tauri desktop app for live Windows WPD/MTP Android detection.",
      },
      ffmpeg_available: false,
      ffmpeg_path: null,
      running_in_tauri: false,
    };
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<EnvironmentDiagnostics>("diagnose_environment");
}

export async function pairUsbDevice(): Promise<RemoteDeviceInfo> {
  if (!isTauriRuntime()) {
    return {
      udid: "00008130-MOCKIPHONE15",
      display_name: "Ashish's Mock iPhone",
      transport_mode: "MOCK",
    };
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<RemoteDeviceInfo>("pair_usb_device");
}

export async function setupUsbDriver(): Promise<UsbSetupResult> {
  if (!isTauriRuntime()) {
    return {
      ok: true,
      method: "preview",
      message: "Browser preview: USB setup runs automatically in the Tauri desktop app.",
      diagnostics: await diagnoseEnvironment(),
    };
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<UsbSetupResult>("setup_usb_driver");
}

export async function installFfmpegSidecar(): Promise<UsbSetupResult> {
  if (!isTauriRuntime()) {
    return {
      ok: true,
      method: "preview",
      message: "Browser preview: ffmpeg sidecar setup runs in the Tauri desktop app via winget.",
      diagnostics: await diagnoseEnvironment(),
    };
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<UsbSetupResult>("install_ffmpeg_sidecar");
}

export async function loadSettings(): Promise<AppSettings> {
  if (!isTauriRuntime()) {
    return {
      destPath: "D:\\DirectSyncBackup",
      folderPattern: "YYYY/MM - Month/DD",
      transcodeMode: "KEEP_ORIGINAL",
      excludeScreenshots: false,
      extractMotionPhotos: false,
      androidRoots: ["/DCIM", "/Pictures", "/Movies"],
      afterDate: "",
      minimizeToTray: true,
      launchAtLogin: false,
      autoSyncOnUsb: false,
      autoStartWifi: false,
      useDeviceSubfolder: true,
      theme: "light",
      mirrorDestPath: "",
      weeklyVerifyEnabled: false,
      windowsToastsEnabled: true,
      lastVerifyAt: null,
      deviceProfiles: {},
    };
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<AppSettings>("load_settings");
}

export async function saveSettings(settings: AppSettings): Promise<AppSettings> {
  if (!isTauriRuntime()) {
    return settings;
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<AppSettings>("save_settings", { settings });
}

export async function scanLibrary(
  destPath: string,
  filters?: {
    excludeScreenshots?: boolean;
    afterDate?: string;
    forceFull?: boolean;
    androidRoots?: string[];
    extractMotionPhotos?: boolean;
    preferredPlatform?: PreferredPlatform;
    useDeviceSubfolder?: boolean;
  },
  onProgress?: (ev: ScanProgressEvent) => void
): Promise<ScanReport> {
  if (!isTauriRuntime()) {
    onProgress?.({ discovered_files: 6, current_dir: "/DCIM/100APPLE" });
    return {
      device_udid: "00008130-MOCKIPHONE15",
      total_remote_files: 6,
      pending_files: 6,
      skipped_files: 0,
      pending_bytes: 3146452,
      suspected_offloaded_stubs: 0,
      pending_entries: [
        {
          remote_path: "/DCIM/100APPLE/IMG_4210.HEIC",
          file_size: 2450000,
          remote_mtime: 1744986600,
          captured_at: "2025-04-18T14:30:00+05:30",
          content_identifier: "CID-LIVE-4210",
          asset_type: "PHOTO",
        },
        {
          remote_path: "/DCIM/100APPLE/IMG_4210.MOV",
          file_size: 4100000,
          remote_mtime: 1744986600,
          captured_at: "2025-04-18T14:30:00+05:30",
          content_identifier: "CID-LIVE-4210",
          asset_type: "LIVE_PHOTO_VIDEO",
        },
        {
          remote_path: "/DCIM/100APPLE/IMG_4211.HEIC",
          file_size: 3200000,
          remote_mtime: 1744986665,
          captured_at: "2025-04-18T14:31:05+05:30",
          content_identifier: null,
          asset_type: "PHOTO",
        },
        {
          remote_path: "/DCIM/100APPLE/IMG_E4211.HEIC",
          file_size: 2950000,
          remote_mtime: 1745600000,
          captured_at: "2025-04-18T14:31:05+05:30",
          content_identifier: null,
          asset_type: "EDIT_RENDER",
        },
        {
          remote_path: "/DCIM/100APPLE/IMG_4211.AAE",
          file_size: 1420,
          remote_mtime: 1745600000,
          captured_at: "2025-04-18T14:31:05+05:30",
          content_identifier: null,
          asset_type: "EDIT_SIDECAR",
        },
        {
          remote_path: "/DCIM/101APPLE/IMG_5001.MOV",
          file_size: 48200000,
          remote_mtime: 1762197342,
          captured_at: "2025-11-03T19:15:42+05:30",
          content_identifier: null,
          asset_type: "VIDEO",
        },
      ],
    };
  }
  const { invoke } = await import("@tauri-apps/api/core");
  const { listen } = await import("@tauri-apps/api/event");
  const unlisten = await listen<ScanProgressEvent>("scan-progress", (ev) => {
    onProgress?.(ev.payload);
  });
  try {
    return await invoke<ScanReport>("scan_library", {
      destPath,
      excludeScreenshots: filters?.excludeScreenshots ?? false,
      afterDate: filters?.afterDate ? filters.afterDate : null,
      forceFull: filters?.forceFull ?? false,
      androidRoots: filters?.androidRoots ?? ["/DCIM", "/Pictures", "/Movies"],
      extractMotionPhotos: filters?.extractMotionPhotos ?? false,
      preferredPlatform: filters?.preferredPlatform ?? "auto",
      useDeviceSubfolder: filters?.useDeviceSubfolder ?? true,
    });
  } finally {
    unlisten();
  }
}

export async function pauseSync(): Promise<boolean> {
  if (!isTauriRuntime()) {
    return true;
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<boolean>("pause_sync");
}

export async function cancelSync(): Promise<boolean> {
  if (!isTauriRuntime()) {
    return true;
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<boolean>("cancel_sync");
}

export async function startSync(
  req: SyncRequest,
  onProgress: (ev: SyncProgressEvent) => void
): Promise<SyncReport> {
  if (!isTauriRuntime()) {
    const steps = [
      "/DCIM/100APPLE/IMG_4210.HEIC",
      "/DCIM/100APPLE/IMG_4210.MOV",
      "/DCIM/100APPLE/IMG_4211.HEIC",
      "/DCIM/100APPLE/IMG_E4211.HEIC",
      "/DCIM/100APPLE/IMG_4211.AAE",
      "/DCIM/101APPLE/IMG_5001.MOV",
    ];
    const totalBytes = 60901420;
    for (let i = 0; i < steps.length; i++) {
      await new Promise((r) => setTimeout(r, 220));
      onProgress({
        session_id: "demo-session",
        file_index: i + 1,
        total_files: steps.length,
        current_file: steps[i],
        bytes_transferred: Math.round(((i + 1) / steps.length) * totalBytes),
        total_bytes: totalBytes,
        throughput_mbps: 142.8,
        eta_seconds: Math.max(0, steps.length - i - 1),
      });
    }
    return {
      session_id: "demo-session",
      device_udid: "00008130-MOCKIPHONE15",
      status: "COMPLETED",
      files_transferred: 6,
      files_skipped_fast_path: 0,
      files_deduped_by_hash: 0,
      files_failed: 0,
      bytes_transferred: totalBytes,
      bytes_resumed: 0,
    };
  }

  const { invoke } = await import("@tauri-apps/api/core");
  const { listen } = await import("@tauri-apps/api/event");
  const unlisten = await listen<SyncProgressEvent>("sync-progress", (event) => {
    onProgress(event.payload);
  });
  try {
    return await invoke<SyncReport>("start_sync", { request: req });
  } finally {
    unlisten();
  }
}

export async function verifyBackup(destPath: string): Promise<VerifyReport> {
  if (!isTauriRuntime()) {
    return {
      total_checked: 6,
      valid_files: 6,
      missing_files: [],
      corrupted_files: [],
    };
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<VerifyReport>("verify_backup", { destPath });
}

export async function verifyBackupDetailed(destPath: string): Promise<VerifyDetailedReport> {
  if (!isTauriRuntime()) {
    return {
      verify: {
        total_checked: 6,
        valid_files: 6,
        missing_files: [],
        corrupted_files: [],
      },
      safeToClear: {
        verified_files: 6,
        verified_bytes: 60901420,
        earliest_captured_date: "2025-04-18",
        latest_captured_date: "2025-11-03",
        integrity_clean: true,
        by_device: [{ key: "SAMPLE-DEVICE", files: 6, bytes: 60901420 }],
      },
    };
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<VerifyDetailedReport>("verify_backup_detailed", { destPath });
}

export async function getStorageAnalytics(destPath: string): Promise<StorageAnalyticsSummary> {
  if (!isTauriRuntime()) {
    return {
      total_asset_rows: 6,
      unique_stored_files: 6,
      total_stored_bytes: 60901420,
      deduped_files: 0,
      deduped_bytes_saved: 0,
      by_device: [{ key: "SAMPLE-DEVICE", files: 6, bytes: 60901420 }],
      by_year: [{ key: "2025", files: 6, bytes: 60901420 }],
      by_type: [{ key: "PHOTO", files: 4, bytes: 12000000 }],
    };
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<StorageAnalyticsSummary>("get_storage_analytics", { destPath });
}

export async function getAssetThumbnail(
  destPath: string,
  relativeLocalPath: string,
  sizePx = 192
): Promise<string | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<string | null>("get_asset_thumbnail", {
    destPath,
    relativeLocalPath,
    sizePx,
  });
}

export async function getSyncHistory(destPath: string): Promise<SessionSummary[]> {
  if (!isTauriRuntime()) {
    return [
      {
        session_id: "demo-session-01",
        device_udid: "00008130-MOCKIPHONE15",
        transport_mode: "MOCK",
        status: "COMPLETED",
        started_at: new Date().toISOString(),
        completed_at: new Date().toISOString(),
        files_transferred: 6,
        files_skipped: 0,
        files_failed: 0,
        bytes_transferred: 60901420,
      },
    ];
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<SessionSummary[]>("get_sync_history", { destPath, limit: 20 });
}

export async function startWifiReceiver(params: {
  destPath: string;
  folderPattern: FolderPattern;
  transcodeMode: TranscodeMode;
  port?: number;
}): Promise<WifiServerStatus> {
  if (!isTauriRuntime()) {
    return {
      running: true,
      lan_ip: "192.168.1.42",
      port: params.port ?? 58420,
      url: `http://192.168.1.42:${params.port ?? 58420}`,
      token: "previewtoken1234",
      mdns_service: "DirectSync._directsync._tcp.local.",
      files_received: 0,
      bytes_received: 0,
    };
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<WifiServerStatus>("start_wifi_receiver", { request: params });
}

export async function rotateWifiToken(params: {
  destPath: string;
  folderPattern: FolderPattern;
  transcodeMode: TranscodeMode;
  port?: number;
}): Promise<WifiServerStatus> {
  if (!isTauriRuntime()) {
    return {
      running: true,
      lan_ip: "192.168.1.42",
      port: params.port ?? 58420,
      url: `http://192.168.1.42:${params.port ?? 58420}`,
      token: Math.random().toString(36).slice(2, 14),
      mdns_service: "DirectSync._directsync._tcp.local.",
      files_received: 0,
      bytes_received: 0,
    };
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<WifiServerStatus>("rotate_wifi_token", { request: params });
}

export async function stopWifiReceiver(): Promise<WifiServerStatus> {
  if (!isTauriRuntime()) {
    return {
      running: false,
      lan_ip: "0.0.0.0",
      port: 0,
      url: "",
      token: "",
      mdns_service: null,
      files_received: 0,
      bytes_received: 0,
    };
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<WifiServerStatus>("stop_wifi_receiver");
}

export async function getWifiReceiverStatus(): Promise<WifiServerStatus> {
  if (!isTauriRuntime()) {
    return {
      running: false,
      lan_ip: "0.0.0.0",
      port: 0,
      url: "",
      token: "",
      mdns_service: null,
      files_received: 0,
      bytes_received: 0,
    };
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<WifiServerStatus>("get_wifi_receiver_status");
}

export async function setTrayBehavior(minimizeToTray: boolean): Promise<boolean> {
  if (!isTauriRuntime()) {
    return minimizeToTray;
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<boolean>("set_tray_behavior", { minimizeToTray });
}

export async function listDeviceSubfolders(destPath: string): Promise<string[]> {
  if (!isTauriRuntime()) {
    return [];
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<string[]>("list_device_subfolders", { destPath });
}

export async function getConnectedDeviceInfo(): Promise<RemoteDeviceInfo | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<RemoteDeviceInfo | null>("get_connected_device_info");
}

export async function getDestinationFreeSpace(destPath: string): Promise<DiskSpaceStatus | null> {
  if (!isTauriRuntime()) {
    return {
      availableBytes: 256 * 1024 * 1024 * 1024,
      totalBytes: 512 * 1024 * 1024 * 1024,
      targetPath: destPath,
    };
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<DiskSpaceStatus>("get_destination_free_space", { destPath });
}

export async function openBackupFolder(destPath: string): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<void>("open_backup_folder", { destPath });
}

export async function setAutostart(enabled: boolean): Promise<boolean> {
  if (!isTauriRuntime()) {
    return enabled;
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<boolean>("set_autostart", { enabled });
}

export async function checkWifiFirewallRule(port = 58420): Promise<FirewallStatus> {
  if (!isTauriRuntime()) {
    return {
      allowed: true,
      ruleName: "DirectSync Wi-Fi Sync",
      port,
      message: "Browser preview: Windows Firewall rule verified in desktop app.",
    };
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<FirewallStatus>("check_wifi_firewall_rule", { port });
}

export async function allowWifiFirewallPort(port = 58420): Promise<FirewallStatus> {
  if (!isTauriRuntime()) {
    return {
      allowed: true,
      ruleName: "DirectSync Wi-Fi Sync",
      port,
      message: "Browser preview: firewall rule simulation enabled.",
    };
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<FirewallStatus>("allow_wifi_firewall_port", { port });
}

export async function requeueBrokenAssets(
  destPath: string,
  relativePaths: string[]
): Promise<number> {
  if (!isTauriRuntime()) {
    return relativePaths.length;
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<number>("requeue_broken_assets", { destPath, relativePaths });
}

export async function cleanupStaging(destPath: string): Promise<StagingCleanupReport> {
  if (!isTauriRuntime()) {
    return { removed_files: 0, freed_bytes: 0 };
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<StagingCleanupReport>("cleanup_staging", { destPath });
}

export async function listBackedUpAssets(params: {
  destPath: string;
  limit?: number;
  search?: string;
  assetType?: string;
}): Promise<BackedUpAsset[]> {
  if (!isTauriRuntime()) {
    return [
      {
        id: 1,
        device_udid: "00008130-SAMPLE",
        root_id: 1,
        session_id: "sample-session",
        remote_path: "/DCIM/100APPLE/IMG_4210.HEIC",
        relative_local_path: "2025/04 - April/18/IMG_4210.HEIC",
        transcoded_relative_path: null,
        blake3_hash: "8f3a9d1244bc710e82a1004ef314d28b92c40e1271aa",
        file_size: 2450000,
        remote_mtime: 1744986600,
        captured_at: "2025-04-18T14:30:00+05:30",
        content_identifier: "CID-LIVE-4210",
        asset_type: "PHOTO",
        status: "COMPLETED",
        error_message: null,
        retry_count: 0,
      },
    ];
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<BackedUpAsset[]>("list_backed_up_assets", {
    destPath: params.destPath,
    limit: params.limit ?? 400,
    search: params.search ?? "",
    assetType: params.assetType ?? "ALL",
  });
}

export async function revealInExplorer(destPath: string, relativeLocalPath: string): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<void>("reveal_in_explorer", { destPath, relativeLocalPath });
}

export async function saveDiagnosticLog(destPath: string, contents: string): Promise<string> {
  if (!isTauriRuntime()) {
    const blob = new Blob([contents], { type: "text/plain;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = "directsync-diagnostics.log";
    a.click();
    URL.revokeObjectURL(url);
    return "directsync-diagnostics.log";
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<string>("save_diagnostic_log", { destPath, contents });
}

export function formatBytes(bytes: number): string {
  if (bytes === 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  const idx = Math.min(units.length - 1, Math.floor(Math.log(bytes) / Math.log(1024)));
  const val = bytes / Math.pow(1024, idx);
  return `${val.toFixed(idx === 0 ? 0 : 1)} ${units[idx]}`;
}

export async function exportAssets(params: {
  destPath: string;
  relativePaths: string[];
  exportPath: string;
  preserveStructure: boolean;
}): Promise<ExportReport> {
  if (!isTauriRuntime()) {
    return {
      exportedFiles: params.relativePaths.length,
      failedFiles: 0,
      exportedBytes: 2450000 * params.relativePaths.length,
      exportPath: `${params.exportPath}\\DirectSync Restore (preview)`,
      manifestPath: `${params.exportPath}\\DirectSync Restore (preview)\\directsync-restore-manifest.json`,
      failures: [],
    };
  }
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<ExportReport>("export_assets", params);
}
