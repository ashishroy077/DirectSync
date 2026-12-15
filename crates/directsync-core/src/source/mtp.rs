use serde::{Deserialize, Serialize};

/// Lightweight descriptor for an Android MTP/PTP device discovered by Windows WPD.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AndroidDeviceSummary {
    pub device_id: String,
    pub display_name: String,
    pub manufacturer: Option<String>,
    pub description: Option<String>,
    pub storage_ready: bool,
    pub storage_count: usize,
}

/// Diagnostic snapshot of Android USB (WPD/MTP + ADB fallback) connectivity on the host.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AndroidEnvironmentStatus {
    pub mtp_supported: bool,
    pub mtp_device_count: usize,
    pub ready_device_count: usize,
    #[serde(default)]
    pub adb_device_count: usize,
    pub needs_file_transfer_mode: bool,
    pub devices: Vec<AndroidDeviceSummary>,
    pub guidance: String,
}

/// Probes connected Android phones using Windows Portable Devices (`WPD`/`MTP`).
/// On non-Windows hosts returns an informative status indicating MTP requires Windows WPD or Wi-Fi Drop.
pub fn diagnose_android_environment() -> AndroidEnvironmentStatus {
    let adb_device_count = crate::source::adb::discover_usb_adb_devices().len();
    #[cfg(windows)]
    {
        let mut status = live::diagnose_wpd_environment();
        status.adb_device_count = adb_device_count;
        if status.ready_device_count == 0 && adb_device_count > 0 && !status.needs_file_transfer_mode
        {
            status.guidance = format!(
                "Detected {adb_device_count} Android ADB USB interface(s) via WinUSB (ready for high-speed ADB sync fallback)."
            );
        }
        status
    }
    #[cfg(not(windows))]
    {
        AndroidEnvironmentStatus {
            mtp_supported: false,
            mtp_device_count: 0,
            ready_device_count: 0,
            adb_device_count,
            needs_file_transfer_mode: false,
            devices: Vec::new(),
            guidance: "Native Windows WPD/MTP is available on Windows; use Wi-Fi Drop or Android File Transfer on this host.".to_string(),
        }
    }
}

/// Async wrapper around `diagnose_android_environment` so COM probing runs off async worker threads.
pub async fn diagnose_android_environment_async() -> AndroidEnvironmentStatus {
    tokio::task::spawn_blocking(diagnose_android_environment)
        .await
        .unwrap_or_else(|e| AndroidEnvironmentStatus {
            mtp_supported: cfg!(windows),
            mtp_device_count: 0,
            ready_device_count: 0,
            adb_device_count: 0,
            needs_file_transfer_mode: false,
            devices: Vec::new(),
            guidance: format!("Failed to probe Android WPD devices: {e}"),
        })
}

/// Returns true for non-trash camera/media filenames we want to index from Android MTP storage.
pub fn is_supported_android_media_path(remote_path: &str) -> bool {
    if remote_path
        .split('/')
        .any(|seg| !seg.is_empty() && should_skip_android_folder(seg))
    {
        return false;
    }
    let file_name = remote_path.rsplit('/').next().unwrap_or(remote_path);
    if file_name.is_empty() || file_name.starts_with('.') {
        return false;
    }
    let ext = file_name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    matches!(
        ext.as_str(),
        "jpg"
            | "jpeg"
            | "heic"
            | "heif"
            | "dng"
            | "png"
            | "webp"
            | "tif"
            | "tiff"
            | "raw"
            | "arw"
            | "cr2"
            | "cr3"
            | "nef"
            | "raf"
            | "mp4"
            | "mov"
            | "m4v"
            | "3gp"
            | "avi"
            | "mkv"
            | "webm"
    )
}

pub fn should_skip_android_folder(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    lower.is_empty() || lower.starts_with('.') || lower == "thumbnails"
}

