use crate::error::{CoreError, CoreResult};
use serde::{Deserialize, Serialize};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::time::Duration;

/// Diagnostic report describing host `usbmuxd`, embedded `rusbmux` (`nusb`), and Apple
/// pairing infrastructure readiness.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsbEnvironmentStatus {
    pub usbmuxd_reachable: bool,
    pub usbmuxd_endpoint: String,
    #[serde(default)]
    pub usbmuxd_usb_devices: usize,
    pub embedded_rusbmux_enabled: bool,
    pub embedded_usb_devices: usize,
    pub active_backend: String,
    pub lockdown_dir_exists: bool,
    pub lockdown_dir: PathBuf,
    pub pair_record_count: usize,
    pub usb_feature_compiled: bool,
    pub needs_setup: bool,
    pub guidance: String,
}

/// Checks host `usbmuxd` and local pairing directories synchronously.
/// Prefer `diagnose_usb_environment_async()` when inside an async runtime so
/// embedded `rusbmux` (`nusb`) devices and `usbmuxd` USB devices are also enumerated.
pub fn diagnose_usb_environment() -> UsbEnvironmentStatus {
    build_status_with_counts(0, 0)
}

#[cfg(feature = "usb")]
async fn count_usbmuxd_usb_devices() -> usize {
    use idevice::usbmuxd::{Connection, UsbmuxdConnection};
    let probe = tokio::time::timeout(Duration::from_millis(800), async {
        let mut mux = UsbmuxdConnection::default().await.ok()?;
        let devices = mux.get_devices().await.ok()?;
        Some(
            devices
                .into_iter()
                .filter(|d| matches!(d.connection_type, Connection::Usb))
                .count(),
        )
    })
    .await;
    probe.ok().flatten().unwrap_or(0)
}

/// Checks both host `usbmuxd` (reachability + attached USB devices) and embedded
/// `rusbmux` (`nusb`) USB device visibility.
pub async fn diagnose_usb_environment_async() -> UsbEnvironmentStatus {
    #[cfg(feature = "usb")]
    let embedded_count = {
        use rusbmux::usb_backend::{NusbBackend, UsbBackend};
        NusbBackend.list_devices().await.len()
    };
    #[cfg(not(feature = "usb"))]
    let embedded_count = 0usize;

    let initial = build_status_with_counts(embedded_count, 0);

    #[cfg(feature = "usb")]
    if initial.usbmuxd_reachable {
        let usbmuxd_count = count_usbmuxd_usb_devices().await;
        return build_status_with_counts(embedded_count, usbmuxd_count);
    }

    initial
}

fn directsync_lockdown_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            return PathBuf::from(local).join("DirectSync").join("lockdown");
        }
    }
    #[cfg(not(windows))]
    {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("directsync")
                .join("lockdown");
        }
    }
    PathBuf::from(".directsync_lockdown")
}

fn count_plist_records(dir: &PathBuf) -> usize {
    if !dir.exists() {
        return 0;
    }
    std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(|e| e.ok())
                .filter(|e| {
                    e.path()
                        .extension()
                        .and_then(|ext| ext.to_str())
                        .map(|ext| ext.eq_ignore_ascii_case("plist"))
                        .unwrap_or(false)
                })
                .count()
        })
        .unwrap_or(0)
}

