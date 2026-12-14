use crate::source::mtp::{is_supported_android_media_path, should_skip_android_folder};
use serde::{Deserialize, Serialize};

/// Lightweight descriptor for an Android USB device exposing an ADB interface (`0xFF/0x42/0x01`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdbDeviceSummary {
    pub serial: String,
    pub display_name: String,
    pub interface_number: u8,
    pub vendor_id: u16,
    pub product_id: u16,
}

/// Discovers USB-connected Android phones with USB Debugging (`ADB`, class `0xFF/0x42/0x01`)
/// using pure-Rust `nusb` without invoking external `adb.exe`.
pub fn discover_usb_adb_devices() -> Vec<AdbDeviceSummary> {
    #[cfg(feature = "usb")]
    {
        live::enumerate_usb_adb_devices()
    }
    #[cfg(not(feature = "usb"))]
    {
        Vec::new()
    }
}

/// Normalizes an Android `/sdcard/...` path to match DirectSync's canonical `/DCIM/...` paths.
pub fn normalize_android_remote_path(adb_path: &str) -> String {
    let trimmed = adb_path.trim();
    if let Some(rest) = trimmed.strip_prefix("/sdcard") {
        if rest.is_empty() {
            "/".to_string()
        } else if rest.starts_with('/') {
            rest.to_string()
        } else {
            format!("/{rest}")
        }
    } else if let Some(rest) = trimmed.strip_prefix("/storage/emulated/0") {
        if rest.is_empty() {
            "/".to_string()
        } else if rest.starts_with('/') {
            rest.to_string()
        } else {
            format!("/{rest}")
        }
    } else if trimmed.starts_with('/') {
        trimmed.to_string()
    } else {
        format!("/{trimmed}")
    }
}

/// Converts a normalized path (`/DCIM/Camera/a.jpg`) back to Android `/sdcard/...` path for ADB `sync:`.
pub fn to_adb_sdcard_path(remote_path: &str) -> String {
    let norm = normalize_android_remote_path(remote_path);
    format!("/sdcard{norm}")
}

/// Parses ADB `sync:` `DENT` entry metadata flags (`mode`, `size`, `mtime`) and checks if entry is a directory.
pub fn is_adb_directory_mode(mode: u32) -> bool {
    // POSIX S_IFDIR == 0o040000
    (mode & 0o170000) == 0o040000
}

pub fn is_adb_regular_file_mode(mode: u32) -> bool {
    // POSIX S_IFREG == 0o100000
    (mode & 0o170000) == 0o100000
}

/// Filters ADB child entries cleanly using DirectSync's shared Android media rules.
pub fn should_include_adb_child(parent_norm_path: &str, name: &str, mode: u32) -> Option<(String, bool)> {
    if name == "." || name == ".." || name.is_empty() {
        return None;
    }
    let child_path = format!("{}/{}", parent_norm_path.trim_end_matches('/'), name);
    if is_adb_directory_mode(mode) {
        if should_skip_android_folder(name) {
            None
        } else {
            Some((child_path, true))
        }
    } else if is_adb_regular_file_mode(mode) && is_supported_android_media_path(&child_path) {
        Some((child_path, false))
    } else {
        None
    }
}

#[cfg(feature = "usb")]
pub mod live {
    //! Pure-Rust USB ADB + `sync:` protocol client built directly on `nusb` (`WinUSB`)
    //! and `rsa` (`0.9`) — zero external `adb.exe` or Android SDK dependencies.
    use super::{
        normalize_android_remote_path, should_include_adb_child, to_adb_sdcard_path,
        AdbDeviceSummary,
    };
    use crate::error::{CoreError, CoreResult};
    use crate::models::{
        AssetType, DevicePlatform, RemoteMediaEntry, ScanProgressEvent, TransportMode,
    };
    use crate::source::{MediaSource, RemoteDeviceInfo};
    use async_trait::async_trait;
    use base64::engine::general_purpose::STANDARD as BASE64;
    use base64::Engine;
    use chrono::DateTime;
    use nusb::descriptors::TransferType;
    use nusb::transfer::{Buffer, Bulk, Direction, In, Out};
    use nusb::{Endpoint, MaybeFuture};
    use pkcs8::{DecodePrivateKey, EncodePrivateKey, LineEnding};
    use rsa::traits::PublicKeyParts;
    use rsa::{BigUint, Pkcs1v15Sign, RsaPrivateKey, RsaPublicKey};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;
    use tokio::sync::Mutex;

