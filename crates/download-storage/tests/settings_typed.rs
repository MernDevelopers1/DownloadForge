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
    assert!(defaults.monitor_clipboard);
    assert!(defaults.browser_integration);
    assert!(defaults.show_complete_dialog);
    assert_eq!(defaults.timeout_seconds, 30);
    assert_eq!(defaults.max_retries, 8);
    assert_eq!(defaults.theme, "dark");
    assert_eq!(defaults.language, "en");
    assert!(defaults.monitored_extensions.contains("MP4"));

    // 2. Default fallback for individual key
    let val = storage
        .get_setting_or_default("connection.max_connections_per_server")
        .expect("get default key");
    assert_eq!(val, "4");
    assert_eq!(
        storage
            .get_setting_or_default("appearance.theme")
            .expect("get theme default"),
        "dark"
    );

    // 3. Save modified typed settings
    let mut modified = defaults.clone();
    modified.max_connections_per_server = 6;
    modified.global_speed_limit_kbps = 1024;
    modified.file_exists_policy = "overwrite".to_string();
    modified.antivirus_enabled = true;
    modified.antivirus_command = "/usr/bin/clamscan".to_string();
    modified.theme = "light".to_string();
    modified.timeout_seconds = 45;
    modified.max_retries = 10;
    modified.category_video_path = "/downloads/video".to_string();
    modified.custom_categories =
        r#"[{"name":"Dev","extensions":["rs","toml"],"folder":"/dev"}]"#.to_string();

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
    assert_eq!(
        storage
            .get_setting_or_default("appearance.theme")
            .expect("get theme"),
        "light"
    );
    assert_eq!(
        storage
            .get_setting_or_default("paths.category.video")
            .expect("get video path"),
        "/downloads/video"
    );

    // 6. Unknown key returns None / not found
    let unknown = storage
        .get_setting("non_existent_key")
        .expect("get unknown");
    assert_eq!(unknown, None);

    // 7. Validation of new keys
    assert!(storage
        .set_typed_setting("appearance.theme", "light")
        .unwrap()
        .is_ok());
    // Phase 13 (P13-0): System follows the OS colour scheme.
    assert!(storage
        .set_typed_setting("appearance.theme", "system")
        .unwrap()
        .is_ok());
    assert!(storage
        .set_typed_setting("appearance.theme", "invalid_theme")
        .unwrap()
        .is_err());
    assert!(storage
        .set_typed_setting("connection.timeout_seconds", "60")
        .unwrap()
        .is_ok());
    assert!(storage
        .set_typed_setting("connection.timeout_seconds", "0")
        .unwrap()
        .is_err());
}
