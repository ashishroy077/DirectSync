use crate::error::CoreResult;
use chrono::{DateTime, FixedOffset, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

/// Detected Android Motion Photo trailer inside a `.jpg`/`.jpeg` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MotionPhotoTrailer {
    /// Byte offset inside the `.jpg` file where the embedded ISO BMFF (`ftyp`) MP4 begins.
    pub mp4_offset: u64,
    /// Byte length of the embedded MP4 clip (`file_len - mp4_offset`).
    pub mp4_len: u64,
    /// Origin format tag (`XMP:MotionPhoto`, `XMP:MicroVideoOffset`, or `Samsung:MotionPhoto_Data`).
    pub format_tag: &'static str,
}

/// Parses capture date/time encoded in common Android OEM filenames when EXIF is absent.
///
/// Supported patterns:
/// - Google Pixel (`PXL_YYYYMMDD_HHMMSS...`, interpreted as UTC per Pixel camera convention)
/// - Samsung / AOSP / OnePlus (`YYYYMMDD_HHMMSS...`, `IMG_YYYYMMDD_HHMMSS...`, `VID_...`, `MVIMG_...`)
/// - Android screenshots / screen recordings (`Screenshot_YYYYMMDD-HHMMSS...`, `Screenshot_YYYY-MM-DD-HH-MM-SS...`)
/// - WhatsApp / social saves (`IMG-YYYYMMDD-WAxxxx`, `VID-YYYYMMDD-WAxxxx` -> local noon fallback)
pub fn parse_android_filename_timestamp(remote_path: &str) -> Option<(DateTime<FixedOffset>, &'static str)> {
    let file_name = remote_path.rsplit('/').next().unwrap_or(remote_path);
    let stem = file_name.rsplit_once('.').map(|(s, _)| s).unwrap_or(file_name);
    let upper = stem.to_ascii_uppercase();

    // 1. Google Pixel `PXL_YYYYMMDD_HHMMSS...` (UTC)
    if let Some(rest) = upper.strip_prefix("PXL_") {
        if let Some(naive) = parse_compact_ymdhms(rest) {
            let utc = FixedOffset::east_opt(0)?;
            if let Some(dt) = utc.from_local_datetime(&naive).single() {
                return Some((dt, "Filename:PixelUtc"));
            }
        }
    }

    let local_offset = *Local::now().offset();

    // 2. WhatsApp `IMG-YYYYMMDD-WA...` / `VID-YYYYMMDD-WA...` (date-only -> local noon)
    for prefix in ["IMG-", "VID-"] {
        if let Some(rest) = upper.strip_prefix(prefix) {
            if rest.len() >= 11 && rest.as_bytes().get(8) == Some(&b'-') && &rest[9..11] == "WA" {
                if let Some(date) = parse_ymd_digits(&rest[..8]) {
                    let naive = NaiveDateTime::new(date, NaiveTime::from_hms_opt(12, 0, 0)?);
                    if let Some(dt) = local_offset.from_local_datetime(&naive).single() {
                        return Some((dt, "Filename:AndroidWhatsAppDate"));
                    }
                }
            }
        }
    }

    // 3. Common camera/screenshot prefixes with compact `YYYYMMDD[_-]HHMMSS`
    for prefix in [
        "MVIMG_",
        "IMG_",
        "VID_",
        "RAW_",
        "SCREENSHOT_",
        "SCREEN_RECORDING_",
        "BURST",
        "",
    ] {
        let candidate = if prefix.is_empty() {
            upper.as_str()
        } else if let Some(rest) = upper.strip_prefix(prefix) {
            rest
        } else {
            continue;
        };
        if let Some(naive) = parse_compact_ymdhms(candidate) {
            if let Some(dt) = local_offset.from_local_datetime(&naive).single() {
                return Some((dt, "Filename:AndroidTimestamp"));
            }
        }
        // Hyphenated format: `Screenshot_YYYY-MM-DD-HH-MM-SS...` or `YYYY-MM-DD_HH-MM-SS`
        if let Some(naive) = parse_hyphenated_ymdhms(candidate) {
            if let Some(dt) = local_offset.from_local_datetime(&naive).single() {
                return Some((dt, "Filename:AndroidTimestamp"));
            }
        }
    }

    None
}

fn parse_ymd_digits(s: &str) -> Option<NaiveDate> {
    if s.len() < 8 || !s.as_bytes()[..8].iter().all(u8::is_ascii_digit) {
        return None;
    }
    let year: i32 = s[0..4].parse().ok()?;
    let month: u32 = s[4..6].parse().ok()?;
    let day: u32 = s[6..8].parse().ok()?;
    if !(2000..=2100).contains(&year) {
        return None;
    }
    NaiveDate::from_ymd_opt(year, month, day)
}

