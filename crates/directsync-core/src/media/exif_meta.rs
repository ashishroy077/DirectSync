use chrono::{DateTime, FixedOffset, NaiveDate, NaiveDateTime, NaiveTime};
use exif::{In, Reader, Tag, Value};
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

/// Metadata extracted from an image's EXIF/TIFF container.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExifMetadata {
    pub captured_at: Option<DateTime<FixedOffset>>,
    pub content_identifier: Option<String>,
    pub source_tag: Option<&'static str>,
}

/// Parses EXIF `DateTimeOriginal` / `DateTimeDigitized` / TIFF `DateTime`, timezone offsets,
/// and Apple MakerNote `ContentIdentifier` from an image file on disk.
pub fn parse_exif_from_file(path: &Path) -> ExifMetadata {
    let Ok(file) = File::open(path) else {
        return ExifMetadata::default();
    };
    let mut reader = BufReader::new(file);
    parse_exif_from_reader(&mut reader)
}

/// Parses EXIF metadata from any buffered, seekable image stream (JPEG, HEIC, TIFF, DNG, PNG, WebP).
pub fn parse_exif_from_reader<R: std::io::BufRead + std::io::Seek>(reader: &mut R) -> ExifMetadata {
    let Ok(exif_data) = Reader::new().read_from_container(reader) else {
        return ExifMetadata::default();
    };

    let (captured_at, source_tag) = extract_capture_datetime(&exif_data);
    let content_identifier = extract_apple_content_identifier(&exif_data);

    ExifMetadata {
        captured_at,
        content_identifier,
        source_tag,
    }
}

fn extract_capture_datetime(exif_data: &exif::Exif) -> (Option<DateTime<FixedOffset>>, Option<&'static str>) {
    let candidates = [
        (Tag::DateTimeOriginal, Tag::OffsetTimeOriginal, "EXIF:DateTimeOriginal"),
        (Tag::DateTimeDigitized, Tag::OffsetTimeDigitized, "EXIF:DateTimeDigitized"),
        (Tag::DateTime, Tag::OffsetTime, "TIFF:DateTime"),
    ];

    for (dt_tag, offset_tag, label) in candidates {
        let Some(field) = exif_data.get_field(dt_tag, In::PRIMARY) else {
            continue;
        };
        let Value::Ascii(ref items) = field.value else {
            continue;
        };
        let Some(raw_bytes) = items.first() else {
            continue;
        };
        let Ok(parsed_dt) = exif::DateTime::from_ascii(raw_bytes) else {
            continue;
        };

        let explicit_offset = parsed_dt
            .offset
            .map(|mins| FixedOffset::east_opt(i32::from(mins) * 60))
            .flatten()
            .or_else(|| read_offset_tag(exif_data, offset_tag));

        if let Some(dt) = build_fixed_datetime(&parsed_dt, explicit_offset) {
            return (Some(dt), Some(label));
        }
    }

    (None, None)
}

fn read_offset_tag(exif_data: &exif::Exif, tag: Tag) -> Option<FixedOffset> {
    let field = exif_data.get_field(tag, In::PRIMARY)?;
    let Value::Ascii(ref items) = field.value else {
        return None;
    };
    let raw = items.first()?;
    let s = std::str::from_utf8(raw).ok()?.trim_matches('\0').trim();
    parse_timezone_offset(s)
}

/// Parses timezone offset strings like `+05:30`, `-07:00`, `+0530`, or `Z`.
pub fn parse_timezone_offset(s: &str) -> Option<FixedOffset> {
    let s = s.trim();
    if s.eq_ignore_ascii_case("Z") || s == "+00:00" || s == "-00:00" {
        return FixedOffset::east_opt(0);
    }
    let sign = match s.as_bytes().first()? {
        b'+' => 1i32,
        b'-' => -1i32,
        _ => return None,
    };
    let rest = &s[1..];
    let (hours, mins) = if let Some((h, m)) = rest.split_once(':') {
        (h.parse::<i32>().ok()?, m.parse::<i32>().ok()?)
    } else if rest.len() == 4 {
        (rest[..2].parse::<i32>().ok()?, rest[2..].parse::<i32>().ok()?)
    } else {
        return None;
    };
    if hours > 23 || mins > 59 {
        return None;
    }
    FixedOffset::east_opt(sign * (hours * 3600 + mins * 60))
}

