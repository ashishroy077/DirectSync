#[cfg(not(feature = "usb"))]
use anyhow::bail;
use anyhow::Result;
use clap::{Parser, Subcommand};
use directsync_core::db::Database;
use directsync_core::media::transcode::TranscodeMode;
use directsync_core::models::{FolderPattern, SyncOptions};
use directsync_core::source::afc::diagnose_usb_environment_async;
use directsync_core::source::mock::{MockAndroidSource, MockDeviceSource};
use directsync_core::source::mtp::diagnose_android_environment_async;
use directsync_core::source::MediaSource;
use directsync_core::sync::SyncEngine;
use directsync_core::wifi::server::{start_wifi_server, WifiServerConfig};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tracing_subscriber::EnvFilter;

#[derive(Parser)]
#[command(
    name = "directsync",
    version,
    about = "DirectSync CLI — Deterministic Phone (iOS & Android) to PC Photo Backup Engine"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Inspect host usbmuxd, embedded rusbmux USB visibility, and pairing records.
    Doctor,

    /// Trigger iPhone "Trust This Computer" pairing via usbmuxd or embedded rusbmux.
    Pair,

    /// Scan device media and show pending vs. already-backed-up assets.
    Scan {
        /// Backup destination directory.
        #[arg(long)]
        dest: PathBuf,
        /// SQLite state database path (defaults to <dest>/directsync.db).
        #[arg(long)]
        db: Option<PathBuf>,
        /// Scan a USB-connected Android phone over Windows WPD/MTP instead of an iPhone.
        #[arg(long, default_value_t = false)]
        android: bool,
        /// Force pure-Rust USB ADB transport (requires USB Debugging enabled on Android).
        #[arg(long, default_value_t = false)]
        adb: bool,
        /// Use built-in virtual mock iPhone library instead of a physical USB device.
        #[arg(long, default_value_t = false)]
        mock: bool,
        /// Use built-in virtual mock Android library instead of a physical USB device.
        #[arg(long, default_value_t = false)]
        mock_android: bool,
        /// Skip PNG and Screenshot_* files during scan.
        #[arg(long, default_value_t = false)]
        exclude_screenshots: bool,
        /// Only include media captured on or after YYYY-MM-DD.
        #[arg(long)]
        after_date: Option<String>,
        /// Ignore SQLite delta fast-path and mark all discovered media for transfer.
        #[arg(long, default_value_t = false)]
        full: bool,
    },

    /// Run an incremental, crash-resumable backup into <dest>.
    Sync {
        /// Backup destination directory.
        #[arg(long)]
        dest: PathBuf,
        /// SQLite state database path (defaults to <dest>/directsync.db).
        #[arg(long)]
        db: Option<PathBuf>,
        /// Folder pattern: 'YYYY/MM - Month/DD', 'YYYY/YYYY-MM-DD', or 'flat'.
        #[arg(long, default_value = "YYYY/MM - Month/DD")]
        pattern: String,
        /// Dry-run triage only (no files written).
        #[arg(long, default_value_t = false)]
        dry_run: bool,
        /// Sync a USB-connected Android phone over Windows WPD/MTP instead of an iPhone.
        #[arg(long, default_value_t = false)]
        android: bool,
        /// Force pure-Rust USB ADB transport (requires USB Debugging enabled on Android).
        #[arg(long, default_value_t = false)]
        adb: bool,
        /// Use built-in virtual mock iPhone library instead of a physical USB device.
        #[arg(long, default_value_t = false)]
        mock: bool,
        /// Use built-in virtual mock Android library instead of a physical USB device.
        #[arg(long, default_value_t = false)]
        mock_android: bool,
        /// Optional fault injection (mock mode only): abort after N bytes to test resume.
        #[arg(long)]
        fail_after_bytes: Option<u64>,
        /// Format handling mode: 'keep', 'convert', or 'dual' (uses ffmpeg when installed).
        #[arg(long, default_value = "keep")]
        transcode: String,
        /// Skip PNG and Screenshot_* files during backup.
        #[arg(long, default_value_t = false)]
        exclude_screenshots: bool,
        /// Extract Pixel/Samsung Motion Photo `.mp4` clips alongside still `.jpg`s.
        #[arg(long, default_value_t = false)]
        extract_motion_photos: bool,
        /// Only include media captured on or after YYYY-MM-DD.
        #[arg(long)]
        after_date: Option<String>,
        /// Force a full re-backup instead of delta/incremental skipping.
        #[arg(long, default_value_t = false)]
        full: bool,
    },

    /// Re-hash all backed-up files under <dest> against SQLite BLAKE3 digests.
    Verify {
        /// Backup destination directory.
        #[arg(long)]
        dest: PathBuf,
        /// SQLite state database path (defaults to <dest>/directsync.db).
        #[arg(long)]
        db: Option<PathBuf>,
    },

    /// Show recent sync sessions recorded in the SQLite database.
    History {
        /// SQLite state database path.
        #[arg(long)]
        db: PathBuf,
        /// Maximum number of sessions to show.
        #[arg(long, default_value_t = 10)]
        limit: usize,
    },

    /// Start the local Wi-Fi LAN receiver + mDNS advertisement for companion iOS Shortcuts/apps.
    WifiServe {
        /// Backup destination directory.
        #[arg(long)]
        dest: PathBuf,
        /// SQLite state database path (defaults to <dest>/directsync.db).
        #[arg(long)]
        db: Option<PathBuf>,
        /// Port to listen on (0 picks an open port automatically).
        #[arg(long, default_value_t = 58420)]
        port: u16,
        /// Folder pattern: 'YYYY/MM - Month/DD', 'YYYY/YYYY-MM-DD', or 'flat'.
        #[arg(long, default_value = "YYYY/MM - Month/DD")]
        pattern: String,
    },
}