fn parse_compact_ymdhms(s: &str) -> Option<NaiveDateTime> {
    if s.len() < 14 {
        return None;
    }
    let date = parse_ymd_digits(&s[..8])?;
    let bytes = s.as_bytes();
    let time_slice = match bytes[8] {
        b'_' | b'-' | b'T' => s.get(9..15)?,
        b'0'..=b'9' => s.get(8..14)?,
        _ => return None,
    };
    if !time_slice.as_bytes().iter().all(u8::is_ascii_digit) {
        return None;
    }
    let hour: u32 = time_slice[0..2].parse().ok()?;
    let min: u32 = time_slice[2..4].parse().ok()?;
    let sec: u32 = time_slice[4..6].parse().ok()?;
    let time = NaiveTime::from_hms_opt(hour, min, sec)?;
    Some(NaiveDateTime::new(date, time))
}

fn parse_hyphenated_ymdhms(s: &str) -> Option<NaiveDateTime> {
    // Expects `YYYY-MM-DD[-_ ]HH[-:]MM[-:]SS` (19 chars)
    if s.len() < 19 {
        return None;
    }
    let b = s.as_bytes();
    if b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let year: i32 = s.get(0..4)?.parse().ok()?;
    let month: u32 = s.get(5..7)?.parse().ok()?;
    let day: u32 = s.get(8..10)?.parse().ok()?;
    if !(2000..=2100).contains(&year) {
        return None;
    }
    let date = NaiveDate::from_ymd_opt(year, month, day)?;
    if !matches!(b[10], b'-' | b'_' | b' ' | b'T') {
        return None;
    }
    let hour: u32 = s.get(11..13)?.parse().ok()?;
    let min: u32 = s.get(14..16)?.parse().ok()?;
    let sec: u32 = s.get(17..19)?.parse().ok()?;
    let time = NaiveTime::from_hms_opt(hour, min, sec)?;
    Some(NaiveDateTime::new(date, time))
}

/// Inspects a staged JPEG file for Google Pixel / Samsung Motion Photo metadata and verifies
/// an appended ISO BMFF (`ftyp`) video box at the resolved offset.
pub fn detect_motion_photo(path: &Path) -> Option<MotionPhotoTrailer> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    if ext != "jpg" && ext != "jpeg" {
        return None;
    }

    let mut file = File::open(path).ok()?;
    let file_len = file.metadata().ok()?.len();
    if file_len < 64 {
        return None;
    }

    // XMP lives near the beginning of JPEG APP1 headers (usually < 128 KiB).
    let header_len = (file_len as usize).min(256 * 1024);
    let mut header = vec![0u8; header_len];
    file.read_exact(&mut header).ok()?;
    let header_text = String::from_utf8_lossy(&header);

    // 1. Modern Google Camera / Samsung OneUI XMP Container:Directory
    if let Some((offset, tag)) = parse_xmp_motion_photo_offset(&header_text, file_len) {
        if verify_mp4_ftyp_at(&mut file, file_len, offset) {
            return Some(MotionPhotoTrailer {
                mp4_offset: offset,
                mp4_len: file_len - offset,
                format_tag: tag,
            });
        }
    }

    // 2. Samsung SEF `MotionPhoto_Data` marker before appended MP4.
    // To stay fast on huge JPEGs, scan up to the last 24 MiB (or entire file if smaller).
    let tail_window = file_len.min(24 * 1024 * 1024);
    let tail_start = file_len - tail_window;
    file.seek(SeekFrom::Start(tail_start)).ok()?;
    let mut tail = vec![0u8; tail_window as usize];
    file.read_exact(&mut tail).ok()?;

    let marker = b"MotionPhoto_Data";
    if let Some(pos) = find_bytes(&tail, marker) {
        let candidate = tail_start + (pos + marker.len()) as u64;
        if verify_mp4_ftyp_at(&mut file, file_len, candidate) {
            return Some(MotionPhotoTrailer {
                mp4_offset: candidate,
                mp4_len: file_len - candidate,
                format_tag: "Samsung:MotionPhoto_Data",
            });
        }
    }

    None
}

fn verify_mp4_ftyp_at(file: &mut File, file_len: u64, offset: u64) -> bool {
    if offset.saturating_add(12) > file_len {
        return false;
    }
    if file.seek(SeekFrom::Start(offset)).is_err() {
        return false;
    }
    let mut box_hdr = [0u8; 8];
    if file.read_exact(&mut box_hdr).is_err() {
        return false;
    }
    let box_size = u32::from_be_bytes([box_hdr[0], box_hdr[1], box_hdr[2], box_hdr[3]]);
    &box_hdr[4..8] == b"ftyp" && (16..=65_536).contains(&box_size)
}

