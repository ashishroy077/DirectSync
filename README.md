# DirectSync — Back up your phone photos to your PC

**Your photos, on your PC. No cloud, no subscription.** Plug in your iPhone or Android phone, press **Back Up Now**, done.

Deterministic, high-throughput, incremental iPhone-to-PC photo/video backup desktop app and CLI written in Rust + Tauri v2 + React.

**[⬇ Download the latest release](https://github.com/ashishroy077/DirectSync/releases/latest)**

## Screenshots

New in 1.0.0: restore / export. In **My photos**, tick individual photos/videos (or select everything shown), keep date folders or flatten them, and export a dated restore package with a manifest and plain-English phone-import instructions. Copies are atomic, existing files are never overwritten, and your original backup is unchanged.

### Back up — your phone, one big button 
![DirectSync backup screen](docs/screenshots/backup.svg)

### My photos — browse, select, restore / export
![DirectSync library screen](docs/screenshots/my-photos.svg)

### Send over Wi-Fi — no cable needed
![DirectSync Wi-Fi sync screen](docs/screenshots/wifi-sync.svg)

## Restore / export

Open **My photos**, tick the items you want, then press **Restore / Export** and choose a destination folder. DirectSync creates `DirectSync Restore YYYY-MM-DD HHMMSS` containing the selected originals, `directsync-restore-manifest.json`, and `HOW TO RESTORE.txt`.

- iPhone: import the package using Windows Photos or Finder/Apple Devices. iOS does not add files to Photos when they are merely copied into DCIM, so DirectSync does not pretend a direct DCIM write is a restore.
- Android: connect in File Transfer mode and copy the package contents into `DCIM` or `Pictures`, or import with your gallery app.
- Existing destination files are renamed, never overwritten; interrupted copies leave no half-written final file.

## Workspace Layout

- `crates/directsync-core`: Core backup library (`MediaSource` trait, `MockDeviceSource`, dual-backend `AfcSource` supporting `usbmuxd` + embedded `rusbmux`, SQLite WAL state store, target-volume `.directsync_staging/` atomic commit, BLAKE3 verification, byte-range `.part` resume, EXIF + QuickTime metadata extraction, `ContentIdentifier` Live Photo & `.AAE`/mutation grouping, optional `ffmpeg` sidecar, and local Wi-Fi LAN receiver + mDNS advertisement).
- `crates/directsync-cli`: CLI (`doctor`, `pair`, `scan`, `sync`, `verify`, `history`, `wifi-serve`).
- `apps/desktop`: Tauri v2 + React + TypeScript + Tailwind CSS v4 desktop GUI (with Windows system tray daemon, USB hotplug detection, dry-run preview, live MB/s + ETA monitor, BLAKE3 integrity audit, 1-click USB setup, and Wi-Fi Sync panel).

## Quick Start

Run the core unit & integration test suite (15 tests):

```powershell
cargo test --features usb
```

Run the CLI:

```powershell
cargo run -p directsync-cli -- doctor
cargo run -p directsync-cli -- scan --dest D:\DirectSyncBackup --mock
cargo run -p directsync-cli -- sync --dest D:\DirectSyncBackup --mock
cargo run -p directsync-cli -- verify --dest D:\DirectSyncBackup
cargo run -p directsync-cli -- wifi-serve --dest D:\DirectSyncBackup --port 58420
```

Build the standalone desktop frontend & Tauri v2 Windows app (`custom-protocol` embeds `dist/` into the `.exe` so no `npm run dev` server is needed):

```powershell
cd apps\desktop
npm install
npm run build
cd src-tauri
cargo build --release
```

Run the standalone app directly:

```powershell
.\target\release\directsync-desktop.exe
```

For production NSIS installer packaging (`npx @tauri-apps/cli build` targeting `x86_64-pc-windows-msvc`), ensure Visual Studio 2022 C++ Build Tools are installed.
