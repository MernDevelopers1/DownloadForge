//! A5.16: "the queue advances" must be proved by an FFI-level test where real
//! downloads from download-testkit finish and the next queued job starts.
//! Calling on_job_completed directly in a test does not count.

use download_ffi::*;
use download_testkit::{fixture, Faults, MockServer};
use std::ffi::{c_void, CStr, CString};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

struct Server {
    url: String,
    _rt: tokio::runtime::Runtime,
    _srv: MockServer,
}

fn server(body: Vec<u8>) -> Server {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let srv = rt.block_on(MockServer::start(body, Faults::default()));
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
    let counter = &*(user as *const AtomicU32);
    if (*d).status == DF_STATUS_COMPLETE {
        counter.fetch_add(1, Ordering::SeqCst);
    }
}

#[test]
fn test_queue_advances_on_real_completion_e2e() {
    let srv = server(fixture(64 * 1024));
    let root = std::env::temp_dir().join(format!("df-queue-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let parts_dir = root.join("parts");
    let out_dir = root.join("out");
    std::fs::create_dir_all(&out_dir).unwrap();

    let parts_c = CString::new(parts_dir.to_str().unwrap()).unwrap();
    let handle = unsafe { df_engine_create(parts_c.as_ptr()) };
    assert!(!handle.is_null());

    let complete_count = Arc::new(AtomicU32::new(0));
    unsafe {
        df_set_progress_callback(
            handle,
            Some(on_progress),
            Arc::as_ptr(&complete_count) as *mut c_void,
        );
    }

    // 1. Create a queue with concurrency limit 1
    let q_name = CString::new("E2EQueue").unwrap();
    let rc = unsafe { df_queue_create(handle, q_name.as_ptr(), 1) };
    assert_eq!(rc, DF_OK);

    // 2. Add 3 distinct jobs to the engine and queue
    for i in 1..=3 {
        let url = CString::new(format!("{}/file{}.bin", srv.url, i)).unwrap();
        let fname = CString::new(format!("file{}.bin", i)).unwrap();
        let dir = CString::new(out_dir.to_str().unwrap()).unwrap();
        let mut out_id = [0i8; 64];

        let rc = unsafe {
            df_download_add(
                handle,
                url.as_ptr(),
                fname.as_ptr(),
                dir.as_ptr(),
                1,
                out_id.as_mut_ptr(),
                out_id.len() as u32,
            )
        };
        assert_eq!(rc, DF_OK);
        let id_str = unsafe {
            CStr::from_ptr(out_id.as_ptr())
                .to_str()
                .unwrap()
                .to_string()
        };
        let id_c = CString::new(id_str.clone()).unwrap();

        let rc = unsafe { df_queue_add_job(handle, q_name.as_ptr(), id_c.as_ptr()) };
        assert_eq!(rc, DF_OK);
    }

    // Give asynchronous probing a moment to finish
    std::thread::sleep(Duration::from_millis(300));

    // 3. Start the queue
    let rc = unsafe { df_queue_start(handle, q_name.as_ptr()) };
    assert_eq!(rc, DF_OK);

    // 4. Wait for all 3 jobs to complete sequentially via queue advancement
    let start_time = Instant::now();
    while complete_count.load(Ordering::SeqCst) < 3 {
        if start_time.elapsed() > Duration::from_secs(4) {
            // Test fails here before queue advancement is implemented!
            panic!(
                "Timed out waiting for queue to advance: completed {} / 3",
                complete_count.load(Ordering::SeqCst)
            );
        }
        std::thread::sleep(Duration::from_millis(50));
    }

    assert_eq!(complete_count.load(Ordering::SeqCst), 3);

    unsafe {
        df_engine_destroy(handle);
    }
    let _ = std::fs::remove_dir_all(&root);
}