fn resolve_db_path(dest: &Path, explicit: Option<PathBuf>) -> PathBuf {
    explicit.unwrap_or_else(|| dest.join("directsync.db"))
}

fn parse_optional_date(raw: Option<&str>) -> Result<Option<chrono::NaiveDate>> {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        Some(text) => Ok(Some(chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d")?)),
        None => Ok(None),
    }
}

async fn open_source(
    mock_ios: bool,
    mock_android: bool,
    android: bool,
    adb: bool,
    fail_after_bytes: Option<u64>,
) -> Result<Box<dyn MediaSource>> {
    if mock_android {
        return Ok(Box::new(MockAndroidSource::with_sample_library()));
    }

    if mock_ios {
        let mut dev = MockDeviceSource::with_sample_library();
        dev.set_fail_after_bytes(fail_after_bytes);
        return Ok(Box::new(dev));
    }

    if adb {
        #[cfg(feature = "usb")]
        {
            let adb_src = directsync_core::source::adb::live::AdbSource::connect_first().await?;
            return Ok(Box::new(adb_src));
        }
        #[cfg(not(feature = "usb"))]
        {
            bail!("Rebuild with `--features usb` to enable pure-Rust USB ADB transfers.");
        }
    }

    if android {
        #[cfg(windows)]
        {
            if let Ok(mtp) = directsync_core::source::mtp::live::WpdMtpSource::connect_first().await {
                return Ok(Box::new(mtp));
            }
        }
        #[cfg(feature = "usb")]
        {
            let adb_devs = directsync_core::source::adb::discover_usb_adb_devices();
            if !adb_devs.is_empty() {
                let adb_src = directsync_core::source::adb::live::AdbSource::connect_first().await?;
                return Ok(Box::new(adb_src));
            }
        }
        #[cfg(windows)]
        {
            let mtp = directsync_core::source::mtp::live::WpdMtpSource::connect_first().await?;
            return Ok(Box::new(mtp));
        }
        #[cfg(not(windows))]
        {
            anyhow::bail!(
                "Native Windows WPD/MTP Android USB backup requires Windows. Use Wi-Fi Drop (`wifi-serve`) or `--mock-android` on this OS."
            );
        }
    }

    #[cfg(feature = "usb")]
    {
        let afc = directsync_core::source::afc::live::AfcSource::connect_first().await?;
        Ok(Box::new(afc))
    }

    #[cfg(not(feature = "usb"))]
    {
        let status = diagnose_usb_environment_async().await;
        bail!(
            "Live iOS USB transport is not enabled in this build. {} Pass `--mock` / `--mock-android` / `--android`, or build with `--features usb`.",
            status.guidance
        );
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .init();

    let cli = Cli::parse();

    match cli.command {
        Commands::Doctor => {
            let ios = diagnose_usb_environment_async().await;
            let android = diagnose_android_environment_async().await;
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "ios": ios,
                    "android": android,
                }))?
            );
        }
        Commands::Pair => {
            #[cfg(feature = "usb")]
            {
                let dev = directsync_core::source::afc::live::pair_first_device().await?;
                println!("{}", serde_json::to_string_pretty(&dev)?);
            }
            #[cfg(not(feature = "usb"))]
            {
                bail!("Build with `--features usb` to pair physical USB devices.");
            }
        }
        Commands::Scan {
            dest,
            db,
            android,
            adb,
            mock,
            mock_android,
            exclude_screenshots,
            after_date,
            full,
        } => {
            std::fs::create_dir_all(&dest)?;
            let db_path = resolve_db_path(&dest, db);
            let database = Database::open(&db_path)?;
            let root = database.ensure_backup_root("default", &dest, "YYYY/MM - Month/DD")?;
            let source = open_source(mock, mock_android, android, adb, None).await?;
            let engine = SyncEngine::new(&database);
            let opts = SyncOptions {
                exclude_screenshots,
                after_date: parse_optional_date(after_date.as_deref())?,
                force_full: full,
                ..Default::default()
            };
            let report = engine
                .scan_with_options(source.as_ref(), &root, &opts)
                .await?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Commands::Sync {
            dest,
            db,
            pattern,
            dry_run,
            android,
            adb,
            mock,
            mock_android,
            fail_after_bytes,
            transcode,
            exclude_screenshots,
            extract_motion_photos,
            after_date,
            full,
        } => {
            std::fs::create_dir_all(&dest)?;
            let db_path = resolve_db_path(&dest, db);
            let database = Database::open(&db_path)?;
            let folder_pattern = FolderPattern::from_str_lossy(&pattern);
            let transcode_mode = match transcode.to_ascii_lowercase().as_str() {
                "convert" | "remux" => TranscodeMode::ConvertOrRemux,
                "dual" | "dual-keep" => TranscodeMode::DualKeep,
                _ => TranscodeMode::KeepOriginal,
            };
            let root =
                database.ensure_backup_root("default", &dest, folder_pattern.as_str())?;
            let source = open_source(mock, mock_android, android, adb, fail_after_bytes).await?;
            let engine = SyncEngine::new(&database);
            let options = SyncOptions {
                folder_pattern,
                dry_run,
                transcode_mode,
                exclude_screenshots,
                extract_motion_photos,
                after_date: parse_optional_date(after_date.as_deref())?,
                force_full: full,
                ..Default::default()
            };
            let report = engine.sync(source.as_ref(), &root, &options).await?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Commands::Verify { dest, db } => {
            let db_path = resolve_db_path(&dest, db);
            let database = Database::open(&db_path)?;
            let root = database.ensure_backup_root("default", &dest, "YYYY/MM - Month/DD")?;
            let engine = SyncEngine::new(&database);
            let report = engine.verify_backup(&root)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Commands::History { db, limit } => {
            let database = Database::open(&db)?;
            let sessions = database.list_recent_sessions(limit)?;
            for s in sessions {
                println!(
                    "{} | device={} | mode={} | status={} | transferred={} | skipped={} | bytes={}",
                    s.session_id,
                    s.device_udid,
                    s.transport_mode,
                    s.status,
                    s.files_transferred,
                    s.files_skipped,
                    s.bytes_transferred
                );
            }
        }
        Commands::WifiServe {
            dest,
            db,
            port,
            pattern,
        } => {
            std::fs::create_dir_all(&dest)?;
            let db_path = resolve_db_path(&dest, db);
            let database = Arc::new(Database::open(&db_path)?);
            let folder_pattern = FolderPattern::from_str_lossy(&pattern);
            let root =
                database.ensure_backup_root("default", &dest, folder_pattern.as_str())?;
            let handle = start_wifi_server(
                database,
                root,
                WifiServerConfig {
                    bind_addr: SocketAddr::from(([0, 0, 0, 0], port)),
                    advertise_mdns: true,
                    folder_pattern,
                    ..Default::default()
                },
                |ev| {
                    println!("Wi-Fi received: {} -> {}", ev.remote_path, ev.relative_local_path);
                },
            )
            .await?;
            println!("{}", serde_json::to_string_pretty(&handle.status())?);
            println!("Press Ctrl+C to stop Wi-Fi sync receiver...");
            tokio::signal::ctrl_c().await?;
            handle.stop().await;
        }
    }

    Ok(())
}
