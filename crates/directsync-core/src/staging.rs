use crate::error::{CoreError, CoreResult};
use crate::models::{FolderPattern, RemoteMediaEntry};
use chrono::{DateTime, Datelike, FixedOffset, Local, Timelike};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const STAGING_DIR_NAME: &str = ".directsync_staging";

/// Summary of staged `.part` cleanup under `<backup_root>/.directsync_staging`.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StagingCleanupReport {
    pub removed_files: usize,
    pub freed_bytes: u64,
}

/// Removes `.part` files inside `<backup_root>/.directsync_staging`.
/// When `max_age_days` is `Some(days)`, only files older than `days` days are removed.
pub fn cleanup_staging_parts(
    backup_root: &Path,
    max_age_days: Option<u64>,
) -> CoreResult<StagingCleanupReport> {
    let dir = backup_root.join(STAGING_DIR_NAME);
    if !dir.exists() {
        return Ok(StagingCleanupReport::default());
    }
    let now = std::time::SystemTime::now();
    let max_age = max_age_days.map(|d| std::time::Duration::from_secs(d.saturating_mul(86_400)));
    let mut report = StagingCleanupReport::default();

    for entry in fs::read_dir(&dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("part") {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        if let Some(threshold) = max_age {
            let Ok(modified) = meta.modified() else {
                continue;
            };
            let Ok(age) = now.duration_since(modified) else {
                continue;
            };
            if age < threshold {
                continue;
            }
        }
        let len = meta.len();
        if fs::remove_file(&path).is_ok() {
            report.removed_files += 1;
            report.freed_bytes = report.freed_bytes.saturating_add(len);
        }
    }
    Ok(report)
}

/// Returns `<backup_root>/.directsync_staging`, creating it if absent.
/// Keeping staging on the destination volume guarantees `rename`/`MoveFileEx` is same-volume atomic.
pub fn ensure_staging_dir(backup_root: &Path) -> CoreResult<PathBuf> {
    let dir = backup_root.join(STAGING_DIR_NAME);
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Computes a deterministic staging `.part` filename for `(device_udid, remote_path)`.
pub fn staging_part_path(staging_dir: &Path, device_udid: &str, remote_path: &str) -> PathBuf {
    let mut hasher = blake3::Hasher::new();
    hasher.update(device_udid.as_bytes());
    hasher.update(b"::");
    hasher.update(remote_path.as_bytes());
    let key = hasher.finalize().to_hex();
    staging_dir.join(format!("{}.part", &key[..24]))
}

/// Computes the full BLAKE3 hex digest of an existing file on disk.
pub fn compute_file_blake3(path: &Path) -> CoreResult<String> {
    let mut file = File::open(path).map_err(|source| CoreError::Io {
        path: Some(path.to_path_buf()),
        source,
    })?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().to_hex().to_string())
}

/// Seeds a BLAKE3 hasher with an existing `.part` file prefix and returns its current byte offset.
/// If the `.part` file is larger than `expected_total_size`, it is truncated/reset to 0.
pub fn prepare_resume_state(
    part_path: &Path,
    expected_total_size: u64,
    allow_resume: bool,
) -> CoreResult<(File, blake3::Hasher, u64)> {
    if allow_resume && part_path.exists() {
        let existing_len = fs::metadata(part_path)?.len();
        if existing_len > 0 && existing_len <= expected_total_size {
            let mut hasher = blake3::Hasher::new();
            {
                let mut reader = File::open(part_path)?;
                let mut buf = vec![0u8; 256 * 1024];
                loop {
                    let n = reader.read(&mut buf)?;
                    if n == 0 {
                        break;
                    }
                    hasher.update(&buf[..n]);
                }
            }
            let file = OpenOptions::new().append(true).open(part_path)?;
            return Ok((file, hasher, existing_len));
        }
    }

    let file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(part_path)?;
    Ok((file, blake3::Hasher::new(), 0))
}

/// Appends a chunk to the staging `.part` file and updates the BLAKE3 hasher.
pub fn write_staging_chunk(
    file: &mut File,
    hasher: &mut blake3::Hasher,
    bytes: &[u8],
) -> CoreResult<()> {
    file.write_all(bytes)?;
    hasher.update(bytes);
    Ok(())
}

/// Computes the relative destination path under `backup_root` according to `pattern`.
pub fn format_relative_destination(
    entry: &RemoteMediaEntry,
    pattern: FolderPattern,
    fallback_time: DateTime<FixedOffset>,
) -> PathBuf {
    let dt = entry
        .captured_at
        .or_else(|| {
            entry
                .remote_mtime
                .and_then(|ts| DateTime::from_timestamp(ts, 0))
                .map(|utc| utc.with_timezone(&Local::now().offset().clone()))
        })
        .unwrap_or(fallback_time);

    let file_name = sanitize_filename(entry.file_name());
    let year = format!("{:04}", dt.year());
    let month_num = format!("{:02}", dt.month());
    let day = format!("{:02}", dt.day());

    match pattern {
        FolderPattern::YearMonthNameDay => {
            let month_dir = format!("{month_num} - {}", month_name(dt.month()));
            PathBuf::from(year)
                .join(month_dir)
                .join(day)
                .join(file_name)
        }
        FolderPattern::YearIsoDate => {
            let date_dir = format!("{year}-{month_num}-{day}");
            PathBuf::from(year).join(date_dir).join(file_name)
        }
        FolderPattern::FlatTimestamp => {
            let prefixed = format!(
                "{year}{month_num}{day}_{:02}{:02}{:02}_{file_name}",
                dt.hour(),
                dt.minute(),
                dt.second()
            );
            PathBuf::from(prefixed)
        }
    }
}

/// Moves a verified staging file to its final destination without ever overwriting a
/// different existing file. Returns the committed relative path (with forward slashes).
pub fn commit_staged_atomic(
    staging_part: &Path,
    backup_root: &Path,
    desired_relative: &Path,
    expected_blake3: &str,
) -> CoreResult<String> {
    let target_rel = resolve_non_colliding_relative_path(
        backup_root,
        desired_relative,
        expected_blake3,
    )?;
    let target_abs = backup_root.join(&target_rel);

    if let Some(parent) = target_abs.parent() {
        fs::create_dir_all(parent)?;
    }

    if target_abs.exists() {
        // Identical content already exists at target_abs; drop staged duplicate cleanly.
        let _ = fs::remove_file(staging_part);
    } else {
        fs::rename(staging_part, &target_abs).map_err(|source| CoreError::Io {
            path: Some(target_abs.clone()),
            source,
        })?;
    }

    Ok(normalize_rel_path(&target_rel))
}

fn resolve_non_colliding_relative_path(
    backup_root: &Path,
    desired_relative: &Path,
    expected_blake3: &str,
) -> CoreResult<PathBuf> {
    let candidate_abs = backup_root.join(desired_relative);
    if !candidate_abs.exists() {
        return Ok(desired_relative.to_path_buf());
    }

    let existing_hash = compute_file_blake3(&candidate_abs)?;
    if existing_hash == expected_blake3 {
        return Ok(desired_relative.to_path_buf());
    }

    let short_hash = &expected_blake3[..6.min(expected_blake3.len())];
    let stem = desired_relative
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("asset");
    let ext = desired_relative.extension().and_then(|e| e.to_str());
    let parent = desired_relative.parent().unwrap_or_else(|| Path::new(""));

    let mut suffix_index = 0usize;
    loop {
        let disambiguated = if suffix_index == 0 {
            match ext {
                Some(ext) => format!("{stem}_{short_hash}.{ext}"),
                None => format!("{stem}_{short_hash}"),
            }
        } else {
            match ext {
                Some(ext) => format!("{stem}_{short_hash}_{suffix_index}.{ext}"),
                None => format!("{stem}_{short_hash}_{suffix_index}"),
            }
        };
        let next_rel = parent.join(disambiguated);
        let next_abs = backup_root.join(&next_rel);
        if !next_abs.exists() {
            return Ok(next_rel);
        }
        if compute_file_blake3(&next_abs)? == expected_blake3 {
            return Ok(next_rel);
        }
        suffix_index += 1;
    }
}

fn normalize_rel_path(path: &Path) -> String {
    path.components()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect::<Vec<_>>()
        .join("/")
}

fn sanitize_filename(name: &str) -> String {
    name.chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            _ => c,
        })
        .collect()
}

