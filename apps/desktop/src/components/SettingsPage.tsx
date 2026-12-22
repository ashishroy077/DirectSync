import {
  Check,
  Cpu,
  Download,
  ExternalLink,
  FolderCog,
  FolderOpen,
  HardDrive,
  Moon,
  MonitorCog,
  ShieldAlert,
  ShieldCheck,
  Sliders,
  Smartphone,
  Sun,
  Trash2,
} from "lucide-react";
import { formatBytes } from "../api";
import type {
  DeviceProfile,
  DiskSpaceStatus,
  EnvironmentDiagnostics,
  FirewallStatus,
  FolderPattern,
  RemoteDeviceInfo,
  ThemeMode,
  TranscodeMode,
} from "../types";
import { DiagnosticsPanel } from "./DiagnosticsPanel";

interface SettingsPageProps {
  destPath: string;
  folderPattern: FolderPattern;
  transcodeMode: TranscodeMode;
  excludeScreenshots: boolean;
  extractMotionPhotos: boolean;
  forceFull: boolean;
  afterDate: string;
  androidRoots: string[];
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
  connectedDevice: RemoteDeviceInfo | null;
  deviceProfiles: Record<string, DeviceProfile>;
  diskSpace: DiskSpaceStatus | null;
  firewall: FirewallStatus | null;
  firewallBusy: boolean;
  cleaningTemp: boolean;
  syncing: boolean;
  diagnostics: EnvironmentDiagnostics | null;
  diagLoading: boolean;
  settingUpUsb: boolean;
  pairingUsb: boolean;
  installingFfmpeg: boolean;
  onChangeDestPath: (val: string) => void;
  onBrowseDest: () => void;
  onOpenDestFolder: () => void;
  onChangeFolderPattern: (val: FolderPattern) => void;
  onChangeTranscodeMode: (val: TranscodeMode) => void;
  onToggleExcludeScreenshots: (val: boolean) => void;
  onToggleExtractMotionPhotos: (val: boolean) => void;
  onToggleForceFull: (val: boolean) => void;
  onChangeAfterDate: (val: string) => void;
  onToggleAndroidRoot: (root: string) => void;
  onCleanupTemp: () => void;
  onToggleTray: (val: boolean) => void;
  onToggleAutostart: (val: boolean) => void;
  onToggleAutoSyncOnUsb: (val: boolean) => void;
  onToggleAutoStartWifi: (val: boolean) => void;
  onChangeTheme: (val: ThemeMode) => void;
  onChangeMirrorDestPath: (val: string) => void;
  onBrowseMirrorDest: () => void;
  onToggleWeeklyVerify: (val: boolean) => void;
  onToggleWindowsToasts: (val: boolean) => void;
  onToggleUseDeviceSubfolder: (val: boolean) => void;
  onSaveCurrentDeviceProfile: () => void;
  onRemoveDeviceProfile: (udid: string) => void;
  onAllowFirewall: () => void;
  onRefreshDiagnostics: () => void;
  onSetupUsb: () => void;
  onPairDevice: () => void;
  onInstallFfmpeg: () => void;
}

