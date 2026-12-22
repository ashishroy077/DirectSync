export type AssetType =
  | "PHOTO"
  | "RAW_PHOTO"
  | "VIDEO"
  | "LIVE_PHOTO_VIDEO"
  | "EDIT_RENDER"
  | "EDIT_SIDECAR";

export type DevicePlatform = "IOS" | "ANDROID" | "UNKNOWN";

export type PreferredPlatform = "auto" | "ios" | "android" | "android_adb";

export type ThemeMode = "light" | "dark";

export interface DeviceProfile {
  displayName: string;
  customDestPath?: string | null;
  folderPattern?: FolderPattern | null;
  excludeScreenshots?: boolean | null;
  extractMotionPhotos?: boolean | null;
}

export interface BackedUpAsset {
  id: number;
  device_udid: string;
  root_id: number;
  session_id: string | null;
  remote_path: string;
  relative_local_path: string;
  transcoded_relative_path: string | null;
  blake3_hash: string;
  file_size: number;
  remote_mtime: number | null;
  captured_at: string | null;
  content_identifier: string | null;
  asset_type: AssetType;
  status: string;
  error_message: string | null;
  retry_count: number;
}

export type FolderPattern =
  | "YYYY/MM - Month/DD"
  | "YYYY/YYYY-MM-DD"
  | "YYYYMMDD_HHMMSS_OriginalName";

export type TranscodeMode = "KEEP_ORIGINAL" | "CONVERT_OR_REMUX" | "DUAL_KEEP";

export interface RemoteMediaEntry {
  remote_path: string;
  file_size: number;
  remote_mtime: number | null;
  captured_at: string | null;
  content_identifier: string | null;
  asset_type: AssetType;
}

export interface ScanProgressEvent {
  discovered_files: number;
  current_dir: string;
}

export interface ScanReport {
  device_udid: string;
  total_remote_files: number;
  pending_files: number;
  skipped_files: number;
  pending_bytes: number;
  suspected_offloaded_stubs: number;
  pending_entries: RemoteMediaEntry[];
}

export interface SyncReport {
  session_id: string;
  device_udid: string;
  status: "IN_PROGRESS" | "PAUSED" | "COMPLETED" | "ABORTED" | "FAILED";
  files_transferred: number;
  files_skipped_fast_path: number;
  files_deduped_by_hash: number;
  files_failed: number;
  bytes_transferred: number;
  bytes_resumed: number;
}

export interface BucketStorageStat {
  key: string;
  files: number;
  bytes: number;
}

export interface StorageAnalyticsSummary {
  total_asset_rows: number;
  unique_stored_files: number;
  total_stored_bytes: number;
  deduped_files: number;
  deduped_bytes_saved: number;
  by_device: BucketStorageStat[];
  by_year: BucketStorageStat[];
  by_type: BucketStorageStat[];
}

export interface SafeToClearSummary {
  verified_files: number;
  verified_bytes: number;
  earliest_captured_date: string | null;
  latest_captured_date: string | null;
  integrity_clean: boolean;
  by_device: BucketStorageStat[];
}

export interface VerifyDetailedReport {
  verify: VerifyReport;
  safeToClear: SafeToClearSummary;
}

export interface VerifyReport {
  total_checked: number;
  valid_files: number;
  missing_files: string[];
  corrupted_files: string[];
}

export interface SyncProgressEvent {
  session_id: string;
  file_index: number;
  total_files: number;
  current_file: string;
  bytes_transferred: number;
  total_bytes: number;
  throughput_mbps: number;
  eta_seconds: number | null;
}

export interface SessionSummary {
  session_id: string;
  device_udid: string;
  transport_mode: string;
  platform?: DevicePlatform;
  status: string;
  started_at: string;
  completed_at: string | null;
  files_transferred: number;
  files_skipped: number;
  files_failed: number;
  bytes_transferred: number;
}

export interface AndroidDeviceSummary {
  device_id: string;
  display_name: string;
  manufacturer?: string | null;
  description?: string | null;
  storage_ready: boolean;
  storage_count: number;
}