fn month_name(month: u32) -> &'static str {
    match month {
        1 => "January",
        2 => "February",
        3 => "March",
        4 => "April",
        5 => "May",
        6 => "June",
        7 => "July",
        8 => "August",
        9 => "September",
        10 => "October",
        11 => "November",
        12 => "December",
        _ => "Unknown",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::AssetType;
    use chrono::TimeZone;
    use tempfile::TempDir;

    #[test]
    fn collision_disambiguation_never_overwrites_different_content() {
        let dir = TempDir::new().unwrap();
        let staging = ensure_staging_dir(dir.path()).unwrap();
        let rel = Path::new("2025/04 - April/18/IMG_0001.HEIC");

        let p1 = staging.join("one.part");
        fs::write(&p1, b"photo-from-iphone-a").unwrap();
        let h1 = compute_file_blake3(&p1).unwrap();
        let committed1 = commit_staged_atomic(&p1, dir.path(), rel, &h1).unwrap();
        assert_eq!(committed1, "2025/04 - April/18/IMG_0001.HEIC");

        let p2 = staging.join("two.part");
        fs::write(&p2, b"photo-from-iphone-b").unwrap();
        let h2 = compute_file_blake3(&p2).unwrap();
        let committed2 = commit_staged_atomic(&p2, dir.path(), rel, &h2).unwrap();
        assert_ne!(committed2, committed1);
        assert!(committed2.starts_with("2025/04 - April/18/IMG_0001_"));
        assert!(committed2.ends_with(".HEIC"));

        // Original photo A remains intact.
        assert_eq!(fs::read(dir.path().join(&committed1)).unwrap(), b"photo-from-iphone-a");
        assert_eq!(fs::read(dir.path().join(&committed2)).unwrap(), b"photo-from-iphone-b");
    }

    #[test]
    fn formats_supported_folder_patterns() {
        let dt = FixedOffset::east_opt(0)
            .unwrap()
            .with_ymd_and_hms(2024, 4, 18, 9, 5, 3)
            .unwrap();
        let entry = RemoteMediaEntry {
            remote_path: "/DCIM/100APPLE/IMG_4210.HEIC".into(),
            file_size: 100,
            remote_mtime: None,
            captured_at: Some(dt),
            content_identifier: None,
            asset_type: AssetType::Photo,
        };

        assert_eq!(
            normalize_rel_path(&format_relative_destination(
                &entry,
                FolderPattern::YearMonthNameDay,
                dt
            )),
            "2024/04 - April/18/IMG_4210.HEIC"
        );
        assert_eq!(
            normalize_rel_path(&format_relative_destination(
                &entry,
                FolderPattern::YearIsoDate,
                dt
            )),
            "2024/2024-04-18/IMG_4210.HEIC"
        );
        assert_eq!(
            normalize_rel_path(&format_relative_destination(
                &entry,
                FolderPattern::FlatTimestamp,
                dt
            )),
            "20240418_090503_IMG_4210.HEIC"
        );
    }

    #[test]
    fn cleanup_staging_parts_removes_stale_parts() {
        let dir = TempDir::new().unwrap();
        let staging = ensure_staging_dir(dir.path()).unwrap();
        let p1 = staging.join("orphan1.part");
        let keep = staging.join("notes.txt");
        fs::write(&p1, vec![1u8; 64]).unwrap();
        fs::write(&keep, b"keep").unwrap();

        // Recent staging file must survive 14-day age pruning.
        let pruned_recent = cleanup_staging_parts(dir.path(), Some(14)).unwrap();
        assert_eq!(pruned_recent.removed_files, 0);
        assert!(p1.exists());

        let report = cleanup_staging_parts(dir.path(), None).unwrap();
        assert_eq!(report.removed_files, 1);
        assert_eq!(report.freed_bytes, 64);
        assert!(!p1.exists());
        assert!(keep.exists());
    }
}
