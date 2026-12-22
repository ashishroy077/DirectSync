import { formatBytes } from "../api";
import type { AssetType, RemoteMediaEntry } from "../types";

interface StorageBreakdownProps {
  entries: RemoteMediaEntry[];
}

const CATEGORY_META: Record<AssetType, { label: string; color: string }> = {
  PHOTO: { label: "Photos (HEIC/JPG)", color: "bg-[#0A2540]" },
  RAW_PHOTO: { label: "RAW Photos (.DNG)", color: "bg-[#71717A]" },
  VIDEO: { label: "Videos (MOV/MP4)", color: "bg-[#0D9488]" },
  LIVE_PHOTO_VIDEO: { label: "Live Photo Clips", color: "bg-[#47617A]" },
  EDIT_RENDER: { label: "Edited Renders", color: "bg-[#7A93A8]" },
  EDIT_SIDECAR: { label: "Sidecars (.AAE)", color: "bg-[#D6D3D1]" },
};

export function StorageBreakdown({ entries }: StorageBreakdownProps) {
  const totals = new Map<AssetType, { count: number; bytes: number }>();
  let grandBytes = 0;

  for (const e of entries) {
    const prev = totals.get(e.asset_type) ?? { count: 0, bytes: 0 };
    totals.set(e.asset_type, {
      count: prev.count + 1,
      bytes: prev.bytes + e.file_size,
    });
    grandBytes += e.file_size;
  }

  const ordered = (Object.keys(CATEGORY_META) as AssetType[])
    .map((type) => ({
      type,
      meta: CATEGORY_META[type],
      stats: totals.get(type) ?? { count: 0, bytes: 0 },
    }))
    .filter((item) => item.stats.count > 0);

  return (
    <div className="rounded-2xl border border-[#D7E3EC] bg-white p-5 shadow-[0_1px_2px_rgba(10,37,64,0.04)]">
      <div className="flex items-center justify-between mb-3">
        <h3 className="text-sm font-semibold text-[#0A2540]">Media Storage Breakdown</h3>
        <span className="text-xs font-mono text-[#47617A]">
          {entries.length} pending ({formatBytes(grandBytes)})
        </span>
      </div>

      <div className="h-3 w-full overflow-hidden rounded-full bg-[#E6EFF5] flex">
        {ordered.map((item) => {
          const pct = grandBytes > 0 ? Math.max(2, (item.stats.bytes / grandBytes) * 100) : 0;
          return (
            <div
              key={item.type}
              style={{ width: `${pct}%` }}
              className={`${item.meta.color} transition-all`}
              title={`${item.meta.label}: ${formatBytes(item.stats.bytes)}`}
            />
          );
        })}
      </div>

      <div className="mt-3 grid grid-cols-2 gap-2 sm:grid-cols-3">
        {ordered.map((item) => (
          <div
            key={item.type}
            className="flex items-center justify-between rounded-lg border border-[#7A93A8]/25 bg-[#F3F7FA] px-2.5 py-1.5 text-xs"
          >
            <div className="flex items-center gap-2 truncate">
              <span className={`h-2.5 w-2.5 shrink-0 rounded-full ${item.meta.color}`} />
              <span className="truncate text-[#47617A]">{item.meta.label}</span>
            </div>
            <span className="ml-2 shrink-0 font-mono text-[#0A2540]">
              {item.stats.count} · {formatBytes(item.stats.bytes)}
            </span>
          </div>
        ))}
      </div>
    </div>
  );
}
