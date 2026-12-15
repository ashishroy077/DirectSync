import { Activity, Clock, Download, Gauge, Terminal } from "lucide-react";
import { formatBytes } from "../api";
import type { LogEntry, SyncProgressEvent } from "../types";

interface LiveMonitorProps {
  syncing: boolean;
  paused?: boolean;
  progress: SyncProgressEvent | null;
  logs: LogEntry[];
  onExportLog?: () => void;
}

function formatEta(seconds: number | null | undefined): string {
  if (seconds === null || seconds === undefined) return "—";
  if (seconds < 60) return `${seconds}s`;
  const m = Math.floor(seconds / 60);
  const s = seconds % 60;
  return `${m}m ${s}s`;
}

export function LiveMonitor({ syncing, paused = false, progress, logs, onExportLog }: LiveMonitorProps) {
  const pct =
    progress && progress.total_bytes > 0
      ? Math.min(100, Math.round((progress.bytes_transferred / progress.total_bytes) * 100))
      : 0;

  return (
    <div className="grid grid-cols-1 gap-4 lg:grid-cols-5">
      <div className="lg:col-span-3 rounded-2xl border border-[#E4E1DB] bg-white p-5 shadow-[0_1px_2px_rgba(24,24,27,0.04)]">
        <div className="flex items-center justify-between mb-3">
          <div className="flex items-center gap-2 text-sm font-semibold text-[#18181B]">
            <Activity className={`h-4 w-4 ${syncing ? "text-[#E11D48] animate-pulse" : paused ? "text-[#E11D48]" : "text-[#57534E]"}`} />
            <span>Live Transfer Monitor</span>
            {paused && !syncing && (
              <span className="rounded-full bg-[#18181B] px-2 py-0.5 text-[10px] font-semibold text-[#FAF9F6]">
                Paused
              </span>
            )}
          </div>
          <span className="font-mono tabular-nums text-xs font-semibold text-[#E11D48]">{pct}%</span>
        </div>

        <div className="h-2.5 w-full overflow-hidden rounded-full bg-[#F2EFE9]">
          <div
            className="h-full bg-[#E11D48] transition-all duration-200 rounded-full"
            style={{ width: `${pct}%` }}
          />
        </div>

        <div className="mt-4 grid grid-cols-3 gap-3">
          <div className="rounded-xl border border-[#E4E1DB] bg-[#FAF9F6] p-3">
            <div className="flex items-center gap-1.5 text-[11px] text-[#57534E]">
              <Gauge className="h-3.5 w-3.5 text-[#E11D48]" />
              <span>Throughput</span>
            </div>
            <div className="mt-1 font-mono tabular-nums text-base font-semibold text-[#18181B]">
              {paused && !syncing
                ? "Paused"
                : progress
                ? `${progress.throughput_mbps.toFixed(1)} MB/s`
                : "0.0 MB/s"}
            </div>
          </div>

          <div className="rounded-xl border border-[#E4E1DB] bg-[#FAF9F6] p-3">
            <div className="flex items-center gap-1.5 text-[11px] text-[#57534E]">
              <Clock className="h-3.5 w-3.5 text-[#57534E]" />
              <span>Est. Remaining</span>
            </div>
            <div className="mt-1 font-mono tabular-nums text-base font-semibold text-[#18181B]">
              {paused && !syncing ? "Paused" : formatEta(progress?.eta_seconds)}
            </div>
          </div>

          <div className="rounded-xl border border-[#E4E1DB] bg-[#FAF9F6] p-3">
            <div className="text-[11px] text-[#57534E]">Transferred</div>
            <div className="mt-1 font-mono tabular-nums text-base font-semibold text-[#18181B]">
              {progress
                ? `${formatBytes(progress.bytes_transferred)} / ${formatBytes(progress.total_bytes)}`
                : "0 B"}
            </div>
          </div>
        </div>

        <div className="mt-3 truncate rounded-xl border border-[#E4E1DB] bg-[#FAF9F6] px-3 py-2 font-mono text-xs text-[#57534E]">
          {progress
            ? `[${progress.file_index}/${progress.total_files}] ${progress.current_file}`
            : "Idle — click Scan to preview pending media."}
        </div>
      </div>

      <div className="lg:col-span-2 rounded-2xl border border-[#E4E1DB] bg-white p-5 shadow-[0_1px_2px_rgba(24,24,27,0.04)] flex flex-col">
        <div className="flex items-center justify-between gap-2 mb-2">
          <div className="flex items-center gap-2 text-sm font-semibold text-[#18181B]">
            <Terminal className="h-4 w-4 text-[#57534E]" />
            <span>Activity & Error Log</span>
          </div>
          {onExportLog && logs.length > 0 && (
            <button
              type="button"
              onClick={onExportLog}
              className="inline-flex items-center gap-1 rounded border border-[#A8A29E]/45 bg-[#FAF9F6] px-2 py-0.5 text-[11px] font-medium text-[#18181B] hover:bg-[#F2EFE9]"
              title="Export log to destination folder"
            >
              <Download className="h-3 w-3 text-[#E11D48]" />
              Export
            </button>
          )}
        </div>
        <div className="flex-1 max-h-44 overflow-y-auto space-y-1.5 pr-1 font-mono text-[11px]">
          {logs.length === 0 ? (
            <div className="text-[#A8A29E]">No events recorded yet.</div>
          ) : (
            logs.map((entry) => (
              <div
                key={entry.id}
                className={`rounded-md px-2.5 py-1.5 border ${
                  entry.level === "error"
                    ? "border-[#E11D48]/30 bg-[#E11D48]/10 text-[#9F1239]"
                    : entry.level === "warn"
                    ? "border-[#A8A29E]/40 bg-[#F5F3EE] text-[#57534E]"
                    : entry.level === "success"
                    ? "border-[#18181B]/15 bg-[#18181B] text-[#FAF9F6]"
                    : "border-[#A8A29E]/25 bg-[#FAF9F6] text-[#57534E]"
                }`}
              >
                <span className="opacity-60 mr-1.5">[{entry.timestamp}]</span>
                {entry.message}
              </div>
            ))
          )}
        </div>
      </div>
    </div>
  );
}