fn build_status_with_counts(
    embedded_usb_devices: usize,
    usbmuxd_usb_devices: usize,
) -> UsbEnvironmentStatus {
    #[cfg(windows)]
    let (endpoint, lockdown_dir) = (
        "127.0.0.1:27015".to_string(),
        PathBuf::from(r"C:\ProgramData\Apple\Lockdown"),
    );

    #[cfg(not(windows))]
    let (endpoint, lockdown_dir) = (
        "/var/run/usbmuxd".to_string(),
        PathBuf::from("/var/lib/lockdown"),
    );

    #[cfg(windows)]
    let usbmuxd_reachable = endpoint
        .parse::<SocketAddr>()
        .ok()
        .and_then(|addr| TcpStream::connect_timeout(&addr, Duration::from_millis(350)).ok())
        .is_some();

    #[cfg(not(windows))]
    let usbmuxd_reachable = std::path::Path::new(&endpoint).exists();

    let lockdown_dir_exists = lockdown_dir.exists();
    let app_lockdown = directsync_lockdown_dir();
    let pair_record_count = count_plist_records(&lockdown_dir) + count_plist_records(&app_lockdown);

    let usb_feature_compiled = cfg!(feature = "usb");
    let embedded_rusbmux_enabled = cfg!(feature = "usb");

    let active_backend = if usbmuxd_usb_devices > 0 {
        "usbmuxd".to_string()
    } else if embedded_rusbmux_enabled && embedded_usb_devices > 0 {
        "embedded_rusbmux".to_string()
    } else if usbmuxd_reachable {
        "usbmuxd_idle".to_string()
    } else if embedded_rusbmux_enabled {
        "embedded_rusbmux_idle".to_string()
    } else {
        "setup_required".to_string()
    };

    let needs_setup = !usb_feature_compiled || (usbmuxd_usb_devices == 0 && embedded_usb_devices == 0);

    let guidance = if !usb_feature_compiled {
        "Rebuild with `--features usb` to enable live usbmuxd and embedded rusbmux USB transfers."
            .to_string()
    } else if usbmuxd_usb_devices > 0 && pair_record_count == 0 {
        format!(
            "Detected {usbmuxd_usb_devices} iOS USB device(s) via usbmuxd, but no pairing record was found. Unlock your iPhone and tap 'Trust This Computer'."
        )
    } else if usbmuxd_usb_devices > 0 {
        format!(
            "Detected {usbmuxd_usb_devices} iPhone USB device(s) ready via system usbmuxd (127.0.0.1:27015)."
        )
    } else if embedded_usb_devices > 0 {
        format!(
            "Detected {embedded_usb_devices} Apple USB device(s) directly via embedded rusbmux (no iTunes/Apple Devices needed). Click Scan or Pair iPhone."
        )
    } else if usbmuxd_reachable {
        "System usbmuxd (127.0.0.1:27015) is running, but no iPhone is currently attached. Plug in an unlocked iPhone with a data cable and tap 'Trust This Computer', or connect an Android phone in File Transfer (MTP) mode."
            .to_string()
    } else {
        "No active usbmuxd service or Apple USB device detected. DirectSync uses embedded rusbmux (no Apple Devices app needed): plug in an unlocked iPhone with a data cable and click 1-Click Setup, or use Wi-Fi Drop."
            .to_string()
    };

    UsbEnvironmentStatus {
        usbmuxd_reachable,
        usbmuxd_endpoint: endpoint,
        usbmuxd_usb_devices,
        embedded_rusbmux_enabled,
        embedded_usb_devices,
        active_backend,
        lockdown_dir_exists,
        lockdown_dir,
        pair_record_count,
        usb_feature_compiled,
        needs_setup,
        guidance,
    }
}

/// Ensures `usbmuxd` is reachable before attempting legacy socket-only operations.
pub fn require_usbmuxd() -> CoreResult<UsbEnvironmentStatus> {
    let status = diagnose_usb_environment();
    if !status.usbmuxd_reachable {
        return Err(CoreError::UsbmuxdUnavailable(status.guidance));
    }
    Ok(status)
}

