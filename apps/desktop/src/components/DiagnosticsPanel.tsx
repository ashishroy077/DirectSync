import { AlertTriangle, CheckCircle2, Cpu, Download, Link2, RefreshCw, Usb, Wrench } from "lucide-react";
import type { EnvironmentDiagnostics } from "../types";

interface DiagnosticsPanelProps {
  diagnostics: EnvironmentDiagnostics | null;
  loading: boolean;
  settingUp: boolean;
  pairing: boolean;
  installingFfmpeg: boolean;
  onRefresh: () => void;
  onSetupUsb: () => void;
  onPairDevice: () => void;
  onInstallFfmpeg: () => void;
}

export function DiagnosticsPanel({
  diagnostics,
  loading,
  settingUp,
  pairing,
  installingFfmpeg,
  onRefresh,
  onSetupUsb,
  onPairDevice,
  onInstallFfmpeg,
}: DiagnosticsPanelProps) {
  const usb = diagnostics?.usb;
  const android = diagnostics?.android;
  const usbmuxdCount = usb?.usbmuxd_usb_devices ?? 0;
  const embeddedCount = usb?.embedded_usb_devices ?? 0;
  const iosDeviceCount = Math.max(usbmuxdCount, embeddedCount);
  const embeddedReady = Boolean(usb?.embedded_rusbmux_enabled && embeddedCount > 0);
  const usbReady = Boolean(usbmuxdCount > 0 || embeddedReady);
  const adbCount = android?.adb_device_count ?? 0;
  const androidReady = Boolean((android?.ready_device_count ?? 0) > 0 || adbCount > 0);
  const androidChargingOnly = Boolean(android?.needs_file_transfer_mode && adbCount === 0);
  const anyUsbReady = usbReady || androidReady;

  const iosLabel =
    usb?.active_backend === "usbmuxd"
      ? "System usbmuxd"
      : usb?.active_backend === "embedded_rusbmux"
      ? "Embedded rusbmux"
      : usb?.active_backend === "usbmuxd_idle"
      ? "usbmuxd (Waiting)"
      : usb?.active_backend === "embedded_rusbmux_idle"
      ? "rusbmux (Waiting)"
      : "Standby";

  const androidLabel = (android?.ready_device_count ?? 0) > 0
    ? `MTP Ready (${android?.ready_device_count ?? 1})`
    : adbCount > 0
    ? `ADB Ready (${adbCount})`
    : androidChargingOnly
    ? "Charging Only"
    : "MTP Waiting";

  const activeGuidance = androidChargingOnly
    ? android?.guidance
    : androidReady && !usbReady
    ? android?.guidance
    : usb?.guidance;

  return (
    <div className="rounded-2xl border border-[#D7E3EC] bg-white p-4 shadow-[0_1px_2px_rgba(10,37,64,0.04)]">
      <div className="flex items-center justify-between mb-3">
        <div className="flex items-center gap-2 text-[11px] font-semibold uppercase tracking-wider text-[#47617A]">
          <Usb className="h-3.5 w-3.5 text-[#0D9488]" />
          <span>Windows & Device Preflight</span>
        </div>
        <button
          type="button"
          onClick={onRefresh}
          disabled={loading}
          className="rounded-lg p-1.5 text-[#47617A] hover:bg-[#F3F7FA] hover:text-[#0A2540] transition disabled:opacity-50"
          title="Re-check iOS rusbmux, Android MTP/WPD, and sidecar tools"
        >
          <RefreshCw className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`} />
        </button>
      </div>

      <div className="space-y-2.5 text-xs">
        <div className="flex items-center justify-between gap-2">
          <span className="text-[#47617A]">iOS USB</span>
          {usbReady ? (
            <span className="inline-flex items-center gap-1 rounded-full bg-[#0A2540] px-2.5 py-0.5 text-[11px] font-medium text-[#F3F7FA]">
              <CheckCircle2 className="h-3 w-3 text-[#0D9488]" /> {iosLabel}
            </span>
          ) : (
            <span className="inline-flex items-center gap-1 rounded-full border border-[#7A93A8]/35 bg-[#F3F7FA] px-2.5 py-0.5 text-[11px] font-medium text-[#47617A]">
              {iosLabel}
            </span>
          )}
        </div>

        <div className="flex items-center justify-between gap-2">
          <span className="text-[#47617A]">Android USB</span>
          {androidReady ? (
            <span className="inline-flex items-center gap-1 rounded-full bg-[#0A2540] px-2.5 py-0.5 text-[11px] font-medium text-[#F3F7FA]">
              <CheckCircle2 className="h-3 w-3 text-[#0D9488]" /> {androidLabel}
            </span>
          ) : androidChargingOnly ? (
            <span className="inline-flex items-center gap-1 rounded-full bg-[#0D9488]/10 border border-[#0D9488]/25 px-2.5 py-0.5 text-[11px] font-medium text-[#0D9488]">
              <AlertTriangle className="h-3 w-3" /> {androidLabel}
            </span>
          ) : (
            <span className="inline-flex items-center gap-1 rounded-full border border-[#7A93A8]/35 bg-[#F3F7FA] px-2.5 py-0.5 text-[11px] font-medium text-[#47617A]">
              {androidLabel}
            </span>
          )}
        </div>

        <div className="flex items-center justify-between">
          <span className="text-[#47617A]">USB Devices (iOS / MTP / ADB)</span>
          <span className="font-mono font-semibold text-[#0A2540]">
            {iosDeviceCount} / {android?.mtp_device_count ?? 0} / {adbCount}
          </span>
        </div>

        <div className="flex items-center justify-between">
          <span className="text-[#47617A]">iOS Pair Records</span>
          <span className="font-mono font-semibold text-[#0A2540]">
            {usb?.pair_record_count ?? 0}
          </span>
        </div>

        <div className="flex items-center justify-between gap-2">
          <span className="text-[#47617A]">ffmpeg Sidecar</span>
          {diagnostics?.ffmpeg_available ? (
            <span className="inline-flex items-center gap-1 font-medium text-[#0A2540]">
              <Cpu className="h-3 w-3 text-[#0D9488]" />
              Detected
            </span>
          ) : (
            <button
              type="button"
              onClick={onInstallFfmpeg}
              disabled={installingFfmpeg}
              className="inline-flex items-center gap-1 rounded-md border border-[#7A93A8]/45 bg-[#F3F7FA] px-2 py-0.5 text-[11px] font-medium text-[#0A2540] hover:bg-[#E6EFF5] transition disabled:opacity-50"
              title="Install Gyan.FFmpeg via winget for HEVC/MOV transcoding"
            >
              <Download className="h-3 w-3 text-[#0D9488]" />
              {installingFfmpeg ? "Installing..." : "Install ffmpeg"}
            </button>
          )}
        </div>

        {activeGuidance && (
          <p
            className={`mt-2 rounded-lg border p-2.5 text-[11px] leading-relaxed ${
              anyUsbReady && !androidChargingOnly
                ? "border-[#7A93A8]/30 bg-[#F3F7FA] text-[#47617A]"
                : "border-[#0D9488]/25 bg-[#0D9488]/5 text-[#47617A]"
            }`}
          >
            {activeGuidance}
          </p>
        )}

        <div className="grid grid-cols-2 gap-2 pt-1">
          <button
            type="button"
            onClick={onPairDevice}
            disabled={pairing || settingUp}
            className="inline-flex items-center justify-center gap-1.5 rounded-lg border border-[#7A93A8]/45 bg-[#F3F7FA] px-2.5 py-1.5 text-[11px] font-medium text-[#0A2540] hover:bg-[#E6EFF5] transition disabled:opacity-50"
          >
            <Link2 className="h-3 w-3 text-[#0D9488]" />
            {pairing ? "Pairing..." : "Pair iPhone"}
          </button>
          <button
            type="button"
            onClick={onSetupUsb}
            disabled={settingUp || pairing}
            className="inline-flex items-center justify-center gap-1.5 rounded-lg bg-[#0A2540] px-2.5 py-1.5 text-[11px] font-semibold text-[#F3F7FA] hover:bg-[#12365C] transition disabled:opacity-50"
          >
            <Wrench className="h-3 w-3 text-[#0D9488]" />
            {settingUp ? "Checking..." : "1-Click Setup"}
          </button>
        </div>
      </div>
    </div>
  );
}
