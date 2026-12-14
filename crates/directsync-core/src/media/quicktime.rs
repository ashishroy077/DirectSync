use crate::media::exif_meta::parse_timezone_offset;
use chrono::{DateTime, FixedOffset, NaiveDateTime, TimeZone};
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

/// Seconds between Mac HFS+ epoch (1904-01-01T00:00:00Z) and Unix epoch (1970-01-01T00:00:00Z).
const MAC_TO_UNIX_EPOCH_SECS: i64 = 2_082_844_800;

/// Metadata extracted from a QuickTime / ISOBMFF container (`.MOV`, `.MP4`, `.M4V`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QuickTimeMetadata {
    pub captured_at: Option<DateTime<FixedOffset>>,
    pub content_identifier: Option<String>,
    pub source_tag: Option<&'static str>,
}

/// Parses QuickTime metadata atoms (`moov/meta/keys+ilst`, `moov/udta/©day`, and `moov/mvhd`)
/// from a file on disk, normalizing UTC `mvhd` timestamps with `fallback_offset` when no
/// explicit timezone-aware tag is present.
pub fn parse_quicktime_from_file(
    path: &Path,
    fallback_offset: FixedOffset,
) -> QuickTimeMetadata {
    let Ok(file) = File::open(path) else {
        return QuickTimeMetadata::default();
    };
    let Ok(file_len) = file.metadata().map(|m| m.len()) else {
        return QuickTimeMetadata::default();
    };
    let mut reader = BufReader::new(file);
    parse_quicktime_from_reader(&mut reader, file_len, fallback_offset)
}

/// Parses QuickTime metadata from any seekable reader of known byte length.
pub fn parse_quicktime_from_reader<R: Read + Seek>(
    reader: &mut R,
    total_len: u64,
    fallback_offset: FixedOffset,
) -> QuickTimeMetadata {
    let mut out = QuickTimeMetadata::default();
    let mut mvhd_utc: Option<DateTime<FixedOffset>> = None;
    let mut udta_dt: Option<DateTime<FixedOffset>> = None;
    let mut mdta_dt: Option<DateTime<FixedOffset>> = None;

    let Some(moov_range) = find_top_level_box(reader, 0, total_len, b"moov") else {
        return out;
    };

    let mut cursor = moov_range.payload_start;
    while cursor + 8 <= moov_range.end {
        let Some(hdr) = read_box_header(reader, cursor, moov_range.end) else {
            break;
        };
        match &hdr.box_type {
            b"mvhd" => {
                if let Some(utc) = parse_mvhd(reader, hdr.payload_start, hdr.end) {
                    mvhd_utc = Some(utc.with_timezone(&fallback_offset));
                }
            }
            b"udta" => {
                if let Some(dt) = parse_udta_creation_date(reader, hdr.payload_start, hdr.end) {
                    udta_dt = Some(dt);
                }
            }
            b"meta" => {
                let (dt, cid) = parse_meta_box(reader, hdr.payload_start, hdr.end);
                if dt.is_some() {
                    mdta_dt = dt;
                }
                if cid.is_some() {
                    out.content_identifier = cid;
                }
            }
            _ => {}
        }
        if hdr.end <= cursor {
            break;
        }
        cursor = hdr.end;
    }

    if let Some(dt) = mdta_dt {
        out.captured_at = Some(dt);
        out.source_tag = Some("QT:com.apple.quicktime.creationdate");
    } else if let Some(dt) = udta_dt {
        out.captured_at = Some(dt);
        out.source_tag = Some("QT:udta.day");
    } else if let Some(dt) = mvhd_utc {
        out.captured_at = Some(dt);
        out.source_tag = Some("QT:mvhd");
    }

    out
}

#[derive(Debug, Clone, Copy)]
struct BoxSpan {
    box_type: [u8; 4],
    payload_start: u64,
    end: u64,
}

fn read_box_header<R: Read + Seek>(reader: &mut R, offset: u64, limit: u64) -> Option<BoxSpan> {
    if offset + 8 > limit {
        return None;
    }
    reader.seek(SeekFrom::Start(offset)).ok()?;
    let mut raw = [0u8; 8];
    reader.read_exact(&mut raw).ok()?;
    let size32 = u32::from_be_bytes([raw[0], raw[1], raw[2], raw[3]]) as u64;
    let box_type = [raw[4], raw[5], raw[6], raw[7]];

    let (payload_start, end) = if size32 == 1 {
        if offset + 16 > limit {
            return None;
        }
        let mut ext = [0u8; 8];
        reader.read_exact(&mut ext).ok()?;
        let size64 = u64::from_be_bytes(ext);
        if size64 < 16 {
            return None;
        }
        (offset + 16, offset.saturating_add(size64).min(limit))
    } else if size32 == 0 {
        (offset + 8, limit)
    } else {
        if size32 < 8 {
            return None;
        }
        (offset + 8, offset.saturating_add(size32).min(limit))
    };

    Some(BoxSpan {
        box_type,
        payload_start,
        end,
    })
}