#[cfg(feature = "usb")]
pub mod live {
    //! Dual-backend USB/AFC transport supporting both system `usbmuxd` (`127.0.0.1:27015`)
    //! and embedded pure-Rust `rusbmux` (`nusb`) without requiring iTunes or Apple Devices.
    use super::{directsync_lockdown_dir, diagnose_usb_environment_async};
    use crate::error::{CoreError, CoreResult};
    use crate::models::{
        AssetType, DevicePlatform, RemoteMediaEntry, ScanProgressEvent, TransportMode,
    };
    use crate::source::{MediaSource, RemoteDeviceInfo};
    use async_trait::async_trait;
    use idevice::afc::{opcode::AfcFopenMode, AfcClient};
    use idevice::pairing_file::PairingFile;
    use idevice::provider::{IdeviceProvider, UsbmuxdProvider};
    use idevice::services::lockdown::LockdownClient;
    use idevice::usbmuxd::{Connection, UsbmuxdAddr, UsbmuxdConnection};
    use idevice::IdeviceService;
    use rusbmux::device::usb::UsbDevice;
    use rusbmux::handler::LOCKDOWN_PATH;
    use rusbmux::provider::RusbmuxProvider;
    use rusbmux::usb_backend::{next_device_id, NusbBackend, UsbBackend};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering};
    use tokio::io::{AsyncReadExt, AsyncSeekExt};
    use tokio::sync::Mutex;

    enum ActiveProvider {
        Usbmuxd(UsbmuxdProvider),
        Embedded(RusbmuxProvider),
    }

    impl ActiveProvider {
        async fn connect_afc(&self) -> CoreResult<AfcClient> {
            let res = match self {
                Self::Usbmuxd(p) => AfcClient::connect(p).await,
                Self::Embedded(p) => AfcClient::connect(p).await,
            };
            res.map_err(|e| CoreError::DeviceLockedOrUntrusted(e.to_string()))
        }
    }

    fn load_saved_pairing_file(udid: &str) -> Option<PairingFile> {
        let candidates = [
            directsync_lockdown_dir().join(format!("{udid}.plist")),
            PathBuf::from(LOCKDOWN_PATH).join(format!("{udid}.plist")),
        ];
        for path in candidates {
            if let Ok(bytes) = std::fs::read(&path) {
                if let Ok(pf) = PairingFile::from_bytes(&bytes) {
                    return Some(pf);
                }
            }
        }
        None
    }

    fn persist_pairing_file(udid: &str, pairing_file: &PairingFile) {
        let Ok(bytes) = pairing_file.clone().serialize() else {
            return;
        };
        let app_dir = directsync_lockdown_dir();
        if std::fs::create_dir_all(&app_dir).is_ok() {
            let _ = std::fs::write(app_dir.join(format!("{udid}.plist")), &bytes);
        }
        let sys_dir = PathBuf::from(LOCKDOWN_PATH);
        if sys_dir.exists() {
            let _ = std::fs::write(sys_dir.join(format!("{udid}.plist")), &bytes);
        }
    }

    async fn connect_embedded_provider() -> CoreResult<(RemoteDeviceInfo, RusbmuxProvider)> {
        let devices = NusbBackend.list_devices().await;
        let device_info = devices.into_iter().next().ok_or_else(|| {
            CoreError::Device(
                "No Apple USB device detected via embedded rusbmux. Plug in your iPhone and unlock it."
                    .into(),
            )
        })?;

        let udid = device_info
            .udid()
            .map(|u| u.into_owned())
            .unwrap_or_else(|| format!("apple-usb-{:04x}", device_info.product_id()));

        let usb_dev = UsbDevice::new(device_info, next_device_id())
            .await
            .map_err(|e| {
                CoreError::Device(format!(
                    "Embedded rusbmux could not open USB endpoints ({e}). Check that the iPhone is unlocked, another app isn't locking the USB interface, or use Wi-Fi Drop."
                ))
            })?;

        let mut provider = RusbmuxProvider::new(usb_dev, "DirectSync".to_string());
        if let Some(pf) = load_saved_pairing_file(&udid) {
            provider.set_pairing_file(pf);
        }

        let generated_new = provider
            .preflight()
            .await
            .map_err(|e| CoreError::DeviceLockedOrUntrusted(format!("USB pairing failed: {e}")))?;

        if generated_new {
            if let Ok(pf) = provider.get_pairing_file().await {
                persist_pairing_file(&udid, &pf);
            }
        }

        let mut display_name = format!("iPhone ({})", &udid[..udid.len().min(8)]);
        let mut product_type = None;
        let mut product_version = None;
        if let Ok(mut lockdown) = LockdownClient::connect(&provider).await {
            if let Ok(val) = lockdown.get_value(Some("DeviceName"), None).await {
                if let Some(name) = val.into_string() {
                    display_name = name;
                }
            }
            if let Ok(val) = lockdown.get_value(Some("ProductType"), None).await {
                product_type = val.into_string();
            }
            if let Ok(val) = lockdown.get_value(Some("ProductVersion"), None).await {
                product_version = val.into_string();
            }
        }

        let info = RemoteDeviceInfo {
            udid,
            display_name,
            transport_mode: TransportMode::Usb,
            platform: DevicePlatform::Ios,
            product_type,
            product_version,
        };
        Ok((info, provider))
    }

    async fn first_usbmuxd_provider() -> CoreResult<Option<(String, UsbmuxdProvider)>> {
        let mut mux = UsbmuxdConnection::default()
            .await
            .map_err(|e| CoreError::UsbmuxdUnavailable(e.to_string()))?;
        let devices = mux
            .get_devices()
            .await
            .map_err(|e| CoreError::Device(e.to_string()))?;
        Ok(devices
            .into_iter()
            .find(|d| matches!(d.connection_type, Connection::Usb))
            .map(|dev| {
                let udid = dev.udid.clone();
                let provider = dev.to_provider(UsbmuxdAddr::default(), "DirectSync");
                (udid, provider)
            }))
    }

    async fn read_usbmuxd_device_info(
        provider: &UsbmuxdProvider,
        udid: String,
        default_name: String,
        require_lockdown: bool,
    ) -> CoreResult<RemoteDeviceInfo> {
        let mut lockdown = match LockdownClient::connect(provider).await {
            Ok(client) => client,
            Err(err) => {
                if require_lockdown {
                    return Err(CoreError::DeviceLockedOrUntrusted(err.to_string()));
                }
                return Ok(RemoteDeviceInfo {
                    udid,
                    display_name: default_name,
                    transport_mode: TransportMode::Usb,
                    platform: DevicePlatform::Ios,
                    product_type: None,
                    product_version: None,
                });
            }
        };
        let display_name = lockdown
            .get_value(Some("DeviceName"), None)
            .await
            .ok()
            .and_then(|v| v.into_string())
            .unwrap_or(default_name);
        let product_type = lockdown
            .get_value(Some("ProductType"), None)
            .await
            .ok()
            .and_then(|v| v.into_string());
        let product_version = lockdown
            .get_value(Some("ProductVersion"), None)
            .await
            .ok()
            .and_then(|v| v.into_string());
        Ok(RemoteDeviceInfo {
            udid,
            display_name,
            transport_mode: TransportMode::Usb,
            platform: DevicePlatform::Ios,
            product_type,
            product_version,
        })
    }

    /// Triggers USB discovery + iPhone "Trust This Computer" pairing via whichever
    /// backend sees a device (`usbmuxd` if attached there, otherwise embedded `rusbmux`).
    pub async fn pair_first_device() -> CoreResult<RemoteDeviceInfo> {
        let env = diagnose_usb_environment_async().await;
        if env.usbmuxd_reachable {
            if let Ok(Some((udid, provider))) = first_usbmuxd_provider().await {
                let fallback_name = format!("iPhone ({})", &udid[..udid.len().min(8)]);
                return read_usbmuxd_device_info(&provider, udid, fallback_name, true).await;
            }
            if env.embedded_usb_devices == 0 {
                return Err(CoreError::Device("No USB iOS device connected".into()));
            }
        }

        let (info, _provider) = connect_embedded_provider().await?;
        Ok(info)
    }

    /// Discovers USB-connected iOS devices via `usbmuxd` or embedded `rusbmux`.
    pub async fn list_usb_devices() -> CoreResult<Vec<RemoteDeviceInfo>> {
        let env = diagnose_usb_environment_async().await;
        if env.usbmuxd_reachable {
            if let Ok(mut mux) = UsbmuxdConnection::default().await {
                if let Ok(devices) = mux.get_devices().await {
                    let usb_devs: Vec<RemoteDeviceInfo> = devices
                        .into_iter()
                        .filter(|d| matches!(d.connection_type, Connection::Usb))
                        .map(|d| RemoteDeviceInfo {
                            udid: d.udid.clone(),
                            display_name: format!("iOS Device ({})", d.udid),
                            transport_mode: TransportMode::Usb,
                            platform: DevicePlatform::Ios,
                            product_type: None,
                            product_version: None,
                        })
                        .collect();
                    if !usb_devs.is_empty() || env.embedded_usb_devices == 0 {
                        return Ok(usb_devs);
                    }
                }
            }
        }

        let devices = NusbBackend.list_devices().await;
        Ok(devices
            .into_iter()
            .map(|d| {
                let udid = d
                    .udid()
                    .map(|u| u.into_owned())
                    .unwrap_or_else(|| format!("apple-usb-{:04x}", d.product_id()));
                RemoteDeviceInfo {
                    display_name: format!("Apple USB Device ({})", &udid[..udid.len().min(8)]),
                    udid,
                    transport_mode: TransportMode::Usb,
                    platform: DevicePlatform::Ios,
                    product_type: None,
                    product_version: None,
                }
            })
            .collect())
    }

    /// AFC-backed `MediaSource` for physical iOS devices over USB, automatically
    /// selecting `usbmuxd` when an iOS device is attached there or embedded `rusbmux` (`nusb`) otherwise.
    pub struct AfcSource {
        info: RemoteDeviceInfo,
        provider: ActiveProvider,
        client: Mutex<Option<AfcClient>>,
    }

    impl AfcSource {
        pub async fn connect_first() -> CoreResult<Self> {
            let env = diagnose_usb_environment_async().await;
            if env.usbmuxd_reachable {
                if let Ok(Some((udid, provider))) = first_usbmuxd_provider().await {
                    let info = read_usbmuxd_device_info(
                        &provider,
                        udid,
                        "iPhone (USB AFC via usbmuxd)".to_string(),
                        false,
                    )
                    .await?;
                    return Ok(Self {
                        info,
                        provider: ActiveProvider::Usbmuxd(provider),
                        client: Mutex::new(None),
                    });
                }
                if env.embedded_usb_devices == 0 {
                    return Err(CoreError::Device(
                        "no USB-connected iOS device found via usbmuxd".into(),
                    ));
                }
            }

            let (info, provider) = connect_embedded_provider().await?;
            Ok(Self {
                info,
                provider: ActiveProvider::Embedded(provider),
                client: Mutex::new(None),
            })
        }

        async fn ensure_client(&self) -> CoreResult<()> {
            let mut guard = self.client.lock().await;
            if guard.is_none() {
                let afc = self.provider.connect_afc().await?;
                *guard = Some(afc);
            }
            Ok(())
        }
    }

    #[async_trait]
    impl MediaSource for AfcSource {
        fn device_info(&self) -> &RemoteDeviceInfo {
            &self.info
        }

        async fn preflight(&self) -> CoreResult<()> {
            self.ensure_client().await
        }

        async fn list_media(&self) -> CoreResult<Vec<RemoteMediaEntry>> {
            self.list_media_with_progress(None, &mut |_| {}).await
        }

        async fn list_media_with_progress(
            &self,
            cancel_flag: Option<&AtomicBool>,
            on_progress: &mut (dyn FnMut(ScanProgressEvent) + Send),
        ) -> CoreResult<Vec<RemoteMediaEntry>> {
            if cancel_flag.map_or(false, |f| f.load(Ordering::Relaxed)) {
                return Err(CoreError::Cancelled);
            }
            self.ensure_client().await?;
            let mut guard = self.client.lock().await;
            let afc = guard
                .as_mut()
                .ok_or_else(|| CoreError::Device("AFC client not initialized".into()))?;

            let mut results = Vec::new();
            let mut stack = vec!["/DCIM".to_string(), "/PhotoData/Mutations".to_string()];

            while let Some(dir) = stack.pop() {
                if cancel_flag.map_or(false, |f| f.load(Ordering::Relaxed)) {
                    return Err(CoreError::Cancelled);
                }
                on_progress(ScanProgressEvent {
                    discovered_files: results.len(),
                    current_dir: dir.clone(),
                });
                let Ok(entries) = afc.list_dir(&dir).await else {
                    continue;
                };
                for name in entries {
                    if cancel_flag.map_or(false, |f| f.load(Ordering::Relaxed)) {
                        return Err(CoreError::Cancelled);
                    }
                    if name == "." || name == ".." {
                        continue;
                    }
                    let full_path = if dir == "/" {
                        format!("/{name}")
                    } else {
                        format!("{dir}/{name}")
                    };
                    let Ok(info) = afc.get_file_info(&full_path).await else {
                        continue;
                    };
                    if info.st_ifmt == "S_IFDIR" {
                        stack.push(full_path);
                    } else if info.st_ifmt == "S_IFREG" {
                        results.push(RemoteMediaEntry {
                            asset_type: AssetType::infer_from_path(&full_path),
                            remote_path: full_path,
                            file_size: info.size as u64,
                            remote_mtime: Some(info.modified.and_utc().timestamp()),
                            captured_at: None,
                            content_identifier: None,
                        });
                        if results.len() % 25 == 0 {
                            on_progress(ScanProgressEvent {
                                discovered_files: results.len(),
                                current_dir: dir.clone(),
                            });
                        }
                    }
                }
            }

            on_progress(ScanProgressEvent {
                discovered_files: results.len(),
                current_dir: "Complete".to_string(),
            });
            Ok(results)
        }

        async fn read_chunk(
            &self,
            remote_path: &str,
            offset: u64,
            len: usize,
        ) -> CoreResult<Vec<u8>> {
            self.ensure_client().await?;
            let mut guard = self.client.lock().await;
            let afc = guard
                .as_mut()
                .ok_or_else(|| CoreError::Device("AFC client not initialized".into()))?;

            let mut file = afc
                .open(remote_path, AfcFopenMode::RdOnly)
                .await
                .map_err(|e| CoreError::Device(e.to_string()))?;
            if offset > 0 {
                file.seek(std::io::SeekFrom::Start(offset))
                    .await
                    .map_err(|e| CoreError::Device(e.to_string()))?;
            }
            let mut buf = vec![0u8; len];
            let n = file
                .read(&mut buf)
                .await
                .map_err(|e| CoreError::Device(e.to_string()))?;
            buf.truncate(n);
            let _ = file.close().await;
            Ok(buf)
        }

        async fn stream_from_offset(
            &self,
            remote_path: &str,
            start_offset: u64,
            expected_size: u64,
            chunk_size: usize,
            on_chunk: &mut (dyn for<'a> FnMut(&'a [u8]) -> CoreResult<()> + Send),
        ) -> CoreResult<u64> {
            self.ensure_client().await?;
            let mut guard = self.client.lock().await;
            let afc = guard
                .as_mut()
                .ok_or_else(|| CoreError::Device("AFC client not initialized".into()))?;

            let mut file = afc
                .open(remote_path, AfcFopenMode::RdOnly)
                .await
                .map_err(|e| CoreError::Device(e.to_string()))?;

            if start_offset > 0 {
                if let Err(err) = file.seek(std::io::SeekFrom::Start(start_offset)).await {
                    let _ = file.close().await;
                    return Err(CoreError::Device(err.to_string()));
                }
            }

            let buf_len = chunk_size.max(64 * 1024);
            let mut buf = vec![0u8; buf_len];
            let mut offset = start_offset;
            let mut read_result: CoreResult<()> = Ok(());

            while offset < expected_size {
                let remaining = (expected_size - offset) as usize;
                let to_read = remaining.min(buf_len);
                match file.read(&mut buf[..to_read]).await {
                    Ok(0) => break,
                    Ok(n) => {
                        if let Err(err) = on_chunk(&buf[..n]) {
                            read_result = Err(err);
                            break;
                        }
                        offset += n as u64;
                    }
                    Err(err) => {
                        read_result = Err(CoreError::Device(err.to_string()));
                        break;
                    }
                }
            }

            let _ = file.close().await;
            read_result?;
            Ok(offset)
        }
    }
}
