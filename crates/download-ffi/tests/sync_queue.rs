use download_ffi::*;
use download_testkit::{sha256_hex, Faults, MockServer};
use std::ffi::{c_void, CStr, CString};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

struct Server {
    url: String,
    _rt: tokio::runtime::Runtime,
    _srv: MockServer,
}

fn server(body: Vec<u8>, faults: Faults) -> Server {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let srv = rt.block_on(MockServer::start(body, faults));
    Server {
        url: srv.url.clone(),
        _rt: rt,
        _srv: srv,
    }
}

unsafe extern "C" fn on_progress(d: *const DfProgressData, user: *mut c_void) {
    if d.is_null() || user.is_null() {
        return;
    }
    let counter = unsafe { &*(user as *const AtomicU32) };
    if unsafe { (*d).status } == DF_STATUS_COMPLETE {
        counter.fetch_add(1, Ordering::SeqCst);
    }
}

#[test]
fn test_synchronization_queue_redownloads_on_validator_change() {
    let root = std::env::temp_dir().join(format!("df-sync-queue-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let parts_dir = root.join("parts");
    let dest_dir = root.join("dest");
    std::fs::create_dir_all(&parts_dir).unwrap();
    std::fs::create_dir_all(&dest_dir).unwrap();

    let body_v1 = vec![b'X'; 64 * 1024];
    let body_v2 = vec![b'Y'; 64 * 1024];
    let sha_v1 = sha256_hex(&body_v1);
    let sha_v2 = sha256_hex(&body_v2);

    // After 1 GET (the 1st download), the server changes ETag to "v2" and body to alt_body
    let faults = Faults {
        change_after: Some(1),
        alt_body: Some(Arc::new(body_v2)),
        ..Faults::default()
    };
    let srv = server(body_v1, faults);

    let parts_c = CString::new(parts_dir.to_str().unwrap()).unwrap();
    let dest_c = CString::new(dest_dir.to_str().unwrap()).unwrap();
    let q_name = CString::new("Synchronization queue").unwrap();

    let engine = unsafe { df_engine_create(parts_c.as_ptr()) };
    assert!(!engine.is_null());

    // 1. Create synchronization queue with concurrency 1
    let rc = unsafe { df_queue_create(engine, q_name.as_ptr(), 1) };
    assert_eq!(rc, DF_OK);

    // 2. Add job
    let url_c = CString::new(srv.url.as_str()).unwrap();
    let file_c = CString::new("synced_file.bin").unwrap();
    let mut job_id_buf = [0i8; 64];

    let rc = unsafe {
        df_download_add(
            engine,
            url_c.as_ptr(),
            file_c.as_ptr(),
            dest_c.as_ptr(),
            1,
            job_id_buf.as_mut_ptr(),
            job_id_buf.len() as u32,
        )
    };
    assert_eq!(rc, DF_OK);
    let _job_id_str = unsafe { CStr::from_ptr(job_id_buf.as_ptr()).to_str().unwrap() };

    // No per-job override: a synchronization update must replace the same file even under the
    // default rename policy (Phase 5 needed an explicit "overwrite" here).

    // 3. Assign job to Synchronization queue
    let rc = unsafe { df_queue_add_job(engine, q_name.as_ptr(), job_id_buf.as_ptr()) };
    assert_eq!(rc, DF_OK);

    // Track completed events
    let complete_count = Arc::new(AtomicU32::new(0));

    unsafe {
        df_set_progress_callback(
            engine,
            Some(on_progress),
            Arc::as_ptr(&complete_count) as *mut c_void,
        );
    }

    // Give asynchronous probing a moment to finish
    std::thread::sleep(Duration::from_millis(300));

    // 4. Start queue -> first download of v1
    let rc = unsafe { df_queue_start(engine, q_name.as_ptr()) };
    assert_eq!(rc, DF_OK);

    // Wait for first download to complete
    let deadline = Instant::now() + Duration::from_secs(10);
    while complete_count.load(Ordering::SeqCst) < 1 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(complete_count.load(Ordering::SeqCst), 1);

    // Verify first downloaded file has sha_v1
    let file_path = dest_dir.join("synced_file.bin");
    let downloaded_bytes_v1 = std::fs::read(&file_path).expect("read v1 file");
    assert_eq!(sha256_hex(&downloaded_bytes_v1), sha_v1);

    // 5. Switch server to v2 and trigger sync check
    srv._srv.stats.gets.fetch_add(1, Ordering::SeqCst);
    // The check runs in the background and must return at once (A5.4).
    let t0 = Instant::now();
    let rc = unsafe { df_queue_sync_check(engine, q_name.as_ptr()) };
    assert_eq!(rc, DF_OK);
    assert!(
        t0.elapsed() < Duration::from_millis(100),
        "sync check blocked the caller"
    );

    // 6. Wait for second download (v2) to complete automatically
    let deadline = Instant::now() + Duration::from_secs(10);
    while complete_count.load(Ordering::SeqCst) < 2 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(
        complete_count.load(Ordering::SeqCst),
        2,
        "Expected redownload to complete"
    );

    // 7. Verify updated file has sha_v2
    let downloaded_bytes_v2 = std::fs::read(&file_path).expect("read v2 file");
    assert_eq!(sha256_hex(&downloaded_bytes_v2), sha_v2);
    assert!(
        !dest_dir.join("synced_file (1).bin").exists(),
        "the update went to a renamed copy"
    );

    unsafe {
        df_engine_destroy(engine);
    }
    let _ = std::fs::remove_dir_all(&root);
}
