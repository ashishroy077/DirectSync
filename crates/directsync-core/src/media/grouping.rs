use crate::models::{AssetType, RemoteMediaEntry};
use chrono::{DateTime, FixedOffset};
use std::collections::HashMap;

/// Normalized stem key linking originals, Live Photo `.MOV`s, `IMG_E*` renders, `.AAE`
/// sidecars, and `/PhotoData/Mutations/...` artifacts (e.g. `"100APPLE/IMG_4211"`).
pub fn normalized_asset_stem(remote_path: &str) -> String {
    let trimmed = remote_path.trim_start_matches('/');
    let parts: Vec<&str> = trimmed.split('/').collect();

    // Example: PhotoData/Mutations/DCIM/100APPLE/IMG_4211/Adjustments/FullSizeRender.jpg
    if parts.len() >= 5
        && parts[0].eq_ignore_ascii_case("PhotoData")
        && parts[1].eq_ignore_ascii_case("Mutations")
        && parts[2].eq_ignore_ascii_case("DCIM")
    {
        return format!("{}/{}", parts[3].to_ascii_uppercase(), parts[4].to_ascii_uppercase());
    }

    // Example: DCIM/100APPLE/IMG_E4211.HEIC -> 100APPLE/IMG_4211
    if parts.len() >= 3 && parts[0].eq_ignore_ascii_case("DCIM") {
        let folder = parts[1].to_ascii_uppercase();
        let file = parts[2];
        let stem = file.rsplit_once('.').map(|(s, _)| s).unwrap_or(file);
        let normalized_stem = strip_apple_edit_prefix(stem);
        return format!("{folder}/{normalized_stem}");
    }

    let file = parts.last().copied().unwrap_or(trimmed);
    let stem = file.rsplit_once('.').map(|(s, _)| s).unwrap_or(file);
    strip_apple_edit_prefix(stem)
}

fn strip_apple_edit_prefix(stem: &str) -> String {
    let upper = stem.to_ascii_uppercase();
    if let Some(rest) = upper.strip_prefix("IMG_E") {
        if rest.chars().all(|c| c.is_ascii_digit()) && !rest.is_empty() {
            return format!("IMG_{rest}");
        }
    }
    upper
}

/// Returns true if `entry` is a primary capture (`PHOTO`, `RAW_PHOTO`, or standalone `VIDEO`),
/// which should be processed before dependent Live Photo videos, edits, and `.AAE` sidecars.
pub fn is_primary_asset(asset_type: AssetType) -> bool {
    matches!(
        asset_type,
        AssetType::Photo | AssetType::RawPhoto | AssetType::Video
    )
}

/// Reclassifies matching `.MOV` files alongside still photos as `LIVE_PHOTO_VIDEO`
/// (preferring `content_identifier` matches, then normalized DCIM stem matches)
/// and returns entries ordered so primaries precede dependent companions.
pub fn prepare_grouped_entries(entries: Vec<RemoteMediaEntry>) -> Vec<RemoteMediaEntry> {
    let mut still_cids: HashMap<String, usize> = HashMap::new();
    let mut still_stems: HashMap<String, usize> = HashMap::new();

    for (idx, e) in entries.iter().enumerate() {
        if matches!(e.asset_type, AssetType::Photo | AssetType::RawPhoto) {
            if let Some(ref cid) = e.content_identifier {
                still_cids.insert(cid.clone(), idx);
            }
            still_stems.insert(normalized_asset_stem(&e.remote_path), idx);
        }
    }

    let mut prepared: Vec<RemoteMediaEntry> = entries
        .into_iter()
        .map(|mut entry| {
            if entry.asset_type == AssetType::Video {
                let lower = entry.remote_path.to_ascii_lowercase();
                let is_mov = lower.ends_with(".mov");
                let cid_match = entry
                    .content_identifier
                    .as_ref()
                    .is_some_and(|cid| still_cids.contains_key(cid));
                let stem_match = is_mov
                    && still_stems.contains_key(&normalized_asset_stem(&entry.remote_path));
                if cid_match || stem_match {
                    entry.asset_type = AssetType::LivePhotoVideo;
                }
            }
            entry
        })
        .collect();

    // Stable partition: primaries first, then Live Photo videos, edits, and sidecars.
    prepared.sort_by_key(|e| match e.asset_type {
        AssetType::Photo | AssetType::RawPhoto => 0u8,
        AssetType::Video => 1u8,
        AssetType::LivePhotoVideo => 2u8,
        AssetType::EditRender => 3u8,
        AssetType::EditSidecar => 4u8,
    });

    prepared
}