    const CMD_AUTH: u32 = 0x4854_5541; // "AUTH"
    const CMD_CNXN: u32 = 0x4E58_4E43; // "CNXN"
    const CMD_OPEN: u32 = 0x4E45_504F; // "OPEN"
    const CMD_OKAY: u32 = 0x5941_4B4F; // "OKAY"
    const CMD_CLSE: u32 = 0x4553_4C43; // "CLSE"
    const CMD_WRTE: u32 = 0x4554_5257; // "WRTE"

    const ADB_VERSION: u32 = 0x0100_0001;
    const ADB_MAX_DATA: u32 = 256 * 1024;
    const ADB_AUTH_TOKEN: u32 = 1;
    const ADB_AUTH_SIGNATURE: u32 = 2;
    const ADB_AUTH_RSAPUBLICKEY: u32 = 3;

    const DEFAULT_ANDROID_ROOTS: &[&str] = &["/DCIM", "/Pictures", "/Movies"];

    /// ASN.1 DER DigestInfo prefix for SHA-1 (`1.3.14.3.2.26`), per Android ADB RSASSA-PKCS1-v1_5 spec.
    const SHA1_DIGEST_INFO_PREFIX: [u8; 15] = [
        0x30, 0x21, 0x30, 0x09, 0x06, 0x05, 0x2b, 0x0e, 0x03, 0x02, 0x1a, 0x05, 0x00, 0x04, 0x14,
    ];

