import {
  CheckCircle2,
  Cpu,
  Database,
  HardDriveDownload,
  History,
  Lock,
  ShieldCheck,
  Sliders,
  Smartphone,
  Usb,
  Wifi,
} from "lucide-react";
import type { EnvironmentDiagnostics } from "../types";

interface AboutPageProps {
  diagnostics: EnvironmentDiagnostics | null;
  destPath: string;
  onNavigate: (tab: "backup" | "wifi" | "verify" | "history" | "settings") => void;
}

export function AboutPage({ diagnostics, destPath, onNavigate }: AboutPageProps) {
  return (
    <div className="space-y-6">
      {/* Hero Banner */}
      <section className="relative overflow-hidden rounded-2xl border border-[#18181B]/15 bg-[#18181B] p-7 text-[#FAF9F6] shadow-sm">
        <div className="flex flex-col gap-6 md:flex-row md:items-center md:justify-between">
          <div className="flex items-start gap-4">
            <img
              src="/app-icon.png"
              alt="DirectSync"
              className="h-16 w-16 shrink-0 rounded-2xl border border-white/15 bg-[#FAF9F6] object-contain p-1 shadow-md"
            />
            <div className="space-y-1.5">
              <div className="flex flex-wrap items-center gap-2.5">
                <h2 className="text-2xl font-bold tracking-tight text-white">DirectSync</h2>
                <span className="rounded-full bg-[#E11D48] px-2.5 py-0.5 font-mono text-xs font-semibold text-white">
                  v0.3.0
                </span>
                <span className="rounded-full border border-white/20 bg-white/10 px-2.5 py-0.5 text-[11px] font-medium text-[#E7E5E4]">
                  iOS + Android
                </span>
              </div>
              <p className="max-w-2xl text-sm text-[#D6D3D1] leading-relaxed">
                Deterministic, zero-cloud phone-to-PC photo &amp; video backup engine. Built in
                Rust with native USB transport, crash-resumable atomic staging, and full BLAKE3
                integrity verification.
              </p>
            </div>
          </div>

          <div className="flex flex-wrap gap-2 shrink-0">
            <button
              type="button"
              onClick={() => onNavigate("settings")}
              className="inline-flex items-center gap-2 rounded-xl border border-white/20 bg-white/10 px-4 py-2 text-xs font-semibold text-white hover:bg-white/15 transition"
            >
              <Sliders className="h-3.5 w-3.5 text-[#E11D48]" />
              Open Settings
            </button>
            <button
              type="button"
              onClick={() => onNavigate("verify")}
              className="inline-flex items-center gap-2 rounded-xl bg-[#E11D48] px-4 py-2 text-xs font-semibold text-white hover:bg-[#BE123C] transition"
            >
              <ShieldCheck className="h-3.5 w-3.5" />
              Run BLAKE3 Audit
            </button>
          </div>
        </div>
      </section>

      {/* Architecture Pillars */}
      <section className="grid grid-cols-1 gap-4 md:grid-cols-3">
        <div className="rounded-2xl border border-[#E4E1DB] bg-white p-5 shadow-[0_1px_2px_rgba(24,24,27,0.04)] space-y-2.5">
          <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-[#FAF9F6] border border-[#E4E1DB]">
            <Usb className="h-4 w-4 text-[#E11D48]" />
          </div>
          <h3 className="text-sm font-semibold text-[#18181B]">Zero External User Bloat</h3>
          <p className="text-xs text-[#57534E] leading-relaxed">
            iOS connects via embedded <code className="font-mono text-[#18181B]">rusbmux</code> (or{" "}
            <code className="font-mono text-[#18181B]">usbmuxd</code>) and Android connects via
            built-in Windows Portable Devices (<code className="font-mono text-[#18181B]">MTP</code>
            ) — no iTunes, Apple Devices, Android Studio, or <code className="font-mono">adb.exe</code>{" "}
            required.
          </p>
        </div>

        <div className="rounded-2xl border border-[#E4E1DB] bg-white p-5 shadow-[0_1px_2px_rgba(24,24,27,0.04)] space-y-2.5">
          <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-[#FAF9F6] border border-[#E4E1DB]">
            <Lock className="h-4 w-4 text-[#E11D48]" />
          </div>
          <h3 className="text-sm font-semibold text-[#18181B]">Crash-Safe &amp; Verified</h3>
          <p className="text-xs text-[#57534E] leading-relaxed">
            Every asset streams into a deterministic <code className="font-mono">.part</code> staging
            file on the destination volume, resumes interrupted large transfers by byte offset, and
            commits atomically after <code className="font-mono">BLAKE3</code> hashing.
          </p>
        </div>

        <div className="rounded-2xl border border-[#E4E1DB] bg-white p-5 shadow-[0_1px_2px_rgba(24,24,27,0.04)] space-y-2.5">
          <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-[#FAF9F6] border border-[#E4E1DB]">
            <Smartphone className="h-4 w-4 text-[#E11D48]" />
          </div>
          <h3 className="text-sm font-semibold text-[#18181B]">Smart Media Intelligence</h3>
          <p className="text-xs text-[#57534E] leading-relaxed">
            Preserves iOS Live Photo bundles &amp; <code className="font-mono">.AAE</code> edits,
            extracts Google Pixel &amp; Samsung Motion Photo{" "}
            <code className="font-mono">.mp4</code> clips, indexes <code className="font-mono">.DNG</code>{" "}
            RAW captures, and recovers dates from OEM filenames.
          </p>
        </div>
      </section>

      {/* Runtime & Capabilities Matrix */}
      <div className="grid grid-cols-1 gap-6 lg:grid-cols-2">
        <section className="rounded-2xl border border-[#E4E1DB] bg-white p-6 shadow-[0_1px_2px_rgba(24,24,27,0.04)] space-y-4">
          <div className="flex items-center gap-2 text-sm font-semibold text-[#18181B]">
            <Cpu className="h-4 w-4 text-[#E11D48]" />
            <span>Engine &amp; Runtime Details</span>
          </div>
          <dl className="divide-y divide-[#E4E1DB]/70 text-xs">
            <div className="flex items-center justify-between py-2.5">
              <dt className="text-[#57534E]">Application Version</dt>
              <dd className="font-mono font-semibold text-[#18181B]">0.3.0 (x64 Windows)</dd>
            </div>
            <div className="flex items-center justify-between py-2.5">
              <dt className="text-[#57534E]">Core Engine</dt>
              <dd className="font-mono text-[#18181B]">directsync-core + Tauri v2</dd>
            </div>
            <div className="flex items-center justify-between py-2.5">
              <dt className="text-[#57534E]">Database Schema</dt>
              <dd className="font-mono text-[#18181B]">SQLite WAL v2 (Multi-Platform)</dd>
            </div>
            <div className="flex items-center justify-between py-2.5">
              <dt className="text-[#57534E]">iOS USB Backend</dt>
              <dd className="font-mono text-[#18181B]">
                {diagnostics?.usb.active_backend ?? "embedded_rusbmux"}
              </dd>
            </div>
            <div className="flex items-center justify-between py-2.5">
              <dt className="text-[#57534E]">Android USB Backend</dt>
              <dd className="font-mono text-[#18181B]">
                {diagnostics?.android.mtp_supported ? "Windows WPD / MTP" : "Wi-Fi Drop"}
              </dd>
            </div>
            <div className="flex items-center justify-between py-2.5">
              <dt className="text-[#57534E]">Active Backup Root</dt>
              <dd className="font-mono text-[#18181B] truncate max-w-[260px]" title={destPath}>
                {destPath}
              </dd>
            </div>
            <div className="flex items-center justify-between py-2.5">
              <dt className="text-[#57534E]">ffmpeg Sidecar</dt>
              <dd className="font-mono text-[#18181B] truncate max-w-[260px]">
                {diagnostics?.ffmpeg_available
                  ? diagnostics.ffmpeg_path ?? "Detected"
                  : "Not installed (optional)"}
              </dd>
            </div>
            <div className="flex items-center justify-between py-2.5">
              <dt className="text-[#57534E]">Release Checksums</dt>
              <dd className="font-mono text-[#18181B]">
                SHA256SUMS.txt (NSIS + Portable)
              </dd>
            </div>
          </dl>
        </section>

        <section className="rounded-2xl border border-[#E4E1DB] bg-white p-6 shadow-[0_1px_2px_rgba(24,24,27,0.04)] space-y-4">
          <div className="flex items-center gap-2 text-sm font-semibold text-[#18181B]">
            <HardDriveDownload className="h-4 w-4 text-[#E11D48]" />
            <span>Supported Transports &amp; Quick Navigation</span>
          </div>
          <ul className="space-y-2.5 text-xs">
            <li className="flex items-start gap-2.5 rounded-xl border border-[#E4E1DB] bg-[#FAF9F6] p-3">
              <CheckCircle2 className="h-4 w-4 text-[#E11D48] shrink-0 mt-0.5" />
              <div>
                <div className="font-semibold text-[#18181B]">Wired iPhone (USB / AFC)</div>
                <div className="text-[#57534E] mt-0.5">
                  Unlock iPhone &amp; tap <strong>Trust This Computer</strong>. Supports Live Photos,{" "}
                  <code className="font-mono">.HEIC</code>, <code className="font-mono">.MOV</code>, and{" "}
                  <code className="font-mono">.AAE</code> edits.
                </div>
              </div>
            </li>
            <li className="flex items-start gap-2.5 rounded-xl border border-[#E4E1DB] bg-[#FAF9F6] p-3">
              <CheckCircle2 className="h-4 w-4 text-[#E11D48] shrink-0 mt-0.5" />
              <div>
                <div className="font-semibold text-[#18181B]">Wired Android (Windows WPD / MTP)</div>
                <div className="text-[#57534E] mt-0.5">
                  Swipe down the USB notification and choose <strong>File transfer</strong>. Scans{" "}
                  <code className="font-mono">/DCIM</code>, <code className="font-mono">/Pictures</code>,
                  and <code className="font-mono">/Movies</code>.
                </div>
              </div>
            </li>
            <li className="flex items-start gap-2.5 rounded-xl border border-[#E4E1DB] bg-[#FAF9F6] p-3">
              <Wifi className="h-4 w-4 text-[#18181B] shrink-0 mt-0.5" />
              <div className="flex-1">
                <div className="font-semibold text-[#18181B]">Wireless LAN Wi-Fi Drop</div>
                <div className="text-[#57534E] mt-0.5">
                  Scan QR code from iPhone Safari, iOS Shortcuts, or Android Chrome on the same Wi-Fi.
                </div>
              </div>
              <button
                type="button"
                onClick={() => onNavigate("wifi")}
                className="shrink-0 rounded-lg border border-[#D8D4CC] bg-white px-2.5 py-1 text-[11px] font-semibold text-[#18181B] hover:bg-[#F2EFE9]"
              >
                Open
              </button>
            </li>
          </ul>
          <div className="flex flex-wrap gap-2 pt-1">
            <button
              type="button"
              onClick={() => onNavigate("backup")}
              className="inline-flex items-center gap-1.5 rounded-xl bg-[#18181B] px-3.5 py-2 text-xs font-semibold text-[#FAF9F6] hover:bg-[#27272A] transition"
            >
              <Database className="h-3.5 w-3.5 text-[#E11D48]" />
              Back to Workspace
            </button>
            <button
              type="button"
              onClick={() => onNavigate("history")}
              className="inline-flex items-center gap-1.5 rounded-xl border border-[#D8D4CC] bg-[#FAF9F6] px-3.5 py-2 text-xs font-semibold text-[#18181B] hover:bg-[#F2EFE9] transition"
            >
              <History className="h-3.5 w-3.5 text-[#57534E]" />
              View Session History
            </button>
          </div>
        </section>
      </div>
    </div>
  );
}