/// Runtime index tracking resolved capture timestamps and ContentIdentifiers across
/// grouped assets during a sync session.
#[derive(Debug, Default)]
pub struct BundleMetadataIndex {
    by_content_id: HashMap<String, DateTime<FixedOffset>>,
    by_stem: HashMap<String, (Option<DateTime<FixedOffset>>, Option<String>)>,
}

impl BundleMetadataIndex {
    /// Records a primary asset's resolved capture timestamp and optional `ContentIdentifier`.
    pub fn record(
        &mut self,
        remote_path: &str,
        captured_at: Option<DateTime<FixedOffset>>,
        content_identifier: Option<&str>,
    ) {
        if let (Some(cid), Some(dt)) = (content_identifier, captured_at) {
            self.by_content_id.insert(cid.to_string(), dt);
        }
        let stem = normalized_asset_stem(remote_path);
        let entry = self.by_stem.entry(stem).or_insert((None, None));
        if entry.0.is_none() {
            entry.0 = captured_at;
        }
        if entry.1.is_none() {
            entry.1 = content_identifier.map(|s| s.to_string());
        }
    }

    /// Resolves an inherited `(captured_at, content_identifier)` for a companion asset
    /// (Live Photo `.MOV`, `IMG_E*` mutation, `.AAE` sidecar, or `/PhotoData/Mutations/` file).
    pub fn lookup(
        &self,
        remote_path: &str,
        content_identifier: Option<&str>,
    ) -> (Option<DateTime<FixedOffset>>, Option<String>) {
        if let Some(cid) = content_identifier {
            if let Some(dt) = self.by_content_id.get(cid) {
                return (Some(*dt), Some(cid.to_string()));
            }
        }
        let stem = normalized_asset_stem(remote_path);
        self.by_stem.get(&stem).cloned().unwrap_or((None, None))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn normalizes_dcim_edits_and_mutations_to_parent_stem() {
        assert_eq!(
            normalized_asset_stem("/DCIM/100APPLE/IMG_4211.HEIC"),
            "100APPLE/IMG_4211"
        );
        assert_eq!(
            normalized_asset_stem("/DCIM/100APPLE/IMG_E4211.HEIC"),
            "100APPLE/IMG_4211"
        );
        assert_eq!(
            normalized_asset_stem("/DCIM/100APPLE/IMG_4211.AAE"),
            "100APPLE/IMG_4211"
        );
        assert_eq!(
            normalized_asset_stem(
                "/PhotoData/Mutations/DCIM/100APPLE/IMG_4211/Adjustments/FullSizeRender.jpg"
            ),
            "100APPLE/IMG_4211"
        );
    }

    #[test]
    fn pairs_live_photo_mov_and_orders_primaries_first() {
        let entries = vec![
            RemoteMediaEntry {
                remote_path: "/DCIM/100APPLE/IMG_1020.AAE".into(),
                file_size: 100,
                remote_mtime: None,
                captured_at: None,
                content_identifier: None,
                asset_type: AssetType::EditSidecar,
            },
            RemoteMediaEntry {
                remote_path: "/DCIM/100APPLE/IMG_1020.MOV".into(),
                file_size: 2000,
                remote_mtime: None,
                captured_at: None,
                content_identifier: Some("CID-1020".into()),
                asset_type: AssetType::Video,
            },
            RemoteMediaEntry {
                remote_path: "/DCIM/100APPLE/IMG_1020.HEIC".into(),
                file_size: 1500,
                remote_mtime: None,
                captured_at: None,
                content_identifier: Some("CID-1020".into()),
                asset_type: AssetType::Photo,
            },
        ];

        let ordered = prepare_grouped_entries(entries);
        assert_eq!(ordered[0].asset_type, AssetType::Photo);
        assert_eq!(ordered[1].asset_type, AssetType::LivePhotoVideo);
        assert_eq!(ordered[2].asset_type, AssetType::EditSidecar);
    }

    #[test]
    fn bundle_index_propagates_original_capture_date_to_edits() {
        let mut idx = BundleMetadataIndex::default();
        let ist = FixedOffset::east_opt(5 * 3600 + 1800).unwrap();
        let captured = ist.with_ymd_and_hms(2025, 4, 18, 22, 10, 0).unwrap();

        idx.record(
            "/DCIM/100APPLE/IMG_4211.HEIC",
            Some(captured),
            Some("CID-4211"),
        );

        let (inherited_dt, inherited_cid) = idx.lookup("/DCIM/100APPLE/IMG_E4211.HEIC", None);
        assert_eq!(inherited_dt, Some(captured));
        assert_eq!(inherited_cid.as_deref(), Some("CID-4211"));

        let (mut_dt, _) = idx.lookup(
            "/PhotoData/Mutations/DCIM/100APPLE/IMG_4211/Adjustments/FullSizeRender.jpg",
            None,
        );
        assert_eq!(mut_dt, Some(captured));
    }
}
