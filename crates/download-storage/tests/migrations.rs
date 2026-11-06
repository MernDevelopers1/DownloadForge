use download_storage::{DownloadKind, DownloadRecord, SegmentRecord, Storage};
use std::fs;

#[test]
fn test_migration_empty_and_idempotent() {
    let test_dir = std::env::temp_dir().join(format!(
        "df_storage_test_idempotent_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = fs::create_dir_all(&test_dir);
    let db_path = test_dir.join("test.db");

    // Open once (runs migration 1)
    {
        let storage = Storage::open(&db_path).expect("open first time");
        let version: i64 = storage
            .connection()
            .query_row("PRAGMA user_version;", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, 3);
    }

    // Open second time (idempotent, must not fail)
    {
        let storage = Storage::open(&db_path).expect("open second time");
        let version: i64 = storage
            .connection()
            .query_row("PRAGMA user_version;", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, 3);
    }

    let _ = fs::remove_dir_all(&test_dir);
}

#[test]
fn test_migration_from_legacy_table() {
    let test_dir = std::env::temp_dir().join(format!(
        "df_storage_test_legacy_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = fs::create_dir_all(&test_dir);
    let db_path = test_dir.join("legacy.db");

    // 1. Create a legacy table with rows
    {
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE downloads (
                id TEXT PRIMARY KEY,
                url TEXT NOT NULL,
                filename TEXT NOT NULL,
                directory TEXT NOT NULL,
                category TEXT NOT NULL,
                total_bytes INTEGER,
                downloaded_bytes INTEGER DEFAULT 0,
                status TEXT NOT NULL,
                validator TEXT,
                resumable INTEGER DEFAULT 1,
                created_at TEXT NOT NULL,
                completed_at TEXT
            );
            INSERT INTO downloads (id, url, filename, directory, category, status, created_at)
            VALUES ('old-1', 'http://example.com/file', 'file.zip', '/tmp', 'Other', 'complete', '2026-01-01');",
        )
        .unwrap();
    }

    // 2. Open with Storage - should rename old table to downloads_legacy and create new schema
    {
        let storage = Storage::open(&db_path).expect("open with legacy rows");
        let legacy_count: i64 = storage
            .connection()
            .query_row("SELECT count(*) FROM downloads_legacy;", [], |r| r.get(0))
            .unwrap();
        assert_eq!(legacy_count, 1);

        let new_count: i64 = storage
            .connection()
            .query_row("SELECT count(*) FROM downloads;", [], |r| r.get(0))
            .unwrap();
        assert_eq!(new_count, 0);

        let version: i64 = storage
            .connection()
            .query_row("PRAGMA user_version;", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, 3);
    }

    let _ = fs::remove_dir_all(&test_dir);
}

#[test]
fn test_round_trip_40_segments() {
    let mut storage = Storage::open(":memory:").expect("open in-memory");

    let dl = DownloadRecord {
        id: "job-40".to_string(),
        kind: DownloadKind::Plain,
        parent_id: None,
        url: "https://example.com/bigfile.bin".to_string(),
        filename: "bigfile.bin".to_string(),
        directory: "/downloads".to_string(),
        category: "Programs".to_string(),
        connections: 8,
        total_bytes: Some(40 * 1024 * 1024),
        status: "downloading".to_string(),
        validator: Some("\"etag123\"".to_string()),
        ranges: true,
        safe_headers_json: "{\"Accept\":\"*/*\"}".to_string(),
        public_only: true,
        error_code: None,
        error_message: None,
        final_path: None,
        created_at: "2026-11-05T10:00:00Z".to_string(),
        updated_at: "2026-11-05T10:01:00Z".to_string(),
        completed_at: None,
        speed_limit: 0,
        file_exists_policy: None,
        queue_name: None,
    };

    storage.upsert_download(&dl).unwrap();

    let mut segments = Vec::new();
    for i in 0..40 {
        segments.push(SegmentRecord {
            download_id: "job-40".to_string(),
            idx: i,
            start: (i as u64) * 1024 * 1024,
            end: ((i + 1) as u64) * 1024 * 1024 - 1,
            downloaded: 512 * 1024,
            done: false,
        });
    }

    storage.replace_segments("job-40", &segments).unwrap();

    let all = storage.load_all().unwrap();
    assert_eq!(all.len(), 1);
    let (loaded_dl, loaded_segs) = &all[0];
    assert_eq!(loaded_dl, &dl);
    assert_eq!(loaded_segs.len(), 40);
    for (i, seg) in loaded_segs.iter().enumerate().take(40) {
        assert_eq!(seg.idx, i as u32);
        assert_eq!(seg.downloaded, 512 * 1024);
    }
}

#[test]
fn test_cascade_delete() {
    let mut storage = Storage::open(":memory:").expect("open in-memory");

    let dl = DownloadRecord {
        id: "job-cascade".to_string(),
        kind: DownloadKind::Plain,
        parent_id: None,
        url: "https://example.com/file".to_string(),
        filename: "file".to_string(),
        directory: "/tmp".to_string(),
        category: "Other".to_string(),
        connections: 4,
        total_bytes: Some(1000),
        status: "paused".to_string(),
        validator: None,
        ranges: true,
        safe_headers_json: "{}".to_string(),
        public_only: false,
        error_code: None,
        error_message: None,
        final_path: None,
        created_at: "2026-11-05T10:00:00Z".to_string(),
        updated_at: "2026-11-05T10:00:00Z".to_string(),
        completed_at: None,
        speed_limit: 0,
        file_exists_policy: None,
        queue_name: None,
    };
    storage.upsert_download(&dl).unwrap();

    storage
        .replace_segments(
            "job-cascade",
            &[SegmentRecord {
                download_id: "job-cascade".to_string(),
                idx: 0,
                start: 0,
                end: 999,
                downloaded: 500,
                done: false,
            }],
        )
        .unwrap();

    let deleted = storage.delete_download("job-cascade").unwrap();
    assert!(deleted);

    let seg_count: i64 = storage
        .connection()
        .query_row(
            "SELECT count(*) FROM segments WHERE download_id = 'job-cascade';",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(seg_count, 0, "Segments must be deleted via CASCADE");
}

#[test]
fn test_attempts_and_settings() {
    let storage = Storage::open(":memory:").expect("open in-memory");

    // Attempts
    storage
        .record_attempt(&download_storage::AttemptRecord {
            download_id: "job-1".to_string(),
            at: "2026-11-05T11:00:00Z".to_string(),
            code: "HTTP_503".to_string(),
            message: "Service Unavailable".to_string(),
        })
        .unwrap();

    let attempts = storage.load_attempts("job-1").unwrap();
    assert_eq!(attempts.len(), 1);
    assert_eq!(attempts[0].code, "HTTP_503");

    // Settings
    assert_eq!(storage.get_setting("max_connections").unwrap(), None);
    storage.set_setting("max_connections", "16").unwrap();
    assert_eq!(
        storage.get_setting("max_connections").unwrap(),
        Some("16".to_string())
    );
    storage.set_setting("max_connections", "32").unwrap();
    assert_eq!(
        storage.get_setting("max_connections").unwrap(),
        Some("32".to_string())
    );
}