export function SettingsPage({
  destPath,
  folderPattern,
  transcodeMode,
  excludeScreenshots,
  extractMotionPhotos,
  forceFull,
  afterDate,
  androidRoots,
  minimizeToTray,
  launchAtLogin,
  autoSyncOnUsb,
  autoStartWifi,
  useDeviceSubfolder,
  theme,
  mirrorDestPath,
  weeklyVerifyEnabled,
  windowsToastsEnabled,
  lastVerifyAt,
  connectedDevice,
  deviceProfiles,
  diskSpace,
  firewall,
  firewallBusy,
  cleaningTemp,
  syncing,
  diagnostics,
  diagLoading,
  settingUpUsb,
  pairingUsb,
  installingFfmpeg,
  onChangeDestPath,
  onBrowseDest,
  onOpenDestFolder,
  onChangeFolderPattern,
  onChangeTranscodeMode,
  onToggleExcludeScreenshots,
  onToggleExtractMotionPhotos,
  onToggleForceFull,
  onChangeAfterDate,
  onToggleAndroidRoot,
  onCleanupTemp,
  onToggleTray,
  onToggleAutostart,
  onToggleAutoSyncOnUsb,
  onToggleAutoStartWifi,
  onChangeTheme,
  onChangeMirrorDestPath,
  onBrowseMirrorDest,
  onToggleWeeklyVerify,
  onToggleWindowsToasts,
  onToggleUseDeviceSubfolder,
  onSaveCurrentDeviceProfile,
  onRemoveDeviceProfile,
  onAllowFirewall,
  onRefreshDiagnostics,
  onSetupUsb,
  onPairDevice,
  onInstallFfmpeg,
}: SettingsPageProps) {
  const usedPct =
    diskSpace && diskSpace.totalBytes > 0
      ? Math.min(
          100,
          Math.max(
            2,
            Math.round(((diskSpace.totalBytes - diskSpace.availableBytes) / diskSpace.totalBytes) * 100)
          )
        )
      : null;

  return (
    <div className="space-y-6">
      <div className="grid grid-cols-1 gap-6 xl:grid-cols-12">
        {/* Left column: Backup Destination, Naming & Media Filters */}
        <div className="xl:col-span-7 space-y-6">
          <section className="rounded-2xl border border-[#D7E3EC] bg-white p-6 shadow-[0_1px_2px_rgba(10,37,64,0.04)] space-y-5">
            <div className="flex items-start justify-between gap-4 border-b border-[#D7E3EC]/70 pb-4">
              <div className="flex items-center gap-3">
                <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-[#0A2540] text-[#F3F7FA]">
                  <FolderCog className="h-4 w-4 text-[#0D9488]" />
                </div>
                <div>
                  <h2 className="text-sm font-semibold text-[#0A2540]">
                    Destination Storage & Naming
                  </h2>
                  <p className="text-xs text-[#47617A]">
                    Configure where originals, SQLite history, and staging files are stored.
                  </p>
                </div>
              </div>
              <button
                type="button"
                onClick={onCleanupTemp}
                disabled={cleaningTemp || syncing}
                className="inline-flex items-center gap-1.5 rounded-lg border border-[#D7E3EC] bg-[#F3F7FA] px-3 py-1.5 text-xs font-medium text-[#0A2540] hover:bg-[#E6EFF5] transition disabled:opacity-50"
                title="Remove incomplete .part staging files"
              >
                <Trash2 className="h-3.5 w-3.5 text-[#47617A]" />
                {cleaningTemp ? "Cleaning..." : "Clean Staging (.part)"}
              </button>
            </div>

            <div className="space-y-2">
              <label className="block text-xs font-semibold text-[#0A2540]">
                Backup Destination Folder
              </label>
              <div className="flex gap-2">
                <input
                  type="text"
                  value={destPath}
                  onChange={(e) => onChangeDestPath(e.target.value)}
                  className="w-full min-w-0 rounded-xl border border-[#C3D4E2] bg-[#F3F7FA] px-3.5 py-2 text-xs font-mono text-[#0A2540] focus:border-[#0A2540] focus:outline-none"
                />
                <button
                  type="button"
                  onClick={onBrowseDest}
                  className="shrink-0 inline-flex items-center gap-1.5 rounded-xl border border-[#C3D4E2] bg-[#F3F7FA] px-3.5 py-2 text-xs font-medium text-[#0A2540] hover:bg-[#E6EFF5] transition"
                >
                  <FolderOpen className="h-3.5 w-3.5 text-[#47617A]" />
                  Browse
                </button>
                <button
                  type="button"
                  onClick={onOpenDestFolder}
                  className="shrink-0 inline-flex items-center gap-1.5 rounded-xl border border-[#C3D4E2] bg-[#F3F7FA] px-3 py-2 text-xs font-medium text-[#0A2540] hover:bg-[#E6EFF5] transition"
                >
                  <ExternalLink className="h-3.5 w-3.5 text-[#47617A]" />
                  Open
                </button>
              </div>

              {diskSpace && (
                <div className="rounded-xl border border-[#D7E3EC] bg-[#F3F7FA] p-3 mt-2 space-y-1.5">
                  <div className="flex items-center justify-between text-xs">
                    <span className="inline-flex items-center gap-1.5 font-medium text-[#47617A]">
                      <HardDrive className="h-3.5 w-3.5 text-[#0A2540]" />
                      Target Volume Capacity
                    </span>
                    <span className="font-mono tabular-nums font-semibold text-[#0A2540]">
                      {formatBytes(diskSpace.availableBytes)} free of{" "}
                      {formatBytes(diskSpace.totalBytes)}
                    </span>
                  </div>
                  {usedPct !== null && (
                    <div className="h-1.5 w-full overflow-hidden rounded-full bg-[#E6E3DC]">
                      <div
                        className="h-full bg-[#0A2540] rounded-full transition-all"
                        style={{ width: `${usedPct}%` }}
                      />
                    </div>
                  )}
                </div>
              )}
            </div>

            <div className="space-y-2 pt-2 border-t border-[#D7E3EC]/70">
              <div className="flex items-center justify-between">
                <label className="block text-xs font-semibold text-[#0A2540]">
                  Secondary Mirror Root (3-2-1 Drive / NAS Redundancy)
                </label>
                {mirrorDestPath && (
                  <button
                    type="button"
                    onClick={() => onChangeMirrorDestPath("")}
                    className="text-[11px] font-medium text-[#0D9488] hover:underline"
                  >
                    Disable Mirror
                  </button>
                )}
              </div>
              <div className="flex gap-2">
                <input
                  type="text"
                  value={mirrorDestPath}
                  onChange={(e) => onChangeMirrorDestPath(e.target.value)}
                  placeholder="Optional second drive or \\NAS\Photos path..."
                  className="w-full min-w-0 rounded-xl border border-[#C3D4E2] bg-[#F3F7FA] px-3.5 py-2 text-xs font-mono text-[#0A2540] focus:border-[#0A2540] focus:outline-none"
                />
                <button
                  type="button"
                  onClick={onBrowseMirrorDest}
                  className="shrink-0 inline-flex items-center gap-1.5 rounded-xl border border-[#C3D4E2] bg-[#F3F7FA] px-3.5 py-2 text-xs font-medium text-[#0A2540] hover:bg-[#E6EFF5] transition"
                >
                  <FolderOpen className="h-3.5 w-3.5 text-[#47617A]" />
                  Browse
                </button>
              </div>
            </div>

            <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
              <div>
                <label className="block text-xs font-semibold text-[#0A2540] mb-1.5">
                  Folder Organization Pattern
                </label>
                <select
                  value={folderPattern}
                  onChange={(e) => onChangeFolderPattern(e.target.value as FolderPattern)}
                  className="w-full rounded-xl border border-[#C3D4E2] bg-[#F3F7FA] px-3 py-2 text-xs text-[#0A2540] focus:border-[#0A2540] focus:outline-none"
                >
                  <option value="YYYY/MM - Month/DD">YYYY/MM - Month/DD</option>
                  <option value="YYYY/YYYY-MM-DD">YYYY/YYYY-MM-DD</option>
                  <option value="YYYYMMDD_HHMMSS_OriginalName">Flat Timestamp Prefix</option>
                </select>
                <p className="mt-1.5 font-mono text-[11px] text-[#47617A] truncate">
                  {destPath.replace(/[\\/]+$/, "")}\
                  {folderPattern === "YYYY/MM - Month/DD"
                    ? "2025\\04 - April\\18\\IMG_4210.HEIC"
                    : folderPattern === "YYYY/YYYY-MM-DD"
                    ? "2025\\2025-04-18\\IMG_4210.HEIC"
                    : "20250418_143000_IMG_4210.HEIC"}
                </p>
              </div>

              <div>
                <label className="block text-xs font-semibold text-[#0A2540] mb-1.5">
                  HEIC / MOV Format Strategy
                </label>
                <select
                  value={transcodeMode}
                  onChange={(e) => onChangeTranscodeMode(e.target.value as TranscodeMode)}
                  className="w-full rounded-xl border border-[#C3D4E2] bg-[#F3F7FA] px-3 py-2 text-xs text-[#0A2540] focus:border-[#0A2540] focus:outline-none"
                >
                  <option value="KEEP_ORIGINAL">Keep Original (Bit-Exact)</option>
                  <option value="DUAL_KEEP">Dual-Keep (Originals + JPG/MP4)</option>
                  <option value="CONVERT_OR_REMUX">Convert / Remux to JPG &amp; MP4</option>
                </select>
                <p className="mt-1.5 text-[11px] text-[#47617A]">
                  Uses local <code className="font-mono">ffmpeg</code> sidecar for non-original modes.
                </p>
              </div>
            </div>
          </section>

          <section className="rounded-2xl border border-[#D7E3EC] bg-white p-6 shadow-[0_1px_2px_rgba(10,37,64,0.04)] space-y-5">
            <div className="flex items-center gap-3 border-b border-[#D7E3EC]/70 pb-4">
              <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-[#F3F7FA] border border-[#D7E3EC]">
                <Sliders className="h-4 w-4 text-[#0D9488]" />
              </div>
              <div>
                <h2 className="text-sm font-semibold text-[#0A2540]">
                  Media Filters & Platform Behavior
                </h2>
                <p className="text-xs text-[#47617A]">
                  Customize iOS &amp; Android filtering, Motion Photo extraction, and delta behavior.
                </p>
              </div>
            </div>

            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
              <label className="flex items-start gap-3 cursor-pointer rounded-xl border border-[#D7E3EC] bg-[#F3F7FA] p-3.5 hover:border-[#7A93A8] transition">
                <input
                  type="checkbox"
                  checked={excludeScreenshots}
                  onChange={(e) => onToggleExcludeScreenshots(e.target.checked)}
                  className="mt-0.5 h-4 w-4 accent-[#0D9488]"
                />
                <div>
                  <div className="text-xs font-semibold text-[#0A2540]">
                    Skip Screenshots
                  </div>
                  <div className="text-[11px] text-[#47617A] mt-0.5">
                    Ignore <code className="font-mono">.png</code>, <code className="font-mono">/Screenshots/</code>, and <code className="font-mono">Screenshot_*</code>.
                  </div>
                </div>
              </label>

              <label className="flex items-start gap-3 cursor-pointer rounded-xl border border-[#D7E3EC] bg-[#F3F7FA] p-3.5 hover:border-[#7A93A8] transition">
                <input
                  type="checkbox"
                  checked={extractMotionPhotos}
                  onChange={(e) => onToggleExtractMotionPhotos(e.target.checked)}
                  className="mt-0.5 h-4 w-4 accent-[#0D9488]"
                />
                <div>
                  <div className="text-xs font-semibold text-[#0A2540]">
                    Extract Motion Photos (.mp4)
                  </div>
                  <div className="text-[11px] text-[#47617A] mt-0.5">
                    Save embedded Pixel &amp; Samsung Motion Photo video clips beside JPEGs.
                  </div>
                </div>
              </label>

              <label className="flex items-start gap-3 cursor-pointer rounded-xl border border-[#D7E3EC] bg-[#F3F7FA] p-3.5 hover:border-[#7A93A8] transition">
                <input
                  type="checkbox"
                  checked={forceFull}
                  onChange={(e) => onToggleForceFull(e.target.checked)}
                  className="mt-0.5 h-4 w-4 accent-[#0D9488]"
                />
                <div>
                  <div className="text-xs font-semibold text-[#0A2540]">
                    Full Re-Backup (Ignore Delta)
                  </div>
                  <div className="text-[11px] text-[#47617A] mt-0.5">
                    Bypass SQLite fast-path and re-transfer all discovered media.
                  </div>
                </div>
              </label>

              <div className="rounded-xl border border-[#D7E3EC] bg-[#F3F7FA] p-3.5">
                <div className="text-xs font-semibold text-[#0A2540]">
                  Capture Date Cutoff
                </div>
                <div className="mt-2 flex items-center gap-2">
                  <input
                    type="date"
                    value={afterDate}
                    onChange={(e) => onChangeAfterDate(e.target.value)}
                    className="w-full rounded-lg border border-[#C3D4E2] bg-white px-2.5 py-1 text-xs text-[#0A2540] focus:border-[#0A2540] focus:outline-none"
                  />
                  {afterDate && (
                    <button
                      type="button"
                      onClick={() => onChangeAfterDate("")}
                      className="text-[11px] font-semibold text-[#0D9488] hover:underline shrink-0"
                    >
                      Clear
                    </button>
                  )}
                </div>
              </div>
            </div>

            <div className="rounded-xl border border-[#D7E3EC] bg-[#F3F7FA] p-4 space-y-3">
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-2 text-xs font-semibold text-[#0A2540]">
                  <Smartphone className="h-3.5 w-3.5 text-[#0D9488]" />
                  <span>Multi-Phone Routing &amp; Per-Device Profiles</span>
                </div>
                {connectedDevice && (
                  <button
                    type="button"
                    onClick={onSaveCurrentDeviceProfile}
                    className="rounded-lg bg-[#0A2540] px-2.5 py-1 text-[11px] font-semibold text-[#F3F7FA] hover:bg-[#12365C]"
                  >
                    Save Profile for {connectedDevice.display_name}
                  </button>
                )}
              </div>

              <label className="flex items-center justify-between cursor-pointer text-xs text-[#0A2540]">
                <span>Create separate subfolder per phone (<code className="font-mono">Dest\PhoneName</code>)</span>
                <input
                  type="checkbox"
                  checked={useDeviceSubfolder}
                  onChange={(e) => onToggleUseDeviceSubfolder(e.target.checked)}
                  className="h-4 w-4 accent-[#0D9488]"
                />
              </label>

              {Object.keys(deviceProfiles).length > 0 && (
                <div className="space-y-1.5 pt-1 border-t border-[#D7E3EC]">
                  {Object.entries(deviceProfiles).map(([udid, prof]) => (
                    <div
                      key={udid}
                      className="flex items-center justify-between gap-2 rounded-lg border border-[#D7E3EC] bg-white px-3 py-1.5 text-[11px]"
                    >
                      <div className="min-w-0">
                        <div className="font-semibold text-[#0A2540] truncate">{prof.displayName}</div>
                        <div className="font-mono text-[10px] text-[#47617A] truncate">
                          {prof.folderPattern ?? folderPattern} · {prof.excludeScreenshots ? "No Screenshots" : "All Media"} · {udid.slice(0, 12)}
                        </div>
                      </div>
                      <button
                        type="button"
                        onClick={() => onRemoveDeviceProfile(udid)}
                        className="text-[11px] font-medium text-[#0D9488] hover:underline shrink-0"
                      >
                        Remove
                      </button>
                    </div>
                  ))}
                </div>
              )}
            </div>

            <div className="rounded-xl border border-[#D7E3EC] bg-[#F3F7FA] p-4 space-y-2.5">
              <div className="flex items-center justify-between">
                <div className="flex items-center gap-2 text-xs font-semibold text-[#0A2540]">
                  <Smartphone className="h-3.5 w-3.5 text-[#0D9488]" />
                  <span>Android MTP / ADB Root Directories</span>
                </div>
                <span className="text-[11px] text-[#47617A]">At least one required</span>
              </div>
              <div className="flex flex-wrap gap-2">
                {["/DCIM", "/Pictures", "/Movies"].map((rootDir) => {
                  const active = androidRoots.includes(rootDir);
                  return (
                    <button
                      key={rootDir}
                      type="button"
                      onClick={() => onToggleAndroidRoot(rootDir)}
                      className={`rounded-lg px-3 py-1.5 font-mono text-xs font-medium border transition ${
                        active
                          ? "border-[#0A2540] bg-[#0A2540] text-[#F3F7FA]"
                          : "border-[#C3D4E2] bg-white text-[#47617A] hover:text-[#0A2540]"
                      }`}
                    >
                      {active ? "✓ " : ""}
                      {rootDir}
                    </button>
                  );
                })}
              </div>
            </div>
          </section>
        </div>

        {/* Right column: Desktop Automation, Firewall, Sidecar & Hardware Preflight */}
        <div className="xl:col-span-5 space-y-6">
          <section className="rounded-2xl border border-[#D7E3EC] bg-white p-6 shadow-[0_1px_2px_rgba(10,37,64,0.04)] space-y-4">
            <div className="flex items-center gap-3 border-b border-[#D7E3EC]/70 pb-4">
              <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-[#F3F7FA] border border-[#D7E3EC]">
                <MonitorCog className="h-4 w-4 text-[#0D9488]" />
              </div>
              <div>
                <h2 className="text-sm font-semibold text-[#0A2540]">
                  Windows Integration & Automation
                </h2>
                <p className="text-xs text-[#47617A]">
                  System tray residency, USB hotplug automation, and network permissions.
                </p>
              </div>
            </div>

            <div className="space-y-2.5">
              <div className="flex items-center justify-between rounded-xl border border-[#D7E3EC] bg-[#F3F7FA] px-3.5 py-2.5">
                <span className="text-xs font-medium text-[#0A2540]">Appearance Theme</span>
                <div className="inline-flex rounded-lg border border-[#D7E3EC] bg-white p-0.5">
                  <button
                    type="button"
                    onClick={() => onChangeTheme("light")}
                    className={`inline-flex items-center gap-1 rounded-md px-2.5 py-1 text-[11px] font-semibold transition ${
                      theme === "light" ? "bg-[#0A2540] text-[#F3F7FA]" : "text-[#47617A]"
                    }`}
                  >
                    <Sun className="h-3 w-3" /> Light
                  </button>
                  <button
                    type="button"
                    onClick={() => onChangeTheme("dark")}
                    className={`inline-flex items-center gap-1 rounded-md px-2.5 py-1 text-[11px] font-semibold transition ${
                      theme === "dark" ? "bg-[#0A2540] text-[#F3F7FA]" : "text-[#47617A]"
                    }`}
                  >
                    <Moon className="h-3 w-3" /> Dark
                  </button>
                </div>
              </div>
              <label className="flex items-center justify-between cursor-pointer rounded-xl border border-[#D7E3EC] bg-[#F3F7FA] px-3.5 py-2.5">
                <span className="text-xs font-medium text-[#0A2540]">Close to System Tray</span>
                <input
                  type="checkbox"
                  checked={minimizeToTray}
                  onChange={(e) => onToggleTray(e.target.checked)}
                  className="h-4 w-4 accent-[#0D9488]"
                />
              </label>
              <label className="flex items-center justify-between cursor-pointer rounded-xl border border-[#D7E3EC] bg-[#F3F7FA] px-3.5 py-2.5">
                <span className="text-xs font-medium text-[#0A2540]">Launch in Tray at Login</span>
                <input
                  type="checkbox"
                  checked={launchAtLogin}
                  onChange={(e) => onToggleAutostart(e.target.checked)}
                  className="h-4 w-4 accent-[#0D9488]"
                />
              </label>
              <label className="flex items-center justify-between cursor-pointer rounded-xl border border-[#D7E3EC] bg-[#F3F7FA] px-3.5 py-2.5">
                <span className="text-xs font-medium text-[#0A2540]">Auto-Sync on USB Plug-In</span>
                <input
                  type="checkbox"
                  checked={autoSyncOnUsb}
                  onChange={(e) => onToggleAutoSyncOnUsb(e.target.checked)}
                  className="h-4 w-4 accent-[#0D9488]"
                />
              </label>
              <label className="flex items-center justify-between cursor-pointer rounded-xl border border-[#D7E3EC] bg-[#F3F7FA] px-3.5 py-2.5">
                <span className="text-xs font-medium text-[#0A2540]">Auto-Start Wi-Fi on Launch</span>
                <input
                  type="checkbox"
                  checked={autoStartWifi}
                  onChange={(e) => onToggleAutoStartWifi(e.target.checked)}
                  className="h-4 w-4 accent-[#0D9488]"
                />
              </label>
              <label className="flex items-center justify-between cursor-pointer rounded-xl border border-[#D7E3EC] bg-[#F3F7FA] px-3.5 py-2.5">
                <span className="text-xs font-medium text-[#0A2540]">Windows Toast Notifications</span>
                <input
                  type="checkbox"
                  checked={windowsToastsEnabled}
                  onChange={(e) => onToggleWindowsToasts(e.target.checked)}
                  className="h-4 w-4 accent-[#0D9488]"
                />
              </label>
              <label className="flex items-center justify-between cursor-pointer rounded-xl border border-[#D7E3EC] bg-[#F3F7FA] px-3.5 py-2.5">
                <div>
                  <div className="text-xs font-medium text-[#0A2540]">Weekly Scheduled Integrity Audit</div>
                  {lastVerifyAt && (
                    <div className="text-[10px] text-[#47617A]">
                      Last audit: {new Date(lastVerifyAt).toLocaleDateString()}
                    </div>
                  )}
                </div>
                <input
                  type="checkbox"
                  checked={weeklyVerifyEnabled}
                  onChange={(e) => onToggleWeeklyVerify(e.target.checked)}
                  className="h-4 w-4 accent-[#0D9488]"
                />
              </label>
            </div>

            <div className="rounded-xl border border-[#D7E3EC] bg-[#F3F7FA] p-3.5 flex items-center justify-between gap-3">
              <div className="min-w-0">
                <div className="flex items-center gap-1.5 text-xs font-semibold text-[#0A2540]">
                  {firewall?.allowed ? (
                    <ShieldCheck className="h-3.5 w-3.5 text-[#0A2540]" />
                  ) : (
                    <ShieldAlert className="h-3.5 w-3.5 text-[#0D9488]" />
                  )}
                  <span>Windows Firewall (TCP {firewall?.port ?? 58420})</span>
                </div>
                <p className="text-[11px] text-[#47617A] mt-0.5 truncate">
                  {firewall?.message ?? "Permits Wi-Fi Drop uploads on private LAN."}
                </p>
              </div>
              {firewall?.allowed ? (
                <span className="shrink-0 inline-flex items-center gap-1 rounded-full bg-[#0A2540] px-2.5 py-0.5 text-[11px] font-medium text-[#F3F7FA]">
                  <Check className="h-3 w-3 text-[#0D9488]" /> Allowed
                </span>
              ) : (
                <button
                  type="button"
                  onClick={onAllowFirewall}
                  disabled={firewallBusy}
                  className="shrink-0 rounded-lg bg-[#0A2540] px-3 py-1.5 text-[11px] font-semibold text-[#F3F7FA] hover:bg-[#12365C] transition disabled:opacity-50"
                >
                  {firewallBusy ? "Applying..." : "Allow Port"}
                </button>
              )}
            </div>

            <div className="rounded-xl border border-[#D7E3EC] bg-[#F3F7FA] p-3.5 flex items-center justify-between gap-3">
              <div className="min-w-0">
                <div className="flex items-center gap-1.5 text-xs font-semibold text-[#0A2540]">
                  <Cpu className="h-3.5 w-3.5 text-[#0D9488]" />
                  <span>ffmpeg Transcode Sidecar</span>
                </div>
                <p className="text-[11px] font-mono text-[#47617A] mt-0.5 truncate">
                  {diagnostics?.ffmpeg_available
                    ? diagnostics.ffmpeg_path ?? "Available on PATH"
                    : "Not detected (optional for Convert / Dual-Keep)"}
                </p>
              </div>
              {diagnostics?.ffmpeg_available ? (
                <span className="shrink-0 rounded-full bg-[#0A2540] px-2.5 py-0.5 text-[11px] font-medium text-[#F3F7FA]">
                  Ready
                </span>
              ) : (
                <button
                  type="button"
                  onClick={onInstallFfmpeg}
                  disabled={installingFfmpeg}
                  className="shrink-0 inline-flex items-center gap-1 rounded-lg border border-[#C3D4E2] bg-white px-3 py-1.5 text-[11px] font-medium text-[#0A2540] hover:bg-[#E6EFF5] transition disabled:opacity-50"
                >
                  <Download className="h-3 w-3 text-[#0D9488]" />
                  {installingFfmpeg ? "Installing..." : "Install via winget"}
                </button>
              )}
            </div>
          </section>

          <DiagnosticsPanel
            diagnostics={diagnostics}
            loading={diagLoading}
            settingUp={settingUpUsb}
            pairing={pairingUsb}
            installingFfmpeg={installingFfmpeg}
            onRefresh={onRefreshDiagnostics}
            onSetupUsb={onSetupUsb}
            onPairDevice={onPairDevice}
            onInstallFfmpeg={onInstallFfmpeg}
          />
        </div>
      </div>
    </div>
  );
}