fn find_top_level_box<R: Read + Seek>(
    reader: &mut R,
    start: u64,
    limit: u64,
    target: &[u8; 4],
) -> Option<BoxSpan> {
    let mut cursor = start;
    while cursor + 8 <= limit {
        let hdr = read_box_header(reader, cursor, limit)?;
        if &hdr.box_type == target {
            return Some(hdr);
        }
        if hdr.end <= cursor {
            break;
        }
        cursor = hdr.end;
    }
    None
}

fn parse_mvhd<R: Read + Seek>(
    reader: &mut R,
    start: u64,
    end: u64,
) -> Option<DateTime<FixedOffset>> {
    if start + 12 > end {
        return None;
    }
    reader.seek(SeekFrom::Start(start)).ok()?;
    let mut header = [0u8; 4];
    reader.read_exact(&mut header).ok()?;
    let version = header[0];

    let mac_secs = match version {
        0 => {
            let mut buf = [0u8; 4];
            reader.read_exact(&mut buf).ok()?;
            u32::from_be_bytes(buf) as i64
        }
        1 => {
            if start + 20 > end {
                return None;
            }
            let mut buf = [0u8; 8];
            reader.read_exact(&mut buf).ok()?;
            i64::try_from(u64::from_be_bytes(buf)).ok()?
        }
        _ => return None,
    };

    if mac_secs <= 0 {
        return None;
    }
    let unix_secs = mac_secs - MAC_TO_UNIX_EPOCH_SECS;
    let utc = DateTime::from_timestamp(unix_secs, 0)?;
    let zero = FixedOffset::east_opt(0)?;
    Some(utc.with_timezone(&zero))
}

fn parse_udta_creation_date<R: Read + Seek>(
    reader: &mut R,
    start: u64,
    end: u64,
) -> Option<DateTime<FixedOffset>> {
    let day_box = find_top_level_box(reader, start, end, b"\xa9day")?;
    let len = (day_box.end - day_box.payload_start) as usize;
    if len < 4 || len > 256 {
        return None;
    }
    reader.seek(SeekFrom::Start(day_box.payload_start)).ok()?;
    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf).ok()?;

    // QuickTime udta text atom starts with u16 string length + u16 language code
    let text_bytes = if len >= 4 { &buf[4..] } else { &buf[..] };
    let text = std::str::from_utf8(text_bytes).ok()?.trim_matches('\0').trim();
    parse_iso_datetime(text)
}

fn parse_meta_box<R: Read + Seek>(
    reader: &mut R,
    start: u64,
    end: u64,
) -> (Option<DateTime<FixedOffset>>, Option<String>) {
    // QuickTime `meta` boxes have no 4-byte FullBox header; ISO BMFF `meta` boxes have 4 bytes
    // of version+flags before child boxes (`hdlr`, `keys`, `ilst`). Try direct first, then +4.
    let child_start = if has_valid_child_box(reader, start, end) {
        start
    } else if start + 4 < end && has_valid_child_box(reader, start + 4, end) {
        start + 4
    } else {
        return (None, None);
    };

    let mut keys: Vec<String> = Vec::new();
    let mut creation_date: Option<DateTime<FixedOffset>> = None;
    let mut content_id: Option<String> = None;

    if let Some(keys_box) = find_top_level_box(reader, child_start, end, b"keys") {
        keys = parse_keys_box(reader, keys_box.payload_start, keys_box.end);
    }

    if keys.is_empty() {
        return (None, None);
    }

    if let Some(ilst_box) = find_top_level_box(reader, child_start, end, b"ilst") {
        let mut cursor = ilst_box.payload_start;
        while cursor + 8 <= ilst_box.end {
            let Some(item) = read_box_header(reader, cursor, ilst_box.end) else {
                break;
            };
            // In QuickTime `ilst`, box_type is a 1-based big-endian u32 index into `keys`.
            let key_index = u32::from_be_bytes(item.box_type) as usize;
            if key_index >= 1 && key_index <= keys.len() {
                let key_name = &keys[key_index - 1];
                if let Some(value) = parse_ilst_item_utf8(reader, item.payload_start, item.end) {
                    if key_name == "com.apple.quicktime.creationdate" {
                        creation_date = parse_iso_datetime(&value);
                    } else if key_name == "com.apple.quicktime.content.identifier" {
                        content_id = Some(value);
                    }
                }
            }
            if item.end <= cursor {
                break;
            }
            cursor = item.end;
        }
    }

    (creation_date, content_id)
}

