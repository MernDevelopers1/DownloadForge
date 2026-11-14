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

/// P7 review: upgrading a real Phase 6 database (user_version 2, kind CHECK without the new
/// kinds) keeps every download, segment and queue item, accepts the new kinds, and leaves
/// foreign keys on. The table rebuild runs in one transaction, so an interrupted upgrade
/// cannot lose the downloads table.
#[test]
fn test_migration_v2_to_v3_keeps_data_and_accepts_new_kinds() {
    let dir = std::env::temp_dir().join(format!("df_storage_v2_v3_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let db = dir.join("downloads.db");
    {
        let c = rusqlite::Connection::open(&db).unwrap();
        c.execute_batch(
            "CREATE TABLE downloads (
                id TEXT PRIMARY KEY, kind TEXT CHECK(kind IN ('plain','adaptive','sabr')),
                parent_id TEXT NULL, url TEXT NOT NULL, filename TEXT NOT NULL, directory TEXT NOT NULL,
                category TEXT NOT NULL, connections INT NOT NULL, total_bytes INT NULL, status TEXT NOT NULL,
                validator TEXT NULL, ranges INT NOT NULL DEFAULT 1, safe_headers_json TEXT NOT NULL DEFAULT '{}',
                public_only INT NOT NULL DEFAULT 0, error_code TEXT NULL, error_message TEXT NULL,
                final_path TEXT NULL, created_at TEXT NOT NULL, updated_at TEXT NOT NULL, completed_at TEXT NULL,
                speed_limit INT NOT NULL DEFAULT 0, file_exists_policy TEXT NULL, queue_name TEXT NULL);
             CREATE TABLE segments (download_id TEXT NOT NULL REFERENCES downloads(id) ON DELETE CASCADE,
                idx INT NOT NULL, start INT NOT NULL, end INT NOT NULL, downloaded INT NOT NULL DEFAULT 0,
                done INT NOT NULL DEFAULT 0, PRIMARY KEY(download_id, idx));
             CREATE TABLE attempts (download_id TEXT NOT NULL, at TEXT NOT NULL, code TEXT NOT NULL, message TEXT NOT NULL);
             CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE site_credentials (pattern TEXT PRIMARY KEY, username TEXT NOT NULL, password TEXT NOT NULL,
                custom_headers_json TEXT, updated_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP);
             CREATE TABLE queues (name TEXT PRIMARY KEY, schedule_type INT NOT NULL DEFAULT 0, start_time_secs INT,
                stop_time_secs INT, days_mask INT NOT NULL DEFAULT 127, max_simultaneous INT NOT NULL DEFAULT 1,
                retry_count INT NOT NULL DEFAULT 0, power_action INT NOT NULL DEFAULT 0, is_sync INT NOT NULL DEFAULT 0,
                sync_interval_secs INT NOT NULL DEFAULT 300, is_running INT NOT NULL DEFAULT 0,
                created_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP);
             CREATE TABLE queue_items (queue_name TEXT NOT NULL REFERENCES queues(name) ON DELETE CASCADE,
                job_id TEXT NOT NULL REFERENCES downloads(id) ON DELETE CASCADE, position INT NOT NULL,
                PRIMARY KEY(queue_name, job_id));
             INSERT INTO downloads (id, kind, url, filename, directory, category, connections, status, public_only,
                created_at, updated_at, speed_limit, queue_name)
                VALUES ('job-1', 'plain', 'https://example.com/a.iso', 'a.iso', '/d', 'Programs', 8, 'paused', 1,
                        't0', 't1', 512, 'Main');
             INSERT INTO segments VALUES ('job-1', 0, 0, 99, 50, 0), ('job-1', 1, 100, 199, 100, 1);
             INSERT INTO queues (name) VALUES ('Main');
             INSERT INTO queue_items VALUES ('Main', 'job-1', 0);
             PRAGMA user_version = 2;",
        )
        .unwrap();
    }

    let st = Storage::open(&db).expect("upgrade from v2");
    let c = st.connection();
    assert_eq!(
        c.query_row("PRAGMA user_version;", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        3
    );
    assert_eq!(
        c.query_row("PRAGMA foreign_keys;", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
    let rec = st.get_download("job-1").unwrap().expect("download kept");
    assert_eq!(
        (rec.status.as_str(), rec.public_only, rec.speed_limit),
        ("paused", true, 512)
    );
    assert_eq!(rec.queue_name.as_deref(), Some("Main"));
    let segs: i64 = c
        .query_row(
            "SELECT count(*) FROM segments WHERE download_id='job-1'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let items: i64 = c
        .query_row("SELECT count(*) FROM queue_items", [], |r| r.get(0))
        .unwrap();
    assert_eq!((segs, items), (2, 1), "segments or queue items lost");
    assert!(
        c.query_row(
            "SELECT count(*) FROM sqlite_master WHERE name='downloads_new'",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap()
            == 0
    );

    let mut ftp = rec.clone();
    ftp.id = "job-ftp".into();
    ftp.kind = DownloadKind::Ftp;
    ftp.queue_name = None;
    st.upsert_download(&ftp)
        .expect("new kinds accepted after the upgrade");
    // Foreign keys still point at the rebuilt table: deleting the job cascades.
    st.delete_download("job-1").unwrap();
    let segs: i64 = c
        .query_row("SELECT count(*) FROM segments", [], |r| r.get(0))
        .unwrap();
    assert_eq!(segs, 0, "segments not cascaded after the rebuild");
    drop(st);
    let _ = fs::remove_dir_all(&dir);
}

/// Phase 12 review (F-D): a database from before the `resolved_sources.format` column keeps its
/// resolver jobs (format = best) and stores a chosen format after the upgrade.
#[test]
fn test_resolved_sources_gain_a_format_column() {
    let dir = std::env::temp_dir().join(format!("df_storage_rs_fmt_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let db = dir.join("downloads.db");
    {
        let st = Storage::open(&db).unwrap();
        st.connection()
            .execute_batch(
                "INSERT INTO downloads (id, kind, url, filename, directory, category, connections,
                    status, created_at, updated_at)
                 VALUES ('job-1', 'plain', 'https://video.example/w', '', '/d', 'Video', 1,
                    'probing', 't0', 't0');
                 ALTER TABLE resolved_sources DROP COLUMN format;
                 INSERT INTO resolved_sources (job_id, page_url) VALUES ('job-1', 'https://video.example/w');",
            )
            .unwrap();
    }
    let st = Storage::open(&db).expect("upgrade");
    assert_eq!(
        st.resolved_source("job-1").unwrap().as_deref(),
        Some("https://video.example/w")
    );
    assert_eq!(st.resolved_format("job-1").unwrap(), None);
    st.set_resolved_source(
        "job-1",
        "https://video.example/w",
        Some("bv*[height<=720]+ba/b"),
    )
    .unwrap();
    assert_eq!(
        st.resolved_format("job-1").unwrap().as_deref(),
        Some("bv*[height<=720]+ba/b")
    );
    st.set_resolved_source("job-1", "https://video.example/w", None)
        .unwrap();
    assert_eq!(st.resolved_format("job-1").unwrap(), None);
}