export interface AndroidEnvironmentStatus {
  mtp_supported: boolean;
  mtp_device_count: number;
  ready_device_count: number;
  adb_device_count?: number;
  needs_file_transfer_mode: boolean;
  devices: AndroidDeviceSummary[];
  guidance: string;
}

export interface UsbEnvironmentStatus {
  usbmuxd_reachable: boolean;
  usbmuxd_endpoint: string;
  usbmuxd_usb_devices?: number;
  embedded_rusbmux_enabled: boolean;
  embedded_usb_devices: number;
  active_backend: string;
  lockdown_dir_exists: boolean;
  lockdown_dir: string;
  pair_record_count: number;
  usb_feature_compiled: boolean;
  needs_setup: boolean;
  guidance: string;
}

export interface EnvironmentDiagnostics {
  usb: UsbEnvironmentStatus;
  android: AndroidEnvironmentStatus;
  ffmpeg_available: boolean;
  ffmpeg_path: string | null;
  running_in_tauri: boolean;
}

export interface RemoteDeviceInfo {
  udid: string;
  display_name: string;
  transport_mode: string;
  platform?: DevicePlatform;
  product_type?: string | null;
  product_version?: string | null;
}

export interface DiskSpaceStatus {
  availableBytes: number;
  totalBytes: number;
  targetPath: string;
}

export interface UsbSetupResult {
  ok: boolean;
  method: string;
  message: string;
  diagnostics: EnvironmentDiagnostics;
}

export interface WifiServerStatus {
  running: boolean;
  lan_ip: string;
  port: number;
  url: string;
  token: string;
  mdns_service: string | null;
  files_received: number;
  bytes_received: number;
}

export interface WifiUploadEvent {
  device_udid: string;
  remote_path: string;
  relative_local_path: string;
  file_size: number;
  blake3_hash: string;
  deduplicated: boolean;
}

export interface WifiUploadProgressEvent {
  device_udid: string;
  remote_path: string;
  bytes_received: number;
  total_bytes: number;
  batch_index?: number;
  batch_total?: number;
}

export interface FirewallStatus {
  allowed: boolean;
  ruleName: string;
  port: number;
  message: string;
}

export interface LogEntry {
  id: string;
  timestamp: string;
  level: "info" | "warn" | "error" | "success";
  message: string;
}

export interface StagingCleanupReport {
  removed_files: number;
  freed_bytes: number;
}

export interface SyncRequest {
  destPath: string;
  folderPattern: FolderPattern;
  transcodeMode: TranscodeMode;
  dryRun: boolean;
  excludeScreenshots?: boolean;
  afterDate?: string | null;
  forceFull?: boolean;
  androidRoots?: string[];
  extractMotionPhotos?: boolean;
  preferredPlatform?: PreferredPlatform;
  mirrorDestPath?: string | null;
  isResume?: boolean;
  useDeviceSubfolder?: boolean;
}

export interface PausedBackupState {
  request: SyncRequest;
  deviceName: string;
  deviceUdid: string;
  pausedAt: string;
  filesTransferred: number;
  bytesTransferred: number;
  lastProgress: SyncProgressEvent | null;
}

export interface AppSettings {
  destPath: string;
  folderPattern: FolderPattern;
  transcodeMode: TranscodeMode;
  excludeScreenshots: boolean;
  extractMotionPhotos: boolean;
  androidRoots: string[];
  afterDate: string;
  minimizeToTray: boolean;
  launchAtLogin: boolean;
  autoSyncOnUsb: boolean;
  autoStartWifi: boolean;
  useDeviceSubfolder: boolean;
  theme: ThemeMode;
  mirrorDestPath: string;
  weeklyVerifyEnabled: boolean;
  windowsToastsEnabled: boolean;
  lastVerifyAt?: string | null;
  deviceProfiles: Record<string, DeviceProfile>;
}

export interface ExportReport {
  exportedFiles: number;
  failedFiles: number;
  exportedBytes: number;
  exportPath: string;
  manifestPath: string;
  failures: string[];
}
