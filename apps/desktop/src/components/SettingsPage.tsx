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
          <section className="rounded-2xl border border-[#E4E1DB] bg-white p-6 shadow-[0_1px_2px_rgba(24,24,27,0.04)] space-y-5">
            <div className="flex items-start justify-between gap-4 border-b border-[#E4E1DB]/70 pb-4">
              <div className="flex items-center gap-3">
                <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-[#18181B] text-[#FAF9F6]">
                  <FolderCog className="h-4 w-4 text-[#E11D48]" />
                </div>
                <div>
                  <h2 className="text-sm font-semibold text-[#18181B]">
                    Destination Storage & Naming
                  </h2>
                  <p className="text-xs text-[#57534E]">
                    Configure where originals, SQLite history, and staging files are stored.
                  </p>
                </div>
              </div>
              <button
                type="button"
                onClick={onCleanupTemp}
                disabled={cleaningTemp || syncing}
                className="inline-flex items-center gap-1.5 rounded-lg border border-[#E4E1DB] bg-[#FAF9F6] px-3 py-1.5 text-xs font-medium text-[#18181B] hover:bg-[#F2EFE9] transition disabled:opacity-50"
                title="Remove incomplete .part staging files"
              >
                <Trash2 className="h-3.5 w-3.5 text-[#57534E]" />
                {cleaningTemp ? "Cleaning..." : "Clean Staging (.part)"}
              </button>
            </div>

            <div className="space-y-2">
              <label className="block text-xs font-semibold text-[#18181B]">
                Backup Destination Folder
              </label>
              <div className="flex gap-2">
                <input
                  type="text"
                  value={destPath}
                  onChange={(e) => onChangeDestPath(e.target.value)}
                  className="w-full min-w-0 rounded-xl border border-[#D8D4CC] bg-[#FAF9F6] px-3.5 py-2 text-xs font-mono text-[#18181B] focus:border-[#18181B] focus:outline-none"
                />
                <button
                  type="button"
                  onClick={onBrowseDest}
                  className="shrink-0 inline-flex items-center gap-1.5 rounded-xl border border-[#D8D4CC] bg-[#FAF9F6] px-3.5 py-2 text-xs font-medium text-[#18181B] hover:bg-[#F2EFE9] transition"
                >
                  <FolderOpen className="h-3.5 w-3.5 text-[#57534E]" />
                  Browse
                </button>
                <button
                  type="button"
                  onClick={onOpenDestFolder}
                  className="shrink-0 inline-flex items-center gap-1.5 rounded-xl border border-[#D8D4CC] bg-[#FAF9F6] px-3 py-2 text-xs font-medium text-[#18181B] hover:bg-[#F2EFE9] transition"
                >
                  <ExternalLink className="h-3.5 w-3.5 text-[#57534E]" />
                  Open
                </button>
              </div>

              {diskSpace && (
                <div className="rounded-xl border border-[#E4E1DB] bg-[#FAF9F6] p-3 mt-2 space-y-1.5">
                  <div className="flex items-center justify-between text-xs">
                    <span className="inline-flex items-center gap-1.5 font-medium text-[#57534E]">
                      <HardDrive className="h-3.5 w-3.5 text-[#18181B]" />
                      Target Volume Capacity
                    </span>
                    <span className="font-mono tabular-nums font-semibold text-[#18181B]">
                      {formatBytes(diskSpace.availableBytes)} free of{" "}
                      {formatBytes(diskSpace.totalBytes)}
                    </span>
                  </div>
                  {usedPct !== null && (
                    <div className="h-1.5 w-full overflow-hidden rounded-full bg-[#E6E3DC]">
                      <div
                        className="h-full bg-[#18181B] rounded-full transition-all"
                        style={{ width: `${usedPct}%` }}
                      />
                    </div>
                  )}
                </div>
              )}
            </div>

            <div className="space-y-2 pt-2 border-t border-[#E4E1DB]/70">
              <div className="flex items-center justify-between">
                <label className="block text-xs font-semibold text-[#18181B]">
                  Secondary Mirror Root (3-2-1 Drive / NAS Redundancy)
                </label>
                {mirrorDestPath && (
                  <button
                    type="button"
                    onClick={() => onChangeMirrorDestPath("")}
                    className="text-[11px] font-medium text-[#E11D48] hover:underline"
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
                  className="w-full min-w-0 rounded-xl border border-[#D8D4CC] bg-[#FAF9F6] px-3.5 py-2 text-xs font-mono text-[#18181B] focus:border-[#18181B] focus:outline-none"
                />
                <button
                  type="button"
                  onClick={onBrowseMirrorDest}
                  className="shrink-0 inline-flex items-center gap-1.5 rounded-xl border border-[#D8D4CC] bg-[#FAF9F6] px-3.5 py-2 text-xs font-medium text-[#18181B] hover:bg-[#F2EFE9] transition"
                >
                  <FolderOpen className="h-3.5 w-3.5 text-[#57534E]" />
                  Browse
                </button>
              </div>
            </div>

            <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
              <div>
                <label className="block text-xs font-semibold text-[#18181B] mb-1.5">
                  Folder Organization Pattern
                </label>
                <select
                  value={folderPattern}
                  onChange={(e) => onChangeFolderPattern(e.target.value as FolderPattern)}
                  className="w-full rounded-xl border border-[#D8D4CC] bg-[#FAF9F6] px-3 py-2 text-xs text-[#18181B] focus:border-[#18181B] focus:outline-none"
                >
                  <option value="YYYY/MM - Month/DD">YYYY/MM - Month/DD</option>
                  <option value="YYYY/YYYY-MM-DD">YYYY/YYYY-MM-DD</option>
                  <option value="YYYYMMDD_HHMMSS_OriginalName">Flat Timestamp Prefix</option>
                </select>
                <p className="mt-1.5 font-mono text-[11px] text-[#57534E] truncate">
                  {destPath.replace(/[\\/]+$/, "")}\
                  {folderPattern === "YYYY/MM - Month/DD"
                    ? "2025\\04 - April\\18\\IMG_4210.HEIC"
                    : folderPattern === "YYYY/YYYY-MM-DD"
                    ? "2025\\2025-04-18\\IMG_4210.HEIC"
                    : "20250418_143000_IMG_4210.HEIC"}
                </p>
              </div>

              <div>
                <label className="block text-xs font-semibold text-[#18181B] mb-1.5">
                  HEIC / MOV Format Strategy
                </label>
                <select
                  value={transcodeMode}
                  onChange={(e) => onChangeTranscodeMode(e.target.value as TranscodeMode)}
                  className="w-full rounded-xl border border-[#D8D4CC] bg-[#FAF9F6] px-3 py-2 text-xs text-[#18181B] focus:border-[#18181B] focus:outline-none"
                >
                  <option value="KEEP_ORIGINAL">Keep Original (Bit-Exact)</option>
                  <option value="DUAL_KEEP">Dual-Keep (Originals + JPG/MP4)</option>
                  <option value="CONVERT_OR_REMUX">Convert / Remux to JPG &amp; MP4</option>
                </select>
                <p className="mt-1.5 text-[11px] text-[#57534E]">
                  Uses local <code className="font-mono">ffmpeg</code> sidecar for non-original modes.
                </p>
              </div>
            </div>
          </section>

          <section className="rounded-2xl border border-[#E4E1DB] bg-white p-6 shadow-[0_1px_2px_rgba(24,24,27,0.04)] space-y-5">
            <div className="flex items-center gap-3 border-b border-[#E4E1DB]/70 pb-4">
              <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-[#FAF9F6] border border-[#E4E1DB]">
                <Sliders className="h-4 w-4 text-[#E11D48]" />
              </div>
              <div>
                <h2 className="text-sm font-semibold text-[#18181B]">
                  Media Filters & Platform Behavior
                </h2>
                <p className="text-xs text-[#57534E]">
                  Customize iOS &amp; Android filtering, Motion Photo extraction, and delta behavior.
                </p>
              </div>
            </div>

            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
              <label className="flex items-start gap-3 cursor-pointer rounded-xl border border-[#E4E1DB] bg-[#FAF9F6] p-3.5 hover:border-[#A8A29E] transition">
                <input
                  type="checkbox"
                  checked={excludeScreenshots}
                  onChange={(e) => onToggleExcludeScreenshots(e.target.checked)}
                  className="mt-0.5 h-4 w-4 accent-[#E11D48]"
                />
                <div>
                  <div className="text-xs font-semibold text-[#18181B]">
                    Skip Screenshots
                  </div>
                  <div className="text-[11px] text-[#57534E] mt-0.5">
                    Ignore <code className="font-mono">.png</code>, <code className="font-mono">/Screenshots/</code>, and <code className="font-mono">Screenshot_*</code>.
                  </div>
                </div>
              </label>

              <label className="flex items-start gap-3 cursor-pointer rounded-xl border border-[#E4E1DB] bg-[#FAF9F6] p-3.5 hover:border-[#A8A29E] transition">
                <input
                  type="checkbox"
                  checked={extractMotionPhotos}
                  onChange={(e) => onToggleExtractMotionPhotos(e.target.checked)}
                  className="mt-0.5 h-4 w-4 accent-[#E11D48]"
                />
                <div>
                  <div className="text-xs font-semibold text-[#18181B]">
                    Extract Motion Photos (.mp4)
                  </div>
                  <div className="text-[11px] text-[#57534E] mt-0.5">
                    Save embedded Pixel &amp; Samsung Motion Photo video clips beside JPEGs.
                  </div>
                </div>
              </label>

              <label className="flex items-start gap-3 cursor-pointer rounded-xl border border-[#E4E1DB] bg-[#FAF9F6] p-3.5 hover:border-[#A8A29E] transition">
                <input
                  type="checkbox"
                  checked={forceFull}
                  onChange={(e) => onToggleForceFull(e.target.checked)}
                  className="mt-0.5 h-4 w-4 accent-[#E11D48]"
                />
                <div>
                  <div className="text-xs font-semibold text-[#18181B]">
                    Full Re-Backup (Ignore Delta)
                  </div>
                  <div className="text-[11px] text-[#57534E] mt-0.5">
                    Bypass SQLite fast-path and re-transfer all discovered media.
                  </div>
                </div>
              </label>

              <div className="rounded-xl border border-[#E4E1DB] bg-[#FAF9F6] p-3.5">
                <div className="text-xs font-semibold text-[#18181B]">
                  Capture Date Cutoff
                </div>
                <div className="mt-2 flex items-center gap-2">
                  <input
                    type="date"
                    value={afterDate}
                    onChange={(e) => onChangeAfterDate(e.target.value)}
                    className="w-full rounded-lg border border-[#D8D4CC] bg-white px-2.5 py-1 text-xs text-[#18181B] focus:border-[#18181B] focus:outline-none"
                  />
                  {afterDate && (
                    <button
                      type="button"
                      onClick={() => onChangeAfterDate("")}
                      className="text-[11px] font-semibold text-[#E11D48] hover:underline shrink-0"
                    >
                      Clear
                    </button>
                  )}
                </div>
              </div>
            </div>

            <div className="rounded-xl border border-[#E4E1DB] bg-[#FAF9F6] p-4 space-y-3">
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-2 text-xs font-semibold text-[#18181B]">
                  <Smartphone className="h-3.5 w-3.5 text-[#E11D48]" />
                  <span>Multi-Phone Routing &amp; Per-Device Profiles</span>
                </div>
                {connectedDevice && (
                  <button
                    type="button"
                    onClick={onSaveCurrentDeviceProfile}
                    className="rounded-lg bg-[#18181B] px-2.5 py-1 text-[11px] font-semibold text-[#FAF9F6] hover:bg-[#27272A]"
                  >
                    Save Profile for {connectedDevice.display_name}
                  </button>
                )}
              </div>

              <label className="flex items-center justify-between cursor-pointer text-xs text-[#18181B]">
                <span>Create separate subfolder per phone (<code className="font-mono">Dest\PhoneName</code>)</span>
                <input
                  type="checkbox"
                  checked={useDeviceSubfolder}
                  onChange={(e) => onToggleUseDeviceSubfolder(e.target.checked)}
                  className="h-4 w-4 accent-[#E11D48]"
                />
              </label>

              {Object.keys(deviceProfiles).length > 0 && (
                <div className="space-y-1.5 pt-1 border-t border-[#E4E1DB]">
                  {Object.entries(deviceProfiles).map(([udid, prof]) => (
                    <div
                      key={udid}
                      className="flex items-center justify-between gap-2 rounded-lg border border-[#E4E1DB] bg-white px-3 py-1.5 text-[11px]"
                    >
                      <div className="min-w-0">
                        <div className="font-semibold text-[#18181B] truncate">{prof.displayName}</div>
                        <div className="font-mono text-[10px] text-[#57534E] truncate">
                          {prof.folderPattern ?? folderPattern} · {prof.excludeScreenshots ? "No Screenshots" : "All Media"} · {udid.slice(0, 12)}
                        </div>
                      </div>
                      <button
                        type="button"
                        onClick={() => onRemoveDeviceProfile(udid)}
                        className="text-[11px] font-medium text-[#E11D48] hover:underline shrink-0"
                      >
                        Remove
                      </button>
                    </div>
                  ))}
                </div>
              )}
            </div>

            <div className="rounded-xl border border-[#E4E1DB] bg-[#FAF9F6] p-4 space-y-2.5">
              <div className="flex items-center justify-between">
                <div className="flex items-center gap-2 text-xs font-semibold text-[#18181B]">
                  <Smartphone className="h-3.5 w-3.5 text-[#E11D48]" />
                  <span>Android MTP / ADB Root Directories</span>
                </div>
                <span className="text-[11px] text-[#57534E]">At least one required</span>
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
                          ? "border-[#18181B] bg-[#18181B] text-[#FAF9F6]"
                          : "border-[#D8D4CC] bg-white text-[#57534E] hover:text-[#18181B]"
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
          <section className="rounded-2xl border border-[#E4E1DB] bg-white p-6 shadow-[0_1px_2px_rgba(24,24,27,0.04)] space-y-4">
            <div className="flex items-center gap-3 border-b border-[#E4E1DB]/70 pb-4">
              <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-[#FAF9F6] border border-[#E4E1DB]">
                <MonitorCog className="h-4 w-4 text-[#E11D48]" />
              </div>
              <div>
                <h2 className="text-sm font-semibold text-[#18181B]">
                  Windows Integration & Automation
                </h2>
                <p className="text-xs text-[#57534E]">
                  System tray residency, USB hotplug automation, and network permissions.
                </p>
              </div>
            </div>

            <div className="space-y-2.5">
              <div className="flex items-center justify-between rounded-xl border border-[#E4E1DB] bg-[#FAF9F6] px-3.5 py-2.5">
                <span className="text-xs font-medium text-[#18181B]">Appearance Theme</span>
                <div className="inline-flex rounded-lg border border-[#E4E1DB] bg-white p-0.5">
                  <button
                    type="button"
                    onClick={() => onChangeTheme("light")}
                    className={`inline-flex items-center gap-1 rounded-md px-2.5 py-1 text-[11px] font-semibold transition ${
                      theme === "light" ? "bg-[#18181B] text-[#FAF9F6]" : "text-[#57534E]"
                    }`}
                  >
                    <Sun className="h-3 w-3" /> Light
                  </button>
                  <button
                    type="button"
                    onClick={() => onChangeTheme("dark")}
                    className={`inline-flex items-center gap-1 rounded-md px-2.5 py-1 text-[11px] font-semibold transition ${
                      theme === "dark" ? "bg-[#18181B] text-[#FAF9F6]" : "text-[#57534E]"
                    }`}
                  >
                    <Moon className="h-3 w-3" /> Dark
                  </button>
                </div>
              </div>
              <label className="flex items-center justify-between cursor-pointer rounded-xl border border-[#E4E1DB] bg-[#FAF9F6] px-3.5 py-2.5">
                <span className="text-xs font-medium text-[#18181B]">Close to System Tray</span>
                <input
                  type="checkbox"
                  checked={minimizeToTray}
                  onChange={(e) => onToggleTray(e.target.checked)}
                  className="h-4 w-4 accent-[#E11D48]"
                />
              </label>
              <label className="flex items-center justify-between cursor-pointer rounded-xl border border-[#E4E1DB] bg-[#FAF9F6] px-3.5 py-2.5">
                <span className="text-xs font-medium text-[#18181B]">Launch in Tray at Login</span>
                <input
                  type="checkbox"
                  checked={launchAtLogin}
                  onChange={(e) => onToggleAutostart(e.target.checked)}
                  className="h-4 w-4 accent-[#E11D48]"
                />
              </label>
              <label className="flex items-center justify-between cursor-pointer rounded-xl border border-[#E4E1DB] bg-[#FAF9F6] px-3.5 py-2.5">
                <span className="text-xs font-medium text-[#18181B]">Auto-Sync on USB Plug-In</span>
                <input
                  type="checkbox"
                  checked={autoSyncOnUsb}
                  onChange={(e) => onToggleAutoSyncOnUsb(e.target.checked)}
                  className="h-4 w-4 accent-[#E11D48]"
                />
              </label>
              <label className="flex items-center justify-between cursor-pointer rounded-xl border border-[#E4E1DB] bg-[#FAF9F6] px-3.5 py-2.5">
                <span className="text-xs font-medium text-[#18181B]">Auto-Start Wi-Fi on Launch</span>
                <input
                  type="checkbox"
                  checked={autoStartWifi}
                  onChange={(e) => onToggleAutoStartWifi(e.target.checked)}
                  className="h-4 w-4 accent-[#E11D48]"
                />
              </label>
              <label className="flex items-center justify-between cursor-pointer rounded-xl border border-[#E4E1DB] bg-[#FAF9F6] px-3.5 py-2.5">
                <span className="text-xs font-medium text-[#18181B]">Windows Toast Notifications</span>
                <input
                  type="checkbox"
                  checked={windowsToastsEnabled}
                  onChange={(e) => onToggleWindowsToasts(e.target.checked)}
                  className="h-4 w-4 accent-[#E11D48]"
                />
              </label>
              <label className="flex items-center justify-between cursor-pointer rounded-xl border border-[#E4E1DB] bg-[#FAF9F6] px-3.5 py-2.5">
                <div>
                  <div className="text-xs font-medium text-[#18181B]">Weekly Scheduled Integrity Audit</div>
                  {lastVerifyAt && (
                    <div className="text-[10px] text-[#57534E]">
                      Last audit: {new Date(lastVerifyAt).toLocaleDateString()}
                    </div>
                  )}
                </div>
                <input
                  type="checkbox"
                  checked={weeklyVerifyEnabled}
                  onChange={(e) => onToggleWeeklyVerify(e.target.checked)}
                  className="h-4 w-4 accent-[#E11D48]"
                />
              </label>
            </div>

            <div className="rounded-xl border border-[#E4E1DB] bg-[#FAF9F6] p-3.5 flex items-center justify-between gap-3">
              <div className="min-w-0">
                <div className="flex items-center gap-1.5 text-xs font-semibold text-[#18181B]">
                  {firewall?.allowed ? (
                    <ShieldCheck className="h-3.5 w-3.5 text-[#18181B]" />
                  ) : (
                    <ShieldAlert className="h-3.5 w-3.5 text-[#E11D48]" />
                  )}
                  <span>Windows Firewall (TCP {firewall?.port ?? 58420})</span>
                </div>
                <p className="text-[11px] text-[#57534E] mt-0.5 truncate">
                  {firewall?.message ?? "Permits Wi-Fi Drop uploads on private LAN."}
                </p>
              </div>
              {firewall?.allowed ? (
                <span className="shrink-0 inline-flex items-center gap-1 rounded-full bg-[#18181B] px-2.5 py-0.5 text-[11px] font-medium text-[#FAF9F6]">
                  <Check className="h-3 w-3 text-[#E11D48]" /> Allowed
                </span>
              ) : (
                <button
                  type="button"
                  onClick={onAllowFirewall}
                  disabled={firewallBusy}
                  className="shrink-0 rounded-lg bg-[#18181B] px-3 py-1.5 text-[11px] font-semibold text-[#FAF9F6] hover:bg-[#27272A] transition disabled:opacity-50"
                >
                  {firewallBusy ? "Applying..." : "Allow Port"}
                </button>
              )}
            </div>

            <div className="rounded-xl border border-[#E4E1DB] bg-[#FAF9F6] p-3.5 flex items-center justify-between gap-3">
              <div className="min-w-0">
                <div className="flex items-center gap-1.5 text-xs font-semibold text-[#18181B]">
                  <Cpu className="h-3.5 w-3.5 text-[#E11D48]" />
                  <span>ffmpeg Transcode Sidecar</span>
                </div>
                <p className="text-[11px] font-mono text-[#57534E] mt-0.5 truncate">
                  {diagnostics?.ffmpeg_available
                    ? diagnostics.ffmpeg_path ?? "Available on PATH"
                    : "Not detected (optional for Convert / Dual-Keep)"}
                </p>
              </div>
              {diagnostics?.ffmpeg_available ? (
                <span className="shrink-0 rounded-full bg-[#18181B] px-2.5 py-0.5 text-[11px] font-medium text-[#FAF9F6]">
                  Ready
                </span>
              ) : (
                <button
                  type="button"
                  onClick={onInstallFfmpeg}
                  disabled={installingFfmpeg}
                  className="shrink-0 inline-flex items-center gap-1 rounded-lg border border-[#D8D4CC] bg-white px-3 py-1.5 text-[11px] font-medium text-[#18181B] hover:bg-[#F2EFE9] transition disabled:opacity-50"
                >
                  <Download className="h-3 w-3 text-[#E11D48]" />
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
