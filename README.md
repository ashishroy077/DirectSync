# DirectSync — Back up your phone photos to your PC

**Your photos, on your PC. No cloud, no subscription.** Plug in your iPhone or Android phone, press **Back Up Now**, done.

Deterministic, high-throughput, incremental iPhone-to-PC photo/video backup desktop app and CLI written in Rust + Tauri v2 + React.

**[⬇ Download the latest release](https://github.com/ashishroy077/DirectSync/releases/latest)**

## Screenshots

New in 0.8.1: clean mockup home screen again — updates, family phones, automatic-backup/health cards and encryption now live in Settings, not on Back up. 0.8.0 added encryption (AES-256 locked backup index / file export, password never stored) and localisation — English, हिन्दी, Español, Deutsch, Français, العربية (RTL), remembered between launches.

### Back up — your phone, one big button 
![DirectSync backup screen](docs/screenshots/backup.svg)

### My photos — everything already on this PC
![DirectSync library screen](docs/screenshots/my-photos.svg)

### Send over Wi-Fi — no cable needed
![DirectSync Wi-Fi sync screen](docs/screenshots/wifi-sync.svg)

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