fn build_fixed_datetime(
    dt: &exif::DateTime,
    offset: Option<FixedOffset>,
) -> Option<DateTime<FixedOffset>> {
    let date = NaiveDate::from_ymd_opt(i32::from(dt.year), u32::from(dt.month), u32::from(dt.day))?;
    let time = NaiveTime::from_hms_opt(u32::from(dt.hour), u32::from(dt.minute), u32::from(dt.second))?;
    let naive = NaiveDateTime::new(date, time);
    // EXIF DateTimeOriginal without an explicit offset already encodes local wall-clock time;
    // attaching +00:00 keeps the exact wall-clock date/time intact without shifting days.
    let tz = offset.unwrap_or_else(|| FixedOffset::east_opt(0).unwrap());
    tz.from_local_datetime_safe(&naive)
}

trait FixedOffsetExt {
    fn from_local_datetime_safe(&self, naive: &NaiveDateTime) -> Option<DateTime<FixedOffset>>;
}

impl FixedOffsetExt for FixedOffset {
    fn from_local_datetime_safe(&self, naive: &NaiveDateTime) -> Option<DateTime<FixedOffset>> {
        use chrono::TimeZone;
        self.from_local_datetime(naive).single()
    }
}

/// Extracts Apple's `ContentIdentifier` (Live Photo pairing ID) from `Tag::MakerNote`.
/// Apple MakerNote header starts with `Apple iOS\0\0\x01` followed by `MM` (big-endian) or `II`
/// (little-endian) and a standard TIFF IFD where tag `0x0011` holds the ContentIdentifier ASCII string.
fn extract_apple_content_identifier(exif_data: &exif::Exif) -> Option<String> {
    let field = exif_data.get_field(Tag::MakerNote, In::PRIMARY)?;
    let Value::Undefined(ref bytes, _) = field.value else {
        return None;
    };
    parse_apple_makernote_content_id(bytes)
}