fn parse_xmp_motion_photo_offset(xmp: &str, file_len: u64) -> Option<(u64, &'static str)> {
    // Check legacy Pixel `GCamera:MicroVideo="1"` + `GCamera:MicroVideoOffset="<bytes_from_end>"`
    let has_micro = xmp.contains("MicroVideo=\"1\"") || xmp.contains("MicroVideo>1<");
    if has_micro {
        if let Some(len) = extract_xmp_u64(xmp, "MicroVideoOffset") {
            if len > 0 && len < file_len {
                return Some((file_len - len, "XMP:MicroVideoOffset"));
            }
        }
    }

    // Check UltraHDR / MotionPhoto 1.0 `GCamera:MotionPhoto="1"` + Container:Directory Item(s)
    let has_motion = xmp.contains("MotionPhoto=\"1\"") || xmp.contains("MotionPhoto>1<");
    if has_motion {
        if let Some(sum_from_video_to_eof) = sum_container_items_from_video(xmp) {
            if sum_from_video_to_eof > 0 && sum_from_video_to_eof < file_len {
                return Some((file_len - sum_from_video_to_eof, "XMP:MotionPhoto"));
            }
        }
    }

    None
}

fn sum_container_items_from_video(xmp: &str) -> Option<u64> {
    let dir_start = xmp.find("Container:Directory")?;
    let slice = &xmp[dir_start..];
    let dir_end = slice.find("</Container:Directory>").unwrap_or(slice.len());
    let dir_body = &slice[..dir_end];

    let mut found_video = false;
    let mut total_trailing: u64 = 0;

    for chunk in dir_body.split("<rdf:li").skip(1) {
        let item_end = chunk
            .find("</rdf:li>")
            .or_else(|| chunk.find("/>"))
            .unwrap_or(chunk.len());
        let item = &chunk[..item_end];
        let is_video = item.contains("video/mp4") || item.contains("video/quicktime");
        if is_video {
            found_video = true;
        }
        if found_video {
            if let Some(len) = extract_xmp_u64(item, "Item:Length")
                .or_else(|| extract_xmp_u64(item, "Length"))
            {
                total_trailing = total_trailing.saturating_add(len);
            }
        }
    }

    if found_video && total_trailing > 0 {
        Some(total_trailing)
    } else {
        None
    }
}

