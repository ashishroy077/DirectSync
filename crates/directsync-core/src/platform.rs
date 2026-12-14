//! OS-specific power management and native Windows shell thumbnail utilities.

use std::path::Path;

/// Guards long transfers against automatic OS idle sleep while active.
#[cfg(windows)]
pub struct SleepGuard;

#[cfg(windows)]
impl SleepGuard {
    pub fn acquire() -> Self {
        unsafe {
            SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED);
        }
        Self
    }
}

#[cfg(windows)]
impl Drop for SleepGuard {
    fn drop(&mut self) {
        unsafe {
            SetThreadExecutionState(ES_CONTINUOUS);
        }
    }
}

#[cfg(windows)]
const ES_CONTINUOUS: u32 = 0x8000_0000;
#[cfg(windows)]
const ES_SYSTEM_REQUIRED: u32 = 0x0000_0001;

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn SetThreadExecutionState(es_flags: u32) -> u32;
}

#[cfg(not(windows))]
pub struct SleepGuard;

#[cfg(not(windows))]
impl SleepGuard {
    pub fn acquire() -> Self {
        Self
    }
}

/// Extracts an Explorer-native thumbnail (`image/bmp` data URL) for `.HEIC`, `.JPG`,
/// `.PNG`, `.DNG`, `.MOV`, `.MP4`, etc. using `IShellItemImageFactory` on Windows.
pub fn extract_thumbnail_data_url(path: &Path, size_px: i32) -> Option<String> {
    #[cfg(windows)]
    {
        windows_shell::extract_bmp_data_url(path, size_px)
    }
    #[cfg(not(windows))]
    {
        let _ = (path, size_px);
        None
    }
}

#[cfg(windows)]
mod windows_shell {
    use base64::engine::general_purpose::STANDARD as BASE64;
    use base64::Engine;
    use std::path::Path;
    use windows::core::HSTRING;
    use windows::Win32::Foundation::SIZE;
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HGDIOBJ,
    };
    use windows::Win32::System::Com::{
        CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::{
        IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK,
        SIIGBF_RESIZETOFIT,
    };

    struct ComGuard;
    impl ComGuard {
        fn enter() -> Option<Self> {
            let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            if hr.is_err() && hr.0 != -2147417850_i32 {
                return None;
            }
            Some(Self)
        }
    }
    impl Drop for ComGuard {
        fn drop(&mut self) {
            unsafe { CoUninitialize() };
        }
    }

    struct BitmapGuard(HBITMAP);
    impl Drop for BitmapGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = DeleteObject(HGDIOBJ(self.0 .0));
            }
        }
    }

    pub fn extract_bmp_data_url(path: &Path, size_px: i32) -> Option<String> {
        if !path.is_file() {
            return None;
        }
        let _com = ComGuard::enter()?;
        let dim = size_px.clamp(64, 512);
        let wide = HSTRING::from(path.as_os_str());
        let factory: IShellItemImageFactory =
            unsafe { SHCreateItemFromParsingName(&wide, None) }.ok()?;
        let hbmp = unsafe {
            factory.GetImage(
                SIZE { cx: dim, cy: dim },
                SIIGBF_RESIZETOFIT | SIIGBF_BIGGERSIZEOK,
            )
        }
        .ok()?;
        let _bmp_guard = BitmapGuard(hbmp);

        let mut bm = BITMAP::default();
        let got = unsafe {
            GetObjectW(
                HGDIOBJ(hbmp.0),
                std::mem::size_of::<BITMAP>() as i32,
                Some(&mut bm as *mut BITMAP as *mut core::ffi::c_void),
            )
        };
        if got == 0 || bm.bmWidth <= 0 || bm.bmHeight <= 0 {
            return None;
        }

        let w = bm.bmWidth;
        let h = bm.bmHeight;
        let pixel_bytes = (w as usize) * (h as usize) * 4;
        let mut pixels = vec![0u8; pixel_bytes];

        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: h, // bottom-up DIB matches standard BMP layout
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            biSizeImage: pixel_bytes as u32,
            ..Default::default()
        };

        let hdc = unsafe { CreateCompatibleDC(None) };
        if hdc.is_invalid() {
            return None;
        }
        let lines = unsafe {
            GetDIBits(
                hdc,
                hbmp,
                0,
                h as u32,
                Some(pixels.as_mut_ptr() as *mut core::ffi::c_void),
                &mut bmi,
                DIB_RGB_COLORS,
            )
        };
        unsafe {
            let _ = DeleteDC(hdc);
        }
        if lines == 0 {
            return None;
        }

        // Build 14-byte BITMAPFILEHEADER + 40-byte BITMAPINFOHEADER + BGRA pixels
        let total_size = 54 + pixel_bytes;
        let mut bmp = Vec::with_capacity(total_size);
        bmp.extend_from_slice(b"BM");
        bmp.extend_from_slice(&(total_size as u32).to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&54u32.to_le_bytes());
        bmp.extend_from_slice(&40u32.to_le_bytes());
        bmp.extend_from_slice(&w.to_le_bytes());
        bmp.extend_from_slice(&h.to_le_bytes());
        bmp.extend_from_slice(&1u16.to_le_bytes());
        bmp.extend_from_slice(&32u16.to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&(pixel_bytes as u32).to_le_bytes());
        bmp.extend_from_slice(&2835i32.to_le_bytes());
        bmp.extend_from_slice(&2835i32.to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&pixels);

        Some(format!("data:image/bmp;base64,{}", BASE64.encode(&bmp)))
    }
}
