import { Check, Copy, Power, QrCode, Radio, RefreshCw, ShieldAlert, ShieldCheck, Sliders, Smartphone, Wifi } from "lucide-react";
import QRCode from "qrcode";
import { useEffect, useState } from "react";
import { formatBytes } from "../api";
import type { FirewallStatus, WifiServerStatus } from "../types";

interface WifiSyncPanelProps {
  status: WifiServerStatus | null;
  busy: boolean;
  firewall: FirewallStatus | null;
  firewallBusy: boolean;
  onStart: () => void;
  onStop: () => void;
  onRotateToken: () => void;
  onAllowFirewall: () => void;
  onOpenSettings: () => void;
}

export function WifiSyncPanel({
  status,
  busy,
  firewall,
  firewallBusy,
  onStart,
  onStop,
  onRotateToken,
  onAllowFirewall,
  onOpenSettings,
}: WifiSyncPanelProps) {
  const [copiedField, setCopiedField] = useState<string | null>(null);
  const [qrDataUrl, setQrDataUrl] = useState<string | null>(null);
  const running = Boolean(status?.running);
  const phoneUrl =
    running && status ? `${status.url}/?token=${encodeURIComponent(status.token)}` : "";

  useEffect(() => {
    if (!phoneUrl) {
      setQrDataUrl(null);
      return;
    }
    let active = true;
    void QRCode.toDataURL(phoneUrl, {
      width: 176,
      margin: 1,
      color: { dark: "#0A2540", light: "#F3F7FA" },
    })
      .then((url) => {
        if (active) setQrDataUrl(url);
      })
      .catch(() => {
        if (active) setQrDataUrl(null);
      });
    return () => {
      active = false;
    };
  }, [phoneUrl]);

  async function copyText(key: string, value: string) {
    try {
      await navigator.clipboard.writeText(value);
      setCopiedField(key);
      setTimeout(() => setCopiedField(null), 1500);
    } catch {
      // Ignore clipboard failures in restricted environments
    }
  }

  return (
    <div className="space-y-6">
      <section className="rounded-2xl border border-[#D7E3EC] bg-white p-6 shadow-[0_1px_2px_rgba(10,37,64,0.04)] space-y-5">
        <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
          <div>
            <div className="flex items-center gap-2">
              <Wifi className={`h-5 w-5 ${running ? "text-[#0D9488]" : "text-[#47617A]"}`} />
              <h2 className="text-base font-semibold text-[#0A2540]">
                Local Wi-Fi Drop Receiver &amp; mDNS
              </h2>
            </div>
            <p className="text-xs text-[#47617A] mt-1">
              Receives full-resolution photos &amp; videos over your local Wi-Fi from an iPhone
              (Safari / Shortcut) or Android phone (Chrome / Files) using BLAKE3 &amp; atomic staging.
            </p>
          </div>

          <button
            type="button"
            onClick={running ? onStop : onStart}
            disabled={busy}
            className={`shrink-0 inline-flex items-center gap-2 rounded-xl px-4 py-2.5 text-xs font-semibold transition disabled:opacity-50 ${
              running
                ? "bg-[#0A2540] text-[#F3F7FA] hover:bg-[#12365C]"
                : "bg-[#0D9488] text-white hover:bg-[#0F766E]"
            }`}
          >
            <Power className="h-4 w-4" />
            {busy ? "Updating..." : running ? "Stop Wi-Fi Receiver" : "Start Wi-Fi Receiver"}
          </button>
        </div>

        <div className="grid grid-cols-1 gap-4 sm:grid-cols-3">
          <div className="rounded-xl border border-[#D7E3EC] bg-[#F3F7FA] p-4">
            <div className="text-xs text-[#47617A]">Status</div>
            <div className="mt-1 flex items-center gap-2 font-mono text-sm font-semibold text-[#0A2540]">
              <Radio className={`h-4 w-4 ${running ? "text-[#0D9488] animate-pulse" : "text-[#7A93A8]"}`} />
              {running ? "Listening (mDNS Active)" : "Stopped"}
            </div>
          </div>

          <div className="rounded-xl border border-[#D7E3EC] bg-[#F3F7FA] p-4">
            <div className="text-xs text-[#47617A]">Files Received (Session)</div>
            <div className="mt-1 font-mono tabular-nums text-2xl font-bold text-[#0A2540]">
              {status?.files_received ?? 0}
            </div>
          </div>

          <div className="rounded-xl border border-[#D7E3EC] bg-[#F3F7FA] p-4">
            <div className="text-xs text-[#47617A]">Volume Received</div>
            <div className="mt-1 font-mono tabular-nums text-2xl font-bold text-[#0D9488]">
              {formatBytes(status?.bytes_received ?? 0)}
            </div>
          </div>
        </div>

        {running && status && (
          <div className="grid grid-cols-1 gap-4 lg:grid-cols-[180px_minmax(0,1fr)] items-center rounded-2xl border border-[#D7E3EC] bg-[#F3F7FA] p-4">
            <div className="flex flex-col items-center justify-center rounded-xl border border-[#D7E3EC] bg-white p-2">
              {qrDataUrl ? (
                <img
                  src={qrDataUrl}
                  alt="Scan with Phone Camera to open DirectSync Wi-Fi Drop"
                  className="h-40 w-40 object-contain"
                />
              ) : (
                <div className="flex h-40 w-40 items-center justify-center text-[#7A93A8]">
                  <QrCode className="h-10 w-10" />
                </div>
              )}
              <span className="mt-1 text-[10px] font-medium text-[#47617A]">
                Scan with Phone Camera
              </span>
            </div>

            <div className="space-y-3 min-w-0">
              <div className="rounded-xl border border-[#D7E3EC] bg-white p-3">
                <div className="text-[11px] font-medium text-[#47617A] mb-1">
                  Phone Browser Upload Page (iPhone Safari &amp; Android Chrome)
                </div>
                <div className="flex items-center justify-between gap-2">
                  <code className="text-xs font-mono text-[#0A2540] truncate">{phoneUrl}</code>
                  <button
                    type="button"
                    onClick={() => void copyText("phone", phoneUrl)}
                    className="shrink-0 rounded-lg border border-[#C3D4E2] bg-[#F3F7FA] px-2 py-1 text-[11px] text-[#0A2540] hover:bg-[#E6EFF5]"
                  >
                    {copiedField === "phone" ? (
                      <Check className="h-3.5 w-3.5 text-[#0D9488]" />
                    ) : (
                      <Copy className="h-3.5 w-3.5" />
                    )}
                  </button>
                </div>
              </div>

              <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                <div className="rounded-xl border border-[#D7E3EC] bg-white p-3 min-w-0">
                  <div className="text-[11px] font-medium text-[#47617A] mb-1">
                    API Upload Endpoint
                  </div>
                  <div className="flex items-center justify-between gap-2">
                    <code className="text-xs font-mono text-[#0A2540] truncate">
                      {status.url}/api/v1/upload
                    </code>
                    <button
                      type="button"
                      onClick={() => void copyText("url", `${status.url}/api/v1/upload`)}
                      className="shrink-0 rounded-lg border border-[#C3D4E2] bg-[#F3F7FA] px-2 py-1 text-[11px] text-[#0A2540] hover:bg-[#E6EFF5]"
                    >
                      {copiedField === "url" ? (
                        <Check className="h-3.5 w-3.5 text-[#0D9488]" />
                      ) : (
                        <Copy className="h-3.5 w-3.5" />
                      )}
                    </button>
                  </div>
                </div>

                <div className="rounded-xl border border-[#D7E3EC] bg-white p-3 min-w-0">
                  <div className="text-[11px] font-medium text-[#47617A] mb-1">
                    Pairing Token (<code className="font-mono">X-DirectSync-Token</code>)
                  </div>
                  <div className="flex items-center justify-between gap-2">
                    <code className="text-xs font-mono font-semibold text-[#0D9488] truncate">
                      {status.token}
                    </code>
                    <div className="flex items-center gap-1 shrink-0">
                      <button
                        type="button"
                        onClick={onRotateToken}
                        disabled={busy}
                        className="rounded-lg border border-[#C3D4E2] bg-[#F3F7FA] px-2 py-1 text-[11px] text-[#0A2540] hover:bg-[#E6EFF5] disabled:opacity-50"
                        title="Generate new token and invalidate previous QR link"
                      >
                        <RefreshCw className={`h-3.5 w-3.5 ${busy ? "animate-spin" : ""}`} />
                      </button>
                      <button
                        type="button"
                        onClick={() => void copyText("token", status.token)}
                        className="rounded-lg border border-[#C3D4E2] bg-[#F3F7FA] px-2 py-1 text-[11px] text-[#0A2540] hover:bg-[#E6EFF5]"
                      >
                        {copiedField === "token" ? (
                          <Check className="h-3.5 w-3.5 text-[#0D9488]" />
                        ) : (
                          <Copy className="h-3.5 w-3.5" />
                        )}
                      </button>
                    </div>
                  </div>
                </div>
              </div>
            </div>
          </div>
        )}
      </section>

      <section className="rounded-2xl border border-[#D7E3EC] bg-white p-5 shadow-[0_1px_2px_rgba(10,37,64,0.04)] flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
        <div>
          <div className="flex items-center gap-2">
            {firewall?.allowed ? (
              <ShieldCheck className="h-4 w-4 text-[#0A2540]" />
            ) : (
              <ShieldAlert className="h-4 w-4 text-[#0D9488]" />
            )}
            <h3 className="text-sm font-semibold text-[#0A2540]">
              Windows Firewall Rule (TCP Port {firewall?.port ?? 58420})
            </h3>
          </div>
          <p className="text-xs text-[#47617A] mt-1">
            {firewall?.message ??
              "Ensure Windows Defender Firewall permits local LAN uploads from iPhone or Android."}
          </p>
        </div>
        <div className="flex items-center gap-2 shrink-0">
          {firewall?.allowed ? (
            <span className="inline-flex items-center gap-1.5 rounded-full bg-[#0A2540] px-3 py-1 text-xs font-medium text-[#F3F7FA]">
              <Check className="h-3.5 w-3.5 text-[#0D9488]" /> Port Open
            </span>
          ) : (
            <button
              type="button"
              onClick={onAllowFirewall}
              disabled={firewallBusy}
              className="inline-flex items-center gap-2 rounded-xl bg-[#0A2540] px-3.5 py-2 text-xs font-semibold text-[#F3F7FA] hover:bg-[#12365C] transition disabled:opacity-50"
            >
              <ShieldCheck className="h-3.5 w-3.5 text-[#0D9488]" />
              {firewallBusy ? "Applying..." : "Allow on Firewall"}
            </button>
          )}
          <button
            type="button"
            onClick={onOpenSettings}
            className="inline-flex items-center gap-1.5 rounded-xl border border-[#C3D4E2] bg-[#F3F7FA] px-3 py-2 text-xs font-medium text-[#0A2540] hover:bg-[#E6EFF5] transition"
          >
            <Sliders className="h-3.5 w-3.5 text-[#47617A]" />
            Auto-Start Settings
          </button>
        </div>
      </section>

      <div className="grid grid-cols-1 gap-6 lg:grid-cols-2">
        <section className="rounded-2xl border border-[#D7E3EC] bg-white p-6 shadow-[0_1px_2px_rgba(10,37,64,0.04)] space-y-3">
          <div className="flex items-center gap-2 text-sm font-semibold text-[#0A2540]">
            <Smartphone className="h-4 w-4 text-[#0D9488]" />
            <span>iPhone Shortcut &amp; Safari Drop</span>
          </div>
          <ol className="list-decimal list-inside space-y-1.5 text-xs text-[#47617A] leading-relaxed">
            <li>
              <strong>Zero-install Safari Drop:</strong> Scan the QR code above and pick photos
              using <strong>Options → Format: Current</strong> to preserve original HEIC &amp; Live Photos.
            </li>
            <li>
              <strong>Batch Shortcuts automation:</strong> In Apple <strong>Shortcuts</strong>, pair{" "}
              <strong>Select Photos</strong> + <strong>Get Contents of URL</strong> (<code className="font-mono">POST</code> to{" "}
              <code className="font-mono text-[#0A2540]">/api/v1/upload</code>) with headers{" "}
              <code className="font-mono text-[#0A2540]">X-DirectSync-Token</code> &amp;{" "}
              <code className="font-mono text-[#0A2540]">X-Remote-Path</code>.
            </li>
          </ol>
        </section>

        <section className="rounded-2xl border border-[#D7E3EC] bg-white p-6 shadow-[0_1px_2px_rgba(10,37,64,0.04)] space-y-3">
          <div className="flex items-center gap-2 text-sm font-semibold text-[#0A2540]">
            <Smartphone className="h-4 w-4 text-[#0A2540]" />
            <span>Android Chrome / Files Wireless Drop</span>
          </div>
          <ol className="list-decimal list-inside space-y-1.5 text-xs text-[#47617A] leading-relaxed">
            <li>
              Scan the QR code with your Android camera or Google Lens to open{" "}
              <strong>DirectSync Wi-Fi Drop</strong> in Chrome.
            </li>
            <li>
              Tap <strong>Choose Photos &amp; Videos → Browse</strong> to select full-resolution JPEGs,{" "}
              <code className="font-mono">.DNG</code> RAWs, Pixel/Samsung Motion Photos, and videos over local Wi-Fi.
            </li>
          </ol>
        </section>
      </div>
    </div>
  );
}
