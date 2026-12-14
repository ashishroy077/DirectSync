import {
  BarChart3,
  Check,
  Copy,
  ExternalLink,
  Film,
  FolderSearch,
  Image as ImageIcon,
  LayoutGrid,
  List,
  RefreshCw,
  Search,
  Sparkles,
  X,
} from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import {
  formatBytes,
  getAssetThumbnail,
  getStorageAnalytics,
  listBackedUpAssets,
  revealInExplorer,
} from "../api";
import type { AssetType, BackedUpAsset, StorageAnalyticsSummary } from "../types";

interface LibraryPageProps {
  destPath: string;
  onLog: (level: "info" | "warn" | "error" | "success", message: string) => void;
}

function AssetThumbnailCard({
  destPath,
  asset,
  onSelect,
  onReveal,
}: {
  destPath: string;
  asset: BackedUpAsset;
  onSelect: (asset: BackedUpAsset, thumb: string | null) => void;
  onReveal: (relPath: string) => void;
}) {
  const [thumb, setThumb] = useState<string | null>(null);
  const [attempted, setAttempted] = useState(false);

  useEffect(() => {
    let active = true;
    void getAssetThumbnail(destPath, asset.relative_local_path, 224)
      .then((url) => {
        if (active) {
          setThumb(url);
          setAttempted(true);
        }
      })
      .catch(() => {
        if (active) setAttempted(true);
      });
    return () => {
      active = false;
    };
  }, [destPath, asset.relative_local_path]);

  const fileName = asset.relative_local_path.split(/[\\/]/).pop() ?? asset.relative_local_path;
  const isVideo = asset.asset_type === "VIDEO" || asset.asset_type === "LIVE_PHOTO_VIDEO";

  return (
    <div className="group rounded-2xl border border-[#E4E1DB] bg-[#FAF9F6] overflow-hidden flex flex-col transition hover:border-[#18181B]">
      <button
        type="button"
        onClick={() => onSelect(asset, thumb)}
        className="relative aspect-square w-full bg-[#F2EFE9] flex items-center justify-center overflow-hidden"
      >
        {thumb ? (
          <img
            src={thumb}
            alt={fileName}
            className="h-full w-full object-cover transition-transform duration-200 group-hover:scale-105"
          />
        ) : (
          <div className="flex flex-col items-center gap-1.5 text-[#A8A29E] px-2 text-center">
            {isVideo ? <Film className="h-7 w-7" /> : <ImageIcon className="h-7 w-7" />}
            <span className="font-mono text-[10px]">
              {attempted ? asset.asset_type : "Loading..."}
            </span>
          </div>
        )}
        <span className="absolute top-2 left-2 rounded-md bg-[#18181B]/85 px-1.5 py-0.5 font-mono text-[9px] font-semibold text-[#FAF9F6]">
          {asset.asset_type}
        </span>
      </button>

      <div className="p-2.5 flex items-center justify-between gap-2 bg-white border-t border-[#E4E1DB]">
        <div className="min-w-0">
          <div className="font-mono text-[11px] font-medium text-[#18181B] truncate" title={fileName}>
            {fileName}
          </div>
          <div className="font-mono text-[10px] text-[#57534E] tabular-nums">
            {formatBytes(asset.file_size)}
            {asset.captured_at ? ` · ${asset.captured_at.slice(0, 10)}` : ""}
          </div>
        </div>
        <button
          type="button"
          onClick={() => onReveal(asset.relative_local_path)}
          className="shrink-0 rounded-lg border border-[#E4E1DB] bg-[#FAF9F6] p-1.5 text-[#57534E] hover:text-[#18181B]"
          title="Reveal in File Explorer"
        >
          <ExternalLink className="h-3 w-3 text-[#E11D48]" />
        </button>
      </div>
    </div>
  );
}