    pub fn enumerate_usb_adb_devices() -> Vec<AdbDeviceSummary> {
        let Ok(devs) = nusb::list_devices().wait() else {
            return Vec::new();
        };
        let mut found = Vec::new();
        for dev in devs {
            // Skip Apple USB devices
            if dev.vendor_id() == 0x05AC {
                continue;
            }
            for intf in dev.interfaces() {
                if intf.class() == 0xFF && intf.subclass() == 0x42 && intf.protocol() == 0x01 {
                    let serial = dev
                        .serial_number()
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| format!("adb-{:04x}-{:04x}", dev.vendor_id(), dev.product_id()));
                    let product = dev
                        .product_string()
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| format!("Android ADB ({serial})"));
                    found.push(AdbDeviceSummary {
                        serial,
                        display_name: product,
                        interface_number: intf.interface_number(),
                        vendor_id: dev.vendor_id(),
                        product_id: dev.product_id(),
                    });
                    break;
                }
            }
        }
        found
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct AdbPacket {
        pub command: u32,
        pub arg0: u32,
        pub arg1: u32,
        pub payload: Vec<u8>,
    }

    impl AdbPacket {
        pub fn header_bytes(&self) -> [u8; 24] {
            let check: u32 = self
                .payload
                .iter()
                .fold(0u32, |acc, &b| acc.wrapping_add(u32::from(b)));
            let magic = self.command ^ 0xFFFF_FFFF;
            let mut hdr = [0u8; 24];
            hdr[0..4].copy_from_slice(&self.command.to_le_bytes());
            hdr[4..8].copy_from_slice(&self.arg0.to_le_bytes());
            hdr[8..12].copy_from_slice(&self.arg1.to_le_bytes());
            hdr[12..16].copy_from_slice(&(self.payload.len() as u32).to_le_bytes());
            hdr[16..20].copy_from_slice(&check.to_le_bytes());
            hdr[20..24].copy_from_slice(&magic.to_le_bytes());
            hdr
        }

        pub fn parse_header(hdr: &[u8; 24]) -> CoreResult<(u32, u32, u32, usize, u32)> {
            let command = u32::from_le_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]);
            let arg0 = u32::from_le_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]);
            let arg1 = u32::from_le_bytes([hdr[8], hdr[9], hdr[10], hdr[11]]);
            let len = u32::from_le_bytes([hdr[12], hdr[13], hdr[14], hdr[15]]) as usize;
            let check = u32::from_le_bytes([hdr[16], hdr[17], hdr[18], hdr[19]]);
            let magic = u32::from_le_bytes([hdr[20], hdr[21], hdr[22], hdr[23]]);
            if command ^ 0xFFFF_FFFF != magic {
                return Err(CoreError::Device(format!(
                    "Invalid ADB packet magic (cmd=0x{command:08x}, magic=0x{magic:08x})"
                )));
            }
            if len > (4 * 1024 * 1024) {
                return Err(CoreError::Device(format!(
                    "ADB packet payload exceeds safety bound: {len} bytes"
                )));
            }
            Ok((command, arg0, arg1, len, check))
        }
    }

    /// Encodes a 2048-bit RSA public key in Android's `RSAPublicKey` struct wire format
    /// (`len=64 || n0inv || n[64] || rr[64] || exponent`) followed by ` directsync@windows\0`.
    pub fn adb_public_key_wire_format(pub_key: &RsaPublicKey) -> CoreResult<Vec<u8>> {
        const WORDS: usize = 64; // 2048 bits / 32 bits
        let mut n_le = pub_key.n().to_bytes_le();
        n_le.resize(WORDS * 4, 0);

        let n0 = u32::from_le_bytes([n_le[0], n_le[1], n_le[2], n_le[3]]);
        if n0 % 2 == 0 {
            return Err(CoreError::Device("Invalid even RSA modulus".into()));
        }
        // inv = n0^{-1} mod 2^32 via Newton's method, n0inv = -inv mod 2^32
        let mut inv: u32 = 1;
        for _ in 0..5 {
            inv = inv.wrapping_mul(2u32.wrapping_sub(n0.wrapping_mul(inv)));
        }
        let n0inv = inv.wrapping_neg();

        let r = BigUint::from(1u8) << 2048usize;
        let rr_big = (&r * &r) % pub_key.n();
        let mut rr_le = rr_big.to_bytes_le();
        rr_le.resize(WORDS * 4, 0);

        let e_u32 = pub_key
            .e()
            .to_bytes_le()
            .iter()
            .enumerate()
            .take(4)
            .fold(0u32, |acc, (i, &b)| acc | (u32::from(b) << (i * 8)));

        let mut raw = Vec::with_capacity(524);
        raw.extend_from_slice(&(WORDS as u32).to_le_bytes());
        raw.extend_from_slice(&n0inv.to_le_bytes());
        raw.extend_from_slice(&n_le[..WORDS * 4]);
        raw.extend_from_slice(&rr_le[..WORDS * 4]);
        raw.extend_from_slice(&e_u32.to_le_bytes());

        let mut out = BASE64.encode(raw).into_bytes();
        out.extend_from_slice(b" directsync@windows\0");
        Ok(out)
    }

    fn adb_key_path() -> PathBuf {
        let base = std::env::var_os("LOCALAPPDATA")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        base.join("DirectSync").join("adbkey")
    }

    fn load_or_generate_adb_key() -> CoreResult<RsaPrivateKey> {
        let path = adb_key_path();
        if let Ok(pem) = std::fs::read_to_string(&path) {
            if let Ok(key) = RsaPrivateKey::from_pkcs8_pem(&pem) {
                return Ok(key);
            }
        }
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let mut rng = rand::thread_rng();
        let key = RsaPrivateKey::new(&mut rng, 2048)
            .map_err(|e| CoreError::Device(format!("Failed to generate ADB RSA keypair: {e}")))?;
        if let Ok(pem) = key.to_pkcs8_pem(LineEnding::LF) {
            let _ = std::fs::write(&path, pem.as_bytes());
        }
        Ok(key)
    }

    pub fn sign_adb_token(key: &RsaPrivateKey, token: &[u8]) -> CoreResult<Vec<u8>> {
        if token.len() != 20 {
            return Err(CoreError::Device(format!(
                "Unexpected ADB AUTH token length: {}",
                token.len()
            )));
        }
        let mut digest_info = Vec::with_capacity(SHA1_DIGEST_INFO_PREFIX.len() + 20);
        digest_info.extend_from_slice(&SHA1_DIGEST_INFO_PREFIX);
        digest_info.extend_from_slice(token);
        let mut rng = rand::thread_rng();
        key.sign_with_rng(&mut rng, Pkcs1v15Sign::new_unprefixed(), &digest_info)
            .map_err(|e| CoreError::Device(format!("Failed to sign ADB auth challenge: {e}")))
    }

    struct AdbUsbConnection {
        ep_out: Endpoint<Bulk, Out>,
        ep_in: Endpoint<Bulk, In>,
        max_packet_out: usize,
        read_buf: Vec<u8>,
        next_local_id: u32,
        banner: String,
    }

    impl AdbUsbConnection {
        async fn connect_first() -> CoreResult<(RemoteDeviceInfo, Self)> {
            let devices = nusb::list_devices()
                .await
                .map_err(|e| CoreError::Device(format!("USB enumeration failed: {e}")))?;

            let mut matched = None;
            for dev in devices {
                if dev.vendor_id() == 0x05AC {
                    continue;
                }
                let intf_num = dev
                    .interfaces()
                    .find(|intf| {
                        intf.class() == 0xFF && intf.subclass() == 0x42 && intf.protocol() == 0x01
                    })
                    .map(|intf| intf.interface_number());
                if let Some(num) = intf_num {
                    matched = Some((dev, num));
                    break;
                }
            }

            let (dev_info, intf_num) = matched.ok_or_else(|| {
                CoreError::Device(
                    "No Android USB ADB interface detected. Enable USB Debugging on the phone or use File Transfer (MTP)."
                        .to_string(),
                )
            })?;

            let serial = dev_info
                .serial_number()
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("adb-{:04x}-{:04x}", dev_info.vendor_id(), dev_info.product_id()));
            let product_name = dev_info
                .product_string()
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("Android ADB ({serial})"));

            let device = dev_info.open().await.map_err(|e| {
                CoreError::Device(format!(
                    "Could not open Android ADB USB device (ensure WinUSB is bound or close competing adb.exe): {e}"
                ))
            })?;
            let config = device.active_configuration().map_err(|e| {
                CoreError::Device(format!("Failed to read active USB config: {e}"))
            })?;
            let intf_desc = config
                .interfaces()
                .find(|i| i.interface_number() == intf_num)
                .and_then(|i| i.alt_settings().next())
                .ok_or_else(|| CoreError::Device("Missing ADB interface descriptor".into()))?;

            let mut out_addr = None;
            let mut in_addr = None;
            let mut max_pkt_out = 512usize;
            for ep in intf_desc.endpoints() {
                if ep.transfer_type() == TransferType::Bulk {
                    match ep.direction() {
                        Direction::Out => {
                            out_addr = Some(ep.address());
                            max_pkt_out = ep.max_packet_size().max(64);
                        }
                        Direction::In => {
                            in_addr = Some(ep.address());
                        }
                    }
                }
            }

            let out_addr = out_addr.ok_or_else(|| CoreError::Device("Missing ADB bulk OUT endpoint".into()))?;
            let in_addr = in_addr.ok_or_else(|| CoreError::Device("Missing ADB bulk IN endpoint".into()))?;

            let interface = device.claim_interface(intf_num).await.map_err(|e| {
                CoreError::Device(format!(
                    "Failed to claim ADB USB interface #{intf_num} (close Android Studio / adb.exe if active): {e}"
                ))
            })?;

            let ep_out = interface
                .endpoint::<Bulk, Out>(out_addr)
                .map_err(|e| CoreError::Device(format!("ADB bulk OUT endpoint error: {e}")))?;
            let ep_in = interface
                .endpoint::<Bulk, In>(in_addr)
                .map_err(|e| CoreError::Device(format!("ADB bulk IN endpoint error: {e}")))?;

            let mut conn = Self {
                ep_out,
                ep_in,
                max_packet_out: max_pkt_out,
                read_buf: Vec::new(),
                next_local_id: 1,
                banner: product_name.clone(),
            };

            conn.handshake().await?;

            let info = RemoteDeviceInfo {
                udid: serial,
                display_name: conn.banner.clone(),
                transport_mode: TransportMode::AndroidAdb,
                platform: DevicePlatform::Android,
                product_type: Some("Android ADB (WinUSB)".to_string()),
                product_version: None,
            };
            Ok((info, conn))
        }

        async fn send_packet(&mut self, pkt: &AdbPacket) -> CoreResult<()> {
            let hdr = pkt.header_bytes().to_vec();
            self.ep_out.submit(Buffer::from(hdr));
            self.ep_out
                .next_complete()
                .await
                .into_result()
                .map_err(|e| CoreError::Device(format!("ADB USB header write failed: {e}")))?;

            if !pkt.payload.is_empty() {
                let is_exact_pkt = pkt.payload.len() % self.max_packet_out == 0;
                self.ep_out.submit(Buffer::from(pkt.payload.clone()));
                self.ep_out
                    .next_complete()
                    .await
                    .into_result()
                    .map_err(|e| CoreError::Device(format!("ADB USB payload write failed: {e}")))?;
                if is_exact_pkt {
                    self.ep_out.submit(Buffer::new(0));
                    let _ = self.ep_out.next_complete().await.into_result();
                }
            }
            Ok(())
        }

        async fn read_exact_usb(&mut self, needed: usize, timeout: Duration) -> CoreResult<Vec<u8>> {
            while self.read_buf.len() < needed {
                let mut req_buf = self.ep_in.allocate(16 * 1024);
                req_buf.set_requested_len(16 * 1024);
                self.ep_in.submit(req_buf);
                let comp = tokio::time::timeout(timeout, self.ep_in.next_complete())
                    .await
                    .map_err(|_| {
                        CoreError::Device(
                            "Timed out waiting for Android ADB USB response (unlock phone & allow USB debugging)"
                                .to_string(),
                        )
                    })?;
                let bytes = comp
                    .into_result()
                    .map_err(|e| CoreError::Device(format!("ADB USB read error: {e}")))?;
                if bytes.is_empty() {
                    continue;
                }
                self.read_buf.extend_from_slice(&bytes);
            }
            Ok(self.read_buf.drain(..needed).collect())
        }

        async fn recv_packet(&mut self, timeout: Duration) -> CoreResult<AdbPacket> {
            let hdr_vec = self.read_exact_usb(24, timeout).await?;
            let hdr: [u8; 24] = hdr_vec.try_into().expect("24 bytes");
            let (command, arg0, arg1, len, _check) = AdbPacket::parse_header(&hdr)?;
            let payload = if len > 0 {
                self.read_exact_usb(len, timeout).await?
            } else {
                Vec::new()
            };
            Ok(AdbPacket {
                command,
                arg0,
                arg1,
                payload,
            })
        }

        async fn handshake(&mut self) -> CoreResult<()> {
            let key = load_or_generate_adb_key()?;
            self.send_packet(&AdbPacket {
                command: CMD_CNXN,
                arg0: ADB_VERSION,
                arg1: ADB_MAX_DATA,
                payload: b"host::features=stat_v2,shell_v2\0".to_vec(),
            })
            .await?;

            let mut tried_signature = false;
            loop {
                let pkt = self.recv_packet(Duration::from_secs(20)).await?;
                match pkt.command {
                    CMD_CNXN => {
                        let banner = String::from_utf8_lossy(&pkt.payload)
                            .trim_matches('\0')
                            .to_string();
                        if let Some(model) = banner.split(';').find_map(|part| part.strip_prefix("ro.product.model=")) {
                            if !model.is_empty() {
                                self.banner = model.to_string();
                            }
                        }
                        return Ok(());
                    }
                    CMD_AUTH if pkt.arg0 == ADB_AUTH_TOKEN => {
                        if !tried_signature {
                            tried_signature = true;
                            let sig = sign_adb_token(&key, &pkt.payload)?;
                            self.send_packet(&AdbPacket {
                                command: CMD_AUTH,
                                arg0: ADB_AUTH_SIGNATURE,
                                arg1: 0,
                                payload: sig,
                            })
                            .await?;
                        } else {
                            let pub_wire = adb_public_key_wire_format(&key.to_public_key())?;
                            self.send_packet(&AdbPacket {
                                command: CMD_AUTH,
                                arg0: ADB_AUTH_RSAPUBLICKEY,
                                arg1: 0,
                                payload: pub_wire,
                            })
                            .await?;
                        }
                    }
                    other => {
                        return Err(CoreError::DeviceLockedOrUntrusted(format!(
                            "Unexpected ADB handshake packet 0x{other:08x}. Tap 'Allow USB debugging' on your Android phone."
                        )));
                    }
                }
            }
        }

        async fn open_sync_stream(&mut self) -> CoreResult<(u32, u32)> {
            let local_id = self.next_local_id;
            self.next_local_id = self.next_local_id.wrapping_add(1).max(1);
            self.send_packet(&AdbPacket {
                command: CMD_OPEN,
                arg0: local_id,
                arg1: 0,
                payload: b"sync:\0".to_vec(),
            })
            .await?;

            loop {
                let pkt = self.recv_packet(Duration::from_secs(10)).await?;
                match pkt.command {
                    CMD_OKAY if pkt.arg1 == local_id => return Ok((local_id, pkt.arg0)),
                    CMD_CLSE if pkt.arg1 == local_id => {
                        return Err(CoreError::Device(
                            "Android device closed ADB sync: service".to_string(),
                        ));
                    }
                    _ => {}
                }
            }
        }

        async fn close_stream(&mut self, local_id: u32, remote_id: u32) {
            let _ = self
                .send_packet(&AdbPacket {
                    command: CMD_CLSE,
                    arg0: local_id,
                    arg1: remote_id,
                    payload: Vec::new(),
                })
                .await;
        }

        async fn sync_send_req(
            &mut self,
            local_id: u32,
            remote_id: u32,
            tag: &[u8; 4],
            path: &str,
        ) -> CoreResult<()> {
            let mut payload = Vec::with_capacity(8 + path.len());
            payload.extend_from_slice(tag);
            payload.extend_from_slice(&(path.len() as u32).to_le_bytes());
            payload.extend_from_slice(path.as_bytes());
            self.send_packet(&AdbPacket {
                command: CMD_WRTE,
                arg0: local_id,
                arg1: remote_id,
                payload,
            })
            .await?;

            // Wait for peer OKAY acknowledging WRTE
            loop {
                let pkt = self.recv_packet(Duration::from_secs(10)).await?;
                if pkt.command == CMD_OKAY && pkt.arg1 == local_id {
                    return Ok(());
                }
                if pkt.command == CMD_CLSE && pkt.arg1 == local_id {
                    return Err(CoreError::Device("ADB stream closed during sync request".into()));
                }
            }
        }

        async fn sync_read_stream_loop<F>(
            &mut self,
            local_id: u32,
            remote_id: u32,
            mut on_bytes: F,
        ) -> CoreResult<()>
        where
            F: FnMut(&mut Vec<u8>) -> CoreResult<bool>,
        {
            let mut sync_buf = Vec::new();
            loop {
                let pkt = self.recv_packet(Duration::from_secs(15)).await?;
                if pkt.arg1 != local_id {
                    continue;
                }
                match pkt.command {
                    CMD_WRTE => {
                        self.send_packet(&AdbPacket {
                            command: CMD_OKAY,
                            arg0: local_id,
                            arg1: remote_id,
                            payload: Vec::new(),
                        })
                        .await?;
                        sync_buf.extend_from_slice(&pkt.payload);
                        let done = on_bytes(&mut sync_buf)?;
                        if done {
                            return Ok(());
                        }
                    }
                    CMD_CLSE => return Ok(()),
                    _ => {}
                }
            }
        }

        async fn list_dir(&mut self, adb_dir: &str) -> CoreResult<Vec<(String, u32, u64, i64)>> {
            let (local_id, remote_id) = self.open_sync_stream().await?;
            let req_res = self.sync_send_req(local_id, remote_id, b"LIST", adb_dir).await;
            if let Err(err) = req_res {
                self.close_stream(local_id, remote_id).await;
                return Err(err);
            }

            let mut entries = Vec::new();
            let mut failed: Option<String> = None;
            let read_res = self
                .sync_read_stream_loop(local_id, remote_id, |buf| {
                    while buf.len() >= 4 {
                        let tag = &buf[0..4];
                        if tag == b"DONE" {
                            buf.drain(..buf.len().min(20));
                            return Ok(true);
                        }
                        if tag == b"FAIL" {
                            if buf.len() < 8 {
                                return Ok(false);
                            }
                            let msg_len = u32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]) as usize;
                            if buf.len() < 8 + msg_len {
                                return Ok(false);
                            }
                            failed = Some(String::from_utf8_lossy(&buf[8..8 + msg_len]).to_string());
                            buf.drain(..8 + msg_len);
                            return Ok(true);
                        }
                        if tag == b"DENT" {
                            if buf.len() < 20 {
                                return Ok(false);
                            }
                            let mode = u32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]);
                            let size = u32::from_le_bytes([buf[8], buf[9], buf[10], buf[11]]) as u64;
                            let mtime = i32::from_le_bytes([buf[12], buf[13], buf[14], buf[15]]) as i64;
                            let name_len = u32::from_le_bytes([buf[16], buf[17], buf[18], buf[19]]) as usize;
                            if buf.len() < 20 + name_len {
                                return Ok(false);
                            }
                            let name = String::from_utf8_lossy(&buf[20..20 + name_len]).to_string();
                            entries.push((name, mode, size, mtime));
                            buf.drain(..20 + name_len);
                        } else {
                            return Err(CoreError::Device(format!(
                                "Unexpected ADB sync LIST tag: {:?}",
                                tag
                            )));
                        }
                    }
                    Ok(false)
                })
                .await;

            self.close_stream(local_id, remote_id).await;
            read_res?;
            if let Some(msg) = failed {
                // Missing directory on phone (e.g. /sdcard/Movies empty/absent) is non-fatal during scan.
                if msg.to_ascii_lowercase().contains("no such file") {
                    return Ok(Vec::new());
                }
                return Err(CoreError::Device(format!("ADB LIST '{adb_dir}' failed: {msg}")));
            }
            Ok(entries)
        }

        async fn recv_file_stream(
            &mut self,
            adb_path: &str,
            start_offset: u64,
            on_chunk: &mut (dyn for<'a> FnMut(&'a [u8]) -> CoreResult<()> + Send),
        ) -> CoreResult<u64> {
            let (local_id, remote_id) = self.open_sync_stream().await?;
            let req_res = self.sync_send_req(local_id, remote_id, b"RECV", adb_path).await;
            if let Err(err) = req_res {
                self.close_stream(local_id, remote_id).await;
                return Err(err);
            }

            let mut total_seen: u64 = 0;
            let mut failed: Option<String> = None;
            let read_res = self
                .sync_read_stream_loop(local_id, remote_id, |buf| {
                    while buf.len() >= 8 {
                        let tag = [buf[0], buf[1], buf[2], buf[3]];
                        let len = u32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]) as usize;
                        if &tag == b"DONE" {
                            buf.drain(..8);
                            return Ok(true);
                        }
                        if &tag == b"FAIL" {
                            if buf.len() < 8 + len {
                                return Ok(false);
                            }
                            failed = Some(String::from_utf8_lossy(&buf[8..8 + len]).to_string());
                            buf.drain(..8 + len);
                            return Ok(true);
                        }
                        if &tag == b"DATA" {
                            if buf.len() < 8 + len {
                                return Ok(false);
                            }
                            let chunk = buf[8..8 + len].to_vec();
                            buf.drain(..8 + len);
                            let prev = total_seen;
                            total_seen = total_seen.saturating_add(chunk.len() as u64);
                            if total_seen > start_offset {
                                let slice_start = start_offset.saturating_sub(prev) as usize;
                                on_chunk(&chunk[slice_start..])?;
                            }
                        } else {
                            return Err(CoreError::Device(format!(
                                "Unexpected ADB sync RECV tag: {:?}",
                                tag
                            )));
                        }
                    }
                    Ok(false)
                })
                .await;

            self.close_stream(local_id, remote_id).await;
            read_res?;
            if let Some(msg) = failed {
                return Err(CoreError::Device(format!("ADB RECV '{adb_path}' failed: {msg}")));
            }
            Ok(total_seen)
        }
    }

    /// Pure-Rust ADB-over-USB `MediaSource` (`TransportMode::AndroidAdb`) for Android phones
    /// with USB Debugging enabled (requires zero external `adb.exe` binaries).
    pub struct AdbSource {
        info: RemoteDeviceInfo,
        roots: Vec<String>,
        conn: Mutex<AdbUsbConnection>,
    }

    impl AdbSource {
        pub async fn connect_first() -> CoreResult<Self> {
            Self::connect_first_with_roots(
                DEFAULT_ANDROID_ROOTS.iter().map(|s| (*s).to_string()).collect(),
            )
            .await
        }

        pub async fn connect_first_with_roots(roots: Vec<String>) -> CoreResult<Self> {
            let (info, conn) = AdbUsbConnection::connect_first().await?;
            Ok(Self {
                info,
                roots,
                conn: Mutex::new(conn),
            })
        }
    }

    #[async_trait]
    impl MediaSource for AdbSource {
        fn device_info(&self) -> &RemoteDeviceInfo {
            &self.info
        }

        async fn preflight(&self) -> CoreResult<()> {
            let mut conn = self.conn.lock().await;
            let (local_id, remote_id) = conn.open_sync_stream().await?;
            conn.close_stream(local_id, remote_id).await;
            Ok(())
        }

        async fn list_media(&self) -> CoreResult<Vec<RemoteMediaEntry>> {
            let noop = AtomicBool::new(false);
            self.list_media_with_progress(Some(&noop), &mut |_| {}).await
        }

        async fn list_media_with_progress(
            &self,
            cancel_flag: Option<&AtomicBool>,
            on_progress: &mut (dyn FnMut(ScanProgressEvent) + Send),
        ) -> CoreResult<Vec<RemoteMediaEntry>> {
            let mut conn = self.conn.lock().await;
            let target_roots: Vec<String> = if self.roots.is_empty() {
                DEFAULT_ANDROID_ROOTS.iter().map(|r| (*r).to_string()).collect()
            } else {
                self.roots.iter().map(|r| normalize_android_remote_path(r)).collect()
            };

            let mut stack: Vec<String> = target_roots;
            let mut entries = Vec::new();

            while let Some(norm_dir) = stack.pop() {
                if cancel_flag.is_some_and(|c| c.load(Ordering::Relaxed)) {
                    return Err(CoreError::Cancelled);
                }
                on_progress(ScanProgressEvent {
                    discovered_files: entries.len(),
                    current_dir: norm_dir.clone(),
                });
                let adb_dir = to_adb_sdcard_path(&norm_dir);
                let children = conn.list_dir(&adb_dir).await?;
                for (name, mode, size, mtime) in children {
                    if let Some((child_path, is_dir)) = should_include_adb_child(&norm_dir, &name, mode) {
                        if is_dir {
                            stack.push(child_path);
                        } else {
                            let captured_at = (mtime > 0)
                                .then(|| DateTime::from_timestamp(mtime, 0).map(|d| d.fixed_offset()))
                                .flatten();
                            entries.push(RemoteMediaEntry {
                                asset_type: AssetType::infer_from_path(&child_path),
                                remote_path: child_path,
                                file_size: size,
                                remote_mtime: (mtime > 0).then_some(mtime),
                                captured_at,
                                content_identifier: None,
                            });
                        }
                    }
                }
            }

            Ok(entries)
        }

        async fn read_chunk(
            &self,
            remote_path: &str,
            offset: u64,
            len: usize,
        ) -> CoreResult<Vec<u8>> {
            let mut out = Vec::new();
            let mut conn = self.conn.lock().await;
            let adb_path = to_adb_sdcard_path(remote_path);
            let _ = conn
                .recv_file_stream(&adb_path, offset, &mut |slice| {
                    if out.len() < len {
                        let take = (len - out.len()).min(slice.len());
                        out.extend_from_slice(&slice[..take]);
                    }
                    Ok(())
                })
                .await?;
            Ok(out)
        }

        async fn stream_from_offset(
            &self,
            remote_path: &str,
            start_offset: u64,
            expected_size: u64,
            _chunk_size: usize,
            on_chunk: &mut (dyn for<'a> FnMut(&'a [u8]) -> CoreResult<()> + Send),
        ) -> CoreResult<u64> {
            let mut conn = self.conn.lock().await;
            let adb_path = to_adb_sdcard_path(remote_path);
            let total = conn.recv_file_stream(&adb_path, start_offset, on_chunk).await?;
            if total != expected_size {
                return Err(CoreError::TransferSizeMismatch {
                    remote_path: remote_path.to_string(),
                    expected_bytes: expected_size,
                    actual_bytes: total,
                });
            }
            Ok(total)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_adb_sdcard_paths_to_canonical_roots() {
        assert_eq!(normalize_android_remote_path("/sdcard/DCIM/Camera/PXL.jpg"), "/DCIM/Camera/PXL.jpg");
        assert_eq!(normalize_android_remote_path("/storage/emulated/0/Pictures/a.png"), "/Pictures/a.png");
        assert_eq!(to_adb_sdcard_path("/DCIM/Camera/PXL.jpg"), "/sdcard/DCIM/Camera/PXL.jpg");
    }

    #[test]
    fn filters_adb_directory_and_media_entries() {
        assert_eq!(
            should_include_adb_child("/DCIM", "Camera", 0o040755),
            Some(("/DCIM/Camera".to_string(), true))
        );
        assert_eq!(should_include_adb_child("/DCIM", ".thumbnails", 0o040755), None);
        assert_eq!(
            should_include_adb_child("/DCIM/Camera", "PXL_2025.dng", 0o100644),
            Some(("/DCIM/Camera/PXL_2025.dng".to_string(), false))
        );
        assert_eq!(should_include_adb_child("/DCIM/Camera", "notes.txt", 0o100644), None);
    }

    #[cfg(feature = "usb")]
    #[test]
    fn encodes_adb_packet_and_rsa_wire_pubkey() {
        use rsa::RsaPrivateKey;
        let pkt = live::AdbPacket {
            command: 0x4E58_4E43,
            arg0: 0x0100_0001,
            arg1: 256 * 1024,
            payload: b"host::\0".to_vec(),
        };
        let hdr = pkt.header_bytes();
        let (cmd, a0, a1, len, _) = live::AdbPacket::parse_header(&hdr).unwrap();
        assert_eq!(cmd, 0x4E58_4E43);
        assert_eq!(a0, 0x0100_0001);
        assert_eq!(a1, 256 * 1024);
        assert_eq!(len, 7);

        let mut rng = rand::thread_rng();
        let key = RsaPrivateKey::new(&mut rng, 2048).unwrap();
        let wire = live::adb_public_key_wire_format(&key.to_public_key()).unwrap();
        let text = String::from_utf8(wire).unwrap();
        assert!(text.ends_with(" directsync@windows\0"));

        let token = [0x42u8; 20];
        let sig = live::sign_adb_token(&key, &token).unwrap();
        assert_eq!(sig.len(), 256);
    }
}
