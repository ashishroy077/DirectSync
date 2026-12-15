import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  AlertTriangle,
  CheckCircle2,
  Cpu,
  ExternalLink,
  FolderOpen,
  HardDrive,
  History,
  Images,
  Info,
  Link2,
  Moon,
  Pause,
  Play,
  RefreshCw,
  RotateCcw,
  ScanSearch,
  Search,
  Settings,
  ShieldCheck,
  Sliders,
  Smartphone,
  Sparkles,
  Square,
  Sun,
  Usb,
  Wifi,
  Wrench,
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

const PAGE_META: Record<ActiveTab, { title: string; subtitle: string }> = {
  backup: {
    title: "Backup & Scan",
    subtitle: "Deterministic USB media discovery, atomic .part staging, and incremental delta backup.",
  },
  library: {
    title: "Backed-Up Library",
    subtitle: "Search verified photos, RAWs, Motion Photos, and videos stored on disk.",
  },
  wifi: {
    title: "Wi-Fi Drop",
    subtitle: "Scan QR code or drop entire folders from iPhone Safari, Shortcuts, or Android Chrome.",
  },
  verify: {
    title: "Verify Integrity",
    subtitle: "Cryptographic BLAKE3 audit across committed destination files and SQLite records.",
  },
  history: {
    title: "Session History",
    subtitle: "Complete local audit log of USB and Wi-Fi backup runs across iOS and Android.",
  },
  settings: {
    title: "Settings & Hardware",
    subtitle: "Configure destination routing, device profiles, automation, and USB diagnostics.",
  },
  about: {
    title: "About DirectSync",
    subtitle: "Architecture overview, runtime versions, and zero-bloat transport specifications.",
  },
};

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