export function LibraryPage({ destPath, onLog }: LibraryPageProps) {
  const [assets, setAssets] = useState<BackedUpAsset[]>([]);
  const [analytics, setAnalytics] = useState<StorageAnalyticsSummary | null>(null);
  const [loading, setLoading] = useState(false);
  const [search, setSearch] = useState("");
  const [assetType, setAssetType] = useState<"ALL" | AssetType>("ALL");
  const [viewMode, setViewMode] = useState<"grid" | "table">("grid");
  const [copiedId, setCopiedId] = useState<number | null>(null);
  const [previewItem, setPreviewItem] = useState<{
    asset: BackedUpAsset;
    thumb: string | null;
  } | null>(null);

  const loadData = useCallback(async () => {
    setLoading(true);
    try {
      const [rows, stats] = await Promise.all([
        listBackedUpAssets({
          destPath,
          limit: viewMode === "grid" ? 120 : 400,
          search,
          assetType,
        }),
        getStorageAnalytics(destPath),
      ]);
      setAssets(rows);
      setAnalytics(stats);
    } catch (err) {
      onLog("error", `Failed to load backed-up library: ${String(err)}`);
    } finally {
      setLoading(false);
    }
  }, [destPath, search, assetType, viewMode, onLog]);

  useEffect(() => {
    const timer = setTimeout(() => {
      void loadData();
    }, 150);
    return () => clearTimeout(timer);
  }, [loadData]);

  async function handleCopyHash(id: number, hash: string) {
    try {
      await navigator.clipboard.writeText(hash);
      setCopiedId(id);
      setTimeout(() => setCopiedId(null), 1500);
    } catch {
      // Ignore clipboard failures
    }
  }

  async function handleReveal(relPath: string) {
    try {
      await revealInExplorer(destPath, relPath);
    } catch (err) {
      onLog("error", `Could not reveal file: ${String(err)}`);
    }
  }

  return (
    <div className="space-y-5">
      {/* Storage Analytics Strip */}
      {analytics && (
        <section className="grid grid-cols-1 gap-4 md:grid-cols-3">
          <div className="rounded-2xl border border-[#E4E1DB] bg-white p-4 shadow-[0_1px_2px_rgba(24,24,27,0.04)]">
            <div className="flex items-center justify-between text-xs text-[#57534E]">
              <span>Archived Unique Media</span>
              <BarChart3 className="h-3.5 w-3.5 text-[#E11D48]" />
            </div>
            <div className="mt-1 font-mono tabular-nums text-2xl font-bold text-[#18181B]">
              {analytics.unique_stored_files}{" "}
              <span className="text-xs font-normal text-[#57534E]">
                ({formatBytes(analytics.total_stored_bytes)})
              </span>
            </div>
          </div>

          <div className="rounded-2xl border border-[#E4E1DB] bg-white p-4 shadow-[0_1px_2px_rgba(24,24,27,0.04)]">
            <div className="flex items-center justify-between text-xs text-[#57534E]">
              <span>Deduplication Savings</span>
              <Sparkles className="h-3.5 w-3.5 text-[#E11D48]" />
            </div>
            <div className="mt-1 font-mono tabular-nums text-2xl font-bold text-[#E11D48]">
              {formatBytes(analytics.deduped_bytes_saved)}{" "}
              <span className="text-xs font-normal text-[#57534E]">
                ({analytics.deduped_files} duplicate skips)
              </span>
            </div>
          </div>

          <div className="rounded-2xl border border-[#E4E1DB] bg-white p-4 shadow-[0_1px_2px_rgba(24,24,27,0.04)] space-y-1.5">
            <div className="text-xs text-[#57534E]">Top Years &amp; Devices</div>
            <div className="flex flex-wrap gap-1.5">
              {analytics.by_year.slice(0, 3).map((y) => (
                <span
                  key={y.key}
                  className="rounded-md border border-[#E4E1DB] bg-[#FAF9F6] px-2 py-0.5 font-mono text-[10px] text-[#18181B]"
                >
                  {y.key}: {y.files} · {formatBytes(y.bytes)}
                </span>
              ))}
              {analytics.by_device.slice(0, 2).map((d) => (
                <span
                  key={d.key}
                  className="rounded-md bg-[#18181B] px-2 py-0.5 font-mono text-[10px] text-[#FAF9F6]"
                  title={d.key}
                >
                  {d.key.slice(0, 8)}: {formatBytes(d.bytes)}
                </span>
              ))}
            </div>
          </div>
        </section>
      )}

      {/* Main Library Browser */}
      <section className="rounded-2xl border border-[#E4E1DB] bg-white overflow-hidden shadow-[0_1px_2px_rgba(24,24,27,0.04)]">
        <div className="px-5 py-4 border-b border-[#E4E1DB] flex flex-col gap-3 lg:flex-row lg:items-center lg:justify-between">
          <div>
            <div className="flex items-center gap-2">
              <FolderSearch className="h-4 w-4 text-[#E11D48]" />
              <h3 className="text-sm font-semibold text-[#18181B]">Backed-Up Media Explorer</h3>
              <span className="rounded-full bg-[#FAF9F6] border border-[#E4E1DB] px-2 py-0.5 text-[11px] font-mono tabular-nums text-[#57534E]">
                {assets.length} shown
              </span>
            </div>
            <p className="text-[11px] text-[#57534E] mt-0.5">
              Search verified assets stored under{" "}
              <code className="font-mono text-[#18181B]">{destPath}</code>
            </p>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <div className="inline-flex rounded-xl border border-[#D8D4CC] bg-[#FAF9F6] p-0.5">
              <button
                type="button"
                onClick={() => setViewMode("grid")}
                className={`inline-flex items-center gap-1 rounded-lg px-2.5 py-1 text-xs font-medium transition ${
                  viewMode === "grid"
                    ? "bg-[#18181B] text-[#FAF9F6]"
                    : "text-[#57534E] hover:text-[#18181B]"
                }`}
              >
                <LayoutGrid className="h-3.5 w-3.5" /> Grid
              </button>
              <button
                type="button"
                onClick={() => setViewMode("table")}
                className={`inline-flex items-center gap-1 rounded-lg px-2.5 py-1 text-xs font-medium transition ${
                  viewMode === "table"
                    ? "bg-[#18181B] text-[#FAF9F6]"
                    : "text-[#57534E] hover:text-[#18181B]"
                }`}
              >
                <List className="h-3.5 w-3.5" /> Table
              </button>
            </div>

            <div className="relative">
              <Search className="h-3.5 w-3.5 text-[#A8A29E] absolute left-2.5 top-1/2 -translate-y-1/2" />
              <input
                type="text"
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                placeholder="Search filename, folder, or BLAKE3..."
                className="rounded-xl border border-[#D8D4CC] bg-[#FAF9F6] pl-8 pr-3 py-1.5 text-xs text-[#18181B] focus:border-[#18181B] focus:outline-none w-52"
              />
            </div>
            <select
              value={assetType}
              onChange={(e) => setAssetType(e.target.value as "ALL" | AssetType)}
              className="rounded-xl border border-[#D8D4CC] bg-[#FAF9F6] px-2.5 py-1.5 text-xs text-[#18181B] focus:border-[#18181B] focus:outline-none"
            >
              <option value="ALL">All Types</option>
              <option value="PHOTO">Photos</option>
              <option value="RAW_PHOTO">RAW (.DNG)</option>
              <option value="VIDEO">Videos</option>
              <option value="LIVE_PHOTO_VIDEO">Live / Motion Clips</option>
              <option value="EDIT_RENDER">Edits</option>
              <option value="EDIT_SIDECAR">Sidecars</option>
            </select>
            <button
              type="button"
              onClick={() => void loadData()}
              disabled={loading}
              className="inline-flex items-center gap-1.5 rounded-xl border border-[#D8D4CC] bg-[#FAF9F6] px-3 py-1.5 text-xs font-medium text-[#18181B] hover:bg-[#F2EFE9] disabled:opacity-50"
            >
              <RefreshCw className={`h-3.5 w-3.5 text-[#E11D48] ${loading ? "animate-spin" : ""}`} />
              Refresh
            </button>
          </div>
        </div>

        {viewMode === "grid" ? (
          <div className="p-5 max-h-[580px] overflow-y-auto">
            {assets.length === 0 ? (
              <div className="py-12 text-center text-xs text-[#A8A29E]">
                {loading
                  ? "Loading thumbnails..."
                  : "No backed-up assets match this search in the selected root."}
              </div>
            ) : (
              <div className="grid grid-cols-2 gap-4 sm:grid-cols-3 md:grid-cols-4 xl:grid-cols-6">
                {assets.map((asset) => (
                  <AssetThumbnailCard
                    key={`${asset.id}-${asset.blake3_hash}`}
                    destPath={destPath}
                    asset={asset}
                    onSelect={(a, thumb) => setPreviewItem({ asset: a, thumb })}
                    onReveal={(rel) => void handleReveal(rel)}
                  />
                ))}
              </div>
            )}
          </div>
        ) : (
          <div className="max-h-[540px] overflow-auto">
            <table className="w-full text-left text-xs">
              <thead className="bg-[#FAF9F6] text-[#57534E] sticky top-0 border-b border-[#E4E1DB]">
                <tr>
                  <th className="px-5 py-2.5 font-medium">Local File</th>
                  <th className="px-4 py-2.5 font-medium">Type</th>
                  <th className="px-4 py-2.5 font-medium">Size</th>
                  <th className="px-4 py-2.5 font-medium">Captured</th>
                  <th className="px-4 py-2.5 font-medium">BLAKE3</th>
                  <th className="px-4 py-2.5 font-medium text-right">Action</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-[#E4E1DB]/60">
                {assets.length === 0 ? (
                  <tr>
                    <td colSpan={6} className="px-5 py-12 text-center text-[#A8A29E]">
                      {loading
                        ? "Loading completed assets..."
                        : "No backed-up assets match this search in the selected root."}
                    </td>
                  </tr>
                ) : (
                  assets.map((asset) => (
                    <tr key={`${asset.id}-${asset.blake3_hash}`} className="hover:bg-[#FAF9F6]">
                      <td className="px-5 py-2.5 max-w-[300px]">
                        <div className="font-mono text-[#18181B] truncate" title={asset.relative_local_path}>
                          {asset.relative_local_path}
                        </div>
                        <div className="font-mono text-[10px] text-[#57534E] truncate" title={asset.remote_path}>
                          {asset.remote_path}
                        </div>
                      </td>
                      <td className="px-4 py-2.5">
                        <span className="rounded-md bg-[#18181B] px-2 py-0.5 font-mono text-[10px] text-[#FAF9F6]">
                          {asset.asset_type}
                        </span>
                      </td>
                      <td className="px-4 py-2.5 font-mono tabular-nums text-[#57534E] whitespace-nowrap">
                        {formatBytes(asset.file_size)}
                      </td>
                      <td className="px-4 py-2.5 font-mono text-[11px] text-[#57534E] whitespace-nowrap">
                        {asset.captured_at ? asset.captured_at.slice(0, 10) : "—"}
                      </td>
                      <td className="px-4 py-2.5">
                        <button
                          type="button"
                          onClick={() => void handleCopyHash(asset.id, asset.blake3_hash)}
                          className="inline-flex items-center gap-1 rounded-md border border-[#E4E1DB] bg-[#FAF9F6] px-2 py-0.5 font-mono text-[11px] text-[#57534E] hover:text-[#18181B]"
                          title={`Copy full BLAKE3: ${asset.blake3_hash}`}
                        >
                          <span>{asset.blake3_hash.slice(0, 10)}</span>
                          {copiedId === asset.id ? (
                            <Check className="h-3 w-3 text-[#E11D48]" />
                          ) : (
                            <Copy className="h-3 w-3" />
                          )}
                        </button>
                      </td>
                      <td className="px-4 py-2.5 text-right whitespace-nowrap">
                        <button
                          type="button"
                          onClick={() => void handleReveal(asset.relative_local_path)}
                          className="inline-flex items-center gap-1 rounded-lg border border-[#D8D4CC] bg-[#FAF9F6] px-2.5 py-1 text-[11px] font-medium text-[#18181B] hover:bg-[#F2EFE9]"
                        >
                          <ExternalLink className="h-3 w-3 text-[#E11D48]" />
                          Reveal
                        </button>
                      </td>
                    </tr>
                  ))
                )}
              </tbody>
            </table>
          </div>
        )}
      </section>

      {/* Lightbox Preview Modal */}
      {previewItem && (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4 backdrop-blur-xs"
          onClick={() => setPreviewItem(null)}
        >
          <div
            className="max-w-lg w-full rounded-2xl border border-[#E4E1DB] bg-white p-5 space-y-4 shadow-xl"
            onClick={(e) => e.stopPropagation()}
          >
            <div className="flex items-center justify-between gap-2">
              <div className="font-mono text-xs font-semibold text-[#18181B] truncate">
                {previewItem.asset.relative_local_path}
              </div>
              <button
                type="button"
                onClick={() => setPreviewItem(null)}
                className="rounded-lg p-1 text-[#57534E] hover:bg-[#FAF9F6] hover:text-[#18181B]"
              >
                <X className="h-4 w-4" />
              </button>
            </div>

            <div className="aspect-square max-h-80 w-full rounded-xl bg-[#FAF9F6] border border-[#E4E1DB] flex items-center justify-center overflow-hidden">
              {previewItem.thumb ? (
                <img
                  src={previewItem.thumb}
                  alt={previewItem.asset.relative_local_path}
                  className="max-h-full max-w-full object-contain"
                />
              ) : (
                <ImageIcon className="h-12 w-12 text-[#A8A29E]" />
              )}
            </div>

            <div className="grid grid-cols-2 gap-2 text-[11px] text-[#57534E]">
              <div>
                Remote: <code className="font-mono text-[#18181B]">{previewItem.asset.remote_path}</code>
              </div>
              <div>
                Size:{" "}
                <span className="font-mono text-[#18181B]">
                  {formatBytes(previewItem.asset.file_size)}
                </span>
              </div>
              <div className="col-span-2 truncate">
                BLAKE3: <code className="font-mono text-[#18181B]">{previewItem.asset.blake3_hash}</code>
              </div>
            </div>

            <div className="flex justify-end gap-2">
              <button
                type="button"
                onClick={() => void handleReveal(previewItem.asset.relative_local_path)}
                className="inline-flex items-center gap-1.5 rounded-xl bg-[#18181B] px-3.5 py-2 text-xs font-semibold text-[#FAF9F6] hover:bg-[#27272A]"
              >
                <ExternalLink className="h-3.5 w-3.5 text-[#E11D48]" />
                Reveal in Explorer
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