fn has_valid_child_box<R: Read + Seek>(reader: &mut R, offset: u64, limit: u64) -> bool {
    let Some(hdr) = read_box_header(reader, offset, limit) else {
        return false;
    };
    matches!(
        &hdr.box_type,
        b"hdlr" | b"keys" | b"ilst" | b"free" | b"skip" | b"pitm" | b"iinf"
    )
}

fn parse_keys_box<R: Read + Seek>(reader: &mut R, start: u64, end: u64) -> Vec<String> {
    if start + 8 > end {
        return Vec::new();
    }
    if reader.seek(SeekFrom::Start(start)).is_err() {
        return Vec::new();
    }
    let mut hdr = [0u8; 8];
    if reader.read_exact(&mut hdr).is_err() {
        return Vec::new();
    }
    let count = u32::from_be_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]) as usize;
    let mut keys = Vec::with_capacity(count.min(256));
    let mut cursor = start + 8;

    for _ in 0..count {
        if cursor + 8 > end {
            break;
        }
        if reader.seek(SeekFrom::Start(cursor)).is_err() {
            break;
        }
        let mut entry_hdr = [0u8; 8];
        if reader.read_exact(&mut entry_hdr).is_err() {
            break;
        }
        let key_size = u32::from_be_bytes([entry_hdr[0], entry_hdr[1], entry_hdr[2], entry_hdr[3]]) as u64;
        if key_size < 8 || cursor + key_size > end {
            break;
        }
        let payload_len = (key_size - 8) as usize;
        if payload_len > 1024 {
            break;
        }
        let mut buf = vec![0u8; payload_len];
        if reader.read_exact(&mut buf).is_err() {
            break;
        }
        let name = String::from_utf8_lossy(&buf).trim_matches('\0').to_string();
        keys.push(name);
        cursor += key_size;
    }

    keys
}

fn parse_ilst_item_utf8<R: Read + Seek>(reader: &mut R, start: u64, end: u64) -> Option<String> {
    let data_box = find_top_level_box(reader, start, end, b"data")?;
    // `data` box payload starts with: u32 type_indicator, u32 locale, then raw UTF-8 bytes
    if data_box.payload_start + 8 >= data_box.end {
        return None;
    }
    let text_len = (data_box.end - (data_box.payload_start + 8)) as usize;
    if text_len == 0 || text_len > 1024 {
        return None;
    }
    reader.seek(SeekFrom::Start(data_box.payload_start + 8)).ok()?;
    let mut buf = vec![0u8; text_len];
    reader.read_exact(&mut buf).ok()?;
    let s = std::str::from_utf8(&buf).ok()?.trim_matches('\0').trim();
    if s.is_empty() {
        None
    } else {
        Some(s.to_string())
    }
}

