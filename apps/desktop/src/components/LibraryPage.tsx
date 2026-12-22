import {
  BarChart3,
  Download,
  FolderDown,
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
  Star,
  X,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  formatBytes,
  getAssetThumbnail,
  getStorageAnalytics,
  exportAssets,
  listBackedUpAssets,
  pickDestinationFolder,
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
  favourite,
  onToggleFavourite,
  selected,
  onToggleSelected,
}: {
  destPath: string;
  asset: BackedUpAsset;
  onSelect: (asset: BackedUpAsset, thumb: string | null) => void;
  onReveal: (relPath: string) => void;
  favourite: boolean;
  onToggleFavourite: (asset: BackedUpAsset) => void;
  selected: boolean;
  onToggleSelected: (asset: BackedUpAsset) => void;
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
    <div className="group relative rounded-2xl border border-[#D7E3EC] bg-[#F3F7FA] overflow-hidden flex flex-col transition hover:border-[#0A2540]">
      <button
        type="button"
        onClick={() => onSelect(asset, thumb)}
        className="relative aspect-square w-full bg-[#E6EFF5] flex items-center justify-center overflow-hidden"
      >
        {thumb ? (
          <img
            src={thumb}
            alt={fileName}
            className="h-full w-full object-cover transition-transform duration-200 group-hover:scale-105"
          />
        ) : (
          <div className="flex flex-col items-center gap-1.5 text-[#7A93A8] px-2 text-center">
            {isVideo ? <Film className="h-7 w-7" /> : <ImageIcon className="h-7 w-7" />}
            <span className="font-mono text-[10px]">
              {attempted ? asset.asset_type : "Loading..."}
            </span>
          </div>
        )}
        <span className="absolute top-2 left-2 rounded-md bg-[#0A2540]/85 px-1.5 py-0.5 font-mono text-[9px] font-semibold text-[#F3F7FA]">
          {asset.asset_type}
        </span>
        {selected && <span className="absolute inset-0 border-4 border-[#0D9488] rounded-t-2xl pointer-events-none" />}
      </button>

      <label className="absolute right-2 top-2 z-10 inline-flex cursor-pointer items-center gap-1 rounded-lg bg-white/95 px-2 py-1 text-[10px] font-bold text-[#0A2540] shadow-sm" title="Select for restore / export">
        <input type="checkbox" checked={selected} onChange={() => onToggleSelected(asset)} className="h-4 w-4 accent-[#0D9488]" /> Select
      </label>
      <div className="p-2.5 flex items-center justify-between gap-2 bg-white border-t border-[#D7E3EC]">
        <div className="min-w-0">
          <div className="font-mono text-[11px] font-medium text-[#0A2540] truncate" title={fileName}>
            {fileName}
          </div>
          <div className="font-mono text-[10px] text-[#47617A] tabular-nums">
            {formatBytes(asset.file_size)}
            {asset.captured_at ? ` · ${asset.captured_at.slice(0, 10)}` : ""}
          </div>
        </div>
        <button
          type="button"
          onClick={() => onToggleFavourite(asset)}
          aria-pressed={favourite}
          className="shrink-0 rounded-lg border border-[#D7E3EC] bg-[#F3F7FA] p-1.5 text-[#47617A] hover:text-[#0A2540]"
          title={favourite ? "Remove from favourites" : "Mark as favourite"}
        >
          <Star className={`h-3 w-3 ${favourite ? "fill-[#F59E0B] text-[#F59E0B]" : ""}`} />
        </button>
        <button
          type="button"
          onClick={() => onReveal(asset.relative_local_path)}
          className="shrink-0 rounded-lg border border-[#D7E3EC] bg-[#F3F7FA] p-1.5 text-[#47617A] hover:text-[#0A2540]"
          title="Reveal in File Explorer"
        >
          <ExternalLink className="h-3 w-3 text-[#0D9488]" />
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
  const [fromDate, setFromDate] = useState("");
  const [toDate, setToDate] = useState("");
  const [sort, setSort] = useState<"newest" | "oldest" | "largest" | "name">("newest");
  const [favouritesOnly, setFavouritesOnly] = useState(false);
  const [favourites, setFavourites] = useState<string[]>(() => {
    try { return JSON.parse(localStorage.getItem("directsync-favourites") ?? "[]") as string[]; } catch { return []; }
  });
  const [selectedPaths, setSelectedPaths] = useState<string[]>([]);
  const [preserveStructure, setPreserveStructure] = useState(true);
  const [exporting, setExporting] = useState(false);
  const [exportMessage, setExportMessage] = useState("");
  const searchRef = useRef<HTMLInputElement>(null);
  const toggleSelected = useCallback((asset: BackedUpAsset) => {
    setSelectedPaths((prev) => prev.includes(asset.relative_local_path)
      ? prev.filter((path) => path !== asset.relative_local_path)
      : [...prev, asset.relative_local_path]);
  }, []);
  const toggleFavourite = useCallback((asset: BackedUpAsset) => {
    setFavourites((prev) => {
      const next = prev.includes(asset.blake3_hash)
        ? prev.filter((h) => h !== asset.blake3_hash)
        : [...prev, asset.blake3_hash];
      try { localStorage.setItem("directsync-favourites", JSON.stringify(next)); } catch { /* ignore */ }
      return next;
    });
  }, []);
  const visibleAssets = useMemo(() => {
    const rows = assets.filter((a) => {
      const day = a.captured_at?.slice(0, 10) ?? "";
      if (fromDate && (!day || day < fromDate)) return false;
      if (toDate && (!day || day > toDate)) return false;
      if (favouritesOnly && !favourites.includes(a.blake3_hash)) return false;
      return true;
    });
    const byName = (a: BackedUpAsset) => a.relative_local_path.toLowerCase();
    return [...rows].sort((a, b) =>
      sort === "largest" ? b.file_size - a.file_size
      : sort === "name" ? byName(a).localeCompare(byName(b))
      : sort === "oldest" ? (a.captured_at ?? "").localeCompare(b.captured_at ?? "")
      : (b.captured_at ?? "").localeCompare(a.captured_at ?? ""));
  }, [assets, fromDate, toDate, favouritesOnly, favourites, sort]);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "/" && !(e.target instanceof HTMLInputElement) && !(e.target instanceof HTMLSelectElement)) {
        e.preventDefault(); searchRef.current?.focus();
      }
      if (e.key === "Escape") setPreviewItem(null);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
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

  const selectedAssets = assets.filter((a) => selectedPaths.includes(a.relative_local_path));
  const selectedBytes = selectedAssets.reduce((sum, a) => sum + a.file_size, 0);

  async function handleExport(paths = selectedPaths) {
    if (!paths.length || exporting) return;
    const folder = await pickDestinationFolder(destPath);
    if (!folder) return;
    setExporting(true); setExportMessage("");
    try {
      const report = await exportAssets({ destPath, relativePaths: paths, exportPath: folder, preserveStructure });
      const message = `Exported ${report.exportedFiles} file${report.exportedFiles === 1 ? "" : "s"} (${formatBytes(report.exportedBytes)}) to ${report.exportPath}${report.failedFiles ? ` — ${report.failedFiles} failed` : ""}. Original backup unchanged; nothing overwritten.`;
      setExportMessage(message);
      onLog(report.failedFiles ? "warn" : "success", message);
      if (!report.failedFiles) setSelectedPaths([]);
    } catch (err) {
      const message = `Restore / export failed: ${String(err)}`;
      setExportMessage(message); onLog("error", message);
    } finally { setExporting(false); }
  }

  return (
    <div className="space-y-5">
      <section className="rounded-2xl border border-[#BFE3DD] bg-[#EAF6F3] p-4 shadow-[0_1px_2px_rgba(10,37,64,0.04)]">
        <div className="flex flex-wrap items-center gap-3">
          <FolderDown className="h-6 w-6 text-[#0D9488]" />
          <div className="min-w-56 flex-1">
            <h3 className="text-sm font-bold text-[#0A2540]">Restore / export selected photos</h3>
            <p className="text-xs text-[#47617A]">Tick photos below, choose a folder, and DirectSync creates a dated restore package with a manifest and phone-import instructions. It never overwrites files or changes your backup.</p>
          </div>
          <span className="rounded-full bg-white px-3 py-1 text-xs font-bold text-[#0A2540]">{selectedPaths.length} selected · {formatBytes(selectedBytes)}</span>
          <label className="inline-flex items-center gap-2 text-xs font-semibold text-[#0A2540]">
            <input type="checkbox" checked={preserveStructure} onChange={(e) => setPreserveStructure(e.target.checked)} className="h-4 w-4 accent-[#0D9488]" />
            Keep date folders
          </label>
          <button type="button" disabled={!visibleAssets.length} onClick={() => setSelectedPaths(visibleAssets.map((a) => a.relative_local_path))} className="rounded-xl border border-[#0D9488] bg-white px-3 py-2 text-xs font-bold text-[#0A2540] disabled:opacity-50">Select shown</button>
          <button type="button" disabled={!selectedPaths.length} onClick={() => setSelectedPaths([])} className="rounded-xl border border-[#C3D4E2] bg-white px-3 py-2 text-xs font-bold text-[#0A2540] disabled:opacity-50">Clear</button>
          <button type="button" disabled={!selectedPaths.length || exporting} onClick={() => void handleExport()} className="inline-flex items-center gap-2 rounded-xl bg-[#0D9488] px-4 py-2.5 text-sm font-bold text-white shadow-sm disabled:opacity-50">
            <Download className="h-4 w-4" /> {exporting ? "Exporting…" : "Restore / Export"}
          </button>
        </div>
        {exportMessage && <p className="mt-3 rounded-xl bg-white px-3 py-2 text-xs font-medium text-[#0A2540]">{exportMessage}</p>}
        <p className="mt-2 text-[11px] text-[#47617A]">iPhone: import the package with Windows Photos or Finder/Apple Devices — iOS ignores files merely copied into DCIM. Android: copy it into DCIM/Pictures in File Transfer mode.</p>
      </section>
      {/* Storage Analytics Strip */}
      {analytics && (
        <section className="grid grid-cols-1 gap-4 md:grid-cols-3">
          <div className="rounded-2xl border border-[#D7E3EC] bg-white p-4 shadow-[0_1px_2px_rgba(10,37,64,0.04)]">
            <div className="flex items-center justify-between text-xs text-[#47617A]">
              <span>Archived Unique Media</span>
              <BarChart3 className="h-3.5 w-3.5 text-[#0D9488]" />
            </div>
            <div className="mt-1 font-mono tabular-nums text-2xl font-bold text-[#0A2540]">
              {analytics.unique_stored_files}{" "}
              <span className="text-xs font-normal text-[#47617A]">
                ({formatBytes(analytics.total_stored_bytes)})
              </span>
            </div>
          </div>

          <div className="rounded-2xl border border-[#D7E3EC] bg-white p-4 shadow-[0_1px_2px_rgba(10,37,64,0.04)]">
            <div className="flex items-center justify-between text-xs text-[#47617A]">
              <span>Deduplication Savings</span>
              <Sparkles className="h-3.5 w-3.5 text-[#0D9488]" />
            </div>
            <div className="mt-1 font-mono tabular-nums text-2xl font-bold text-[#0D9488]">
              {formatBytes(analytics.deduped_bytes_saved)}{" "}
              <span className="text-xs font-normal text-[#47617A]">
                ({analytics.deduped_files} duplicate skips)
              </span>
            </div>
          </div>

          <div className="rounded-2xl border border-[#D7E3EC] bg-white p-4 shadow-[0_1px_2px_rgba(10,37,64,0.04)] space-y-1.5">
            <div className="text-xs text-[#47617A]">Top Years &amp; Devices</div>
            <div className="flex flex-wrap gap-1.5">
              {analytics.by_year.slice(0, 3).map((y) => (
                <span
                  key={y.key}
                  className="rounded-md border border-[#D7E3EC] bg-[#F3F7FA] px-2 py-0.5 font-mono text-[10px] text-[#0A2540]"
                >
                  {y.key}: {y.files} · {formatBytes(y.bytes)}
                </span>
              ))}
              {analytics.by_device.slice(0, 2).map((d) => (
                <span
                  key={d.key}
                  className="rounded-md bg-[#0A2540] px-2 py-0.5 font-mono text-[10px] text-[#F3F7FA]"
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
      <section className="rounded-2xl border border-[#D7E3EC] bg-white overflow-hidden shadow-[0_1px_2px_rgba(10,37,64,0.04)]">
        <div className="px-5 py-4 border-b border-[#D7E3EC] flex flex-col gap-3 lg:flex-row lg:items-center lg:justify-between">
          <div>
            <div className="flex items-center gap-2">
              <FolderSearch className="h-4 w-4 text-[#0D9488]" />
              <h3 className="text-sm font-semibold text-[#0A2540]">Backed-Up Media Explorer</h3>
              <span className="rounded-full bg-[#F3F7FA] border border-[#D7E3EC] px-2 py-0.5 text-[11px] font-mono tabular-nums text-[#47617A]">
                {visibleAssets.length} shown
              </span>
            </div>
            <p className="text-[11px] text-[#47617A] mt-0.5">
              Search verified assets stored under{" "}
              <code className="font-mono text-[#0A2540]">{destPath}</code>
            </p>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <div className="inline-flex rounded-xl border border-[#C3D4E2] bg-[#F3F7FA] p-0.5">
              <button
                type="button"
                onClick={() => setViewMode("grid")}
                className={`inline-flex items-center gap-1 rounded-lg px-2.5 py-1 text-xs font-medium transition ${
                  viewMode === "grid"
                    ? "bg-[#0A2540] text-[#F3F7FA]"
                    : "text-[#47617A] hover:text-[#0A2540]"
                }`}
              >
                <LayoutGrid className="h-3.5 w-3.5" /> Grid
              </button>
              <button
                type="button"
                onClick={() => setViewMode("table")}
                className={`inline-flex items-center gap-1 rounded-lg px-2.5 py-1 text-xs font-medium transition ${
                  viewMode === "table"
                    ? "bg-[#0A2540] text-[#F3F7FA]"
                    : "text-[#47617A] hover:text-[#0A2540]"
                }`}
              >
                <List className="h-3.5 w-3.5" /> Table
              </button>
            </div>

            <div className="relative">
              <Search className="h-3.5 w-3.5 text-[#7A93A8] absolute left-2.5 top-1/2 -translate-y-1/2" />
              <input
                ref={searchRef}
                type="text"
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                placeholder="Search filename or folder…  ( / )"
                className="rounded-xl border border-[#C3D4E2] bg-[#F3F7FA] pl-8 pr-3 py-1.5 text-xs text-[#0A2540] focus:border-[#0A2540] focus:outline-none w-52"
              />
            </div>
            <select
              value={assetType}
              onChange={(e) => setAssetType(e.target.value as "ALL" | AssetType)}
              className="rounded-xl border border-[#C3D4E2] bg-[#F3F7FA] px-2.5 py-1.5 text-xs text-[#0A2540] focus:border-[#0A2540] focus:outline-none"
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
              className="inline-flex items-center gap-1.5 rounded-xl border border-[#C3D4E2] bg-[#F3F7FA] px-3 py-1.5 text-xs font-medium text-[#0A2540] hover:bg-[#E6EFF5] disabled:opacity-50"
            >
              <RefreshCw className={`h-3.5 w-3.5 text-[#0D9488] ${loading ? "animate-spin" : ""}`} />
              Refresh
            </button>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-2 border-b border-[#D7E3EC] bg-[#F3F7FA] px-5 py-3 text-xs text-[#47617A]">
          <span className="font-semibold text-[#0A2540]">Find by date</span>
          <label>From <input type="date" value={fromDate} onChange={(e) => setFromDate(e.target.value)} className="ml-1 rounded-lg border border-[#C3D4E2] bg-white px-2 py-1 text-[#0A2540]" /></label>
          <label>To <input type="date" value={toDate} onChange={(e) => setToDate(e.target.value)} className="ml-1 rounded-lg border border-[#C3D4E2] bg-white px-2 py-1 text-[#0A2540]" /></label>
          <label>Sort
            <select value={sort} onChange={(e) => setSort(e.target.value as typeof sort)} className="ml-1 rounded-lg border border-[#C3D4E2] bg-white px-2 py-1 text-[#0A2540]">
              <option value="newest">Newest first</option>
              <option value="oldest">Oldest first</option>
              <option value="largest">Largest first</option>
              <option value="name">Name A–Z</option>
            </select>
          </label>
          <button type="button" aria-pressed={favouritesOnly} onClick={() => setFavouritesOnly(!favouritesOnly)}
            className={`inline-flex items-center gap-1 rounded-lg px-2.5 py-1 font-semibold ${favouritesOnly ? "bg-[#0A2540] text-white" : "border border-[#C3D4E2] bg-white text-[#0A2540]"}`}>
            <Star className={`h-3.5 w-3.5 ${favouritesOnly ? "fill-[#F59E0B] text-[#F59E0B]" : ""}`} /> Favourites{favourites.length ? ` (${favourites.length})` : ""}
          </button>
          {(fromDate || toDate || favouritesOnly || search) && (
            <button type="button" onClick={() => { setFromDate(""); setToDate(""); setFavouritesOnly(false); setSearch(""); }}
              className="font-semibold text-[#0D9488] hover:underline">Clear filters</button>
          )}
          <span className="ml-auto hidden lg:inline">Tip: press / to search, ★ to keep favourites, Esc to close a preview.</span>
        </div>

        {viewMode === "grid" ? (
          <div className="p-5 max-h-[580px] overflow-y-auto">
            {visibleAssets.length === 0 ? (
              <div className="py-12 text-center text-xs text-[#7A93A8]">
                {loading
                  ? "Loading thumbnails..."
                  : "No backed-up assets match this search in the selected root."}
              </div>
            ) : (
              <div className="grid grid-cols-2 gap-4 sm:grid-cols-3 md:grid-cols-4 xl:grid-cols-6">
                {visibleAssets.map((asset) => (
                  <AssetThumbnailCard
                    key={`${asset.id}-${asset.blake3_hash}`}
                    destPath={destPath}
                    asset={asset}
                    onSelect={(a, thumb) => setPreviewItem({ asset: a, thumb })}
                    onReveal={(rel) => void handleReveal(rel)}
                    favourite={favourites.includes(asset.blake3_hash)}
                    onToggleFavourite={toggleFavourite}
                    selected={selectedPaths.includes(asset.relative_local_path)}
                    onToggleSelected={toggleSelected}
                  />
                ))}
              </div>
            )}
          </div>
        ) : (
          <div className="max-h-[540px] overflow-auto">
            <table className="w-full text-left text-xs">
              <thead className="bg-[#F3F7FA] text-[#47617A] sticky top-0 border-b border-[#D7E3EC]">
                <tr>
                  <th className="px-5 py-2.5 font-medium">Local File</th>
                  <th className="px-4 py-2.5 font-medium">Type</th>
                  <th className="px-4 py-2.5 font-medium">Size</th>
                  <th className="px-4 py-2.5 font-medium">Captured</th>
                  <th className="px-4 py-2.5 font-medium">BLAKE3</th>
                  <th className="px-4 py-2.5 font-medium text-right">Action</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-[#D7E3EC]/60">
                {visibleAssets.length === 0 ? (
                  <tr>
                    <td colSpan={6} className="px-5 py-12 text-center text-[#7A93A8]">
                      {loading
                        ? "Loading completed assets..."
                        : "No backed-up assets match this search in the selected root."}
                    </td>
                  </tr>
                ) : (
                  visibleAssets.map((asset) => (
                    <tr key={`${asset.id}-${asset.blake3_hash}`} className="hover:bg-[#F3F7FA]">
                      <td className="px-5 py-2.5 max-w-[300px]">
                        <label className="mb-1 inline-flex items-center gap-1.5 text-[10px] font-semibold text-[#47617A]">
                          <input type="checkbox" checked={selectedPaths.includes(asset.relative_local_path)} onChange={() => toggleSelected(asset)} className="h-4 w-4 accent-[#0D9488]" /> Select
                        </label>
                        <div className="font-mono text-[#0A2540] truncate" title={asset.relative_local_path}>
                          {asset.relative_local_path}
                        </div>
                        <div className="font-mono text-[10px] text-[#47617A] truncate" title={asset.remote_path}>
                          {asset.remote_path}
                        </div>
                      </td>
                      <td className="px-4 py-2.5">
                        <span className="rounded-md bg-[#0A2540] px-2 py-0.5 font-mono text-[10px] text-[#F3F7FA]">
                          {asset.asset_type}
                        </span>
                      </td>
                      <td className="px-4 py-2.5 font-mono tabular-nums text-[#47617A] whitespace-nowrap">
                        {formatBytes(asset.file_size)}
                      </td>
                      <td className="px-4 py-2.5 font-mono text-[11px] text-[#47617A] whitespace-nowrap">
                        {asset.captured_at ? asset.captured_at.slice(0, 10) : "—"}
                      </td>
                      <td className="px-4 py-2.5">
                        <button
                          type="button"
                          onClick={() => void handleCopyHash(asset.id, asset.blake3_hash)}
                          className="inline-flex items-center gap-1 rounded-md border border-[#D7E3EC] bg-[#F3F7FA] px-2 py-0.5 font-mono text-[11px] text-[#47617A] hover:text-[#0A2540]"
                          title={`Copy full BLAKE3: ${asset.blake3_hash}`}
                        >
                          <span>{asset.blake3_hash.slice(0, 10)}</span>
                          {copiedId === asset.id ? (
                            <Check className="h-3 w-3 text-[#0D9488]" />
                          ) : (
                            <Copy className="h-3 w-3" />
                          )}
                        </button>
                      </td>
                      <td className="px-4 py-2.5 text-right whitespace-nowrap">
                        <button
                          type="button"
                          onClick={() => void handleReveal(asset.relative_local_path)}
                          className="inline-flex items-center gap-1 rounded-lg border border-[#C3D4E2] bg-[#F3F7FA] px-2.5 py-1 text-[11px] font-medium text-[#0A2540] hover:bg-[#E6EFF5]"
                        >
                          <ExternalLink className="h-3 w-3 text-[#0D9488]" />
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
            className="max-w-lg w-full rounded-2xl border border-[#D7E3EC] bg-white p-5 space-y-4 shadow-xl"
            onClick={(e) => e.stopPropagation()}
          >
            <div className="flex items-center justify-between gap-2">
              <div className="font-mono text-xs font-semibold text-[#0A2540] truncate">
                {previewItem.asset.relative_local_path}
              </div>
              <button
                type="button"
                onClick={() => setPreviewItem(null)}
                className="rounded-lg p-1 text-[#47617A] hover:bg-[#F3F7FA] hover:text-[#0A2540]"
              >
                <X className="h-4 w-4" />
              </button>
            </div>

            <div className="aspect-square max-h-80 w-full rounded-xl bg-[#F3F7FA] border border-[#D7E3EC] flex items-center justify-center overflow-hidden">
              {previewItem.thumb ? (
                <img
                  src={previewItem.thumb}
                  alt={previewItem.asset.relative_local_path}
                  className="max-h-full max-w-full object-contain"
                />
              ) : (
                <ImageIcon className="h-12 w-12 text-[#7A93A8]" />
              )}
            </div>

            <div className="grid grid-cols-2 gap-2 text-[11px] text-[#47617A]">
              <div>
                Remote: <code className="font-mono text-[#0A2540]">{previewItem.asset.remote_path}</code>
              </div>
              <div>
                Size:{" "}
                <span className="font-mono text-[#0A2540]">
                  {formatBytes(previewItem.asset.file_size)}
                </span>
              </div>
              <div className="col-span-2 truncate">
                BLAKE3: <code className="font-mono text-[#0A2540]">{previewItem.asset.blake3_hash}</code>
              </div>
            </div>

            <div className="flex justify-end gap-2">
              <button type="button" disabled={exporting} onClick={() => void handleExport([previewItem.asset.relative_local_path])} className="inline-flex items-center gap-1.5 rounded-xl bg-[#0D9488] px-3.5 py-2 text-xs font-semibold text-white disabled:opacity-50">
                <Download className="h-3.5 w-3.5" /> Restore / Export
              </button>
              <button
                type="button"
                onClick={() => void handleReveal(previewItem.asset.relative_local_path)}
                className="inline-flex items-center gap-1.5 rounded-xl bg-[#0A2540] px-3.5 py-2 text-xs font-semibold text-[#F3F7FA] hover:bg-[#12365C]"
              >
                <ExternalLink className="h-3.5 w-3.5 text-[#0D9488]" />
                Reveal in Explorer
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
