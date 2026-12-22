import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  CheckCircle2,
  FolderOpen,
  History,
  Images,
  Info,
  Moon,
  RefreshCw,
  RotateCcw,
  ScanSearch,
  Settings,
  ShieldCheck,
  Smartphone,
  Sun,
  Wifi,
  X,
} from "lucide-react";
import {
  allowWifiFirewallPort,
  cancelSync,
  checkWifiFirewallRule,
  cleanupStaging,
  diagnoseEnvironment,
  formatBytes,
  getConnectedDeviceInfo,
  getDestinationFreeSpace,
  getSyncHistory,
  getWifiReceiverStatus,
  installFfmpegSidecar,
  isTauriRuntime,
  listDeviceSubfolders,
  loadSettings,
  openBackupFolder,
  pairUsbDevice,
  pauseSync,
  pickDestinationFolder,
  requeueBrokenAssets,
  rotateWifiToken,
  saveDiagnosticLog,
  saveSettings,
  scanLibrary,
  setAutostart,
  setTrayBehavior,
  setupUsbDriver,
  startSync,
  startWifiReceiver,
  stopWifiReceiver,
  verifyBackupDetailed,
} from "./api";
import { AboutPage } from "./components/AboutPage";
import { LibraryPage } from "./components/LibraryPage";
import { LiveMonitor } from "./components/LiveMonitor";
import { SettingsPage } from "./components/SettingsPage";
import { StorageBreakdown } from "./components/StorageBreakdown";
import { WifiSyncPanel } from "./components/WifiSyncPanel";
import { APP_VERSION, Enhancements, FamilyProfiles, Onboarding, PrivacyVault, UpdateCheck } from "./components/Enhancements";
import { LOCALES, STRINGS, loadLocale, type Locale } from "./i18n";
import type {
  AssetType,
  DeviceProfile,
  DiskSpaceStatus,
  EnvironmentDiagnostics,
  FirewallStatus,
  FolderPattern,
  LogEntry,
  PausedBackupState,
  PreferredPlatform,
  RemoteDeviceInfo,
  ScanProgressEvent,
  ScanReport,
  SessionSummary,
  SyncProgressEvent,
  SyncRequest,
  ThemeMode,
  TranscodeMode,
  VerifyDetailedReport,
  VerifyReport,
  WifiServerStatus,
  WifiUploadEvent,
  WifiUploadProgressEvent,
} from "./types";

type ActiveTab = "backup" | "library" | "wifi" | "verify" | "history" | "settings" | "about";