export function App() {
  const [tab, setTab] = useState<ActiveTab>("backup");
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
  const [mirrorDestPath, setMirrorDestPath] = useState("");
  const [weeklyVerifyEnabled, setWeeklyVerifyEnabled] = useState(false);
  const [windowsToastsEnabled, setWindowsToastsEnabled] = useState(true);
  const [lastVerifyAt, setLastVerifyAt] = useState<string | null>(null);
  const [toastBanner, setToastBanner] = useState<{ title: string; body: string } | null>(null);
  const [deviceProfiles, setDeviceProfiles] = useState<Record<string, DeviceProfile>>({});
  const [connectedDevice, setConnectedDevice] = useState<RemoteDeviceInfo | null>(null);
  const [diskSpace, setDiskSpace] = useState<DiskSpaceStatus | null>(null);
  const [queueSearch, setQueueSearch] = useState("");
  const [queueTypeFilter, setQueueTypeFilter] = useState<"ALL" | AssetType>("ALL");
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

  const iosDeviceCount = Math.max(
    diagnostics?.usb.usbmuxd_usb_devices ?? 0,
    diagnostics?.usb.embedded_usb_devices ?? 0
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
    ? "Android MTP Ready"
    : adbCount > 0
    ? "Android ADB Ready"
    : iosReady
    ? "iPhone USB Ready"
    : "Waiting for USB";

  const showAndroidControls =
    preferredPlatform === "android" ||
    preferredPlatform === "android_adb" ||
    connectedDevice?.platform === "ANDROID" ||
    (diagnostics?.android?.mtp_device_count ?? 0) > 0 ||
    adbCount > 0;

  return (
    <div className="min-h-screen bg-[#FAF9F6] text-[#18181B] flex flex-col lg:flex-row">
      {/* Left Navigation Rail */}
      <aside className="w-full lg:w-68 shrink-0 border-b lg:border-b-0 lg:border-r border-[#E4E1DB] bg-white px-4 py-5 flex flex-col justify-between gap-6">
        <div className="space-y-6">
          {/* Brand Header */}
          <div className="flex items-center justify-between px-1.5">
            <div className="flex items-center gap-3">
              <img
                src="/app-icon.png"
                alt="DirectSync"
                className="h-10 w-10 rounded-xl border border-[#E4E1DB] bg-[#FAF9F6] object-contain p-0.5 shadow-xs"
              />
              <div>
                <div className="flex items-center gap-2">
                  <h1 className="text-base font-bold tracking-tight text-[#18181B]">DirectSync</h1>
                  <span className="rounded-md bg-[#FAF9F6] border border-[#E4E1DB] px-1.5 py-0.5 font-mono text-[10px] font-semibold text-[#57534E]">
                    0.3.0
                  </span>
                </div>
                <p className="text-[11px] text-[#57534E]">iOS &amp; Android Photo Backup</p>
              </div>
            </div>
            {!isTauriRuntime() && (
              <span className="rounded-full bg-[#18181B] px-2 py-0.5 text-[10px] font-medium text-[#FAF9F6]">
                Web
              </span>
            )}
          </div>

          {/* Primary Workspace Nav */}
          <div className="space-y-4">
            <div>
              <div className="px-2.5 pb-1.5 text-[10px] font-semibold uppercase tracking-wider text-[#A8A29E]">
                Workspace
              </div>
              <nav className="space-y-1">
                {(
                  [
                    { id: "backup", label: "Backup & Scan", icon: ScanSearch },
                    { id: "library", label: "Backed-Up Library", icon: Images },
                    { id: "wifi", label: "Wi-Fi Drop", icon: Wifi, badge: wifiStatus?.running ? "Live" : undefined },
                    { id: "verify", label: "Verify Integrity", icon: ShieldCheck },
                    { id: "history", label: "Session History", icon: History },
                  ] as const
                ).map((item) => {
                  const Icon = item.icon;
                  const active = tab === item.id;
                  return (
                    <button
                      key={item.id}
                      type="button"
                      onClick={() => setTab(item.id)}
                      className={`w-full flex items-center justify-between rounded-xl px-3 py-2 text-[13px] font-medium transition ${
                        active
                          ? "bg-[#18181B] text-[#FAF9F6] shadow-xs"
                          : "text-[#57534E] hover:bg-[#FAF9F6] hover:text-[#18181B]"
                      }`}
                    >
                      <span className="flex items-center gap-2.5">
                        <Icon className={`h-4 w-4 ${active ? "text-[#E11D48]" : ""}`} />
                        <span>{item.label}</span>
                      </span>
                      {"badge" in item && item.badge && (
                        <span className="rounded-full bg-[#E11D48] px-1.5 py-0.5 text-[9px] font-bold uppercase text-white">
                          {item.badge}
                        </span>
                      )}
                    </button>
                  );
                })}
              </nav>
            </div>

            <div>
              <div className="px-2.5 pb-1.5 text-[10px] font-semibold uppercase tracking-wider text-[#A8A29E]">
                System
              </div>
              <nav className="space-y-1">
                <button
                  type="button"
                  onClick={() => setTab("settings")}
                  className={`w-full flex items-center gap-2.5 rounded-xl px-3 py-2 text-[13px] font-medium transition ${
                    tab === "settings"
                      ? "bg-[#18181B] text-[#FAF9F6] shadow-xs"
                      : "text-[#57534E] hover:bg-[#FAF9F6] hover:text-[#18181B]"
                  }`}
                >
                  <Settings className={`h-4 w-4 ${tab === "settings" ? "text-[#E11D48]" : ""}`} />
                  <span>Settings &amp; Hardware</span>
                </button>
                <button
                  type="button"
                  onClick={() => setTab("about")}
                  className={`w-full flex items-center gap-2.5 rounded-xl px-3 py-2 text-[13px] font-medium transition ${
                    tab === "about"
                      ? "bg-[#18181B] text-[#FAF9F6] shadow-xs"
                      : "text-[#57534E] hover:bg-[#FAF9F6] hover:text-[#18181B]"
                  }`}
                >
                  <Info className={`h-4 w-4 ${tab === "about" ? "text-[#E11D48]" : ""}`} />
                  <span>About DirectSync</span>
                </button>
              </nav>
            </div>
          </div>
        </div>

        {/* Bottom Connected Device & Quick Utility Dock */}
        <div className="space-y-3 pt-3 border-t border-[#E4E1DB]">
          <div className="rounded-xl border border-[#E4E1DB] bg-[#FAF9F6] p-3 space-y-2">
            <div className="flex items-center justify-between gap-2">
              <div className="flex items-center gap-2 text-[11px] font-semibold text-[#18181B]">
                <span
                  className={`h-2 w-2 rounded-full ${
                    androidChargingOnly
                      ? "bg-[#E11D48] animate-pulse"
                      : anyHardwareReady
                      ? "bg-emerald-500"
                      : "bg-[#A8A29E]"
                  }`}
                />
                <span>{hardwareStatusText}</span>
              </div>
              <button
                type="button"
                onClick={() => void refreshDiagnostics()}
                disabled={diagLoading}
                className="rounded-md p-1 text-[#57534E] hover:bg-white hover:text-[#18181B] transition"
                title="Refresh USB device status"
              >
                <RefreshCw className={`h-3 w-3 ${diagLoading ? "animate-spin" : ""}`} />
              </button>
            </div>

            {connectedDevice ? (
              <div className="rounded-lg border border-[#E4E1DB] bg-white px-2.5 py-1.5 text-[11px]">
                <div className="font-semibold text-[#18181B] truncate">
                  {connectedDevice.display_name}
                </div>
                <div className="font-mono text-[10px] text-[#57534E] truncate">
                  {[
                    connectedDevice.platform === "ANDROID"
                      ? "Android MTP"
                      : connectedDevice.product_type,
                    connectedDevice.product_version
                      ? connectedDevice.platform === "IOS"
                        ? `iOS ${connectedDevice.product_version}`
                        : connectedDevice.product_version
                      : null,
                  ]
                    .filter(Boolean)
                    .join(" • ") || connectedDevice.udid}
                </div>
              </div>
            ) : (
              <div className="text-[11px] text-[#57534E] leading-snug">
                {androidChargingOnly
                  ? "Phone in Charging Only mode. Tap File transfer."
                  : "Plug in an iPhone or Android phone via USB, or open Wi-Fi Drop."}
              </div>
            )}
          </div>

          <div className="grid grid-cols-2 gap-1.5">
            <button
              type="button"
              onClick={() => setTheme((prev) => (prev === "light" ? "dark" : "light"))}
              className="rounded-xl border border-[#E4E1DB] bg-white p-2 text-[#57534E] hover:text-[#18181B] transition"
              title={`Switch to ${theme === "light" ? "Dark" : "Light"} Theme`}
              aria-label="Toggle Theme"
            >
              {theme === "light" ? <Moon className="h-4 w-4" /> : <Sun className="h-4 w-4 text-[#E11D48]" />}
            </button>
            <button
              type="button"
              onClick={() => setTab("settings")}
              className={`inline-flex items-center justify-center gap-1.5 rounded-xl border px-2.5 py-2 text-xs font-medium transition ${
                tab === "settings"
                  ? "border-[#18181B] bg-[#18181B] text-[#FAF9F6]"
                  : "border-[#E4E1DB] bg-[#FAF9F6] text-[#18181B] hover:bg-[#F2EFE9]"
              }`}
            >
              <Settings className="h-3.5 w-3.5 text-[#E11D48]" />
              Settings
            </button>
            <button
              type="button"
              onClick={() => setTab("about")}
              className={`inline-flex items-center justify-center gap-1.5 rounded-xl border px-2.5 py-2 text-xs font-medium transition ${
                tab === "about"
                  ? "border-[#18181B] bg-[#18181B] text-[#FAF9F6]"
                  : "border-[#E4E1DB] bg-[#FAF9F6] text-[#18181B] hover:bg-[#F2EFE9]"
              }`}
            >
              <Info className="h-3.5 w-3.5 text-[#57534E]" />
              About
            </button>
          </div>
        </div>
      </aside>

      {/* Main Content Area */}
      <div className="flex-1 min-w-0 flex flex-col">
        {/* Top Utility Header */}
        <header className="sticky top-0 z-10 border-b border-[#E4E1DB] bg-[#FAF9F6]/90 backdrop-blur-md px-6 py-3.5 flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
          <div className="min-w-0">
            <h2 className="text-base font-bold tracking-tight text-[#18181B]">
              {PAGE_META[tab].title}
            </h2>
            <p className="text-xs text-[#57534E] truncate">{PAGE_META[tab].subtitle}</p>
          </div>

          <div className="flex flex-wrap items-center gap-2 shrink-0">
            {/* USB / Platform Selector Segmented Control */}
            <div className="inline-flex items-center rounded-xl border border-[#E4E1DB] bg-white p-0.5 shadow-xs">
              {(
                [
                  { id: "auto", label: "Auto USB" },
                  { id: "ios", label: "iPhone" },
                  { id: "android", label: "Android" },
                ] as const
              ).map((opt) => {
                const selected = tab !== "wifi" && preferredPlatform === opt.id;
                return (
                  <button
                    key={opt.id}
                    type="button"
                    onClick={() => {
                      setPreferredPlatform(opt.id);
                      if (tab === "wifi") setTab("backup");
                    }}
                    className={`rounded-lg px-2.5 py-1 text-[11px] font-semibold transition ${
                      selected
                        ? "bg-[#18181B] text-[#FAF9F6]"
                        : "text-[#57534E] hover:text-[#18181B]"
                    }`}
                  >
                    {opt.label}
                  </button>
                );
              })}
              <button
                type="button"
                onClick={() => setTab("wifi")}
                className={`rounded-lg px-2.5 py-1 text-[11px] font-semibold transition ${
                  tab === "wifi"
                    ? "bg-[#E11D48] text-white"
                    : "text-[#57534E] hover:text-[#18181B]"
                }`}
              >
                Wi-Fi
              </button>
            </div>

            <button
              type="button"
              onClick={() => setTheme((prev) => (prev === "light" ? "dark" : "light"))}
              className="rounded-xl border border-[#E4E1DB] bg-white p-2 text-[#57534E] hover:text-[#18181B] transition"
              title={`Switch to ${theme === "light" ? "Dark" : "Light"} Theme`}
              aria-label="Toggle Theme"
            >
              {theme === "light" ? <Moon className="h-4 w-4" /> : <Sun className="h-4 w-4 text-[#E11D48]" />}
            </button>
            <button
              type="button"
              onClick={() => setTab("settings")}
              className={`rounded-xl border p-2 transition ${
                tab === "settings"
                  ? "border-[#18181B] bg-[#18181B] text-[#FAF9F6]"
                  : "border-[#E4E1DB] bg-white text-[#57534E] hover:text-[#18181B]"
              }`}
              title="Settings & Hardware"
              aria-label="Open Settings"
            >
              <Sliders className="h-4 w-4" />
            </button>
            <button
              type="button"
              onClick={() => setTab("about")}
              className={`rounded-xl border p-2 transition ${
                tab === "about"
                  ? "border-[#18181B] bg-[#18181B] text-[#FAF9F6]"
                  : "border-[#E4E1DB] bg-white text-[#57534E] hover:text-[#18181B]"
              }`}
              title="About DirectSync v0.3.0"
              aria-label="About DirectSync"
            >
              <Info className="h-4 w-4" />
            </button>
          </div>
        </header>

        {/* Scrollable Workspace Content */}
        <main className="flex-1 p-6 space-y-5 overflow-y-auto">
          {tab === "backup" && (
            <>
              {/* Hero Command Bar */}
              <section className="rounded-2xl border border-[#E4E1DB] bg-white p-5 space-y-4 shadow-[0_1px_2px_rgba(24,24,27,0.04)]">
                <div className="space-y-1.5">
                  <div className="flex flex-col gap-3 lg:flex-row lg:items-end">
                    <div className="flex-1 min-w-0">
                      <div className="flex items-center justify-between gap-2 mb-1.5">
                        <label className="block text-xs font-semibold text-[#18181B]">
                          Backup Destination Root
                        </label>
                        {diskSpace && (
                          <span
                            className={`inline-flex items-center gap-1 text-[11px] font-mono tabular-nums ${
                              insufficientSpace ? "font-semibold text-[#E11D48]" : "text-[#57534E]"
                            }`}
                          >
                            <HardDrive className="h-3 w-3" />
                            {formatBytes(diskSpace.availableBytes)} free
                          </span>
                        )}
                      </div>
                      <div className="flex gap-2">
                        <input
                          type="text"
                          value={destPath}
                          spellCheck={false}
                          onChange={(e) => setDestPath(e.target.value)}
                          className="w-full min-w-0 rounded-xl border border-[#D8D4CC] bg-[#FAF9F6] px-3.5 py-2 text-xs font-mono text-[#18181B] focus:border-[#18181B] focus:outline-none"
                        />
                        <button
                          type="button"
                          onClick={() => void handleBrowse()}
                          className="shrink-0 inline-flex items-center gap-1.5 rounded-xl border border-[#D8D4CC] bg-[#FAF9F6] px-3.5 py-2 text-xs font-medium text-[#18181B] hover:bg-[#F2EFE9] transition whitespace-nowrap"
                        >
                          <FolderOpen className="h-3.5 w-3.5 text-[#57534E]" />
                          Browse
                        </button>
                        <button
                          type="button"
                          onClick={() => void openBackupFolder(effectiveDestPath).catch((e) => pushLog("error", String(e)))}
                          className="shrink-0 inline-flex items-center gap-1.5 rounded-xl border border-[#D8D4CC] bg-[#FAF9F6] px-3 py-2 text-xs font-medium text-[#18181B] hover:bg-[#F2EFE9] transition whitespace-nowrap"
                          title="Open backup folder in File Explorer"
                        >
                          <ExternalLink className="h-3.5 w-3.5 text-[#57534E]" />
                          Open
                        </button>
                      </div>
                    </div>

                    <div className="flex items-center gap-2 shrink-0">
                      <button
                        type="button"
                        onClick={() => void handleScan()}
                        disabled={scanning || syncing}
                        className="inline-flex items-center justify-center gap-1.5 rounded-xl bg-[#18181B] px-4 py-2 text-xs font-semibold text-[#FAF9F6] hover:bg-[#27272A] transition disabled:opacity-50 whitespace-nowrap"
                      >
                        <ScanSearch className="h-3.5 w-3.5" />
                        {scanning
                          ? scanProgress
                            ? `Scanning (${scanProgress.discovered_files})...`
                            : "Scanning..."
                          : "Scan"}
                      </button>
                      {syncing ? (
                        <>
                          <button
                            type="button"
                            onClick={() => void handlePauseSync()}
                            disabled={pausing || cancelling}
                            className="inline-flex items-center justify-center gap-1.5 rounded-xl border border-[#D8D4CC] bg-[#FAF9F6] px-4 py-2 text-xs font-semibold text-[#18181B] hover:bg-[#F2EFE9] transition disabled:opacity-50 whitespace-nowrap"
                          >
                            <Pause className="h-3.5 w-3.5 text-[#E11D48]" />
                            {pausing ? "Pausing..." : "Pause"}
                          </button>
                          <button
                            type="button"
                            onClick={() => void handleCancelSync()}
                            disabled={cancelling}
                            className="inline-flex items-center justify-center gap-1.5 rounded-xl bg-[#18181B] px-4 py-2 text-xs font-semibold text-[#FAF9F6] hover:bg-[#27272A] transition disabled:opacity-50 whitespace-nowrap"
                          >
                            <Square className="h-3.5 w-3.5 text-[#E11D48]" />
                            {cancelling ? "Stopping..." : "Cancel"}
                          </button>
                        </>
                      ) : scanning ? (
                        <button
                          type="button"
                          onClick={() => void handleCancelSync()}
                          disabled={cancelling}
                          className="inline-flex items-center justify-center gap-1.5 rounded-xl bg-[#18181B] px-5 py-2 text-xs font-semibold text-[#FAF9F6] hover:bg-[#27272A] transition disabled:opacity-50 whitespace-nowrap"
                        >
                          <Square className="h-3.5 w-3.5 text-[#E11D48]" />
                          {cancelling ? "Stopping..." : "Cancel"}
                        </button>
                      ) : pausedBackup ? (
                        <>
                          <button
                            type="button"
                            onClick={() => void handleResumeSync()}
                            className="inline-flex items-center justify-center gap-1.5 rounded-xl bg-[#E11D48] px-5 py-2 text-xs font-semibold text-white hover:bg-[#BE123C] transition shadow-xs whitespace-nowrap"
                          >
                            <Play className="h-3.5 w-3.5" />
                            Resume
                          </button>
                          <button
                            type="button"
                            onClick={handleDiscardPause}
                            className="inline-flex items-center justify-center gap-1.5 rounded-xl border border-[#D8D4CC] bg-[#FAF9F6] px-3.5 py-2 text-xs font-semibold text-[#18181B] hover:bg-[#F2EFE9] transition whitespace-nowrap"
                            title="Discard paused backup state"
                          >
                            <X className="h-3.5 w-3.5 text-[#57534E]" />
                            Discard
                          </button>
                        </>
                      ) : (
                        <button
                          type="button"
                          onClick={() => void handleSync()}
                          className="inline-flex items-center justify-center gap-1.5 rounded-xl bg-[#E11D48] px-5 py-2 text-xs font-semibold text-white hover:bg-[#BE123C] transition shadow-xs whitespace-nowrap"
                        >
                          <Play className="h-3.5 w-3.5" />
                          Sync
                        </button>
                      )}
                    </div>
                  </div>

                  {useDeviceSubfolder && (
                    <div className="text-[11px] text-[#57534E] truncate">
                      {connectedDevice ? (
                        <>
                          Auto device folder:{" "}
                          <code className="font-mono font-medium text-[#18181B]">
                            {effectiveDestPath}
                          </code>
                        </>
                      ) : (
                        <>
                          Automatically creates a{" "}
                          <code className="font-mono text-[#18181B]">&lt;Device Name&gt;</code>{" "}
                          subfolder inside{" "}
                          <code className="font-mono text-[#18181B]">{destPath}</code> when a phone
                          connects.
                        </>
                      )}
                    </div>
                  )}
                </div>

                {/* Quick Rules & Format Bar */}
                <div className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-4 pt-1 border-t border-[#E4E1DB]/70">
                  <div>
                    <label className="block text-[11px] font-medium text-[#57534E] mb-1">
                      Folder Layout
                    </label>
                    <select
                      value={folderPattern}
                      onChange={(e) => setFolderPattern(e.target.value as FolderPattern)}
                      className="w-full rounded-xl border border-[#D8D4CC] bg-[#FAF9F6] px-2.5 py-1.5 text-xs text-[#18181B] focus:border-[#18181B] focus:outline-none"
                    >
                      <option value="YYYY/MM - Month/DD">YYYY/MM - Month/DD</option>
                      <option value="YYYY/YYYY-MM-DD">YYYY/YYYY-MM-DD</option>
                      <option value="YYYYMMDD_HHMMSS_OriginalName">Flat Timestamp</option>
                    </select>
                  </div>

                  <div>
                    <label className="block text-[11px] font-medium text-[#57534E] mb-1">
                      HEIC / MOV Mode
                    </label>
                    <select
                      value={transcodeMode}
                      onChange={(e) => setTranscodeMode(e.target.value as TranscodeMode)}
                      className="w-full rounded-xl border border-[#D8D4CC] bg-[#FAF9F6] px-2.5 py-1.5 text-xs text-[#18181B] focus:border-[#18181B] focus:outline-none"
                    >
                      <option value="KEEP_ORIGINAL">Keep Original</option>
                      <option value="DUAL_KEEP">Dual-Keep</option>
                      <option value="CONVERT_OR_REMUX">Convert / Remux</option>
                    </select>
                  </div>

                  <div>
                    <label className="block text-[11px] font-medium text-[#57534E] mb-1">
                      Capture Date Cutoff
                    </label>
                    <div className="flex items-center gap-1.5">
                      <input
                        type="date"
                        value={afterDate}
                        onChange={(e) => setAfterDate(e.target.value)}
                        className="w-full rounded-xl border border-[#D8D4CC] bg-[#FAF9F6] px-2.5 py-1.5 text-xs text-[#18181B] focus:border-[#18181B] focus:outline-none"
                      />
                      {afterDate && (
                        <button
                          type="button"
                          onClick={() => setAfterDate("")}
                          className="text-[11px] font-semibold text-[#E11D48] hover:underline shrink-0"
                        >
                          Clear
                        </button>
                      )}
                    </div>
                  </div>

                  <div className="flex flex-col justify-end gap-1.5">
                    <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
                      <label className="inline-flex items-center gap-1.5 text-xs text-[#18181B] cursor-pointer">
                        <input
                          type="checkbox"
                          checked={excludeScreenshots}
                          onChange={(e) => setExcludeScreenshots(e.target.checked)}
                          className="h-3.5 w-3.5 accent-[#E11D48]"
                        />
                        <span>Skip Screenshots</span>
                      </label>
                      <label className="inline-flex items-center gap-1.5 text-xs text-[#18181B] cursor-pointer">
                        <input
                          type="checkbox"
                          checked={forceFull}
                          onChange={(e) => setForceFull(e.target.checked)}
                          className="h-3.5 w-3.5 accent-[#E11D48]"
                        />
                        <span>Full Re-Backup</span>
                      </label>
                    </div>
                    <div className="flex items-center justify-between gap-2">
                      <label
                        className="inline-flex items-center gap-1.5 text-xs text-[#18181B] cursor-pointer"
                        title="Extract Pixel/Samsung Motion Photo .mp4 clips"
                      >
                        <input
                          type="checkbox"
                          checked={extractMotionPhotos}
                          onChange={(e) => setExtractMotionPhotos(e.target.checked)}
                          className="h-3.5 w-3.5 accent-[#E11D48]"
                        />
                        <span>Motion Photos (.mp4)</span>
                      </label>
                      <button
                        type="button"
                        onClick={() => setTab("settings")}
                        className="text-[11px] font-semibold text-[#57534E] hover:text-[#18181B] underline underline-offset-2"
                      >
                        All Settings
                      </button>
                    </div>
                  </div>
                </div>

                {showAndroidControls && (
                  <div className="flex flex-wrap items-center gap-2 pt-2 border-t border-[#E4E1DB]/70 text-xs">
                    <span className="text-[#57534E] font-medium">Android Folders:</span>
                    {["/DCIM", "/Pictures", "/Movies"].map((rootDir) => {
                      const active = androidRoots.includes(rootDir);
                      return (
                        <button
                          key={rootDir}
                          type="button"
                          onClick={() => toggleAndroidRoot(rootDir)}
                          className={`rounded-lg px-2.5 py-0.5 font-mono text-[11px] border transition ${
                            active
                              ? "border-[#18181B] bg-[#18181B] text-[#FAF9F6]"
                              : "border-[#D8D4CC] bg-[#FAF9F6] text-[#57534E] hover:text-[#18181B]"
                          }`}
                        >
                          {rootDir}
                        </button>
                      );
                    })}
                  </div>
                )}
              </section>

              {/* Inline Compact Hardware & Preflight Bar */}
              <section className="rounded-2xl border border-[#E4E1DB] bg-white px-5 py-3.5 shadow-[0_1px_2px_rgba(24,24,27,0.04)] flex flex-col gap-3 xl:flex-row xl:items-center xl:justify-between">
                <div className="flex flex-wrap items-center gap-2.5 text-xs">
                  <span className="inline-flex items-center gap-1.5 font-semibold text-[#57534E] uppercase tracking-wider text-[11px] mr-1">
                    <Usb className="h-3.5 w-3.5 text-[#E11D48]" />
                    Preflight
                  </span>
                  <span
                    className={`inline-flex items-center gap-1.5 rounded-full px-2.5 py-0.5 text-[11px] font-medium ${
                      iosReady
                        ? "bg-[#18181B] text-[#FAF9F6]"
                        : "border border-[#E4E1DB] bg-[#FAF9F6] text-[#57534E]"
                    }`}
                  >
                    <CheckCircle2 className={`h-3 w-3 ${iosReady ? "text-[#E11D48]" : "text-[#A8A29E]"}`} />
                    iPhone USB: {iosDeviceCount}
                  </span>
                  <span
                    className={`inline-flex items-center gap-1.5 rounded-full px-2.5 py-0.5 text-[11px] font-medium ${
                      androidReady
                        ? "bg-[#18181B] text-[#FAF9F6]"
                        : androidChargingOnly
                        ? "border border-[#E11D48]/30 bg-[#E11D48]/10 text-[#E11D48]"
                        : "border border-[#E4E1DB] bg-[#FAF9F6] text-[#57534E]"
                    }`}
                  >
                    {androidChargingOnly ? (
                      <AlertTriangle className="h-3 w-3" />
                    ) : (
                      <CheckCircle2 className={`h-3 w-3 ${androidReady ? "text-[#E11D48]" : "text-[#A8A29E]"}`} />
                    )}
                    Android: {diagnostics?.android.ready_device_count ?? 0} MTP
                    {adbCount > 0 ? ` · ${adbCount} ADB` : ""}
                  </span>
                  <span className="inline-flex items-center gap-1.5 rounded-full border border-[#E4E1DB] bg-[#FAF9F6] px-2.5 py-0.5 text-[11px] font-medium text-[#57534E]">
                    <Cpu className="h-3 w-3 text-[#E11D48]" />
                    ffmpeg: {diagnostics?.ffmpeg_available ? "Detected" : "Optional"}
                  </span>
                </div>

                <div className="flex flex-wrap items-center gap-2 shrink-0">
                  <button
                    type="button"
                    onClick={() => void handlePairDevice()}
                    disabled={pairingUsb || settingUpUsb}
                    className="inline-flex items-center gap-1.5 rounded-xl border border-[#D8D4CC] bg-[#FAF9F6] px-3 py-1.5 text-xs font-medium text-[#18181B] hover:bg-[#F2EFE9] transition disabled:opacity-50"
                  >
                    <Link2 className="h-3.5 w-3.5 text-[#E11D48]" />
                    {pairingUsb ? "Pairing..." : "Pair iPhone"}
                  </button>
                  <button
                    type="button"
                    onClick={() => void handleUsbSetup()}
                    disabled={settingUpUsb || pairingUsb}
                    className="inline-flex items-center gap-1.5 rounded-xl bg-[#18181B] px-3 py-1.5 text-xs font-semibold text-[#FAF9F6] hover:bg-[#27272A] transition disabled:opacity-50"
                  >
                    <Wrench className="h-3.5 w-3.5 text-[#E11D48]" />
                    {settingUpUsb ? "Checking..." : "1-Click Setup"}
                  </button>
                </div>
              </section>

              {/* KPI Summary */}
              <section className="grid grid-cols-1 gap-4 sm:grid-cols-2 xl:grid-cols-4">
                <div className="rounded-2xl border border-[#E4E1DB] bg-white p-4 shadow-[0_1px_2px_rgba(24,24,27,0.04)]">
                  <div className="text-xs text-[#57534E]">Total Media Found</div>
                  <div className="mt-1 font-mono tabular-nums text-2xl font-bold text-[#18181B]">
                    {scanReport?.total_remote_files ?? 0}
                  </div>
                </div>
                <div className="rounded-2xl border border-[#E4E1DB] bg-white p-4 shadow-[0_1px_2px_rgba(24,24,27,0.04)]">
                  <div className="text-xs text-[#57534E]">Already Backed Up</div>
                  <div className="mt-1 font-mono tabular-nums text-2xl font-bold text-[#18181B]">
                    {scanReport?.skipped_files ?? 0}
                  </div>
                </div>
                <div className="rounded-2xl border border-[#E11D48]/30 bg-[#E11D48]/5 p-4 shadow-[0_1px_2px_rgba(24,24,27,0.04)]">
                  <div className="flex items-center justify-between">
                    <span className="text-xs font-medium text-[#9F1239]">Pending Queue</span>
                    <Sparkles className="h-3.5 w-3.5 text-[#E11D48]" />
                  </div>
                  <div className="mt-1 font-mono tabular-nums text-2xl font-bold text-[#E11D48]">
                    {scanReport?.pending_files ?? 0}
                  </div>
                </div>
                <div className="rounded-2xl border border-[#18181B]/20 bg-[#18181B] p-4 text-[#FAF9F6] shadow-xs">
                  <div className="text-xs text-[#A8A29E]">Queue Volume</div>
                  <div className="mt-1 font-mono tabular-nums text-2xl font-bold">
                    {formatBytes(scanReport?.pending_bytes ?? 0)}
                  </div>
                </div>
              </section>

              {/* Low-disk warning */}
              {insufficientSpace && diskSpace && scanReport && (
                <div className="flex items-center gap-3 rounded-2xl border border-[#E11D48]/40 bg-[#E11D48]/10 px-4 py-3 text-xs text-[#9F1239]">
                  <AlertTriangle className="h-4 w-4 shrink-0 text-[#E11D48]" />
                  <span>
                    <strong>Insufficient free space:</strong> Pending queue needs{" "}
                    <span className="font-mono font-semibold">
                      {formatBytes(scanReport.pending_bytes)}
                    </span>
                    , but target drive only has{" "}
                    <span className="font-mono font-semibold">
                      {formatBytes(diskSpace.availableBytes)}
                    </span>{" "}
                    free. Enable Capture Date Cutoff or pick another drive.
                  </span>
                </div>
              )}

              {/* Paused backup banner */}
              {pausedBackup && !syncing && (
                <div className="flex flex-col gap-3 rounded-2xl border border-[#18181B]/25 bg-white px-5 py-4 shadow-[0_1px_2px_rgba(24,24,27,0.04)] sm:flex-row sm:items-center sm:justify-between">
                  <div className="flex items-start gap-3 min-w-0">
                    <div className="mt-0.5 flex h-8 w-8 shrink-0 items-center justify-center rounded-xl bg-[#18181B] text-[#FAF9F6]">
                      <Pause className="h-4 w-4 text-[#E11D48]" />
                    </div>
                    <div className="min-w-0">
                      <div className="flex flex-wrap items-center gap-2 text-xs font-semibold text-[#18181B]">
                        <span>Backup Paused — {pausedBackup.deviceName}</span>
                        <span className="rounded-full border border-[#E4E1DB] bg-[#FAF9F6] px-2 py-0.5 font-mono text-[10px] font-medium text-[#57534E]">
                          {pausedBackup.pausedAt}
                        </span>
                      </div>
                      <p className="mt-1 text-xs text-[#57534E]">
                        {anyHardwareReady
                          ? "Phone connected and ready — click Resume to continue seamlessly from saved progress."
                          : androidChargingOnly
                          ? "Android phone detected in Charging Only mode. Tap 'File transfer' on your phone, then click Resume."
                          : "Phone disconnected — safe to keep unplugged while paused. Reconnect your phone via USB and click Resume."}
                      </p>
                      <p className="mt-1 font-mono text-[11px] text-[#57534E] truncate">
                        {pausedBackup.filesTransferred} file(s) ({formatBytes(pausedBackup.bytesTransferred)}) saved before pause ·{" "}
                        {pausedBackup.request.useDeviceSubfolder
                          ? `${pausedBackup.request.destPath.replace(/[\\/]+$/, "")}\\${sanitizeFolderSegment(pausedBackup.deviceName)}`
                          : pausedBackup.request.destPath}
                      </p>
                    </div>
                  </div>
                  <div className="flex items-center gap-2 shrink-0">
                    <button
                      type="button"
                      onClick={() => void handleResumeSync()}
                      className="inline-flex items-center gap-1.5 rounded-xl bg-[#E11D48] px-4 py-2 text-xs font-semibold text-white hover:bg-[#BE123C] transition shadow-xs whitespace-nowrap"
                    >
                      <Play className="h-3.5 w-3.5" />
                      Resume Backup
                    </button>
                    <button
                      type="button"
                      onClick={handleDiscardPause}
                      className="inline-flex items-center gap-1.5 rounded-xl border border-[#D8D4CC] bg-[#FAF9F6] px-3 py-2 text-xs font-medium text-[#18181B] hover:bg-[#F2EFE9] transition whitespace-nowrap"
                    >
                      Discard
                    </button>
                  </div>
                </div>
              )}

              {/* Live Transfer Monitor + Logs */}
              <LiveMonitor
                syncing={syncing}
                paused={Boolean(pausedBackup) && !syncing}
                progress={progress}
                logs={logs}
                onExportLog={() => void handleExportLog()}
              />

              {/* Visual Storage Breakdown */}
              {scanReport && scanReport.pending_entries.length > 0 && (
                <StorageBreakdown entries={scanReport.pending_entries} />
              )}

              {/* Pending Backup Queue */}
              <section className="rounded-2xl border border-[#E4E1DB] bg-white overflow-hidden shadow-[0_1px_2px_rgba(24,24,27,0.04)]">
                <div className="px-5 py-3.5 border-b border-[#E4E1DB] flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
                  <div className="flex items-center gap-2">
                    <h3 className="text-sm font-semibold text-[#18181B]">Pending Backup Queue</h3>
                    <span className="rounded-full bg-[#FAF9F6] border border-[#E4E1DB] px-2 py-0.5 text-[11px] font-mono tabular-nums text-[#57534E]">
                      {filteredQueue.length} / {scanReport?.pending_files ?? 0}
                    </span>
                  </div>
                  <div className="flex flex-wrap items-center gap-2">
                    <div className="relative">
                      <Search className="h-3.5 w-3.5 text-[#A8A29E] absolute left-2.5 top-1/2 -translate-y-1/2" />
                      <input
                        type="text"
                        value={queueSearch}
                        onChange={(e) => setQueueSearch(e.target.value)}
                        placeholder="Filter filenames..."
                        className="rounded-xl border border-[#D8D4CC] bg-[#FAF9F6] pl-8 pr-3 py-1.5 text-xs text-[#18181B] focus:border-[#18181B] focus:outline-none w-44"
                      />
                    </div>
                    <select
                      value={queueTypeFilter}
                      onChange={(e) => setQueueTypeFilter(e.target.value as "ALL" | AssetType)}
                      className="rounded-xl border border-[#D8D4CC] bg-[#FAF9F6] px-2.5 py-1.5 text-xs text-[#18181B] focus:border-[#18181B] focus:outline-none"
                    >
                      <option value="ALL">All Types</option>
                      <option value="PHOTO">Photos</option>
                      <option value="RAW_PHOTO">RAW (.DNG)</option>
                      <option value="VIDEO">Videos</option>
                      <option value="LIVE_PHOTO_VIDEO">Live Photos</option>
                      <option value="EDIT_RENDER">Edits</option>
                      <option value="EDIT_SIDECAR">Sidecars</option>
                    </select>
                  </div>
                </div>
                <div className="max-h-72 overflow-y-auto">
                  <table className="w-full text-left text-xs">
                    <thead className="bg-[#FAF9F6] text-[#57534E] sticky top-0 border-b border-[#E4E1DB]">
                      <tr>
                        <th className="px-5 py-2.5 font-medium">Remote Path</th>
                        <th className="px-4 py-2.5 font-medium">Type</th>
                        <th className="px-4 py-2.5 font-medium">Size</th>
                        <th className="px-4 py-2.5 font-medium">Content ID</th>
                      </tr>
                    </thead>
                    <tbody className="divide-y divide-[#E4E1DB]/60">
                      {!scanReport || filteredQueue.length === 0 ? (
                        <tr>
                          <td colSpan={4} className="px-5 py-10 text-center text-[#A8A29E]">
                            {scanReport
                              ? scanReport.pending_entries.length === 0
                                ? "All discovered media is already backed up."
                                : "No pending items match the current queue filter."
                              : "Click Scan to preview pending phone photos, RAWs, Live Photos, and videos."}
                          </td>
                        </tr>
                      ) : (
                        filteredQueue.map((item) => (
                          <tr key={item.remote_path} className="hover:bg-[#FAF9F6]">
                            <td className="px-5 py-2.5 font-mono text-[#18181B]">{item.remote_path}</td>
                            <td className="px-4 py-2.5">
                              <span className="rounded-md bg-[#18181B] px-2 py-0.5 font-mono text-[10px] text-[#FAF9F6]">
                                {item.asset_type}
                              </span>
                            </td>
                            <td className="px-4 py-2.5 font-mono tabular-nums text-[#57534E]">
                              {formatBytes(item.file_size)}
                            </td>
                            <td className="px-4 py-2.5 font-mono text-[#A8A29E]">
                              {item.content_identifier ?? "—"}
                            </td>
                          </tr>
                        ))
                      )}
                    </tbody>
                  </table>
                </div>
              </section>
            </>
          )}

          {tab === "library" && (
            <div className="space-y-4">
              {useDeviceSubfolder && !connectedDevice && deviceSubfolders.length > 0 && (
                <div className="flex flex-wrap items-center justify-between gap-2 rounded-2xl border border-[#E4E1DB] bg-white px-5 py-3 shadow-[0_1px_2px_rgba(24,24,27,0.04)]">
                  <span className="text-xs font-medium text-[#57534E]">
                    Viewing device backup folder:{" "}
                    <code className="font-mono text-[#18181B]">{effectiveDestPath}</code>
                  </span>
                  <select
                    value={selectedDeviceFolder ?? ""}
                    onChange={(e) => setSelectedDeviceFolder(e.target.value || null)}
                    className="rounded-xl border border-[#D8D4CC] bg-[#FAF9F6] px-3 py-1.5 text-xs font-mono text-[#18181B] focus:border-[#18181B] focus:outline-none"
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
            <section className="rounded-2xl border border-[#E4E1DB] bg-white p-6 space-y-5 shadow-[0_1px_2px_rgba(24,24,27,0.04)]">
              <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
                <div>
                  <h3 className="text-base font-semibold text-[#18181B]">
                    BLAKE3 Backup Integrity Audit
                  </h3>
                  <p className="text-xs text-[#57534E] mt-1">
                    Re-hashes every committed file under{" "}
                    <code className="font-mono text-[#18181B]">{effectiveDestPath}</code> against its SQLite
                    BLAKE3 digest.
                  </p>
                </div>
                <div className="flex flex-wrap items-center gap-2">
                  {useDeviceSubfolder && !connectedDevice && deviceSubfolders.length > 0 && (
                    <select
                      value={selectedDeviceFolder ?? ""}
                      onChange={(e) => setSelectedDeviceFolder(e.target.value || null)}
                      className="rounded-xl border border-[#D8D4CC] bg-[#FAF9F6] px-3 py-2 text-xs font-mono text-[#18181B] focus:border-[#18181B] focus:outline-none"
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
                    className="inline-flex items-center gap-2 rounded-xl bg-[#E11D48] px-4 py-2.5 text-xs font-semibold text-white hover:bg-[#BE123C] transition disabled:opacity-50"
                  >
                    <ShieldCheck className="h-4 w-4" />
                    {verifying ? "Verifying..." : "Run BLAKE3 Audit"}
                  </button>
                </div>
              </div>

              {verifyReport ? (
                <div className="space-y-4">
                  <div className="grid grid-cols-1 gap-4 sm:grid-cols-3">
                    <div className="rounded-xl border border-[#E4E1DB] bg-[#FAF9F6] p-4">
                      <div className="text-xs text-[#57534E]">Checked Assets</div>
                      <div className="mt-1 font-mono tabular-nums text-2xl font-bold text-[#18181B]">
                        {verifyReport.total_checked}
                      </div>
                    </div>
                    <div className="rounded-xl border border-[#18181B]/20 bg-[#18181B] p-4">
                      <div className="text-xs text-[#A8A29E]">Verified Valid</div>
                      <div className="mt-1 font-mono tabular-nums text-2xl font-bold text-[#FAF9F6] flex items-center gap-2">
                        <CheckCircle2 className="h-5 w-5 text-[#E11D48]" />
                        {verifyReport.valid_files}
                      </div>
                    </div>
                    <div className="rounded-xl border border-[#E11D48]/30 bg-[#E11D48]/10 p-4">
                      <div className="text-xs text-[#9F1239]">Missing / Corrupted</div>
                      <div className="mt-1 font-mono tabular-nums text-2xl font-bold text-[#E11D48]">
                        {verifyReport.missing_files.length + verifyReport.corrupted_files.length}
                      </div>
                    </div>
                  </div>

                  {verifyReport.missing_files.length + verifyReport.corrupted_files.length > 0 && (
                    <div className="rounded-2xl border border-[#E11D48]/30 bg-[#E11D48]/5 p-4 flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
                      <div className="text-xs text-[#57534E] min-w-0">
                        <div className="font-semibold text-[#18181B]">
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
                        className="shrink-0 inline-flex items-center gap-1.5 rounded-xl bg-[#18181B] px-3.5 py-2 text-xs font-semibold text-[#FAF9F6] hover:bg-[#27272A] transition disabled:opacity-50"
                      >
                        <RotateCcw className="h-3.5 w-3.5 text-[#E11D48]" />
                        {requeueing ? "Re-queuing..." : "Re-queue Missing / Corrupted"}
                      </button>
                    </div>
                  )}

                  {safeToClear && safeToClear.integrity_clean && safeToClear.verified_files > 0 && (
                    <div className="rounded-2xl border border-[#E4E1DB] bg-[#FAF9F6] p-4 space-y-2">
                      <div className="flex flex-wrap items-center justify-between gap-2">
                        <div className="flex items-center gap-2 text-xs font-semibold text-[#18181B]">
                          <CheckCircle2 className="h-4 w-4 text-emerald-600" />
                          <span>Verified Safe-to-Clear Coverage Summary</span>
                        </div>
                        <span className="font-mono text-xs font-semibold text-[#18181B]">
                          {safeToClear.verified_files} files · {formatBytes(safeToClear.verified_bytes)}
                        </span>
                      </div>
                      <p className="text-[11px] text-[#57534E]">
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
                            className="rounded-md border border-[#E4E1DB] bg-white px-2 py-0.5 font-mono text-[10px] text-[#18181B]"
                          >
                            {dev.key}: {dev.files} files ({formatBytes(dev.bytes)})
                          </span>
                        ))}
                      </div>
                    </div>
                  )}
                </div>
              ) : (
                <div className="rounded-xl border border-dashed border-[#D8D4CC] bg-[#FAF9F6] p-8 text-center text-xs text-[#57534E]">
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
            <section className="rounded-2xl border border-[#E4E1DB] bg-white overflow-hidden shadow-[0_1px_2px_rgba(24,24,27,0.04)]">
              <div className="px-5 py-3.5 border-b border-[#E4E1DB] flex items-center justify-between">
                <div>
                  <h3 className="text-sm font-semibold text-[#18181B]">Recent Sync Sessions</h3>
                  <p className="text-[11px] text-[#57534E]">
                    Recorded in <code className="font-mono">{effectiveDestPath}\directsync.db</code>
                  </p>
                </div>
                <div className="flex flex-wrap items-center gap-2">
                  {useDeviceSubfolder && !connectedDevice && deviceSubfolders.length > 0 && (
                    <select
                      value={selectedDeviceFolder ?? ""}
                      onChange={(e) => setSelectedDeviceFolder(e.target.value || null)}
                      className="rounded-xl border border-[#D8D4CC] bg-[#FAF9F6] px-2.5 py-1.5 text-xs font-mono text-[#18181B] focus:border-[#18181B] focus:outline-none"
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
                    className="inline-flex items-center gap-1.5 rounded-xl border border-[#D8D4CC] bg-[#FAF9F6] px-3 py-1.5 text-xs font-medium text-[#18181B] hover:bg-[#F2EFE9]"
                  >
                    <RefreshCw className="h-3.5 w-3.5 text-[#E11D48]" />
                    Refresh
                  </button>
                </div>
              </div>
              <div className="overflow-x-auto">
                <table className="w-full text-left text-xs">
                  <thead className="bg-[#FAF9F6] text-[#57534E] border-b border-[#E4E1DB]">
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
                  <tbody className="divide-y divide-[#E4E1DB]/60">
                    {history.length === 0 ? (
                      <tr>
                        <td colSpan={7} className="px-5 py-10 text-center text-[#A8A29E]">
                          No sync sessions recorded in {destPath} yet.
                        </td>
                      </tr>
                    ) : (
                      history.map((s) => (
                        <tr
                          key={s.session_id}
                          onClick={() => setSelectedSession(s)}
                          className={`cursor-pointer hover:bg-[#FAF9F6] ${
                            selectedSession?.session_id === s.session_id ? "bg-[#FAF9F6]" : ""
                          }`}
                        >
                          <td className="px-5 py-3 text-[#57534E] whitespace-nowrap">
                            {new Date(s.started_at).toLocaleString()}
                          </td>
                          <td className="px-4 py-3">
                            <span className="inline-flex items-center gap-1 rounded-md border border-[#E4E1DB] bg-[#FAF9F6] px-2 py-0.5 font-mono text-[10px] font-semibold text-[#18181B]">
                              <Smartphone className="h-2.5 w-2.5 text-[#E11D48]" />
                              {s.platform ?? "UNKNOWN"}
                            </span>
                          </td>
                          <td className="px-4 py-3 font-mono text-[#57534E]">{s.transport_mode}</td>
                          <td className="px-4 py-3 font-mono font-semibold text-[#18181B]">
                            {s.status}
                          </td>
                          <td className="px-4 py-3 font-mono tabular-nums text-[#18181B]">
                            {s.files_transferred}
                          </td>
                          <td className="px-4 py-3 font-mono tabular-nums text-[#57534E]">
                            {s.files_skipped}
                          </td>
                          <td className="px-4 py-3 font-mono tabular-nums text-[#18181B]">
                            {formatBytes(s.bytes_transferred)}
                          </td>
                        </tr>
                      ))
                    )}
                  </tbody>
                </table>
              </div>
              {selectedSession && (
                <div className="border-t border-[#E4E1DB] bg-[#FAF9F6] px-5 py-4 space-y-2">
                  <div className="flex items-center justify-between">
                    <div className="text-xs font-semibold text-[#18181B]">
                      Session Details ·{" "}
                      <code className="font-mono text-[#57534E]">{selectedSession.session_id}</code>
                    </div>
                    <button
                      type="button"
                      onClick={() => setSelectedSession(null)}
                      className="rounded-lg p-1 text-[#57534E] hover:bg-white hover:text-[#18181B]"
                      aria-label="Close Session Details"
                    >
                      <X className="h-3.5 w-3.5" />
                    </button>
                  </div>
                  <div className="grid grid-cols-2 gap-3 sm:grid-cols-4 text-[11px]">
                    <div>
                      <span className="text-[#57534E]">Device UDID: </span>
                      <span className="font-mono text-[#18181B]">{selectedSession.device_udid}</span>
                    </div>
                    <div>
                      <span className="text-[#57534E]">Completed: </span>
                      <span className="font-mono text-[#18181B]">
                        {selectedSession.completed_at
                          ? new Date(selectedSession.completed_at).toLocaleString()
                          : "In Progress"}
                      </span>
                    </div>
                    <div>
                      <span className="text-[#57534E]">Failed Files: </span>
                      <span className="font-mono text-[#E11D48]">{selectedSession.files_failed}</span>
                    </div>
                    <div>
                      <span className="text-[#57534E]">Volume: </span>
                      <span className="font-mono text-[#18181B]">
                        {formatBytes(selectedSession.bytes_transferred)}
                      </span>
                    </div>
                  </div>
                </div>
              )}
            </section>
          )}

          {tab === "settings" && (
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
        <div className="fixed bottom-5 right-5 z-50 max-w-sm rounded-2xl border border-[#E4E1DB] bg-[#18181B] px-4 py-3 text-[#FAF9F6] shadow-xl flex items-start gap-3">
          <CheckCircle2 className="h-4 w-4 text-[#E11D48] shrink-0 mt-0.5" />
          <div className="min-w-0 flex-1">
            <div className="text-xs font-semibold">{toastBanner.title}</div>
            <div className="text-[11px] text-[#D6D3D1] mt-0.5 leading-snug">
              {toastBanner.body}
            </div>
          </div>
          <button
            type="button"
            onClick={() => setToastBanner(null)}
            className="text-[#A8A29E] hover:text-white"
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