fn extract_xmp_u64(text: &str, key: &str) -> Option<u64> {
    let attr_needle = format!("{key}=\"");
    if let Some(pos) = text.find(&attr_needle) {
        let rest = &text[pos + attr_needle.len()..];
        let end = rest.find('"')?;
        return rest[..end].trim().parse::<u64>().ok();
    }
    let elem_open = format!("<{key}>");
    if let Some(pos) = text.find(&elem_open) {
        let rest = &text[pos + elem_open.len()..];
        let end = rest.find('<')?;
        return rest[..end].trim().parse::<u64>().ok();
    }
    None
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// Extracts an embedded Motion Photo `.mp4` clip alongside `jpg_path` using an atomic
/// temporary file + rename. Returns `Ok(Some(mp4_path))` when a valid Motion Photo clip
/// is detected and extracted, or `Ok(None)` for ordinary static JPEGs.
pub fn extract_motion_photo_mp4(jpg_path: &Path) -> CoreResult<Option<std::path::PathBuf>> {
    let Some(trailer) = detect_motion_photo(jpg_path) else {
        return Ok(None);
    };

    let parent = jpg_path.parent().unwrap_or_else(|| Path::new("."));
    let stem = jpg_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("motion");

    let mut target = parent.join(format!("{stem}.mp4"));
    if target.exists() {
        target = parent.join(format!("{stem}_motion.mp4"));
        let mut idx = 2usize;
        while target.exists() {
            target = parent.join(format!("{stem}_motion_{idx}.mp4"));
            idx += 1;
        }
    }

    let tmp_path = parent.join(format!(".{stem}.motion.tmp"));
    let mut src = File::open(jpg_path)?;
    src.seek(SeekFrom::Start(trailer.mp4_offset))?;

    let mut dst = File::create(&tmp_path)?;
    let mut remaining = trailer.mp4_len;
    let mut buf = vec![0u8; 64 * 1024];
    while remaining > 0 {
        let to_read = (remaining as usize).min(buf.len());
        let n = src.read(&mut buf[..to_read])?;
        if n == 0 {
            break;
        }
        dst.write_all(&buf[..n])?;
        remaining -= n as u64;
    }
    dst.flush()?;
    drop(dst);

    fs::rename(&tmp_path, &target)?;
    Ok(Some(target))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Datelike;
    use tempfile::TempDir;

    fn sample_mp4_ftyp() -> Vec<u8> {
        let mut v = Vec::new();
        v.extend_from_slice(&20u32.to_be_bytes());
        v.extend_from_slice(b"ftypmp42\0\0\0\0mp42isom");
        v.extend_from_slice(b"mdat-mock-video-stream");
        v
    }

    #[test]
    fn parses_pixel_samsung_and_whatsapp_filenames() {
        let (pxl, tag1) =
            parse_android_filename_timestamp("/DCIM/Camera/PXL_20250418_143012345.MP.jpg").unwrap();
        assert_eq!(tag1, "Filename:PixelUtc");
        assert_eq!(pxl.to_rfc3339(), "2025-04-18T14:30:12+00:00");

        let (sam, tag2) =
            parse_android_filename_timestamp("/DCIM/Camera/20250821_194500.jpg").unwrap();
        assert_eq!(tag2, "Filename:AndroidTimestamp");
        assert_eq!(sam.year(), 2025);
        assert_eq!(sam.month(), 8);
        assert_eq!(sam.day(), 21);

        let (shot, _) =
            parse_android_filename_timestamp("/Pictures/Screenshots/Screenshot_20251103-091522.png")
                .unwrap();
        assert_eq!(shot.year(), 2025);
        assert_eq!(shot.month(), 11);
        assert_eq!(shot.day(), 3);

        let (wa, tag_wa) =
            parse_android_filename_timestamp("/Pictures/WhatsApp Images/IMG-20241225-WA0004.jpg")
                .unwrap();
        assert_eq!(tag_wa, "Filename:AndroidWhatsAppDate");
        assert_eq!(wa.year(), 2024);
        assert_eq!(wa.month(), 12);
        assert_eq!(wa.day(), 25);

        assert!(parse_android_filename_timestamp("/DCIM/100APPLE/IMG_4210.HEIC").is_none());
    }

    #[test]
    fn detects_and_extracts_pixel_xmp_motion_photo() {
        let dir = TempDir::new().unwrap();
        let jpg_path = dir.path().join("PXL_20250501_120000.MP.jpg");
        let mp4 = sample_mp4_ftyp();

        let xmp = format!(
            concat!(
                "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">",
                "<rdf:RDF><rdf:Description GCamera:MotionPhoto=\"1\">",
                "<Container:Directory><rdf:Seq>",
                "<rdf:li><Container:Item Item:Semantic=\"Primary\" Item:Mime=\"image/jpeg\"/></rdf:li>",
                "<rdf:li><Container:Item Item:Semantic=\"MotionPhoto\" Item:Mime=\"video/mp4\" Item:Length=\"{}\"/>",
                "</rdf:li></rdf:Seq></Container:Directory></rdf:Description></rdf:RDF></x:xmpmeta>JPEGDATA"
            ),
            mp4.len()
        );
        let mut bytes = b"\xff\xd8\xff\xe1".to_vec();
        bytes.extend_from_slice(xmp.as_bytes());
        bytes.extend_from_slice(&mp4);
        fs::write(&jpg_path, &bytes).unwrap();

        let detected = detect_motion_photo(&jpg_path).unwrap();
        assert_eq!(detected.format_tag, "XMP:MotionPhoto");
        assert_eq!(detected.mp4_len, mp4.len() as u64);

        let extracted = extract_motion_photo_mp4(&jpg_path).unwrap().unwrap();
        assert_eq!(extracted.file_name().unwrap(), "PXL_20250501_120000.MP.mp4");
        assert_eq!(fs::read(&extracted).unwrap(), mp4);
    }

    #[test]
    fn detects_samsung_motion_photo_data_trailer() {
        let dir = TempDir::new().unwrap();
        let jpg_path = dir.path().join("20250501_120000.jpg");
        let mp4 = sample_mp4_ftyp();

        let mut bytes = b"\xff\xd8\xff\xe0MOCK-SAMSUNG-JPEG-DATA".to_vec();
        bytes.extend_from_slice(b"MotionPhoto_Data");
        bytes.extend_from_slice(&mp4);
        fs::write(&jpg_path, &bytes).unwrap();

        let detected = detect_motion_photo(&jpg_path).unwrap();
        assert_eq!(detected.format_tag, "Samsung:MotionPhoto_Data");
        assert_eq!(detected.mp4_len, mp4.len() as u64);

        let extracted = extract_motion_photo_mp4(&jpg_path).unwrap().unwrap();
        assert_eq!(fs::read(&extracted).unwrap(), mp4);
    }
}