/// Parses ISO-8601 strings produced by iOS (`2025-04-18T14:30:00+05:30`,
/// `2025-04-18T14:30:00+0530`, or naive `2025-04-18T14:30:00`).
pub fn parse_iso_datetime(s: &str) -> Option<DateTime<FixedOffset>> {
    let trimmed = s.trim();
    if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        return Some(dt);
    }
    for fmt in ["%Y-%m-%dT%H:%M:%S%z", "%Y-%m-%d %H:%M:%S%z", "%Y-%m-%dT%H:%M:%S%.f%z"] {
        if let Ok(dt) = DateTime::parse_from_str(trimmed, fmt) {
            return Some(dt);
        }
    }
    if let Ok(naive) = NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%dT%H:%M:%S") {
        let zero = FixedOffset::east_opt(0)?;
        return zero.from_local_datetime(&naive).single();
    }
    // Attempt manual split if formatted like `YYYY-MM-DDTHH:MM:SS+HH:MM` with fractional seconds
    if trimmed.len() >= 19 {
        let base = &trimmed[..19];
        let rest = &trimmed[19..];
        if let Ok(naive) = NaiveDateTime::parse_from_str(base, "%Y-%m-%dT%H:%M:%S") {
            let tz = parse_timezone_offset(rest).or_else(|| FixedOffset::east_opt(0))?;
            return tz.from_local_datetime(&naive).single();
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Datelike;
    use std::io::Cursor;

    fn wrap_box(tag: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let total = (8 + payload.len()) as u32;
        let mut out = Vec::with_capacity(total as usize);
        out.extend_from_slice(&total.to_be_bytes());
        out.extend_from_slice(tag);
        out.extend_from_slice(payload);
        out
    }

    #[test]
    fn extracts_apple_quicktime_creationdate_and_content_identifier() {
        // Build `keys` box
        let key1 = b"com.apple.quicktime.creationdate";
        let key2 = b"com.apple.quicktime.content.identifier";
        let mut keys_payload = Vec::new();
        keys_payload.extend_from_slice(&0u32.to_be_bytes()); // version + flags
        keys_payload.extend_from_slice(&2u32.to_be_bytes()); // count = 2
        for k in [key1.as_slice(), key2.as_slice()] {
            let klen = (8 + k.len()) as u32;
            keys_payload.extend_from_slice(&klen.to_be_bytes());
            keys_payload.extend_from_slice(b"mdta");
            keys_payload.extend_from_slice(k);
        }
        let keys_box = wrap_box(b"keys", &keys_payload);

        // Build `ilst` box with entries 1 and 2
        let mut data1 = vec![0u8; 8];
        data1[3] = 1; // UTF-8 type
        data1.extend_from_slice(b"2025-04-18T23:55:00+05:30");
        let item1 = wrap_box(&1u32.to_be_bytes(), &wrap_box(b"data", &data1));

        let mut data2 = vec![0u8; 8];
        data2[3] = 1;
        data2.extend_from_slice(b"CID-QT-LIVE-999");
        let item2 = wrap_box(&2u32.to_be_bytes(), &wrap_box(b"data", &data2));

        let mut ilst_payload = Vec::new();
        ilst_payload.extend_from_slice(&item1);
        ilst_payload.extend_from_slice(&item2);
        let ilst_box = wrap_box(b"ilst", &ilst_payload);

        let mut meta_payload = Vec::new();
        meta_payload.extend_from_slice(&keys_box);
        meta_payload.extend_from_slice(&ilst_box);
        let meta_box = wrap_box(b"meta", &meta_payload);

        let moov_box = wrap_box(b"moov", &meta_box);
        let len = moov_box.len() as u64;
        let mut cursor = Cursor::new(moov_box);

        let parsed = parse_quicktime_from_reader(
            &mut cursor,
            len,
            FixedOffset::east_opt(0).unwrap(),
        );
        let dt = parsed.captured_at.expect("creationdate should parse");
        assert_eq!(dt.year(), 2025);
        assert_eq!(dt.month(), 4);
        assert_eq!(dt.day(), 18);
        assert_eq!(dt.offset().local_minus_utc(), 5 * 3600 + 1800);
        assert_eq!(
            parsed.content_identifier.as_deref(),
            Some("CID-QT-LIVE-999")
        );
    }

    #[test]
    fn normalizes_mvhd_utc_to_target_timezone() {
        // 2025-04-18T19:00:00Z -> in +05:30 this is 2025-04-19T00:30:00+05:30
        let utc_target = chrono::Utc.with_ymd_and_hms(2025, 4, 18, 19, 0, 0).unwrap();
        let mac_secs = (utc_target.timestamp() + MAC_TO_UNIX_EPOCH_SECS) as u32;

        let mut mvhd_payload = vec![0u8; 16];
        mvhd_payload[0] = 0; // version 0
        mvhd_payload[4..8].copy_from_slice(&mac_secs.to_be_bytes());
        let mvhd_box = wrap_box(b"mvhd", &mvhd_payload);
        let moov_box = wrap_box(b"moov", &mvhd_box);
        let len = moov_box.len() as u64;
        let mut cursor = Cursor::new(moov_box);

        let ist = FixedOffset::east_opt(5 * 3600 + 1800).unwrap();
        let parsed = parse_quicktime_from_reader(&mut cursor, len, ist);
        let dt = parsed.captured_at.expect("mvhd should parse");
        assert_eq!(dt.day(), 19);
        assert_eq!(parsed.source_tag, Some("QT:mvhd"));
    }
}