function sanitizeFolderSegment(name: string): string {
  const stripped = name
    .trim()
    .replace(/\s+\((?:Embedded rusbmux|USB AFC via usbmuxd)\)$/i, "");
  const cleaned = stripped
    .replace(/[<>:"/\\|?*\x00-\x1F]+/g, "_")
    .trim()
    .replace(/[. ]+$/, "");
  return cleaned || "Device";
}


// Apple product_type (e.g. "iPhone16,1") -> marketing model name
const APPLE_MODELS: Record<string, string> = {
  "iPhone10,3": "iPhone X", "iPhone10,6": "iPhone X",
  "iPhone11,2": "iPhone XS", "iPhone11,4": "iPhone XS Max", "iPhone11,6": "iPhone XS Max", "iPhone11,8": "iPhone XR",
  "iPhone12,1": "iPhone 11", "iPhone12,3": "iPhone 11 Pro", "iPhone12,5": "iPhone 11 Pro Max", "iPhone12,8": "iPhone SE (2nd gen)",
  "iPhone13,1": "iPhone 12 mini", "iPhone13,2": "iPhone 12", "iPhone13,3": "iPhone 12 Pro", "iPhone13,4": "iPhone 12 Pro Max",
  "iPhone14,2": "iPhone 13 Pro", "iPhone14,3": "iPhone 13 Pro Max", "iPhone14,4": "iPhone 13 mini", "iPhone14,5": "iPhone 13",
  "iPhone14,6": "iPhone SE (3rd gen)", "iPhone14,7": "iPhone 14", "iPhone14,8": "iPhone 14 Plus",
  "iPhone15,2": "iPhone 14 Pro", "iPhone15,3": "iPhone 14 Pro Max",
  "iPhone15,4": "iPhone 15", "iPhone15,5": "iPhone 15 Plus",
  "iPhone16,1": "iPhone 15 Pro", "iPhone16,2": "iPhone 15 Pro Max",
  "iPhone17,1": "iPhone 16 Pro", "iPhone17,2": "iPhone 16 Pro Max", "iPhone17,3": "iPhone 16", "iPhone17,4": "iPhone 16 Plus", "iPhone17,5": "iPhone 16e",
  "iPhone18,1": "iPhone 17 Pro", "iPhone18,2": "iPhone 17 Pro Max", "iPhone18,3": "iPhone 17", "iPhone18,4": "iPhone Air",
};
export function deviceModelName(dev: RemoteDeviceInfo | null): string | null {
  if (!dev) return null;
  if (dev.product_type && APPLE_MODELS[dev.product_type]) return APPLE_MODELS[dev.product_type];
  if (dev.platform === "ANDROID") return dev.display_name || null; // Android reports model as name
  return dev.product_type ?? null;
}

function Toggle({ label, hint, checked, onChange }: { label: string; hint: string; checked: boolean; onChange: (v: boolean) => void }) {
  return (
    <button type="button" role="switch" aria-checked={checked} onClick={() => onChange(!checked)} className="w-full flex items-center gap-4 text-left">
      <span className="flex-1"><span className="block text-sm font-semibold">{label}</span><span className="block text-xs text-[#47617A]">{hint}</span></span>
      <span className={`h-7 w-12 shrink-0 rounded-full p-1 transition ${checked ? "bg-[#0D9488]" : "bg-[#C3D4E2]"}`}><span className={`block h-5 w-5 rounded-full bg-white shadow transition-transform ${checked ? "translate-x-5" : ""}`} /></span>
    </button>
  );
}

export function App() {
  const [tab, setTab] = useState<ActiveTab>(() => { const t = new URLSearchParams(location.search).get("tab"); return (["backup","library","wifi","verify","history","settings","about"].includes(t ?? "") ? t : "backup") as ActiveTab; });
  const [locale, setLocale] = useState<Locale>(() => loadLocale());
  const t = STRINGS[locale];
  useEffect(() => { try { localStorage.setItem("directsync-locale", locale); } catch { /* ignore */ } document.documentElement.lang = locale; document.documentElement.dir = LOCALES.find((l) => l.id === locale)?.dir ?? "ltr"; }, [locale]);
  const [destPath, setDestPath] = useState("D:\\DirectSyncBackup");
  const [folderPattern, setFolderPattern] = useState<FolderPattern>("YYYY/MM - Month/DD");
  const [transcodeMode, setTranscodeMode] = useState<TranscodeMode>("KEEP_ORIGINAL");
  const [excludeScreenshots, setExcludeScreenshots] = useState(false);
  const [extractMotionPhotos, setExtractMotionPhotos] = useState(false);
  const [androidRoots, setAndroidRoots] = useState<string[]>(["/DCIM", "/Pictures", "/Movies"]);
  const [preferredPlatform, setPreferredPlatform] = useState<PreferredPlatform>("auto");
  const [afterDate, setAfterDate] = useState("");
  const [forceFull, setForceFull] = useState(false);
  const [cleaningTemp, setCleaningTemp] = useState(false);

  const [diagnostics, setDiagnostics] = useState<EnvironmentDiagnostics | null>(null);
  const [diagLoading, setDiagLoading] = useState(false);
  const [settingUpUsb, setSettingUpUsb] = useState(false);
  const [pairingUsb, setPairingUsb] = useState(false);
  const [installingFfmpeg, setInstallingFfmpeg] = useState(false);

  const [scanReport, setScanReport] = useState<ScanReport | null>(null);
  const [scanProgress, setScanProgress] = useState<ScanProgressEvent | null>(null);
  const [scanning, setScanning] = useState(false);

  const [syncing, setSyncing] = useState(false);
  const [pausing, setPausing] = useState(false);
  const [cancelling, setCancelling] = useState(false);
  const [progress, setProgress] = useState<SyncProgressEvent | null>(null);
  const [pausedBackup, setPausedBackup] = useState<PausedBackupState | null>(null);

  const [verifyReport, setVerifyReport] = useState<VerifyReport | null>(null);
  const [safeToClear, setSafeToClear] = useState<VerifyDetailedReport["safeToClear"] | null>(null);
  const [verifying, setVerifying] = useState(false);
  const [requeueing, setRequeueing] = useState(false);

  const [history, setHistory] = useState<SessionSummary[]>([]);
  const [selectedSession, setSelectedSession] = useState<SessionSummary | null>(null);
  const [wifiStatus, setWifiStatus] = useState<WifiServerStatus | null>(null);
  const [wifiBusy, setWifiBusy] = useState(false);
  const [firewallStatus, setFirewallStatus] = useState<FirewallStatus | null>(null);
  const [firewallBusy, setFirewallBusy] = useState(false);
  const [minimizeToTray, setMinimizeToTray] = useState(true);
  const [launchAtLogin, setLaunchAtLogin] = useState(false);
  const [autoSyncOnUsb, setAutoSyncOnUsb] = useState(false);
  const [autoStartWifi, setAutoStartWifi] = useState(false);
  const [useDeviceSubfolder, setUseDeviceSubfolder] = useState(true);
  const [deviceSubfolders, setDeviceSubfolders] = useState<string[]>([]);
  const [selectedDeviceFolder, setSelectedDeviceFolder] = useState<string | null>(null);
  const [theme, setTheme] = useState<ThemeMode>("light");
  const [showOnboarding, setShowOnboarding] = useState(() => { try { return !localStorage.getItem("directsync-onboarded") && !new URLSearchParams(location.search).has("onboarded"); } catch { return false; } });
  const finishOnboarding = () => { try { localStorage.setItem("directsync-onboarded", "1"); } catch {} setShowOnboarding(false); };
  const [mirrorDestPath, setMirrorDestPath] = useState("");
  const [weeklyVerifyEnabled, setWeeklyVerifyEnabled] = useState(false);
  const [windowsToastsEnabled, setWindowsToastsEnabled] = useState(true);
  const [lastVerifyAt, setLastVerifyAt] = useState<string | null>(null);
  const [toastBanner, setToastBanner] = useState<{ title: string; body: string } | null>(null);
  const [deviceProfiles, setDeviceProfiles] = useState<Record<string, DeviceProfile>>({});
  const [connectedDevice, setConnectedDevice] = useState<RemoteDeviceInfo | null>(null);
  const [diskSpace, setDiskSpace] = useState<DiskSpaceStatus | null>(null);
  const [queueSearch] = useState("");
  const [queueTypeFilter] = useState<"ALL" | AssetType>("ALL");
  const [logs, setLogs] = useState<LogEntry[]>([]);

  const settingsLoadedRef = useRef(false);
  const wifiAppliedKeyRef = useRef<string | null>(null);
  const lastAutoSyncAtRef = useRef(0);
  const autoSyncStateRef = useRef({ autoSyncOnUsb: false, busy: false });
  const handleSyncTriggerRef = useRef<() => void>(() => {});
  const handleResumeTriggerRef = useRef<() => void>(() => {});
  const progressRef = useRef<SyncProgressEvent | null>(null);
  const pausedBackupRef = useRef<PausedBackupState | null>(null);
  const connectedDeviceRef = useRef<RemoteDeviceInfo | null>(null);

  const pushLog = useCallback((level: LogEntry["level"], message: string) => {
    const timestamp = new Date().toLocaleTimeString([], {
      hour: "2-digit",
      minute: "2-digit",
      second: "2-digit",
    });
    setLogs((prev) => [
      {
        id: `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
        timestamp,
        level,
        message,
      },
      ...prev.slice(0, 99),
    ]);
  }, []);

  const refreshDiagnostics = useCallback(async () => {
    setDiagLoading(true);
    try {
      const diag = await diagnoseEnvironment();
      setDiagnostics(diag);
    } catch (err) {
      pushLog("error", `Diagnostics failed: ${String(err)}`);
    } finally {
      setDiagLoading(false);
    }
  }, [pushLog]);

  const refreshDeviceSubfolders = useCallback(async () => {
    try {
      const folders = await listDeviceSubfolders(destPath);
      setDeviceSubfolders(folders);
      setSelectedDeviceFolder((prev) => {
        if (prev && folders.includes(prev)) return prev;
        return folders[0] ?? null;
      });
    } catch {
      setDeviceSubfolders([]);
    }
  }, [destPath]);

  const effectiveDestPath = useMemo(() => {
    const cleanBase = destPath.replace(/[\\/]+$/, "");
    if (connectedDevice) {
      const profile = deviceProfiles[connectedDevice.udid];
      if (profile?.customDestPath) return profile.customDestPath;
      if (useDeviceSubfolder) {
        return `${cleanBase}\\${sanitizeFolderSegment(connectedDevice.display_name)}`;
      }
      return destPath;
    }
    if (useDeviceSubfolder && selectedDeviceFolder) {
      return `${cleanBase}\\${selectedDeviceFolder}`;
    }
    return destPath;
  }, [destPath, useDeviceSubfolder, connectedDevice, deviceProfiles, selectedDeviceFolder]);

  const refreshHistory = useCallback(async () => {
    try {
      const rows = await getSyncHistory(effectiveDestPath);
      setHistory(rows);
    } catch {
      // Ignore when destination database has not been initialized yet
    }
  }, [effectiveDestPath]);

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
  }, [theme]);

  useEffect(() => {
    void loadSettings()
      .then((s) => {
        setDestPath(s.destPath);
        setFolderPattern(s.folderPattern);
        setTranscodeMode(s.transcodeMode);
        setExcludeScreenshots(s.excludeScreenshots);
        setExtractMotionPhotos(Boolean(s.extractMotionPhotos));
        setAndroidRoots(
          s.androidRoots && s.androidRoots.length > 0
            ? s.androidRoots
            : ["/DCIM", "/Pictures", "/Movies"]
        );
        setAfterDate(s.afterDate);
        setMinimizeToTray(s.minimizeToTray);
        setLaunchAtLogin(s.launchAtLogin);
        setAutoSyncOnUsb(s.autoSyncOnUsb);
        setAutoStartWifi(s.autoStartWifi);
        setUseDeviceSubfolder(Boolean(s.useDeviceSubfolder));
        setTheme(s.theme === "dark" ? "dark" : "light");
        setMirrorDestPath(s.mirrorDestPath ?? "");
        setWeeklyVerifyEnabled(Boolean(s.weeklyVerifyEnabled));
        setWindowsToastsEnabled(s.windowsToastsEnabled ?? true);
        setLastVerifyAt(s.lastVerifyAt ?? null);
        setDeviceProfiles(s.deviceProfiles ?? {});
        settingsLoadedRef.current = true;
      })
      .catch(() => {
        settingsLoadedRef.current = true;
      });
    void refreshDiagnostics();
    void getConnectedDeviceInfo().then(setConnectedDevice).catch(() => {});
    void getWifiReceiverStatus().then(setWifiStatus).catch(() => {});
  }, [refreshDiagnostics]);

  useEffect(() => {
    const port = wifiStatus?.port || 58420;
    void checkWifiFirewallRule(port).then(setFirewallStatus).catch(() => {});
  }, [wifiStatus?.running, wifiStatus?.port]);

  useEffect(() => {
    const handle = setTimeout(() => {
      void getDestinationFreeSpace(destPath)
        .then(setDiskSpace)
        .catch(() => setDiskSpace(null));
    }, 300);
    return () => clearTimeout(handle);
  }, [destPath]);

  useEffect(() => {
    progressRef.current = progress;
  }, [progress]);

  useEffect(() => {
    pausedBackupRef.current = pausedBackup;
  }, [pausedBackup]);

  useEffect(() => {
    void refreshDeviceSubfolders();
  }, [refreshDeviceSubfolders]);

  useEffect(() => {
    connectedDeviceRef.current = connectedDevice;
    if (connectedDevice && useDeviceSubfolder) {
      setSelectedDeviceFolder(sanitizeFolderSegment(connectedDevice.display_name));
    }
  }, [connectedDevice, useDeviceSubfolder]);

  useEffect(() => {
    autoSyncStateRef.current = {
      autoSyncOnUsb,
      busy: syncing || scanning,
    };
  }, [autoSyncOnUsb, syncing, scanning]);

  useEffect(() => {
    if (!settingsLoadedRef.current) return;
    const handle = setTimeout(() => {
      void saveSettings({
        destPath,
        folderPattern,
        transcodeMode,
        excludeScreenshots,
        extractMotionPhotos,
        androidRoots,
        afterDate,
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
        deviceProfiles,
      }).catch(() => {});
    }, 300);
    return () => clearTimeout(handle);
  }, [
    destPath,
    folderPattern,
    transcodeMode,
    excludeScreenshots,
    extractMotionPhotos,
    androidRoots,
    afterDate,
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
    deviceProfiles,
  ]);

  useEffect(() => {
    if (!wifiStatus?.running) {
      wifiAppliedKeyRef.current = null;
      return;
    }
    const nextKey = `${destPath}::${folderPattern}::${transcodeMode}`;
    if (wifiAppliedKeyRef.current === null) {
      wifiAppliedKeyRef.current = nextKey;
      return;
    }
    if (wifiAppliedKeyRef.current === nextKey) return;

    const timer = setTimeout(() => {
      wifiAppliedKeyRef.current = nextKey;
      void startWifiReceiver({
        destPath,
        folderPattern,
        transcodeMode,
        port: wifiStatus.port || 58420,
      })
        .then((updated) => {
          setWifiStatus(updated);
          pushLog("info", `Applied updated destination/layout to active Wi-Fi Drop (${updated.url}).`);
        })
        .catch(() => {});
    }, 500);
    return () => clearTimeout(timer);
  }, [destPath, folderPattern, transcodeMode, wifiStatus?.running, wifiStatus?.port, pushLog]);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let active = true;
    const unlisteners: Array<() => void> = [];

    void (async () => {
      const { listen } = await import("@tauri-apps/api/event");
      const u1 = await listen<EnvironmentDiagnostics>("usb-device-changed", (ev) => {
        if (!active) return;
        setDiagnostics(ev.payload);
        const iosCount = Math.max(
          ev.payload.usb.usbmuxd_usb_devices ?? 0,
          ev.payload.usb.embedded_usb_devices
        );
        pushLog(
          "info",
          `USB change detected: iOS ${iosCount} device(s), Android MTP ${ev.payload.android.ready_device_count}/${ev.payload.android.mtp_device_count} ready.`
        );
        const iosReady =
          (ev.payload.usb.usbmuxd_usb_devices ?? 0) > 0 ||
          (ev.payload.usb.embedded_rusbmux_enabled && ev.payload.usb.embedded_usb_devices > 0);
        const androidReady =
          ev.payload.android.ready_device_count > 0 || (ev.payload.android.adb_device_count ?? 0) > 0;
        const ready = iosReady || androidReady;
        if (!ready) {
          setConnectedDevice(null);
          if (pausedBackupRef.current) {
            pushLog(
              "info",
              "Phone disconnected while backup is paused. Reconnect USB cable and click Resume when ready."
            );
          }
        } else if (pausedBackupRef.current && !autoSyncStateRef.current.busy) {
          pushLog("success", "Phone reconnected — click Resume to continue paused backup.");
        }
        const now = Date.now();
        if (
          ready &&
          autoSyncStateRef.current.autoSyncOnUsb &&
          !autoSyncStateRef.current.busy &&
          now - lastAutoSyncAtRef.current > 15000
        ) {
          lastAutoSyncAtRef.current = now;
          if (pausedBackupRef.current) {
            pushLog("info", "Auto-resume on USB reconnect triggered...");
            handleResumeTriggerRef.current();
          } else {
            pushLog("info", "Auto-sync on USB plug-in triggered...");
            handleSyncTriggerRef.current();
          }
        }
      });
      const u2 = await listen<WifiUploadEvent>("wifi-upload", (ev) => {
        if (!active) return;
        pushLog(
          "success",
          `Wi-Fi ${ev.payload.deduplicated ? "deduped" : "saved"}: ${ev.payload.relative_local_path}`
        );
        void getWifiReceiverStatus().then(setWifiStatus).catch(() => {});
      });
      const u3 = await listen<WifiUploadProgressEvent>("wifi-upload-progress", (ev) => {
        if (!active) return;
        setProgress({
          session_id: "wifi-live",
          file_index: Math.max(1, ev.payload.batch_index ?? 1),
          total_files: Math.max(1, ev.payload.batch_total ?? 1),
          current_file: ev.payload.remote_path,
          bytes_transferred: ev.payload.bytes_received,
          total_bytes: ev.payload.total_bytes,
          throughput_mbps: 0,
          eta_seconds: null,
        });
      });
      const u4 = await listen<RemoteDeviceInfo | null>("device-info-updated", (ev) => {
        if (!active) return;
        setConnectedDevice(ev.payload);
      });
      const u5 = await listen("tray-scan-requested", () => {
        if (!active) return;
        setTab("backup");
        pushLog("info", "Tray action: ready to scan connected USB phone.");
      });
      const u6 = await listen<{ title: string; body: string }>("desktop-toast", (ev) => {
        if (!active) return;
        setToastBanner(ev.payload);
        setTimeout(() => {
          setToastBanner((cur) => (cur?.body === ev.payload.body ? null : cur));
        }, 6500);
      });
      unlisteners.push(u1, u2, u3, u4, u5, u6);
    })();

    return () => {
      active = false;
      for (const unlisten of unlisteners) unlisten();
    };
  }, [pushLog]);

  useEffect(() => {
    if (!connectedDevice) return;
    const prof = deviceProfiles[connectedDevice.udid];
    if (!prof) return;
    if (prof.folderPattern) setFolderPattern(prof.folderPattern);
    if (typeof prof.excludeScreenshots === "boolean") {
      setExcludeScreenshots(prof.excludeScreenshots);
    }
    if (typeof prof.extractMotionPhotos === "boolean") {
      setExtractMotionPhotos(prof.extractMotionPhotos);
    }
  }, [connectedDevice, deviceProfiles]);

  useEffect(() => {
    if (tab === "history") {
      void refreshHistory();
    }
  }, [tab, refreshHistory]);

  async function handleStartWifi() {
    setWifiBusy(true);
    try {
      const status = await startWifiReceiver({
        destPath,
        folderPattern,
        transcodeMode,
        port: 58420,
      });
      setWifiStatus(status);
      pushLog("success", `Wi-Fi receiver started at ${status.url}`);
    } catch (err) {
      pushLog("error", `Failed to start Wi-Fi receiver: ${String(err)}`);
    } finally {
      setWifiBusy(false);
    }
  }

  async function handleStopWifi() {
    setWifiBusy(true);
    try {
      const status = await stopWifiReceiver();
      setWifiStatus(status);
      pushLog("info", "Wi-Fi receiver stopped.");
    } catch (err) {
      pushLog("error", `Failed to stop Wi-Fi receiver: ${String(err)}`);
    } finally {
      setWifiBusy(false);
    }
  }

  async function handleRotateWifiToken() {
    setWifiBusy(true);
    try {
      const status = await rotateWifiToken({
        destPath,
        folderPattern,
        transcodeMode,
        port: wifiStatus?.port || 58420,
      });
      setWifiStatus(status);
      pushLog("success", "Generated fresh Wi-Fi pairing token (previous QR code invalidated).");
    } catch (err) {
      pushLog("error", `Failed to rotate Wi-Fi token: ${String(err)}`);
    } finally {
      setWifiBusy(false);
    }
  }

  async function handleToggleTray(next: boolean) {
    setMinimizeToTray(next);
    try {
      await setTrayBehavior(next);
      pushLog("info", next ? "Close-to-tray enabled." : "Close-to-tray disabled (window close exits app).");
    } catch (err) {
      pushLog("error", `Tray setting update failed: ${String(err)}`);
    }
  }

  async function handleToggleAutostart(next: boolean) {
    try {
      const applied = await setAutostart(next);
      setLaunchAtLogin(applied);
      pushLog("info", applied ? "Enabled launch minimized at Windows login." : "Disabled launch at login.");
    } catch (err) {
      pushLog("error", `Autostart update failed: ${String(err)}`);
    }
  }

  async function handleAllowFirewall() {
    const targetPort = wifiStatus?.port || 58420;
    setFirewallBusy(true);
    pushLog("info", `Adding Windows Defender Firewall allow rule for TCP port ${targetPort}...`);
    try {
      const res = await allowWifiFirewallPort(targetPort);
      setFirewallStatus(res);
      pushLog(res.allowed ? "success" : "warn", res.message);
    } catch (err) {
      pushLog("error", `Firewall rule update failed: ${String(err)}`);
    } finally {
      setFirewallBusy(false);
    }
  }

  async function handleCleanupTemp() {
    setCleaningTemp(true);
    try {
      const report = await cleanupStaging(effectiveDestPath);
      pushLog(
        "success",
        report.removed_files > 0
          ? `Removed ${report.removed_files} partial temp file(s), freed ${formatBytes(report.freed_bytes)}.`
          : "Staging folder is already clean."
      );
    } catch (err) {
      pushLog("error", `Temp cleanup failed: ${String(err)}`);
    } finally {
      setCleaningTemp(false);
    }
  }

  async function handleExportLog() {
    const lines = [...logs]
      .reverse()
      .map((l) => `[${l.timestamp}] [${l.level.toUpperCase()}] ${l.message}`)
      .join("\n");
    try {
      const savedPath = await saveDiagnosticLog(effectiveDestPath, lines);
      pushLog("success", `Diagnostic log saved to ${savedPath}`);
    } catch (err) {
      pushLog("error", `Could not save log: ${String(err)}`);
    }
  }

  async function handleRequeueBroken() {
    if (!verifyReport) return;
    const targets = [...verifyReport.missing_files, ...verifyReport.corrupted_files];
    if (targets.length === 0) return;
    setRequeueing(true);
    try {
      const count = await requeueBrokenAssets(effectiveDestPath, targets);
      pushLog(
        "success",
        `Re-queued ${count} missing/corrupted file(s). Switch to Backup & Scan and click Scan / Sync to restore.`
      );
      setTab("backup");
      await handleScan();
    } catch (err) {
      pushLog("error", `Re-queue failed: ${String(err)}`);
    } finally {
      setRequeueing(false);
    }
  }

  async function handleUsbSetup() {
    setSettingUpUsb(true);
    pushLog("info", "Running 1-Click USB Setup (probing iOS rusbmux & Android WPD/MTP)...");
    try {
      const res = await setupUsbDriver();
      setDiagnostics(res.diagnostics);
      pushLog(res.ok ? "success" : "warn", `[${res.method}] ${res.message}`);
    } catch (err) {
      pushLog("error", `USB setup failed: ${String(err)}`);
    } finally {
      setSettingUpUsb(false);
    }
  }

  async function handlePairDevice() {
    setPairingUsb(true);
    pushLog("info", "Attempting iPhone USB pairing (unlock phone & tap 'Trust This Computer')...");
    try {
      const dev = await pairUsbDevice();
      pushLog("success", `Paired with ${dev.display_name} (${dev.udid})`);
      await refreshDiagnostics();
    } catch (err) {
      pushLog("error", `Pairing failed: ${String(err)}`);
    } finally {
      setPairingUsb(false);
    }
  }

  async function handleInstallFfmpeg() {
    setInstallingFfmpeg(true);
    pushLog("info", "Installing ffmpeg sidecar via winget (Gyan.FFmpeg)...");
    try {
      const res = await installFfmpegSidecar();
      setDiagnostics(res.diagnostics);
      pushLog(res.ok ? "success" : "warn", `[${res.method}] ${res.message}`);
    } catch (err) {
      pushLog("error", `ffmpeg install failed: ${String(err)}`);
    } finally {
      setInstallingFfmpeg(false);
    }
  }

  async function handleBrowse() {
    try {
      const picked = await pickDestinationFolder(destPath);
      if (picked) {
        setDestPath(picked);
        pushLog("info", `Destination set to ${picked}`);
      }
    } catch (err) {
      pushLog("error", `Folder picker failed: ${String(err)}`);
    }
  }

  function toggleAndroidRoot(rootPath: string) {
    setAndroidRoots((prev) => {
      if (prev.includes(rootPath)) {
        const next = prev.filter((r) => r !== rootPath);
        return next.length > 0 ? next : prev;
      }
      return [...prev, rootPath];
    });
  }

  async function handleBrowseMirror() {
    try {
      const picked = await pickDestinationFolder(mirrorDestPath || destPath);
      if (picked) {
        setMirrorDestPath(picked);
        pushLog("info", `Secondary mirror set to ${picked}`);
      }
    } catch (err) {
      pushLog("error", `Mirror picker failed: ${String(err)}`);
    }
  }

  function handleSaveCurrentDeviceProfile() {
    if (!connectedDevice) return;
    setDeviceProfiles((prev) => ({
      ...prev,
      [connectedDevice.udid]: {
        displayName: connectedDevice.display_name,
        customDestPath: effectiveDestPath !== destPath ? effectiveDestPath : null,
        folderPattern,
        excludeScreenshots,
        extractMotionPhotos,
      },
    }));
    pushLog("success", `Saved backup profile for '${connectedDevice.display_name}'.`);
  }

  function handleRemoveDeviceProfile(udid: string) {
    setDeviceProfiles((prev) => {
      const next = { ...prev };
      delete next[udid];
      return next;
    });
    pushLog("info", "Removed saved device profile.");
  }

  async function handleScan() {
    setScanning(true);
    setCancelling(false);
    setScanProgress(null);
    pushLog(
      "info",
      preferredPlatform === "android"
        ? "Scanning connected Android phone (MTP/ADB)..."
        : preferredPlatform === "android_adb"
        ? "Scanning Android phone via USB ADB..."
        : preferredPlatform === "ios"
        ? "Scanning connected USB iPhone..."
        : "Scanning connected USB phone (iOS / Android)..."
    );
    try {
      const report = await scanLibrary(
        destPath,
        {
          excludeScreenshots,
          afterDate: afterDate || undefined,
          forceFull,
          androidRoots,
          extractMotionPhotos,
          preferredPlatform,
          useDeviceSubfolder,
        },
        (ev) => setScanProgress(ev)
      );
      setScanReport(report);
      void refreshDeviceSubfolders();
      pushLog(
        "success",
        `Scan complete: ${report.pending_files} pending (${formatBytes(
          report.pending_bytes
        )}), ${report.skipped_files} skipped.`
      );
    } catch (err) {
      const msg = String(err);
      pushLog(msg.toLowerCase().includes("cancelled") ? "warn" : "error", `Scan failed: ${msg}`);
    } finally {
      setScanning(false);
      setCancelling(false);
      setScanProgress(null);
    }
  }

  async function handlePauseSync() {
    setPausing(true);
    pushLog("warn", "Pausing backup cleanly (saving progress and .part resume offset)...");
    try {
      await pauseSync();
    } catch (err) {
      setPausing(false);
      pushLog("error", `Pause request failed: ${String(err)}`);
    }
  }

  async function handleCancelSync() {
    setCancelling(true);
    pushLog("warn", "Cancelling cleanly (preserving staged .part offset for resume)...");
    try {
      await cancelSync();
    } catch (err) {
      pushLog("error", `Cancel request failed: ${String(err)}`);
    }
  }

  function handleDiscardPause() {
    setPausedBackup(null);
    setProgress(null);
    pushLog("info", "Cleared paused backup state (already-backed-up files remain saved).");
  }

  async function runSync(request: SyncRequest, resumeFrom?: PausedBackupState) {
    setSyncing(true);
    setPausing(false);
    setCancelling(false);
    if (!resumeFrom) {
      progressRef.current = null;
      setProgress(null);
      setPausedBackup(null);
    }
    pushLog(
      "info",
      resumeFrom
        ? `Resuming backup for ${resumeFrom.deviceName} to ${request.destPath}...`
        : `Starting backup to ${request.destPath} (${request.folderPattern})...`
    );
    try {
      const report = await startSync(request, (ev) => {
        progressRef.current = ev;
        setProgress(ev);
      });
      if (report.status === "PAUSED") {
        const nextPaused: PausedBackupState = {
          request: { ...request, isResume: false },
          deviceName:
            connectedDeviceRef.current?.display_name || resumeFrom?.deviceName || "USB Phone",
          deviceUdid:
            report.device_udid || connectedDeviceRef.current?.udid || resumeFrom?.deviceUdid || "",
          pausedAt: new Date().toLocaleTimeString([], {
            hour: "2-digit",
            minute: "2-digit",
            second: "2-digit",
          }),
          filesTransferred: (resumeFrom?.filesTransferred ?? 0) + report.files_transferred,
          bytesTransferred: (resumeFrom?.bytesTransferred ?? 0) + report.bytes_transferred,
          lastProgress: progressRef.current ?? resumeFrom?.lastProgress ?? null,
        };
        setPausedBackup(nextPaused);
        pushLog(
          "warn",
          `Backup paused (${report.files_transferred} transferred in this run, .part offsets saved). Safe to unplug phone or click Resume.`
        );
        await refreshDeviceSubfolders();
        await refreshHistory();
        return;
      }

      setPausedBackup(null);
      pushLog(
        "success",
        `Backup ${report.status}: ${report.files_transferred} transferred, ${report.files_skipped_fast_path} fast-path skipped, ${report.files_deduped_by_hash} deduped.`
      );
      await refreshDeviceSubfolders();
      await handleScan();
      await refreshHistory();
    } catch (err) {
      const msg = String(err);
      if (msg.toLowerCase().includes("cancelled")) {
        setPausedBackup(null);
        pushLog("warn", `Sync stopped: ${msg}`);
      } else if (resumeFrom) {
        setPausedBackup(resumeFrom);
        pushLog(
          "error",
          `Resume did not start: ${msg}. Reconnect/unlock your phone and click Resume again.`
        );
      } else {
        pushLog("error", `Sync stopped: ${msg}`);
      }
      await refreshHistory();
    } finally {
      setSyncing(false);
      setPausing(false);
      setCancelling(false);
    }
  }

  async function handleSync() {
    await runSync({
      destPath,
      folderPattern,
      transcodeMode,
      dryRun: false,
      excludeScreenshots,
      afterDate: afterDate || null,
      forceFull,
      androidRoots,
      extractMotionPhotos,
      preferredPlatform,
      mirrorDestPath: mirrorDestPath.trim() ? mirrorDestPath.trim() : null,
      isResume: false,
      useDeviceSubfolder,
    });
  }

  async function handleResumeSync() {
    const activePause = pausedBackupRef.current ?? pausedBackup;
    if (!activePause) return;
    await runSync({ ...activePause.request, isResume: true }, activePause);
  }

  handleSyncTriggerRef.current = () => {
    void handleSync();
  };

  handleResumeTriggerRef.current = () => {
    void handleResumeSync();
  };

  async function handleVerify() {
    setVerifying(true);
    pushLog("info", `Verifying BLAKE3 digests under ${effectiveDestPath}...`);
    try {
      const detailed = await verifyBackupDetailed(effectiveDestPath);
      setVerifyReport(detailed.verify);
      setSafeToClear(detailed.safeToClear);
      setLastVerifyAt(new Date().toISOString());
      if (
        detailed.verify.missing_files.length === 0 &&
        detailed.verify.corrupted_files.length === 0
      ) {
        pushLog(
          "success",
          `Integrity verified: ${detailed.verify.valid_files}/${detailed.verify.total_checked} files match BLAKE3.`
        );
      } else {
        pushLog(
          "warn",
          `Verification found ${detailed.verify.missing_files.length} missing and ${detailed.verify.corrupted_files.length} corrupted files.`
        );
      }
    } catch (err) {
      pushLog("error", `Verification failed: ${String(err)}`);
    } finally {
      setVerifying(false);
    }
  }

  const filteredQueue = useMemo(() => {
    if (!scanReport) return [];
    const q = queueSearch.trim().toLowerCase();
    return scanReport.pending_entries.filter((item) => {
      if (queueTypeFilter !== "ALL" && item.asset_type !== queueTypeFilter) return false;
      if (q && !item.remote_path.toLowerCase().includes(q)) return false;
      return true;
    });
  }, [scanReport, queueSearch, queueTypeFilter]);

  const insufficientSpace = Boolean(
    scanReport && diskSpace && scanReport.pending_bytes > diskSpace.availableBytes
  );

  const iosReady = Boolean(
    (diagnostics?.usb.usbmuxd_usb_devices ?? 0) > 0 ||
      (diagnostics?.usb.embedded_rusbmux_enabled && (diagnostics?.usb.embedded_usb_devices ?? 0) > 0)
  );
  const adbCount = diagnostics?.android.adb_device_count ?? 0;
  const androidReady = Boolean((diagnostics?.android.ready_device_count ?? 0) > 0 || adbCount > 0);
  const androidChargingOnly = Boolean(diagnostics?.android.needs_file_transfer_mode && adbCount === 0);
  const anyHardwareReady = iosReady || androidReady;

  const hardwareStatusText = syncing
    ? "Transferring"
    : scanning
    ? "Scanning"
    : androidChargingOnly
    ? "Android Charging Only"
    : androidReady && iosReady
    ? "iOS + Android Ready"
    : (diagnostics?.android.ready_device_count ?? 0) > 0
    ? `${deviceModelName(connectedDevice) ?? "Android phone"} connected`
    : adbCount > 0
    ? `${deviceModelName(connectedDevice) ?? "Android phone"} connected`
    : iosReady
    ? `${deviceModelName(connectedDevice) ?? "iPhone"} connected`
    : "Waiting for USB";

  const showAndroidControls =
    preferredPlatform === "android" ||
    preferredPlatform === "android_adb" ||
    connectedDevice?.platform === "ANDROID" ||
    (diagnostics?.android?.mtp_device_count ?? 0) > 0 ||
    adbCount > 0;

  // Desktop keyboard shortcuts: Ctrl+1..7 switch screens
  useEffect(() => {
    const tabs: ActiveTab[] = ["backup", "library", "wifi", "verify", "history", "settings", "about"];
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key >= "1" && e.key <= "7") {
        e.preventDefault();
        setTab(tabs[Number(e.key) - 1]);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const navItems = [
    { id: "backup", label: t.backup, icon: ScanSearch },
    { id: "library", label: t.library, icon: Images },
    { id: "wifi", label: t.wifi, icon: Wifi },
    { id: "verify", label: t.verify, icon: ShieldCheck },
    { id: "history", label: t.history, icon: History },
    { id: "settings", label: t.settings, icon: Settings },
  ] as const;
  const model = deviceModelName(connectedDevice);
  const pct = progress && progress.total_files > 0 ? Math.min(100, Math.round((progress.file_index / progress.total_files) * 100)) : 0;

  return (
    <div className="h-screen w-screen overflow-hidden bg-[#F3F7FA] text-[#0A2540] flex">
      {showOnboarding && <Onboarding destPath={destPath} onDone={finishOnboarding} onWifi={() => { finishOnboarding(); setTab("wifi"); }} />}
      <aside className="w-[232px] shrink-0 h-full bg-[#0A2540] text-white flex flex-col px-4 py-5">
        <div className="flex items-center gap-3 px-1">
          <img src="/app-icon.png" alt="" className="h-10 w-10 rounded-xl bg-white object-contain p-0.5" />
          <div>
            <div className="font-bold leading-tight">DirectSync</div>
            <div className="text-[11px] text-[#9DB8CC]">v{APP_VERSION} · {t.noCloud}</div>
          </div>
        </div>
        <nav className="mt-8 space-y-1">
          {navItems.map((item) => {
            const Icon = item.icon; const active = tab === item.id;
            return (
              <button key={item.id} type="button" onClick={() => setTab(item.id)}
                className={`w-full flex items-center gap-3 rounded-xl px-3 py-2.5 text-sm font-medium transition ${active ? "bg-[#0D9488] text-white" : "text-[#C7DCEC] hover:bg-white/10"}`}>
                <Icon className="h-[18px] w-[18px]" />{item.label}
                {item.id === "wifi" && wifiStatus?.running && <span className="ml-auto h-2 w-2 rounded-full bg-[#5EEAD4]" />}
              </button>
            );
          })}
        </nav>
        <div className="mt-auto space-y-3">
          <div className="rounded-2xl bg-white/10 p-3.5">
            <div className="flex items-center gap-2 text-sm font-semibold">
              <Smartphone className="h-4 w-4 text-[#5EEAD4]" />
              <span className="truncate">{connectedDevice ? connectedDevice.display_name : "No phone yet"}</span>
            </div>
            <div className="mt-1 text-xs text-[#B9D2E4]">
              {connectedDevice ? [model, connectedDevice.product_version ? (connectedDevice.platform === "IOS" ? `iOS ${connectedDevice.product_version}` : connectedDevice.product_version) : null].filter(Boolean).join(" · ") : "Plug in by USB or use Wi-Fi"}
            </div>
            <div className="mt-2 flex items-center gap-1.5 text-xs text-[#B9D2E4]">
              <span className={`h-2 w-2 rounded-full ${anyHardwareReady ? "bg-[#5EEAD4]" : "bg-[#7A93A8]"}`} />{hardwareStatusText}
              <button type="button" onClick={() => void refreshDiagnostics()} className="ml-auto p-1 hover:text-white" title="Refresh"><RefreshCw className={`h-3.5 w-3.5 ${diagLoading ? "animate-spin" : ""}`} /></button>
            </div>
          </div>
          <label className="flex items-center gap-2 rounded-xl px-3 py-2 text-sm text-[#C7DCEC]"><span>{t.language}</span>
            <select aria-label={t.language} value={locale} onChange={(e) => setLocale(e.target.value as Locale)} className="ml-auto rounded-lg bg-white/10 px-2 py-1 text-sm text-white [&>option]:text-[#0A2540]">
              {LOCALES.map((l) => <option key={l.id} value={l.id}>{l.label}</option>)}
            </select></label>
          <button type="button" onClick={() => setTheme(theme === "light" ? "dark" : "light")} className="w-full flex items-center gap-2 rounded-xl px-3 py-2 text-sm text-[#C7DCEC] hover:bg-white/10">
            {theme === "light" ? <Moon className="h-4 w-4" /> : <Sun className="h-4 w-4" />}{theme === "light" ? t.darkMode : t.lightMode}
          </button>
        </div>
      </aside>

      <div className="flex-1 min-w-0 min-h-0 flex flex-col">
        <header className="shrink-0 px-8 pt-7 pb-4 flex items-start justify-between gap-4">
          <div>
            <h2 className="text-[26px] font-bold tracking-tight">{t.titles[tab][0]}</h2>
            <p className="text-sm text-[#47617A] mt-0.5">{t.titles[tab][1]}</p>
          </div>
          <button type="button" onClick={() => setTab("about")} className="rounded-full border border-[#D7E3EC] bg-white p-2 text-[#47617A]" title="About DirectSync"><Info className="h-4 w-4" /></button>
        </header>
        <main className="flex-1 min-h-0 overflow-y-auto px-8 pb-8">
          {tab === "backup" && (
            <div className="mx-auto max-w-[760px] space-y-4">
              <section className="rounded-3xl border border-[#D7E3EC] bg-white p-6 shadow-[0_2px_12px_rgba(10,37,64,0.05)]">
                <div className="flex items-center gap-4">
                  <div className="h-16 w-16 rounded-2xl bg-[#0A2540] flex items-center justify-center shrink-0"><Smartphone className="h-8 w-8 text-[#5EEAD4]" /></div>
                  <div className="min-w-0 flex-1">
                    <div className="text-lg font-bold truncate">{connectedDevice ? connectedDevice.display_name : "Connect your phone"}</div>
                    <div className="text-sm text-[#47617A]">
                      {connectedDevice ? [model, connectedDevice.product_version ? (connectedDevice.platform === "IOS" ? `iOS ${connectedDevice.product_version}` : connectedDevice.product_version) : null, hardwareStatusText].filter(Boolean).join(" · ")
                        : androidChargingOnly ? "Phone is charging only — tap “File transfer” on it." : "Plug in with a USB cable and unlock it, or send over Wi-Fi."}
                    </div>
                    <div className="mt-1 text-sm font-medium text-[#0D9488]">
                      {syncing && progress ? `Copying ${progress.file_index.toLocaleString()} of ${progress.total_files.toLocaleString()}${progress.eta_seconds ? ` — about ${Math.max(1, Math.round(progress.eta_seconds / 60))} min left` : ""}`
                        : scanReport ? scanReport.pending_files > 0 ? `${scanReport.pending_files.toLocaleString()} new items · ${formatBytes(scanReport.pending_bytes)} to copy` : "All backed up ✓ Nothing new on this phone."
                        : history[0] ? `Last backup ${new Date(history[0].completed_at ?? history[0].started_at).toLocaleDateString()} · ${history[0].files_transferred.toLocaleString()} copied${history[0].files_failed ? ` · ${history[0].files_failed} failed` : " · all good ✓"}`
                        : "Your first backup takes a few minutes."}
                    </div>
                  </div>
                  <button type="button" onClick={() => void handleScan()} disabled={scanning || syncing} className="shrink-0 rounded-xl border border-[#C3D4E2] px-4 py-2.5 text-sm font-semibold hover:bg-[#F3F7FA] disabled:opacity-50">
                    {scanning ? "Checking…" : "Check phone"}
                  </button>
                </div>
                {(syncing || scanning) && (
                  <div className="mt-5">
                    <div className="h-2.5 rounded-full bg-[#E6EFF5] overflow-hidden"><div className="h-full rounded-full bg-[#0D9488] transition-all" style={{ width: `${scanning ? 30 : Math.max(3, pct)}%` }} /></div>
                    <div className="mt-1.5 text-xs text-[#47617A] truncate">{scanning ? `Looking through your phone${scanProgress ? ` — ${scanProgress.discovered_files.toLocaleString()} found` : ""}…` : progress?.current_file ?? "Starting…"}</div>
                  </div>
                )}
                {pausedBackup && !syncing && (
                  <div className="mt-5 rounded-2xl bg-[#F3F7FA] p-4 text-sm">Backup paused — safe to unplug. <b>{pausedBackup.filesTransferred.toLocaleString()} copied</b> so far; Resume picks up where it left off.</div>
                )}
              </section>

              <section className="rounded-3xl border border-[#D7E3EC] bg-white p-6 space-y-5 shadow-[0_2px_12px_rgba(10,37,64,0.05)]">
                <div>
                  <label className="text-sm font-semibold">Save to</label>
                  <div className="mt-2 flex gap-2">
                    <input value={destPath} spellCheck={false} onChange={(e) => setDestPath(e.target.value)} className="flex-1 min-w-0 rounded-xl border border-[#C3D4E2] bg-[#F3F7FA] px-3.5 py-2.5 text-sm font-mono focus:border-[#0D9488] focus:outline-none" />
                    <button type="button" onClick={() => void handleBrowse()} className="rounded-xl border border-[#C3D4E2] px-4 text-sm font-semibold hover:bg-[#F3F7FA]">Change…</button>
                    <button type="button" onClick={() => void openBackupFolder(effectiveDestPath).catch((e) => pushLog("error", String(e)))} className="rounded-xl border border-[#C3D4E2] px-3 hover:bg-[#F3F7FA]" title="Open folder"><FolderOpen className="h-4 w-4" /></button>
                  </div>
                  <div className="mt-1.5 text-xs text-[#47617A]">{diskSpace ? `${formatBytes(diskSpace.availableBytes)} free on this drive · ` : ""}{useDeviceSubfolder && connectedDevice ? `Photos go to ${effectiveDestPath}` : "A folder named after your phone is created inside."}{insufficientSpace ? " Not enough space for everything new." : ""}</div>
                </div>
                <Toggle label="Skip screenshots" hint="Leave screenshots and screen recordings on the phone" checked={excludeScreenshots} onChange={setExcludeScreenshots} />
                <Toggle label="Separate folder for this phone" hint="Keeps family phones' photos apart" checked={useDeviceSubfolder} onChange={setUseDeviceSubfolder} />
                <details className="border-t border-[#D7E3EC] pt-3">
                  <summary className="cursor-pointer text-sm font-semibold text-[#47617A]">More options</summary>
                  <div className="mt-4 grid grid-cols-1 sm:grid-cols-2 gap-4 text-sm">
                    <label className="block">Organise photos by
                      <select value={folderPattern} onChange={(e) => setFolderPattern(e.target.value as FolderPattern)} className="mt-1 w-full rounded-xl border border-[#C3D4E2] bg-[#F3F7FA] px-3 py-2"><option value="YYYY/MM - Month/DD">Year / Month / Day</option><option value="YYYY/YYYY-MM-DD">Year / Date</option><option value="YYYYMMDD_HHMMSS_OriginalName">One flat folder</option></select></label>
                    <label className="block">iPhone photo format
                      <select value={transcodeMode} onChange={(e) => setTranscodeMode(e.target.value as TranscodeMode)} className="mt-1 w-full rounded-xl border border-[#C3D4E2] bg-[#F3F7FA] px-3 py-2"><option value="KEEP_ORIGINAL">Keep original (HEIC)</option><option value="DUAL_KEEP">Keep original + JPG</option><option value="CONVERT_OR_REMUX">Convert to JPG</option></select></label>
                    <label className="block">Only photos taken after
                      <input type="date" value={afterDate} onChange={(e) => setAfterDate(e.target.value)} className="mt-1 w-full rounded-xl border border-[#C3D4E2] bg-[#F3F7FA] px-3 py-2" /></label>
                    <label className="block">Phone type
                      <select value={preferredPlatform} onChange={(e) => setPreferredPlatform(e.target.value as PreferredPlatform)} className="mt-1 w-full rounded-xl border border-[#C3D4E2] bg-[#F3F7FA] px-3 py-2"><option value="auto">Detect automatically</option><option value="ios">iPhone</option><option value="android">Android</option></select></label>
                  </div>
                  <div className="mt-4 space-y-3">
                    <Toggle label="Copy everything again" hint="Ignore what's already backed up" checked={forceFull} onChange={setForceFull} />
                    <Toggle label="Motion Photos" hint="Also save the short clip inside Android Motion Photos" checked={extractMotionPhotos} onChange={setExtractMotionPhotos} />
                  </div>
                  {showAndroidControls && (
                    <div className="mt-4 flex flex-wrap items-center gap-2 text-sm"><span className="text-[#47617A]">Android folders:</span>
                      {["/DCIM", "/Pictures", "/Movies"].map((r) => <button key={r} type="button" onClick={() => toggleAndroidRoot(r)} className={`rounded-lg px-2.5 py-1 font-mono text-xs border ${androidRoots.includes(r) ? "bg-[#0A2540] text-white border-[#0A2540]" : "border-[#C3D4E2] text-[#47617A]"}`}>{r}</button>)}
                    </div>
                  )}
                  <div className="mt-4 flex flex-wrap gap-2">
                    <button type="button" onClick={() => void handlePairDevice()} className="rounded-xl border border-[#C3D4E2] px-3.5 py-2 text-sm font-medium hover:bg-[#F3F7FA]">Trust this computer</button>
                    <button type="button" onClick={() => void handleUsbSetup()} className="rounded-xl border border-[#C3D4E2] px-3.5 py-2 text-sm font-medium hover:bg-[#F3F7FA]">Fix USB connection</button>
                    <button type="button" onClick={() => setTab("wifi")} className="rounded-xl border border-[#C3D4E2] px-3.5 py-2 text-sm font-medium hover:bg-[#F3F7FA]">No cable? Use Wi-Fi</button>
                  </div>
                </details>
              </section>

              {syncing ? (
                <div className="flex gap-3">
                  <button type="button" onClick={() => void handlePauseSync()} disabled={pausing || cancelling} className="flex-1 rounded-2xl bg-[#0A2540] py-4 text-base font-bold text-white disabled:opacity-50">{pausing ? "Pausing…" : "Pause"}</button>
                  <button type="button" onClick={() => void handleCancelSync()} disabled={cancelling} className="rounded-2xl border border-[#C3D4E2] bg-white px-6 text-base font-semibold disabled:opacity-50">{cancelling ? "Stopping…" : "Cancel"}</button>
                </div>
              ) : pausedBackup ? (
                <div className="flex gap-3">
                  <button type="button" onClick={() => void handleResumeSync()} className="flex-1 rounded-2xl bg-[#0D9488] py-4 text-lg font-bold text-white hover:bg-[#0F766E]">Resume backup</button>
                  <button type="button" onClick={handleDiscardPause} className="rounded-2xl border border-[#C3D4E2] bg-white px-6 font-semibold">Discard</button>
                </div>
              ) : (
                <button type="button" onClick={() => void handleSync()} disabled={scanning} className="w-full rounded-2xl bg-[#0D9488] py-4 text-lg font-bold text-white shadow-[0_6px_20px_rgba(13,148,136,0.35)] hover:bg-[#0F766E] disabled:opacity-50">{t.backUpNow}</button>
              )}
              <p className="text-center text-xs text-[#7A93A8]">Photos stay on this PC. Nothing is uploaded, nothing is deleted from your phone.</p>

              <details className="rounded-3xl border border-[#D7E3EC] bg-white p-5">
                <summary className="cursor-pointer text-sm font-semibold text-[#47617A]">Details — activity &amp; what's waiting</summary>
                <div className="mt-4 space-y-4">
                  <LiveMonitor syncing={syncing} paused={Boolean(pausedBackup) && !syncing} progress={progress} logs={logs} onExportLog={() => void handleExportLog()} />
                  {scanReport && scanReport.pending_entries.length > 0 && <StorageBreakdown entries={scanReport.pending_entries} />}
                  {scanReport && (
                    <div className="max-h-64 overflow-y-auto rounded-2xl border border-[#D7E3EC]">
                      <table className="w-full text-left text-xs"><tbody className="divide-y divide-[#D7E3EC]/60">
                        {filteredQueue.slice(0, 200).map((item) => (
                          <tr key={item.remote_path}><td className="px-4 py-2 font-mono truncate max-w-[420px]">{item.remote_path}</td><td className="px-3 py-2 text-[#47617A]">{item.asset_type}</td><td className="px-3 py-2 font-mono text-[#47617A]">{formatBytes(item.file_size)}</td></tr>
                        ))}
                        {filteredQueue.length === 0 && <tr><td className="px-4 py-6 text-center text-[#7A93A8]">Nothing waiting — all backed up.</td></tr>}
                      </tbody></table>
                    </div>
                  )}
                </div>
              </details>
            </div>
          )}

          {tab === "library" && (
            <div className="space-y-4">
              {useDeviceSubfolder && !connectedDevice && deviceSubfolders.length > 0 && (
                <div className="flex flex-wrap items-center justify-between gap-2 rounded-2xl border border-[#D7E3EC] bg-white px-5 py-3 shadow-[0_1px_2px_rgba(10,37,64,0.04)]">
                  <span className="text-xs font-medium text-[#47617A]">
                    Viewing device backup folder:{" "}
                    <code className="font-mono text-[#0A2540]">{effectiveDestPath}</code>
                  </span>
                  <select
                    value={selectedDeviceFolder ?? ""}
                    onChange={(e) => setSelectedDeviceFolder(e.target.value || null)}
                    className="rounded-xl border border-[#C3D4E2] bg-[#F3F7FA] px-3 py-1.5 text-xs font-mono text-[#0A2540] focus:border-[#0A2540] focus:outline-none"
                    title="Select backed-up device folder"
                  >
                    {deviceSubfolders.map((folder) => (
                      <option key={folder} value={folder}>
                        {folder}
                      </option>
                    ))}
                  </select>
                </div>
              )}
              <LibraryPage destPath={effectiveDestPath} onLog={pushLog} />
            </div>
          )}

          {tab === "verify" && (
            <section className="rounded-2xl border border-[#D7E3EC] bg-white p-6 space-y-5 shadow-[0_1px_2px_rgba(10,37,64,0.04)]">
              <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
                <div>
                  <h3 className="text-base font-semibold text-[#0A2540]">
                    BLAKE3 Backup Integrity Audit
                  </h3>
                  <p className="text-xs text-[#47617A] mt-1">
                    Re-hashes every committed file under{" "}
                    <code className="font-mono text-[#0A2540]">{effectiveDestPath}</code> against its SQLite
                    BLAKE3 digest.
                  </p>
                </div>
                <div className="flex flex-wrap items-center gap-2">
                  {useDeviceSubfolder && !connectedDevice && deviceSubfolders.length > 0 && (
                    <select
                      value={selectedDeviceFolder ?? ""}
                      onChange={(e) => setSelectedDeviceFolder(e.target.value || null)}
                      className="rounded-xl border border-[#C3D4E2] bg-[#F3F7FA] px-3 py-2 text-xs font-mono text-[#0A2540] focus:border-[#0A2540] focus:outline-none"
                      title="Select backed-up device folder to verify"
                    >
                      {deviceSubfolders.map((folder) => (
                        <option key={folder} value={folder}>
                          {folder}
                        </option>
                      ))}
                    </select>
                  )}
                  <button
                    type="button"
                    onClick={() => void handleVerify()}
                    disabled={verifying}
                    className="inline-flex items-center gap-2 rounded-xl bg-[#0D9488] px-4 py-2.5 text-xs font-semibold text-white hover:bg-[#0F766E] transition disabled:opacity-50"
                  >
                    <ShieldCheck className="h-4 w-4" />
                    {verifying ? "Verifying..." : "Run BLAKE3 Audit"}
                  </button>
                </div>
              </div>

              {verifyReport ? (
                <div className="space-y-4">
                  <div className="grid grid-cols-1 gap-4 sm:grid-cols-3">
                    <div className="rounded-xl border border-[#D7E3EC] bg-[#F3F7FA] p-4">
                      <div className="text-xs text-[#47617A]">Checked Assets</div>
                      <div className="mt-1 font-mono tabular-nums text-2xl font-bold text-[#0A2540]">
                        {verifyReport.total_checked}
                      </div>
                    </div>
                    <div className="rounded-xl border border-[#0A2540]/20 bg-[#0A2540] p-4">
                      <div className="text-xs text-[#7A93A8]">Verified Valid</div>
                      <div className="mt-1 font-mono tabular-nums text-2xl font-bold text-[#F3F7FA] flex items-center gap-2">
                        <CheckCircle2 className="h-5 w-5 text-[#0D9488]" />
                        {verifyReport.valid_files}
                      </div>
                    </div>
                    <div className="rounded-xl border border-[#0D9488]/30 bg-[#0D9488]/10 p-4">
                      <div className="text-xs text-[#9F1239]">Missing / Corrupted</div>
                      <div className="mt-1 font-mono tabular-nums text-2xl font-bold text-[#0D9488]">
                        {verifyReport.missing_files.length + verifyReport.corrupted_files.length}
                      </div>
                    </div>
                  </div>

                  {verifyReport.missing_files.length + verifyReport.corrupted_files.length > 0 && (
                    <div className="rounded-2xl border border-[#0D9488]/30 bg-[#0D9488]/5 p-4 flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
                      <div className="text-xs text-[#47617A] min-w-0">
                        <div className="font-semibold text-[#0A2540]">
                          Affected Files Detected (ready for targeted re-transfer)
                        </div>
                        <div className="mt-1 font-mono truncate">
                          {[...verifyReport.missing_files, ...verifyReport.corrupted_files]
                            .slice(0, 5)
                            .join(", ")}
                        </div>
                      </div>
                      <button
                        type="button"
                        onClick={() => void handleRequeueBroken()}
                        disabled={requeueing}
                        className="shrink-0 inline-flex items-center gap-1.5 rounded-xl bg-[#0A2540] px-3.5 py-2 text-xs font-semibold text-[#F3F7FA] hover:bg-[#12365C] transition disabled:opacity-50"
                      >
                        <RotateCcw className="h-3.5 w-3.5 text-[#0D9488]" />
                        {requeueing ? "Re-queuing..." : "Re-queue Missing / Corrupted"}
                      </button>
                    </div>
                  )}

                  {safeToClear && safeToClear.integrity_clean && safeToClear.verified_files > 0 && (
                    <div className="rounded-2xl border border-[#D7E3EC] bg-[#F3F7FA] p-4 space-y-2">
                      <div className="flex flex-wrap items-center justify-between gap-2">
                        <div className="flex items-center gap-2 text-xs font-semibold text-[#0A2540]">
                          <CheckCircle2 className="h-4 w-4 text-emerald-600" />
                          <span>Verified Safe-to-Clear Coverage Summary</span>
                        </div>
                        <span className="font-mono text-xs font-semibold text-[#0A2540]">
                          {safeToClear.verified_files} files · {formatBytes(safeToClear.verified_bytes)}
                        </span>
                      </div>
                      <p className="text-[11px] text-[#47617A]">
                        Every listed file matched its BLAKE3 hash on disk
                        {safeToClear.earliest_captured_date && safeToClear.latest_captured_date
                          ? ` (${safeToClear.earliest_captured_date} through ${safeToClear.latest_captured_date})`
                          : ""}
                        . You can safely review and free older space on your phone for this verified window.
                      </p>
                      <div className="flex flex-wrap gap-1.5 pt-1">
                        {safeToClear.by_device.map((dev) => (
                          <span
                            key={dev.key}
                            className="rounded-md border border-[#D7E3EC] bg-white px-2 py-0.5 font-mono text-[10px] text-[#0A2540]"
                          >
                            {dev.key}: {dev.files} files ({formatBytes(dev.bytes)})
                          </span>
                        ))}
                      </div>
                    </div>
                  )}
                </div>
              ) : (
                <div className="rounded-xl border border-dashed border-[#C3D4E2] bg-[#F3F7FA] p-8 text-center text-xs text-[#47617A]">
                  Click <strong>Run BLAKE3 Audit</strong> to verify every backed-up photo and video
                  against stored checksums.
                </div>
              )}
            </section>
          )}

          {tab === "wifi" && (
            <WifiSyncPanel
              status={wifiStatus}
              busy={wifiBusy}
              firewall={firewallStatus}
              firewallBusy={firewallBusy}
              onStart={() => void handleStartWifi()}
              onStop={() => void handleStopWifi()}
              onRotateToken={() => void handleRotateWifiToken()}
              onAllowFirewall={() => void handleAllowFirewall()}
              onOpenSettings={() => setTab("settings")}
            />
          )}

          {tab === "history" && (
            <section className="rounded-2xl border border-[#D7E3EC] bg-white overflow-hidden shadow-[0_1px_2px_rgba(10,37,64,0.04)]">
              <div className="px-5 py-3.5 border-b border-[#D7E3EC] flex items-center justify-between">
                <div>
                  <h3 className="text-sm font-semibold text-[#0A2540]">Recent Sync Sessions</h3>
                  <p className="text-[11px] text-[#47617A]">
                    Recorded in <code className="font-mono">{effectiveDestPath}\directsync.db</code>
                  </p>
                </div>
                <div className="flex flex-wrap items-center gap-2">
                  {useDeviceSubfolder && !connectedDevice && deviceSubfolders.length > 0 && (
                    <select
                      value={selectedDeviceFolder ?? ""}
                      onChange={(e) => setSelectedDeviceFolder(e.target.value || null)}
                      className="rounded-xl border border-[#C3D4E2] bg-[#F3F7FA] px-2.5 py-1.5 text-xs font-mono text-[#0A2540] focus:border-[#0A2540] focus:outline-none"
                      title="Select backed-up device folder"
                    >
                      {deviceSubfolders.map((folder) => (
                        <option key={folder} value={folder}>
                          {folder}
                        </option>
                      ))}
                    </select>
                  )}
                  <button
                    type="button"
                    onClick={() => void refreshHistory()}
                    className="inline-flex items-center gap-1.5 rounded-xl border border-[#C3D4E2] bg-[#F3F7FA] px-3 py-1.5 text-xs font-medium text-[#0A2540] hover:bg-[#E6EFF5]"
                  >
                    <RefreshCw className="h-3.5 w-3.5 text-[#0D9488]" />
                    Refresh
                  </button>
                </div>
              </div>
              <div className="overflow-x-auto">
                <table className="w-full text-left text-xs">
                  <thead className="bg-[#F3F7FA] text-[#47617A] border-b border-[#D7E3EC]">
                    <tr>
                      <th className="px-5 py-2.5 font-medium">Started</th>
                      <th className="px-4 py-2.5 font-medium">Platform</th>
                      <th className="px-4 py-2.5 font-medium">Transport</th>
                      <th className="px-4 py-2.5 font-medium">Status</th>
                      <th className="px-4 py-2.5 font-medium">Transferred</th>
                      <th className="px-4 py-2.5 font-medium">Skipped</th>
                      <th className="px-4 py-2.5 font-medium">Volume</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-[#D7E3EC]/60">
                    {history.length === 0 ? (
                      <tr>
                        <td colSpan={7} className="px-5 py-10 text-center text-[#7A93A8]">
                          No sync sessions recorded in {destPath} yet.
                        </td>
                      </tr>
                    ) : (
                      history.map((s) => (
                        <tr
                          key={s.session_id}
                          onClick={() => setSelectedSession(s)}
                          className={`cursor-pointer hover:bg-[#F3F7FA] ${
                            selectedSession?.session_id === s.session_id ? "bg-[#F3F7FA]" : ""
                          }`}
                        >
                          <td className="px-5 py-3 text-[#47617A] whitespace-nowrap">
                            {new Date(s.started_at).toLocaleString()}
                          </td>
                          <td className="px-4 py-3">
                            <span className="inline-flex items-center gap-1 rounded-md border border-[#D7E3EC] bg-[#F3F7FA] px-2 py-0.5 font-mono text-[10px] font-semibold text-[#0A2540]">
                              <Smartphone className="h-2.5 w-2.5 text-[#0D9488]" />
                              {s.platform ?? "UNKNOWN"}
                            </span>
                          </td>
                          <td className="px-4 py-3 font-mono text-[#47617A]">{s.transport_mode}</td>
                          <td className="px-4 py-3 font-mono font-semibold text-[#0A2540]">
                            {s.status}
                          </td>
                          <td className="px-4 py-3 font-mono tabular-nums text-[#0A2540]">
                            {s.files_transferred}
                          </td>
                          <td className="px-4 py-3 font-mono tabular-nums text-[#47617A]">
                            {s.files_skipped}
                          </td>
                          <td className="px-4 py-3 font-mono tabular-nums text-[#0A2540]">
                            {formatBytes(s.bytes_transferred)}
                          </td>
                        </tr>
                      ))
                    )}
                  </tbody>
                </table>
              </div>
              {selectedSession && (
                <div className="border-t border-[#D7E3EC] bg-[#F3F7FA] px-5 py-4 space-y-2">
                  <div className="flex items-center justify-between">
                    <div className="text-xs font-semibold text-[#0A2540]">
                      Session Details ·{" "}
                      <code className="font-mono text-[#47617A]">{selectedSession.session_id}</code>
                    </div>
                    <button
                      type="button"
                      onClick={() => setSelectedSession(null)}
                      className="rounded-lg p-1 text-[#47617A] hover:bg-white hover:text-[#0A2540]"
                      aria-label="Close Session Details"
                    >
                      <X className="h-3.5 w-3.5" />
                    </button>
                  </div>
                  <div className="grid grid-cols-2 gap-3 sm:grid-cols-4 text-[11px]">
                    <div>
                      <span className="text-[#47617A]">Device UDID: </span>
                      <span className="font-mono text-[#0A2540]">{selectedSession.device_udid}</span>
                    </div>
                    <div>
                      <span className="text-[#47617A]">Completed: </span>
                      <span className="font-mono text-[#0A2540]">
                        {selectedSession.completed_at
                          ? new Date(selectedSession.completed_at).toLocaleString()
                          : "In Progress"}
                      </span>
                    </div>
                    <div>
                      <span className="text-[#47617A]">Failed Files: </span>
                      <span className="font-mono text-[#0D9488]">{selectedSession.files_failed}</span>
                    </div>
                    <div>
                      <span className="text-[#47617A]">Volume: </span>
                      <span className="font-mono text-[#0A2540]">
                        {formatBytes(selectedSession.bytes_transferred)}
                      </span>
                    </div>
                  </div>
                </div>
              )}
            </section>
          )}

          {tab === "settings" && (
            <div className="mx-auto max-w-[760px] space-y-4">
            <SettingsPage
              destPath={destPath}
              folderPattern={folderPattern}
              transcodeMode={transcodeMode}
              excludeScreenshots={excludeScreenshots}
              extractMotionPhotos={extractMotionPhotos}
              forceFull={forceFull}
              afterDate={afterDate}
              androidRoots={androidRoots}
              minimizeToTray={minimizeToTray}
              launchAtLogin={launchAtLogin}
              autoSyncOnUsb={autoSyncOnUsb}
              autoStartWifi={autoStartWifi}
              useDeviceSubfolder={useDeviceSubfolder}
              theme={theme}
              mirrorDestPath={mirrorDestPath}
              weeklyVerifyEnabled={weeklyVerifyEnabled}
              windowsToastsEnabled={windowsToastsEnabled}
              lastVerifyAt={lastVerifyAt}
              connectedDevice={connectedDevice}
              deviceProfiles={deviceProfiles}
              diskSpace={diskSpace}
              firewall={firewallStatus}
              firewallBusy={firewallBusy}
              cleaningTemp={cleaningTemp}
              syncing={syncing}
              diagnostics={diagnostics}
              diagLoading={diagLoading}
              settingUpUsb={settingUpUsb}
              pairingUsb={pairingUsb}
              installingFfmpeg={installingFfmpeg}
              onChangeDestPath={setDestPath}
              onBrowseDest={() => void handleBrowse()}
              onOpenDestFolder={() =>
                void openBackupFolder(effectiveDestPath).catch((e) => pushLog("error", String(e)))
              }
              onChangeFolderPattern={setFolderPattern}
              onChangeTranscodeMode={setTranscodeMode}
              onToggleExcludeScreenshots={setExcludeScreenshots}
              onToggleExtractMotionPhotos={setExtractMotionPhotos}
              onToggleForceFull={setForceFull}
              onChangeAfterDate={setAfterDate}
              onToggleAndroidRoot={toggleAndroidRoot}
              onCleanupTemp={() => void handleCleanupTemp()}
              onToggleTray={(next) => void handleToggleTray(next)}
              onToggleAutostart={(next) => void handleToggleAutostart(next)}
              onToggleAutoSyncOnUsb={setAutoSyncOnUsb}
              onToggleAutoStartWifi={setAutoStartWifi}
              onChangeTheme={setTheme}
              onChangeMirrorDestPath={setMirrorDestPath}
              onBrowseMirrorDest={() => void handleBrowseMirror()}
              onToggleWeeklyVerify={setWeeklyVerifyEnabled}
              onToggleWindowsToasts={setWindowsToastsEnabled}
              onToggleUseDeviceSubfolder={setUseDeviceSubfolder}
              onSaveCurrentDeviceProfile={handleSaveCurrentDeviceProfile}
              onRemoveDeviceProfile={handleRemoveDeviceProfile}
              onAllowFirewall={() => void handleAllowFirewall()}
              onRefreshDiagnostics={() => void refreshDiagnostics()}
              onSetupUsb={() => void handleUsbSetup()}
              onPairDevice={() => void handlePairDevice()}
              onInstallFfmpeg={() => void handleInstallFfmpeg()}
            />
            <FamilyProfiles profiles={deviceProfiles} folders={deviceSubfolders} selectedFolder={selectedDeviceFolder}
              connectedName={connectedDevice?.display_name ?? null}
              onSelectFolder={setSelectedDeviceFolder} onSaveCurrent={handleSaveCurrentDeviceProfile}
              onRename={(udid, name) => setDeviceProfiles((prev) => prev[udid] ? { ...prev, [udid]: { ...prev[udid], displayName: name } } : prev)}
              onRemove={handleRemoveDeviceProfile} onOpenLibrary={() => setTab("library")} />
            <UpdateCheck />
            <Enhancements destPath={effectiveDestPath} history={history} freeBytes={diskSpace?.availableBytes ?? null}
              autoSyncOnUsb={autoSyncOnUsb} setAutoSyncOnUsb={setAutoSyncOnUsb}
              autoStartWifi={autoStartWifi} setAutoStartWifi={setAutoStartWifi}
              weeklyVerify={weeklyVerifyEnabled} setWeeklyVerify={setWeeklyVerifyEnabled}
              onVerify={() => setTab("verify")} onWifi={() => setTab("wifi")}
              safeVerifiedBytes={safeToClear?.integrity_clean ? safeToClear.verified_bytes : null} />
            <PrivacyVault destPath={effectiveDestPath} history={history} />
            </div>
          )}

          {tab === "about" && (
            <AboutPage
              diagnostics={diagnostics}
              destPath={effectiveDestPath}
              onNavigate={(target) => setTab(target)}
            />
          )}
        </main>
      </div>

      {toastBanner && (
        <div className="fixed bottom-5 right-5 z-50 max-w-sm rounded-2xl border border-[#D7E3EC] bg-[#0A2540] px-4 py-3 text-[#F3F7FA] shadow-xl flex items-start gap-3">
          <CheckCircle2 className="h-4 w-4 text-[#0D9488] shrink-0 mt-0.5" />
          <div className="min-w-0 flex-1">
            <div className="text-xs font-semibold">{toastBanner.title}</div>
            <div className="text-[11px] text-[#D6D3D1] mt-0.5 leading-snug">
              {toastBanner.body}
            </div>
          </div>
          <button
            type="button"
            onClick={() => setToastBanner(null)}
            className="text-[#7A93A8] hover:text-white"
            aria-label="Dismiss notification"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      )}
    </div>
  );
}

export default App;
