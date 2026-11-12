//! The engine log (Phase 11 replaced every `eprintln!` with `tracing`) must actually be written:
//! review 2026-11-12 found `init_logging` had no caller, so every engine error vanished (a YouTube
//! add failed with only "engine error code -3"). Own test binary: the logger is process-wide.
use download_ffi::*;
use std::ffi::CString;
use std::os::raw::c_char;

#[test]
fn engine_errors_reach_the_log_file_without_secrets() {
    let root = std::env::temp_dir().join(format!("df_logging_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let parts = CString::new(root.join("parts").to_str().unwrap()).unwrap();
    let handle = unsafe { df_engine_create(parts.as_ptr()) };
    assert!(!handle.is_null());

    let bad = CString::new("{not json").unwrap();
    let dir = CString::new(root.join("out").to_str().unwrap()).unwrap();
    let mut id = [0 as c_char; 64];
    let rc = unsafe {
        df_download_add_sabr(
            handle,
            bad.as_ptr(),
            std::ptr::null(),
            dir.as_ptr(),
            std::ptr::null(),
            id.as_mut_ptr(),
            64,
        )
    };
    assert_eq!(rc, DF_ERR_ENGINE);
    tracing::warn!("probe https://user:hunter2@cdn.example.com/v.mp4?token=abc123 end");
    tracing::info!("info-level line {} {:?}", 42, vec![1, 2]);
    unsafe { df_engine_destroy(handle) };

    let log = std::fs::read_to_string(root.join("logs/downloadforge.log"))
        .expect("no engine log written");
    assert!(
        log.contains("Failed to parse SABR session JSON"),
        "engine error missing from the log:\n{log}"
    );
    assert!(log.contains("cdn.example.com"), "{log}");
    assert!(
        log.contains("info-level line 42 [1, 2]"),
        "INFO events must be written:\n{log}"
    );
    assert!(
        !log.contains("hunter2") && !log.contains("abc123"),
        "secret written to the log:\n{log}"
    );
    let _ = std::fs::remove_dir_all(&root);
}