pub fn parse_apple_makernote_content_id(bytes: &[u8]) -> Option<String> {
    const APPLE_PREFIX: &[u8] = b"Apple iOS\0";
    if bytes.len() < 16 || !bytes.starts_with(APPLE_PREFIX) {
        return None;
    }

    // Standard Apple iOS MakerNote layout places endianness marker (`MM` or `II`) at offset 12,
    // or sometimes directly at offset 10 depending on firmware.
    let tiff_base = if bytes.get(12..14) == Some(b"MM") || bytes.get(12..14) == Some(b"II") {
        12
    } else if bytes.get(10..12) == Some(b"MM") || bytes.get(10..12) == Some(b"II") {
        10
    } else {
        return None;
    };

    let big_endian = &bytes[tiff_base..tiff_base + 2] == b"MM";
    let read_u16 = |off: usize| -> Option<u16> {
        let slice = bytes.get(off..off + 2)?;
        Some(if big_endian {
            u16::from_be_bytes([slice[0], slice[1]])
        } else {
            u16::from_le_bytes([slice[0], slice[1]])
        })
    };
    let read_u32 = |off: usize| -> Option<u32> {
        let slice = bytes.get(off..off + 4)?;
        Some(if big_endian {
            u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]])
        } else {
            u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]])
        })
    };

    let count_off = tiff_base + 2;
    let entry_count = usize::from(read_u16(count_off)?);
    let entries_start = count_off + 2;

    for i in 0..entry_count {
        let entry_off = entries_start + i * 12;
        if entry_off + 12 > bytes.len() {
            break;
        }
        let tag_id = read_u16(entry_off)?;
        let field_type = read_u16(entry_off + 2)?;
        let count = read_u32(entry_off + 4)? as usize;

        // Tag 0x0011 = Apple ContentIdentifier, ASCII (field_type == 2)
        if tag_id == 0x0011 && field_type == 2 && count > 1 && count < 256 {
            let raw = if count <= 4 {
                bytes.get(entry_off + 8..entry_off + 8 + count)?
            } else {
                let rel_offset = read_u32(entry_off + 8)? as usize;
                // Apple MakerNote offsets are relative to the start of MakerNote bytes (`0`),
                // or occasionally relative to `tiff_base`. Check primary first.
                bytes
                    .get(rel_offset..rel_offset + count)
                    .or_else(|| bytes.get(tiff_base + rel_offset..tiff_base + rel_offset + count))?
            };
            let s = std::str::from_utf8(raw).ok()?.trim_matches('\0').trim();
            if !s.is_empty() {
                return Some(s.to_string());
            }
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Datelike;
    use std::io::Cursor;

    #[test]
    fn parses_exif_datetime_original_and_offset_and_makernote() {
        let tiff = build_synthetic_tiff_with_makernote(
            "2025:04:18 23:45:10\0",
            "+05:30\0",
            "CID-APPLE-LIVE-1234\0",
        );
        let mut cursor = Cursor::new(tiff);
        let meta = parse_exif_from_reader(&mut cursor);

        let dt = meta.captured_at.expect("captured_at should parse");
        assert_eq!(dt.year(), 2025);
        assert_eq!(dt.month(), 4);
        assert_eq!(dt.day(), 18);
        assert_eq!(dt.offset().local_minus_utc(), 5 * 3600 + 1800);
        assert_eq!(meta.content_identifier.as_deref(), Some("CID-APPLE-LIVE-1234"));
        assert_eq!(meta.source_tag, Some("EXIF:DateTimeOriginal"));
    }

    /// Builds a valid little-endian TIFF container with IFD0 -> ExifIFD (`DateTimeOriginal`,
    /// `OffsetTimeOriginal`, `MakerNote` containing Apple iOS IFD tag `0x0011`).
    fn build_synthetic_tiff_with_makernote(
        dt_orig: &str,
        offset_orig: &str,
        content_id: &str,
    ) -> Vec<u8> {
        let mut buf = Vec::new();
        // TIFF Header (LE): "II", 42, IFD0 offset = 8
        buf.extend_from_slice(b"II");
        buf.extend_from_slice(&42u16.to_le_bytes());
        buf.extend_from_slice(&8u32.to_le_bytes());

        // IFD0 at offset 8: 1 entry (ExifIFDPointer tag 0x8769)
        buf.extend_from_slice(&1u16.to_le_bytes());
        // Entry: tag 0x8769, type LONG(4), count 1, value = offset of ExifIFD (8 + 2 + 12 + 4 = 26)
        let exif_ifd_off = 26u32;
        buf.extend_from_slice(&0x8769u16.to_le_bytes());
        buf.extend_from_slice(&4u16.to_le_bytes());
        buf.extend_from_slice(&1u32.to_le_bytes());
        buf.extend_from_slice(&exif_ifd_off.to_le_bytes());
        // Next IFD = 0
        buf.extend_from_slice(&0u32.to_le_bytes());

        // Build Apple MakerNote blob
        let mut makernote = Vec::new();
        makernote.extend_from_slice(b"Apple iOS\0\x00\x01");
        makernote.extend_from_slice(b"MM"); // big-endian MakerNote
        makernote.extend_from_slice(&1u16.to_be_bytes()); // 1 entry
        // Entry: tag 0x0011, type ASCII(2), count = len, offset = 12 + 2 + 2 + 12 = 28
        let mn_str_off = 28u32;
        makernote.extend_from_slice(&0x0011u16.to_be_bytes());
        makernote.extend_from_slice(&2u16.to_be_bytes());
        makernote.extend_from_slice(&(content_id.len() as u32).to_be_bytes());
        makernote.extend_from_slice(&mn_str_off.to_be_bytes());
        makernote.extend_from_slice(content_id.as_bytes());

        // ExifIFD at offset 26: 3 entries (must be sorted by tag ID: 0x9003, 0x9011, 0x927C)
        let data_start = exif_ifd_off + 2 + 3 * 12 + 4; // 26 + 42 = 68
        let dt_off = data_start;
        let off_off = dt_off + dt_orig.len() as u32;
        let mn_off = off_off + offset_orig.len() as u32;

        buf.extend_from_slice(&3u16.to_le_bytes());

        // 0x9003 DateTimeOriginal (ASCII)
        buf.extend_from_slice(&0x9003u16.to_le_bytes());
        buf.extend_from_slice(&2u16.to_le_bytes());
        buf.extend_from_slice(&(dt_orig.len() as u32).to_le_bytes());
        buf.extend_from_slice(&dt_off.to_le_bytes());

        // 0x9011 OffsetTimeOriginal (ASCII)
        buf.extend_from_slice(&0x9011u16.to_le_bytes());
        buf.extend_from_slice(&2u16.to_le_bytes());
        buf.extend_from_slice(&(offset_orig.len() as u32).to_le_bytes());
        buf.extend_from_slice(&off_off.to_le_bytes());

        // 0x927C MakerNote (Undefined = 7)
        buf.extend_from_slice(&0x927Cu16.to_le_bytes());
        buf.extend_from_slice(&7u16.to_le_bytes());
        buf.extend_from_slice(&(makernote.len() as u32).to_le_bytes());
        buf.extend_from_slice(&mn_off.to_le_bytes());

        buf.extend_from_slice(&0u32.to_le_bytes());

        buf.extend_from_slice(dt_orig.as_bytes());
        buf.extend_from_slice(offset_orig.as_bytes());
        buf.extend_from_slice(&makernote);
        buf
    }
}
