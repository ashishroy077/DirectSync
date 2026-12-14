use std::process::Command;
use tempfile::TempDir;

#[test]
fn cli_mock_scan_sync_verify_and_history_e2e() {
    let dir = TempDir::new().expect("tempdir");
    let dest = dir.path();
    let bin = env!("CARGO_BIN_EXE_directsync");

    // 1. Scan mock library with date filter
    let scan_out = Command::new(bin)
        .args([
            "scan",
            "--dest",
            dest.to_str().unwrap(),
            "--mock",
            "--after-date",
            "2020-01-01",
        ])
        .output()
        .expect("run directsync scan");
    assert!(
        scan_out.status.success(),
        "scan failed: {}",
        String::from_utf8_lossy(&scan_out.stderr)
    );
    let scan_json: serde_json::Value =
        serde_json::from_slice(&scan_out.stdout).expect("valid scan json");
    assert!(scan_json["pending_files"].as_u64().unwrap_or(0) >= 6);

    // 2. Sync mock library cleanly into temp destination
    let sync_out = Command::new(bin)
        .args(["sync", "--dest", dest.to_str().unwrap(), "--mock"])
        .output()
        .expect("run directsync sync");
    assert!(
        sync_out.status.success(),
        "sync failed: {}",
        String::from_utf8_lossy(&sync_out.stderr)
    );
    let sync_json: serde_json::Value =
        serde_json::from_slice(&sync_out.stdout).expect("valid sync json");
    assert_eq!(sync_json["status"].as_str(), Some("COMPLETED"));
    assert!(sync_json["files_transferred"].as_u64().unwrap_or(0) >= 6);

    // 3. Verify BLAKE3 digests across synced tree
    let verify_out = Command::new(bin)
        .args(["verify", "--dest", dest.to_str().unwrap()])
        .output()
        .expect("run directsync verify");
    assert!(verify_out.status.success());
    let verify_json: serde_json::Value =
        serde_json::from_slice(&verify_out.stdout).expect("valid verify json");
    assert_eq!(
        verify_json["valid_files"],
        verify_json["total_checked"]
    );
    assert_eq!(verify_json["missing_files"].as_array().unwrap().len(), 0);
    assert_eq!(verify_json["corrupted_files"].as_array().unwrap().len(), 0);

    // 4. History shows the completed session
    let db_path = dest.join("directsync.db");
    let history_out = Command::new(bin)
        .args(["history", "--db", db_path.to_str().unwrap(), "--limit", "5"])
        .output()
        .expect("run directsync history");
    assert!(history_out.status.success());
    let hist_text = String::from_utf8_lossy(&history_out.stdout);
    assert!(hist_text.contains("COMPLETED"));
}

#[test]
fn cli_mock_android_scan_sync_verify_e2e() {
    let dir = TempDir::new().expect("tempdir");
    let dest = dir.path();
    let bin = env!("CARGO_BIN_EXE_directsync");

    // 1. Scan mock Android device excluding screenshots (3 assets: JPEG, DNG, MP4; Screenshot PNG skipped)
    let scan_out = Command::new(bin)
        .args([
            "scan",
            "--dest",
            dest.to_str().unwrap(),
            "--mock-android",
            "--exclude-screenshots",
        ])
        .output()
        .expect("run directsync scan --mock-android");
    assert!(
        scan_out.status.success(),
        "android scan failed: {}",
        String::from_utf8_lossy(&scan_out.stderr)
    );
    let scan_json: serde_json::Value =
        serde_json::from_slice(&scan_out.stdout).expect("valid android scan json");
    assert_eq!(scan_json["pending_files"].as_u64(), Some(3));

    // 2. Sync mock Android library
    let sync_out = Command::new(bin)
        .args([
            "sync",
            "--dest",
            dest.to_str().unwrap(),
            "--mock-android",
            "--exclude-screenshots",
            "--extract-motion-photos",
        ])
        .output()
        .expect("run directsync sync --mock-android");
    assert!(
        sync_out.status.success(),
        "android sync failed: {}",
        String::from_utf8_lossy(&sync_out.stderr)
    );
    let sync_json: serde_json::Value =
        serde_json::from_slice(&sync_out.stdout).expect("valid android sync json");
    assert_eq!(sync_json["status"].as_str(), Some("COMPLETED"));
    assert_eq!(sync_json["files_transferred"].as_u64(), Some(3));

    // 3. Verify hashes and check history shows ANDROID_MTP
    let verify_out = Command::new(bin)
        .args(["verify", "--dest", dest.to_str().unwrap()])
        .output()
        .expect("run directsync verify");
    assert!(verify_out.status.success());
    let verify_json: serde_json::Value =
        serde_json::from_slice(&verify_out.stdout).expect("valid verify json");
    assert_eq!(verify_json["valid_files"].as_u64(), Some(3));

    let db_path = dest.join("directsync.db");
    let history_out = Command::new(bin)
        .args(["history", "--db", db_path.to_str().unwrap(), "--limit", "5"])
        .output()
        .expect("run directsync history");
    assert!(history_out.status.success());
    let hist_text = String::from_utf8_lossy(&history_out.stdout);
    assert!(hist_text.contains("ANDROID_MTP"));
}
