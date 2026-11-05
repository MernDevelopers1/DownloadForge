use download_storage::Storage;
use std::fs;

#[test]
fn test_typed_settings_defaults_and_round_trip() {
    let test_dir = std::env::temp_dir().join(format!(
        "df_storage_test_settings_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = fs::create_dir_all(&test_dir);
    let db_path = test_dir.join("test.db");
    let storage = Storage::open(&db_path).expect("open storage");

    // 1. Defaults when nothing in db
    let defaults = storage.get_typed_settings().expect("get defaults");
    assert_eq!(defaults.max_connections_per_download, 8);
    assert_eq!(defaults.max_connections_per_server, 4);
    assert_eq!(defaults.global_speed_limit_kbps, 0);
    assert_eq!(defaults.file_exists_policy, "rename");
    assert_eq!(defaults.monitor_clipboard, true);

    // 2. Default fallback for individual key
    let val = storage
        .get_setting_or_default("connection.max_connections_per_server")
        .expect("get default key");
    assert_eq!(val, "4");

    // 3. Save modified typed settings
    let mut modified = defaults.clone();
    modified.max_connections_per_server = 6;
    modified.global_speed_limit_kbps = 1024;
    modified.file_exists_policy = "overwrite".to_string();
    modified.antivirus_enabled = true;
    modified.antivirus_command = "/usr/bin/clamscan".to_string();

    storage
        .save_typed_settings(&modified)
        .expect("save modified");

    // 4. Read back and verify persistence
    let loaded = storage.get_typed_settings().expect("get loaded");
    assert_eq!(loaded, modified);

    // 5. Individual key read back
    let key_val = storage
        .get_setting_or_default("connection.max_connections_per_server")
        .expect("get updated key");
    assert_eq!(key_val, "6");

    // 6. Unknown key returns None / not found
    let unknown = storage
        .get_setting("non_existent_key")
        .expect("get unknown");
    assert_eq!(unknown, None);
}