#[cfg(windows)]
pub mod live {
    //! Native Windows Portable Devices (`PortableDeviceApi` / MTP) implementation
    //! requiring zero external `adb.exe`, Android Studio, or OEM sync software.
    use super::{
        is_supported_android_media_path, should_skip_android_folder, AndroidDeviceSummary,
        AndroidEnvironmentStatus,
    };
    use crate::error::{CoreError, CoreResult};
    use crate::models::{
        AssetType, DevicePlatform, RemoteMediaEntry, ScanProgressEvent, TransportMode,
    };
    use crate::source::{MediaSource, RemoteDeviceInfo};
    use async_trait::async_trait;
    use chrono::{DateTime, FixedOffset, Local, NaiveDate, NaiveDateTime, TimeZone};
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{mpsc, Arc};
    use tokio::sync::oneshot;
    use windows::core::{GUID, HSTRING, PCWSTR, PWSTR};
    use windows::Win32::Devices::PortableDevices::{
        IEnumPortableDeviceObjectIDs, IPortableDevice, IPortableDeviceContent,
        IPortableDeviceKeyCollection, IPortableDeviceManager, IPortableDeviceProperties,
        IPortableDeviceResources, IPortableDeviceValues, PortableDeviceFTM,
        PortableDeviceKeyCollection, PortableDeviceManager, PortableDeviceValues,
        WPD_CLIENT_DESIRED_ACCESS, WPD_CLIENT_MAJOR_VERSION, WPD_CLIENT_MINOR_VERSION,
        WPD_CLIENT_NAME, WPD_CLIENT_REVISION, WPD_CONTENT_TYPE_FOLDER,
        WPD_CONTENT_TYPE_FUNCTIONAL_OBJECT, WPD_DEVICE_OBJECT_ID, WPD_OBJECT_CONTENT_TYPE,
        WPD_OBJECT_DATE_CREATED, WPD_OBJECT_DATE_MODIFIED, WPD_OBJECT_NAME,
        WPD_OBJECT_ORIGINAL_FILE_NAME, WPD_OBJECT_SIZE, WPD_RESOURCE_DEFAULT,
    };
    use windows::Win32::System::Com::StructuredStorage::{PropVariantClear, PROPVARIANT};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IStream,
        CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, STGM_READ, STREAM_SEEK_SET,
    };
    use windows::Win32::System::Variant::{VT_DATE, VT_FILETIME, VT_LPWSTR};

    const GENERIC_READ_ACCESS: u32 = 0x8000_0000;
    const DEFAULT_ANDROID_ROOTS: &[&str] = &["/DCIM", "/Pictures", "/Movies"];

    struct ComApartment;

    impl ComApartment {
        fn enter_mta() -> CoreResult<Self> {
            let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            // S_OK (0) or S_FALSE (1) are success; RPC_E_CHANGED_MODE (0x80010106) means thread already has STA.
            if hr.is_err() && hr.0 != -2147417850_i32 {
                return Err(CoreError::Device(format!(
                    "Failed to initialize Windows COM for MTP: {hr:?}"
                )));
            }
            Ok(Self)
        }
    }

    impl Drop for ComApartment {
        fn drop(&mut self) {
            unsafe {
                CoUninitialize();
            }
        }
    }

    struct OwnedPropVariant(PROPVARIANT);

    impl Drop for OwnedPropVariant {
        fn drop(&mut self) {
            unsafe {
                let _ = PropVariantClear(&mut self.0);
            }
        }
    }

    fn take_co_pwstr(ptr: PWSTR) -> String {
        if ptr.is_null() {
            return String::new();
        }
        let s = unsafe { ptr.to_string().unwrap_or_default() };
        unsafe {
            CoTaskMemFree(Some(ptr.0 as *const _));
        }
        s
    }

    fn propvariant_to_datetime(pv: &PROPVARIANT) -> Option<DateTime<FixedOffset>> {
        let local_offset = *Local::now().offset();
        unsafe {
            let vt = pv.Anonymous.Anonymous.vt;
            if vt == VT_DATE {
                let ole_days = pv.Anonymous.Anonymous.Anonymous.date;
                if !ole_days.is_finite() || ole_days <= 0.0 {
                    return None;
                }
                let epoch = NaiveDate::from_ymd_opt(1899, 12, 30)?.and_hms_opt(0, 0, 0)?;
                let whole_days = ole_days.trunc() as i64;
                let frac_secs = (ole_days.fract() * 86_400.0).round() as i64;
                let naive = epoch
                    + chrono::Duration::days(whole_days)
                    + chrono::Duration::seconds(frac_secs);
                return local_offset.from_local_datetime(&naive).single();
            }
            if vt == VT_FILETIME {
                let ft = pv.Anonymous.Anonymous.Anonymous.filetime;
                let ticks = ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64);
                if ticks == 0 {
                    return None;
                }
                // FILETIME epoch 1601-01-01 -> Unix epoch offset 11644473600 seconds
                let unix_secs = (ticks / 10_000_000) as i64 - 11_644_473_600;
                return DateTime::from_timestamp(unix_secs, 0).map(|dt| dt.fixed_offset());
            }
            if vt == VT_LPWSTR {
                let raw = pv.Anonymous.Anonymous.Anonymous.pwszVal;
                if raw.is_null() {
                    return None;
                }
                let text = raw.to_string().ok()?;
                return parse_wpd_date_string(&text, local_offset);
            }
        }
        None
    }

    fn parse_wpd_date_string(raw: &str, local_offset: FixedOffset) -> Option<DateTime<FixedOffset>> {
        let trimmed = raw.trim();
        for fmt in [
            "%Y/%m/%d:%H:%M:%S%.f",
            "%Y/%m/%d:%H:%M:%S",
            "%Y-%m-%dT%H:%M:%S%.f",
            "%Y-%m-%dT%H:%M:%S",
            "%Y%m%dT%H%M%S",
        ] {
            if let Ok(naive) = NaiveDateTime::parse_from_str(trimmed, fmt) {
                return local_offset.from_local_datetime(&naive).single();
            }
        }
        DateTime::parse_from_rfc3339(trimmed).ok()
    }

    fn is_apple_pnp_device(device_id: &str, manufacturer: Option<&str>) -> bool {
        let id_lower = device_id.to_ascii_lowercase();
        if id_lower.contains("vid_05ac") {
            return true;
        }
        manufacturer
            .map(|m| m.trim().eq_ignore_ascii_case("Apple Inc."))
            .unwrap_or(false)
    }

    fn make_client_info() -> CoreResult<IPortableDeviceValues> {
        let values: IPortableDeviceValues =
            unsafe { CoCreateInstance(&PortableDeviceValues, None, CLSCTX_INPROC_SERVER) }
                .map_err(|e| CoreError::Device(format!("WPD client values init failed: {e}")))?;
        unsafe {
            let name = HSTRING::from("DirectSync");
            let _ = values.SetStringValue(&WPD_CLIENT_NAME, &name);
            let _ = values.SetUnsignedIntegerValue(&WPD_CLIENT_MAJOR_VERSION, 0);
            let _ = values.SetUnsignedIntegerValue(&WPD_CLIENT_MINOR_VERSION, 2);
            let _ = values.SetUnsignedIntegerValue(&WPD_CLIENT_REVISION, 0);
            let _ = values.SetUnsignedIntegerValue(&WPD_CLIENT_DESIRED_ACCESS, GENERIC_READ_ACCESS);
        }
        Ok(values)
    }

    fn get_manager_string(
        mgr: &IPortableDeviceManager,
        id: &HSTRING,
        which: u8,
    ) -> Option<String> {
        let mut len: u32 = 0;
        let query_len = unsafe {
            match which {
                0 => mgr.GetDeviceFriendlyName(id, PWSTR::null(), &mut len),
                1 => mgr.GetDeviceManufacturer(id, PWSTR::null(), &mut len),
                _ => mgr.GetDeviceDescription(id, PWSTR::null(), &mut len),
            }
        };
        if query_len.is_err() || len <= 1 {
            return None;
        }
        let mut buf = vec![0u16; len as usize];
        let pwstr = PWSTR(buf.as_mut_ptr());
        let read_res = unsafe {
            match which {
                0 => mgr.GetDeviceFriendlyName(id, pwstr, &mut len),
                1 => mgr.GetDeviceManufacturer(id, pwstr, &mut len),
                _ => mgr.GetDeviceDescription(id, pwstr, &mut len),
            }
        };
        if read_res.is_err() {
            return None;
        }
        let nul = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let text = String::from_utf16_lossy(&buf[..nul]).trim().to_string();
        if text.is_empty() {
            None
        } else {
            Some(text)
        }
    }

    fn enumerate_wpd_device_ids(mgr: &IPortableDeviceManager) -> Vec<String> {
        let _ = unsafe { mgr.RefreshDeviceList() };
        let mut count: u32 = 0;
        if unsafe { mgr.GetDevices(std::ptr::null_mut(), &mut count) }.is_err() || count == 0 {
            return Vec::new();
        }
        let mut raw_ids = vec![PWSTR::null(); count as usize];
        if unsafe { mgr.GetDevices(raw_ids.as_mut_ptr(), &mut count) }.is_err() {
            return Vec::new();
        }
        raw_ids
            .into_iter()
            .take(count as usize)
            .map(take_co_pwstr)
            .filter(|id| !id.is_empty())
            .collect()
    }

    fn enum_child_object_ids(
        content: &IPortableDeviceContent,
        parent_id: PCWSTR,
    ) -> CoreResult<Vec<String>> {
        let enumerator: IEnumPortableDeviceObjectIDs =
            unsafe { content.EnumObjects(0, parent_id, None) }
                .map_err(|e| CoreError::Device(format!("WPD EnumObjects failed: {e}")))?;

        let mut ids = Vec::new();
        let mut batch = [PWSTR::null(); 32];
        loop {
            let mut fetched: u32 = 0;
            let hr = unsafe { enumerator.Next(&mut batch, &mut fetched) };
            for slot in batch.iter_mut().take(fetched as usize) {
                let s = take_co_pwstr(*slot);
                *slot = PWSTR::null();
                if !s.is_empty() {
                    ids.push(s);
                }
            }
            if hr.is_err() || fetched == 0 || hr.0 == 1 {
                break;
            }
        }
        Ok(ids)
    }

    fn open_wpd_device(device_id: &str) -> CoreResult<IPortableDevice> {
        let device: IPortableDevice =
            unsafe { CoCreateInstance(&PortableDeviceFTM, None, CLSCTX_INPROC_SERVER) }
                .map_err(|e| CoreError::Device(format!("Failed to create WPD instance: {e}")))?;
        let client_info = make_client_info()?;
        let wide_id = HSTRING::from(device_id);
        unsafe { device.Open(&wide_id, &client_info) }.map_err(|e| {
            CoreError::Device(format!(
                "Failed to open Android MTP device '{device_id}': {e}"
            ))
        })?;
        Ok(device)
    }

    fn count_storage_roots(device_id: &str) -> usize {
        let Ok(dev) = open_wpd_device(device_id) else {
            return 0;
        };
        let Ok(content) = (unsafe { dev.Content() }) else {
            return 0;
        };
        enum_child_object_ids(&content, WPD_DEVICE_OBJECT_ID)
            .map(|ids| ids.len())
            .unwrap_or(0)
    }

    pub fn diagnose_wpd_environment() -> AndroidEnvironmentStatus {
        let Ok(_com) = ComApartment::enter_mta() else {
            return AndroidEnvironmentStatus {
                mtp_supported: true,
                mtp_device_count: 0,
                ready_device_count: 0,
                adb_device_count: 0,
                needs_file_transfer_mode: false,
                devices: Vec::new(),
                guidance: "Could not initialize Windows COM while checking Android MTP devices."
                    .to_string(),
            };
        };

        let mgr: IPortableDeviceManager =
            match unsafe { CoCreateInstance(&PortableDeviceManager, None, CLSCTX_INPROC_SERVER) }
            {
                Ok(m) => m,
                Err(err) => {
                    return AndroidEnvironmentStatus {
                        mtp_supported: true,
                        mtp_device_count: 0,
                        ready_device_count: 0,
                        adb_device_count: 0,
                        needs_file_transfer_mode: false,
                        devices: Vec::new(),
                        guidance: format!("Windows Portable Devices unavailable: {err}"),
                    };
                }
            };

        let mut devices = Vec::new();
        for id in enumerate_wpd_device_ids(&mgr) {
            let wide_id = HSTRING::from(id.as_str());
            let manufacturer = get_manager_string(&mgr, &wide_id, 1);
            if is_apple_pnp_device(&id, manufacturer.as_deref()) {
                continue;
            }
            let description = get_manager_string(&mgr, &wide_id, 2);
            let display_name = get_manager_string(&mgr, &wide_id, 0)
                .or_else(|| description.clone())
                .unwrap_or_else(|| "Android MTP Device".to_string());
            let storage_count = count_storage_roots(&id);
            devices.push(AndroidDeviceSummary {
                device_id: id,
                display_name,
                manufacturer,
                description,
                storage_ready: storage_count > 0,
                storage_count,
            });
        }

        let mtp_device_count = devices.len();
        let ready_device_count = devices.iter().filter(|d| d.storage_ready).count();
        let needs_file_transfer_mode = mtp_device_count > 0 && ready_device_count == 0;

        let guidance = if ready_device_count > 0 {
            format!(
                "Detected {ready_device_count} Android device(s) in File Transfer (MTP) mode — ready to scan & back up natively."
            )
        } else if needs_file_transfer_mode {
            "Android phone connected, but storage is locked or in 'Charging only' mode. Unlock your phone, swipe down the USB notification, and select 'File transfer / Android Auto'."
                .to_string()
        } else {
            "No Android MTP device detected. Plug in your phone via USB, unlock the screen, swipe down the USB notification, and select 'File transfer' (no external drivers or ADB needed)."
                .to_string()
        };

        AndroidEnvironmentStatus {
            mtp_supported: true,
            mtp_device_count,
            ready_device_count,
            adb_device_count: 0,
            needs_file_transfer_mode,
            devices,
            guidance,
        }
    }

    pub fn list_android_mtp_devices() -> Vec<RemoteDeviceInfo> {
        diagnose_wpd_environment()
            .devices
            .into_iter()
            .map(|d| RemoteDeviceInfo {
                udid: d.device_id,
                display_name: d.display_name,
                transport_mode: TransportMode::AndroidMtp,
                platform: DevicePlatform::Android,
                product_type: d.manufacturer,
                product_version: d.description,
            })
            .collect()
    }

    fn build_object_key_collection() -> CoreResult<IPortableDeviceKeyCollection> {
        let keys: IPortableDeviceKeyCollection =
            unsafe { CoCreateInstance(&PortableDeviceKeyCollection, None, CLSCTX_INPROC_SERVER) }
                .map_err(|e| CoreError::Device(format!("WPD KeyCollection init failed: {e}")))?;
        unsafe {
            keys.Add(&WPD_OBJECT_CONTENT_TYPE)
                .and_then(|_| keys.Add(&WPD_OBJECT_NAME))
                .and_then(|_| keys.Add(&WPD_OBJECT_ORIGINAL_FILE_NAME))
                .and_then(|_| keys.Add(&WPD_OBJECT_SIZE))
                .and_then(|_| keys.Add(&WPD_OBJECT_DATE_CREATED))
                .and_then(|_| keys.Add(&WPD_OBJECT_DATE_MODIFIED))
        }
        .map_err(|e| CoreError::Device(format!("WPD property key setup failed: {e}")))?;
        Ok(keys)
    }

    struct WpdObjectMeta {
        name: String,
        content_type: GUID,
        size: u64,
        captured_at: Option<DateTime<FixedOffset>>,
        modified_ts: Option<i64>,
    }

    fn read_object_meta(
        props: &IPortableDeviceProperties,
        keys: &IPortableDeviceKeyCollection,
        object_id: &str,
    ) -> CoreResult<WpdObjectMeta> {
        let wide_obj = HSTRING::from(object_id);
        let vals = unsafe { props.GetValues(&wide_obj, keys) }.map_err(|e| {
            CoreError::Device(format!("WPD GetValues failed for '{object_id}': {e}"))
        })?;

        let orig_name = unsafe { vals.GetStringValue(&WPD_OBJECT_ORIGINAL_FILE_NAME) }
            .ok()
            .map(take_co_pwstr)
            .filter(|s| !s.is_empty());
        let obj_name = unsafe { vals.GetStringValue(&WPD_OBJECT_NAME) }
            .ok()
            .map(take_co_pwstr)
            .filter(|s| !s.is_empty());
        let name = orig_name
            .or(obj_name)
            .unwrap_or_else(|| object_id.to_string());

        let content_type =
            unsafe { vals.GetGuidValue(&WPD_OBJECT_CONTENT_TYPE) }.unwrap_or(GUID::zeroed());
        let size = unsafe { vals.GetUnsignedLargeIntegerValue(&WPD_OBJECT_SIZE) }.unwrap_or(0);

        let date_created = unsafe { vals.GetValue(&WPD_OBJECT_DATE_CREATED) }
            .ok()
            .map(OwnedPropVariant)
            .and_then(|pv| propvariant_to_datetime(&pv.0));
        let date_modified = unsafe { vals.GetValue(&WPD_OBJECT_DATE_MODIFIED) }
            .ok()
            .map(OwnedPropVariant)
            .and_then(|pv| propvariant_to_datetime(&pv.0));

        let modified_ts = date_modified.or(date_created).map(|dt| dt.timestamp());

        Ok(WpdObjectMeta {
            name,
            content_type,
            size,
            captured_at: date_created.or(date_modified),
            modified_ts,
        })
    }

    enum WorkerRequest {
        Preflight(oneshot::Sender<CoreResult<()>>),
        ListMedia {
            roots: Vec<String>,
            cancel: Option<Arc<AtomicBool>>,
            progress_tx: Option<tokio::sync::mpsc::UnboundedSender<ScanProgressEvent>>,
            reply: oneshot::Sender<CoreResult<Vec<RemoteMediaEntry>>>,
        },
        StreamFromOffset {
            remote_path: String,
            offset: u64,
            expected_size: u64,
            chunk_size: usize,
            chunk_tx: tokio::sync::mpsc::Sender<CoreResult<Vec<u8>>>,
            reply: oneshot::Sender<CoreResult<u64>>,
        },
    }

    /// Windows Portable Devices (`WPD`/`MTP`) `MediaSource` for USB-connected Android phones.
    ///
    /// Owns a dedicated MTA COM worker thread so Tauri's main UI thread apartment never
    /// conflicts with blocking COM object/stream calls.
    pub struct WpdMtpSource {
        info: RemoteDeviceInfo,
        roots: Vec<String>,
        tx: mpsc::Sender<WorkerRequest>,
        _worker: Option<std::thread::JoinHandle<()>>,
    }

    impl WpdMtpSource {
        /// Connects to the first Android MTP device visible via Windows WPD.
        pub async fn connect_first() -> CoreResult<Self> {
            Self::connect_first_with_roots(
                DEFAULT_ANDROID_ROOTS
                    .iter()
                    .map(|s| (*s).to_string())
                    .collect(),
            )
            .await
        }

        pub async fn connect_first_with_roots(roots: Vec<String>) -> CoreResult<Self> {
            let status = super::diagnose_android_environment_async().await;
            let selected = status
                .devices
                .iter()
                .find(|d| d.storage_ready)
                .or_else(|| status.devices.first())
                .cloned()
                .ok_or_else(|| CoreError::Device(status.guidance.clone()))?;

            if !selected.storage_ready {
                return Err(CoreError::DeviceLockedOrUntrusted(
                    "Android device detected, but MTP storage is empty/locked. Unlock your phone, swipe down the USB notification, and choose 'File transfer / Android Auto'."
                        .to_string(),
                ));
            }

            let info = RemoteDeviceInfo {
                udid: selected.device_id.clone(),
                display_name: selected.display_name.clone(),
                transport_mode: TransportMode::AndroidMtp,
                platform: DevicePlatform::Android,
                product_type: selected.manufacturer.clone(),
                product_version: selected.description.clone(),
            };

            let (tx, rx) = mpsc::channel::<WorkerRequest>();
            let device_id = selected.device_id;
            let worker = std::thread::Builder::new()
                .name("directsync-wpd-worker".to_string())
                .spawn(move || run_wpd_worker(device_id, rx))
                .map_err(|e| CoreError::Device(format!("Failed to spawn WPD worker thread: {e}")))?;

            Ok(Self {
                info,
                roots,
                tx,
                _worker: Some(worker),
            })
        }
    }

    fn run_wpd_worker(device_id: String, rx: mpsc::Receiver<WorkerRequest>) {
        let Ok(_com) = ComApartment::enter_mta() else {
            while let Ok(req) = rx.recv() {
                let err = || {
                    CoreError::Device("COM initialization failed on WPD worker thread".into())
                };
                match req {
                    WorkerRequest::Preflight(reply) => {
                        let _ = reply.send(Err(err()));
                    }
                    WorkerRequest::ListMedia { reply, .. } => {
                        let _ = reply.send(Err(err()));
                    }
                    WorkerRequest::StreamFromOffset { reply, .. } => {
                        let _ = reply.send(Err(err()));
                    }
                }
            }
            return;
        };

        let mut cached_device: Option<IPortableDevice> = None;
        let mut path_to_object_id: HashMap<String, String> = HashMap::new();

        while let Ok(req) = rx.recv() {
            match req {
                WorkerRequest::Preflight(reply) => {
                    let res = (|| -> CoreResult<()> {
                        let dev = ensure_open_device(&mut cached_device, &device_id)?;
                        let content = unsafe { dev.Content() }
                            .map_err(|e| CoreError::Device(format!("WPD Content failed: {e}")))?;
                        let storages = enum_child_object_ids(&content, WPD_DEVICE_OBJECT_ID)?;
                        if storages.is_empty() {
                            return Err(CoreError::DeviceLockedOrUntrusted(
                                "Android storage is locked or in 'Charging only' mode. Select 'File transfer' on your phone."
                                    .to_string(),
                            ));
                        }
                        Ok(())
                    })();
                    let _ = reply.send(res);
                }
                WorkerRequest::ListMedia {
                    roots,
                    cancel,
                    progress_tx,
                    reply,
                } => {
                    let res = walk_wpd_media(
                        &mut cached_device,
                        &device_id,
                        &roots,
                        cancel.as_deref(),
                        progress_tx.as_ref(),
                        &mut path_to_object_id,
                    );
                    let _ = reply.send(res);
                }
                WorkerRequest::StreamFromOffset {
                    remote_path,
                    offset,
                    expected_size,
                    chunk_size,
                    chunk_tx,
                    reply,
                } => {
                    let res = stream_wpd_object(
                        &mut cached_device,
                        &device_id,
                        &path_to_object_id,
                        &remote_path,
                        offset,
                        expected_size,
                        chunk_size,
                        &chunk_tx,
                    );
                    let _ = reply.send(res);
                }
            }
        }
    }

    fn ensure_open_device<'a>(
        cached: &'a mut Option<IPortableDevice>,
        device_id: &str,
    ) -> CoreResult<&'a IPortableDevice> {
        if cached.is_none() {
            *cached = Some(open_wpd_device(device_id)?);
        }
        Ok(cached.as_ref().expect("device just opened"))
    }

    fn walk_wpd_media(
        cached_device: &mut Option<IPortableDevice>,
        device_id: &str,
        roots: &[String],
        cancel: Option<&AtomicBool>,
        progress_tx: Option<&tokio::sync::mpsc::UnboundedSender<ScanProgressEvent>>,
        path_to_id: &mut HashMap<String, String>,
    ) -> CoreResult<Vec<RemoteMediaEntry>> {
        let dev = ensure_open_device(cached_device, device_id)?;
        let content = unsafe { dev.Content() }
            .map_err(|e| CoreError::Device(format!("WPD Content failed: {e}")))?;
        let props = unsafe { content.Properties() }
            .map_err(|e| CoreError::Device(format!("WPD Properties failed: {e}")))?;
        let keys = build_object_key_collection()?;

        let storages = enum_child_object_ids(&content, WPD_DEVICE_OBJECT_ID)?;
        if storages.is_empty() {
            return Err(CoreError::DeviceLockedOrUntrusted(
                "Android device exposes no MTP storage roots. Tap 'File transfer' on the phone."
                    .to_string(),
            ));
        }

        let target_roots: Vec<String> = if roots.is_empty() {
            DEFAULT_ANDROID_ROOTS
                .iter()
                .map(|r| r.trim_matches('/').to_ascii_lowercase())
                .collect()
        } else {
            roots
                .iter()
                .map(|r| r.trim().trim_matches('/').to_ascii_lowercase())
                .filter(|r| !r.is_empty())
                .collect()
        };

        path_to_id.clear();
        let mut results = Vec::new();
        let multi_storage = storages.len() > 1;

        for (storage_idx, storage_id) in storages.into_iter().enumerate() {
            if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                return Err(CoreError::Cancelled);
            }
            let storage_prefix = if multi_storage && storage_idx > 0 {
                format!("/SDCard{storage_idx}")
            } else {
                String::new()
            };

            let storage_wide = HSTRING::from(storage_id.as_str());
            let top_children = enum_child_object_ids(&content, PCWSTR(storage_wide.as_ptr()))?;

            // Stack items: (wpd_object_id, normalized_remote_path)
            let mut stack: Vec<(String, String)> = Vec::new();
            for child_id in top_children {
                let Ok(meta) = read_object_meta(&props, &keys, &child_id) else {
                    continue;
                };
                let is_dir = meta.content_type == WPD_CONTENT_TYPE_FOLDER
                    || meta.content_type == WPD_CONTENT_TYPE_FUNCTIONAL_OBJECT;
                if !is_dir {
                    continue;
                }
                let lower_name = meta.name.trim().to_ascii_lowercase();
                if target_roots.iter().any(|r| r == &lower_name) {
                    let root_path = format!("{storage_prefix}/{}", meta.name.trim());
                    stack.push((child_id, root_path));
                }
            }

            while let Some((dir_id, dir_path)) = stack.pop() {
                if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                    return Err(CoreError::Cancelled);
                }
                if let Some(tx) = progress_tx {
                    let _ = tx.send(ScanProgressEvent {
                        discovered_files: results.len(),
                        current_dir: dir_path.clone(),
                    });
                }

                let dir_wide = HSTRING::from(dir_id.as_str());
                let children = match enum_child_object_ids(&content, PCWSTR(dir_wide.as_ptr())) {
                    Ok(c) => c,
                    Err(_) => continue,
                };

                for child_id in children {
                    if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                        return Err(CoreError::Cancelled);
                    }
                    let Ok(meta) = read_object_meta(&props, &keys, &child_id) else {
                        continue;
                    };
                    let is_dir = meta.content_type == WPD_CONTENT_TYPE_FOLDER
                        || meta.content_type == WPD_CONTENT_TYPE_FUNCTIONAL_OBJECT;
                    let child_path = format!("{dir_path}/{}", meta.name.trim());

                    if is_dir {
                        if !should_skip_android_folder(&meta.name) {
                            stack.push((child_id, child_path));
                        }
                    } else if is_supported_android_media_path(&child_path) {
                        path_to_id.insert(child_path.clone(), child_id);
                        results.push(RemoteMediaEntry {
                            asset_type: AssetType::infer_from_path(&child_path),
                            remote_path: child_path,
                            file_size: meta.size,
                            remote_mtime: meta.modified_ts,
                            captured_at: meta.captured_at,
                            content_identifier: None,
                        });
                    }
                }
            }
        }

        if let Some(tx) = progress_tx {
            let _ = tx.send(ScanProgressEvent {
                discovered_files: results.len(),
                current_dir: "Scan complete".to_string(),
            });
        }

        Ok(results)
    }

    fn stream_wpd_object(
        cached_device: &mut Option<IPortableDevice>,
        device_id: &str,
        path_to_id: &HashMap<String, String>,
        remote_path: &str,
        offset: u64,
        expected_size: u64,
        chunk_size: usize,
        chunk_tx: &tokio::sync::mpsc::Sender<CoreResult<Vec<u8>>>,
    ) -> CoreResult<u64> {
        let obj_id = path_to_id.get(remote_path).ok_or_else(|| {
            CoreError::Device(format!(
                "MTP object ID not indexed for '{remote_path}'; rescan device first"
            ))
        })?;

        let dev = ensure_open_device(cached_device, device_id)?;
        let content = unsafe { dev.Content() }
            .map_err(|e| CoreError::Device(format!("WPD Content failed: {e}")))?;
        let resources: IPortableDeviceResources = unsafe { content.Transfer() }
            .map_err(|e| CoreError::Device(format!("WPD Transfer failed: {e}")))?;

        let obj_wide = HSTRING::from(obj_id.as_str());
        let mut optimal_buf: u32 = 0;
        let mut stream_opt: Option<IStream> = None;
        unsafe {
            resources.GetStream(
                &obj_wide,
                &WPD_RESOURCE_DEFAULT,
                STGM_READ.0,
                &mut optimal_buf,
                &mut stream_opt,
            )
        }
        .map_err(|e| {
            // Invalidate device handle on WPD transfer error in case USB disconnected.
            *cached_device = None;
            CoreError::Device(format!("WPD GetStream failed for '{remote_path}': {e}"))
        })?;

        let stream = stream_opt.ok_or_else(|| {
            CoreError::Device(format!("WPD GetStream returned null stream for '{remote_path}'"))
        })?;

        if offset > 0 {
            if let Err(seek_err) = unsafe { stream.Seek(offset as i64, STREAM_SEEK_SET, None) } {
                tracing::warn!(
                    remote_path = %remote_path,
                    offset,
                    error = %seek_err,
                    "WPD stream Seek unsupported; skipping prefix bytes via sequential Read"
                );
                let mut remaining_skip = offset;
                let mut skip_buf = vec![0u8; 256 * 1024];
                while remaining_skip > 0 {
                    let to_read = (remaining_skip as usize).min(skip_buf.len()) as u32;
                    let mut bytes_read: u32 = 0;
                    let hr = unsafe {
                        stream.Read(
                            skip_buf.as_mut_ptr() as *mut core::ffi::c_void,
                            to_read,
                            Some(&mut bytes_read),
                        )
                    };
                    if hr.is_err() {
                        *cached_device = None;
                        return Err(CoreError::Device(format!(
                            "MTP stream interrupted while skipping to offset {offset} for '{remote_path}': {hr:?}"
                        )));
                    }
                    if bytes_read == 0 {
                        break;
                    }
                    remaining_skip = remaining_skip.saturating_sub(bytes_read as u64);
                }
                if remaining_skip > 0 {
                    return Err(CoreError::TransferSizeMismatch {
                        remote_path: remote_path.to_string(),
                        expected_bytes: expected_size,
                        actual_bytes: offset - remaining_skip,
                    });
                }
            }
        }

        let buf_len = (optimal_buf as usize)
            .max(chunk_size)
            .clamp(64 * 1024, 4 * 1024 * 1024);
        let mut buf = vec![0u8; buf_len];
        let mut transferred = offset;

        while transferred < expected_size {
            let max_this_read = ((expected_size - transferred) as usize).min(buf.len()) as u32;
            let mut bytes_read: u32 = 0;
            let hr = unsafe {
                stream.Read(
                    buf.as_mut_ptr() as *mut core::ffi::c_void,
                    max_this_read,
                    Some(&mut bytes_read),
                )
            };
            if hr.is_err() {
                *cached_device = None;
                return Err(CoreError::Device(format!(
                    "MTP stream interrupted for '{remote_path}' at {transferred}: {hr:?}"
                )));
            }
            if bytes_read == 0 {
                break;
            }
            transferred = transferred.saturating_add(bytes_read as u64);
            if chunk_tx
                .blocking_send(Ok(buf[..bytes_read as usize].to_vec()))
                .is_err()
            {
                return Err(CoreError::Cancelled);
            }
        }

        if transferred != expected_size {
            return Err(CoreError::TransferSizeMismatch {
                remote_path: remote_path.to_string(),
                expected_bytes: expected_size,
                actual_bytes: transferred,
            });
        }

        Ok(transferred)
    }

    #[async_trait]
    impl MediaSource for WpdMtpSource {
        fn device_info(&self) -> &RemoteDeviceInfo {
            &self.info
        }

        async fn preflight(&self) -> CoreResult<()> {
            let (tx, rx) = oneshot::channel();
            self.tx
                .send(WorkerRequest::Preflight(tx))
                .map_err(|_| CoreError::Device("WPD worker thread exited".into()))?;
            rx.await
                .map_err(|_| CoreError::Device("WPD worker dropped preflight reply".into()))?
        }

        async fn list_media(&self) -> CoreResult<Vec<RemoteMediaEntry>> {
            let (tx, rx) = oneshot::channel();
            self.tx
                .send(WorkerRequest::ListMedia {
                    roots: self.roots.clone(),
                    cancel: None,
                    progress_tx: None,
                    reply: tx,
                })
                .map_err(|_| CoreError::Device("WPD worker thread exited".into()))?;
            rx.await
                .map_err(|_| CoreError::Device("WPD worker dropped scan reply".into()))?
        }

        async fn list_media_with_progress(
            &self,
            cancel_flag: Option<&AtomicBool>,
            on_progress: &mut (dyn FnMut(ScanProgressEvent) + Send),
        ) -> CoreResult<Vec<RemoteMediaEntry>> {
            let cancel_arc = cancel_flag.map(|f| Arc::new(AtomicBool::new(f.load(Ordering::Relaxed))));
            let (ptx, mut prx) = tokio::sync::mpsc::unbounded_channel();
            let (tx, mut rx) = oneshot::channel();

            self.tx
                .send(WorkerRequest::ListMedia {
                    roots: self.roots.clone(),
                    cancel: cancel_arc.clone(),
                    progress_tx: Some(ptx),
                    reply: tx,
                })
                .map_err(|_| CoreError::Device("WPD worker thread exited".into()))?;

            loop {
                if let (Some(ext), Some(inner)) = (cancel_flag, &cancel_arc) {
                    if ext.load(Ordering::Relaxed) {
                        inner.store(true, Ordering::Relaxed);
                    }
                }
                tokio::select! {
                    biased;
                    res = &mut rx => {
                        while let Ok(ev) = prx.try_recv() {
                            on_progress(ev);
                        }
                        return res.map_err(|_| CoreError::Device("WPD worker dropped scan reply".into()))?;
                    }
                    Some(ev) = prx.recv() => {
                        on_progress(ev);
                    }
                }
            }
        }

        async fn read_chunk(
            &self,
            remote_path: &str,
            offset: u64,
            len: usize,
        ) -> CoreResult<Vec<u8>> {
            let mut collected = Vec::with_capacity(len.min(1024 * 1024));
            let _ = self
                .stream_from_offset(
                    remote_path,
                    offset,
                    offset.saturating_add(len as u64),
                    len,
                    &mut |chunk| {
                        collected.extend_from_slice(chunk);
                        Ok(())
                    },
                )
                .await?;
            Ok(collected)
        }

        async fn stream_from_offset(
            &self,
            remote_path: &str,
            start_offset: u64,
            expected_size: u64,
            chunk_size: usize,
            on_chunk: &mut (dyn for<'a> FnMut(&'a [u8]) -> CoreResult<()> + Send),
        ) -> CoreResult<u64> {
            let (chunk_tx, mut chunk_rx) = tokio::sync::mpsc::channel(8);
            let (reply_tx, reply_rx) = oneshot::channel();
            self.tx
                .send(WorkerRequest::StreamFromOffset {
                    remote_path: remote_path.to_string(),
                    offset: start_offset,
                    expected_size,
                    chunk_size,
                    chunk_tx,
                    reply: reply_tx,
                })
                .map_err(|_| CoreError::Device("WPD worker thread exited".into()))?;

            while let Some(chunk_res) = chunk_rx.recv().await {
                let chunk = chunk_res?;
                on_chunk(&chunk)?;
            }

            reply_rx
                .await
                .map_err(|_| CoreError::Device("WPD worker dropped stream reply".into()))?
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_android_media_extensions_and_trash_folders() {
        assert!(is_supported_android_media_path("/DCIM/Camera/PXL_2025.jpg"));
        assert!(is_supported_android_media_path("/DCIM/Camera/PXL_2025.DNG"));
        assert!(is_supported_android_media_path("/Movies/clip.mp4"));
        assert!(!is_supported_android_media_path("/DCIM/.thumbnails/thumb.jpg"));
        assert!(!is_supported_android_media_path("/DCIM/Camera/.trashed-123-img.jpg"));
        assert!(!is_supported_android_media_path("/Pictures/notes.txt"));
        assert!(should_skip_android_folder(".thumbnails"));
        assert!(should_skip_android_folder("thumbnails"));
        assert!(!should_skip_android_folder("Camera"));
    }
}
