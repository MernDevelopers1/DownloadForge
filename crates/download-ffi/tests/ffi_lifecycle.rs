//! P0-D1..D5: C-ABI lifecycle tests driven through the exported functions, as the Qt app does.

use download_ffi::*;
use download_testkit::{fixture, sha256_hex, Faults, MockServer};
use std::ffi::{c_void, CStr, CString};
use std::os::raw::c_char;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
struct Ev {
    job: String,
    status: i32,
    downloaded: u64,
    code: Option<String>,
}

type Log = Mutex<Vec<Ev>>;

unsafe extern "C" fn on_progress(d: *const DfProgressData, user: *mut c_void) {
    let d = &*d;
    let log = &*(user as *const Log);
    let s =
        |p: *const c_char| (!p.is_null()).then(|| CStr::from_ptr(p).to_string_lossy().into_owned());
    log.lock().unwrap().push(Ev {
        job: s(d.job_id).unwrap_or_default(),
        status: d.status,
        downloaded: d.downloaded_bytes,
        code: s(d.error_code),
    });
}

/// Runs a mock server on its own runtime thread (the FFI owns a separate runtime).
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

struct Fixture {
    handle: DfEngineHandle,
    log: &'static Log,
    out: std::path::PathBuf,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("df-ffi-{}-{}", std::process::id(), name));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("out")).unwrap();
        let parts = CString::new(root.join("parts").to_str().unwrap()).unwrap();
        let log: &'static Log = Box::leak(Box::new(Mutex::new(Vec::new())));
        let handle = unsafe { df_engine_create(parts.as_ptr()) };
        assert!(!handle.is_null());
        unsafe {
            df_set_progress_callback(handle, Some(on_progress), log as *const Log as *mut c_void)
        };
        Fixture {
            handle,
            log,
            out: root.join("out"),
        }
    }

    fn add(&self, url: &str, conns: u32) -> String {
        let url = CString::new(url).unwrap();
        let dir = CString::new(self.out.to_str().unwrap()).unwrap();
        let name = CString::new("fixture.bin").unwrap();
        let mut id = [0 as c_char; 64];
        let rc = unsafe {
            df_download_add(
                self.handle,
                url.as_ptr(),
                name.as_ptr(),
                dir.as_ptr(),
                conns,
                id.as_mut_ptr(),
                64,
            )
        };
        assert_eq!(rc, DF_OK);
        unsafe { CStr::from_ptr(id.as_ptr()) }
            .to_str()
            .unwrap()
            .to_string()
    }

    fn call(&self, f: unsafe extern "C" fn(DfEngineHandle, *const c_char) -> i32, id: &str) -> i32 {
        let id = CString::new(id).unwrap();
        unsafe { f(self.handle, id.as_ptr()) }
    }

    fn wait_for(&self, id: &str, status: i32, timeout: Duration) -> Ev {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(e) = self
                .log
                .lock()
                .unwrap()
                .iter()
                .rev()
                .find(|e| e.job == id && e.status == status)
            {
                return e.clone();
            }
            assert!(
                Instant::now() < deadline,
                "timed out waiting for status {status}; log: {:?}",
                self.statuses(id)
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn statuses(&self, id: &str) -> Vec<i32> {
        let mut v: Vec<i32> = self
            .log
            .lock()
            .unwrap()
            .iter()
            .filter(|e| e.job == id)
            .map(|e| e.status)
            .collect();
        v.dedup();
        v
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        unsafe { df_engine_destroy(self.handle) };
        let _ = std::fs::remove_dir_all(self.out.parent().unwrap());
    }
}

#[test]
fn abi_version_is_3() {
    assert_eq!(df_abi_version(), 3);
}

/// D1: `add` must return immediately even when the server never answers the probe.
#[test]
fn add_never_blocks_on_a_hanging_server() {
    let blackhole = std::net::TcpListener::bind("127.0.0.1:0").unwrap(); // accepts, never responds
    let url = format!("http://{}/never", blackhole.local_addr().unwrap());
    let f = Fixture::new("hang");
    let t = Instant::now();
    let id = f.add(&url, 8);
    assert!(
        t.elapsed() < Duration::from_millis(200),
        "add blocked for {:?}",
        t.elapsed()
    );
    f.wait_for(&id, DF_STATUS_PROBING, Duration::from_secs(2));
    // Start while probing, then stop: reported as stopped without ever downloading.
    assert_eq!(f.call(df_download_start, &id), DF_OK);
    assert_eq!(f.call(df_download_stop, &id), DF_OK);
    f.wait_for(&id, DF_STATUS_CANCELLED, Duration::from_secs(2));
}

/// Start can be called before the probe finishes; the file arrives byte-exact.
#[test]
fn start_before_probe_completes_and_file_is_exact() {
    let body = fixture(3 * 1024 * 1024);
    let srv = server(body.clone(), Faults::default());
    let f = Fixture::new("exact");
    let id = f.add(&srv.url, 8);
    assert_eq!(f.call(df_download_start, &id), DF_OK);
    f.wait_for(&id, DF_STATUS_COMPLETE, Duration::from_secs(30));
    let data = std::fs::read(f.out.join("fixture.bin")).unwrap();
    assert_eq!(sha256_hex(&data), sha256_hex(&body));
    assert!(!f.statuses(&id).contains(&DF_STATUS_ERROR));
}

/// D2 + resume: a second start while running is rejected; pause followed immediately by start
/// resumes once the first run has released its files, and the result is exact.
#[test]
fn double_start_rejected_and_quick_resume_works() {
    let body = fixture(8 * 1024 * 1024);
    let srv = server(
        body.clone(),
        Faults {
            throttle_per_64k: Some(Duration::from_millis(40)),
            ..Default::default()
        },
    );
    let f = Fixture::new("resume");
    let id = f.add(&srv.url, 4);
    assert_eq!(f.call(df_download_start, &id), DF_OK);
    f.wait_for(&id, DF_STATUS_DOWNLOADING, Duration::from_secs(10));
    assert_eq!(f.call(df_download_start, &id), DF_ERR_ALREADY_RUNNING);

    assert_eq!(f.call(df_download_pause, &id), DF_OK);
    assert_eq!(f.call(df_download_start, &id), DF_OK); // queued behind the winding-down run
    let paused = f.wait_for(&id, DF_STATUS_PAUSED, Duration::from_secs(10));
    assert!(
        paused.downloaded > 0,
        "D5: pause event must carry real progress"
    );
    f.wait_for(&id, DF_STATUS_COMPLETE, Duration::from_secs(60));
    let data = std::fs::read(f.out.join("fixture.bin")).unwrap();
    assert_eq!(sha256_hex(&data), sha256_hex(&body));
}

/// D3: probe failures surface as ERROR with a stable code; start re-probes.
#[test]
fn probe_error_carries_code_and_start_retries() {
    let srv = server(
        fixture(10),
        Faults {
            fail_status: Some(404),
            head_status: Some(404),
            ..Default::default()
        },
    );
    let f = Fixture::new("404");
    let id = f.add(&srv.url, 4);
    let err = f.wait_for(&id, DF_STATUS_ERROR, Duration::from_secs(10));
    assert_eq!(err.code.as_deref(), Some("HTTP_404"));
    let errors_before = f
        .log
        .lock()
        .unwrap()
        .iter()
        .filter(|e| e.job == id && e.status == DF_STATUS_ERROR)
        .count();
    assert_eq!(f.call(df_download_start, &id), DF_OK);
    let deadline = Instant::now() + Duration::from_secs(10);
    while f
        .log
        .lock()
        .unwrap()
        .iter()
        .filter(|e| e.job == id && e.status == DF_STATUS_ERROR)
        .count()
        == errors_before
    {
        assert!(
            Instant::now() < deadline,
            "start after a failed probe must probe again"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// E2/E3 support: stop_all and remove clean up parts.
#[test]
fn stop_all_and_remove() {
    let body = fixture(8 * 1024 * 1024);
    let srv = server(
        body,
        Faults {
            throttle_per_64k: Some(Duration::from_millis(40)),
            ..Default::default()
        },
    );
    let f = Fixture::new("stopall");
    let a = f.add(&srv.url, 4);
    let b = f.add(&srv.url, 4);
    f.call(df_download_start, &a);
    f.call(df_download_start, &b);
    f.wait_for(&a, DF_STATUS_DOWNLOADING, Duration::from_secs(10));
    f.wait_for(&b, DF_STATUS_DOWNLOADING, Duration::from_secs(10));
    assert_eq!(unsafe { df_download_stop_all(f.handle) }, 2);
    f.wait_for(&a, DF_STATUS_CANCELLED, Duration::from_secs(10));
    f.wait_for(&b, DF_STATUS_CANCELLED, Duration::from_secs(10));

    assert_eq!(f.call(df_download_remove, &a), DF_OK);
    let parts = f.out.parent().unwrap().join("parts").join(&a);
    let deadline = Instant::now() + Duration::from_secs(10);
    while parts.exists() {
        assert!(
            Instant::now() < deadline,
            "parts of removed job not deleted"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(f.call(df_download_start, &a), DF_ERR_NOT_FOUND);
}

#[test]
fn test_df_download_list_and_restart() {
    let payload = fixture(256 * 1024);
    let srv = server(payload, Faults::default());
    let f = Fixture::new("list_restart");

    let job_id = f.add(&srv.url, 4);
    f.wait_for(&job_id, DF_STATUS_QUEUED, Duration::from_secs(5));

    // Set category
    let cat = CString::new("Music").unwrap();
    let c_id = CString::new(job_id.clone()).unwrap();
    unsafe {
        assert_eq!(
            df_download_set_category(f.handle, c_id.as_ptr(), cat.as_ptr()),
            DF_OK
        );
    }

    // List downloads
    let mut list: *mut DfJobInfo = std::ptr::null_mut();
    let mut count: u32 = 0;
    unsafe {
        assert_eq!(df_download_list(f.handle, &mut list, &mut count), DF_OK);
        assert_eq!(count, 1);
        let item = &*list;
        let item_id = CStr::from_ptr(item.id).to_str().unwrap();
        let item_cat = CStr::from_ptr(item.category).to_str().unwrap();
        assert_eq!(item_id, job_id);
        assert_eq!(item_cat, "Music");
        df_download_list_free(list, count);
    }

    let parts_path = f.out.parent().unwrap().join("parts");
    let c_parts = CString::new(parts_path.to_str().unwrap()).unwrap();

    // Destroy engine, simulate restart
    let handle1 = f.handle;
    let _ = f.out.clone(); // keep out alive
    unsafe { df_engine_destroy(handle1) };
    std::mem::forget(f);

    // Second engine instance on same parts dir -> recovery loads the job
    let handle2 = unsafe { df_engine_create(c_parts.as_ptr()) };
    assert!(!handle2.is_null());

    let mut list2: *mut DfJobInfo = std::ptr::null_mut();
    let mut count2: u32 = 0;
    unsafe {
        assert_eq!(df_download_list(handle2, &mut list2, &mut count2), DF_OK);
        assert_eq!(count2, 1);
        let item = &*list2;
        let item_id = CStr::from_ptr(item.id).to_str().unwrap();
        assert_eq!(item_id, job_id);
        df_download_list_free(list2, count2);

        // Remove download and verify list is empty
        assert_eq!(df_download_remove(handle2, c_id.as_ptr()), DF_OK);
        let mut list3: *mut DfJobInfo = std::ptr::null_mut();
        let mut count3: u32 = 0;
        assert_eq!(df_download_list(handle2, &mut list3, &mut count3), DF_OK);
        assert_eq!(count3, 0);
        df_download_list_free(list3, count3);

        df_engine_destroy(handle2);
    }
}

fn media_fixtures() -> (Vec<u8>, Vec<u8>) {
    let tmp = std::env::temp_dir().join(format!("df_media_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&tmp);
    let v_path = tmp.join("v.mp4");
    let a_path = tmp.join("a.m4a");

    let _ = std::process::Command::new("ffmpeg")
        .args([
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc=duration=10:size=1280x720:rate=30",
            "-c:v",
            "libx264",
            v_path.to_str().unwrap(),
        ])
        .output();
    let _ = std::process::Command::new("ffmpeg")
        .args([
            "-y",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=1000:duration=10",
            "-c:a",
            "aac",
            a_path.to_str().unwrap(),
        ])
        .output();

    let v = std::fs::read(&v_path).expect("read v.mp4");
    let a = std::fs::read(&a_path).expect("read a.m4a");
    let _ = std::fs::remove_dir_all(&tmp);
    (v, a)
}

#[test]
fn test_adaptive_persistence_recovery_and_mux() {
    let (v_data, a_data) = media_fixtures();
    let v_srv = server(
        v_data,
        Faults {
            throttle_per_64k: Some(Duration::from_millis(500)),
            ..Default::default()
        },
    );
    let a_srv = server(
        a_data,
        Faults {
            throttle_per_64k: Some(Duration::from_millis(500)),
            ..Default::default()
        },
    );

    let f = Fixture::new("adaptive_rec");
    let c_vurl = CString::new(v_srv.url.as_str()).unwrap();
    let c_aurl = CString::new(a_srv.url.as_str()).unwrap();
    let c_fname = CString::new("muxed_output.mp4").unwrap();
    let c_dest = CString::new(f.out.to_str().unwrap()).unwrap();
    let mut job_id_buf = [0 as c_char; 64];

    unsafe {
        assert_eq!(
            df_download_add_adaptive(
                f.handle,
                c_vurl.as_ptr(),
                c_aurl.as_ptr(),
                c_fname.as_ptr(),
                c_dest.as_ptr(),
                2,
                job_id_buf.as_mut_ptr(),
                job_id_buf.len() as u32,
            ),
            DF_OK
        );
    }
    let job_id = unsafe { CStr::from_ptr(job_id_buf.as_ptr()).to_str().unwrap() }.to_string();

    // Start downloading and wait until in-flight
    f.call(df_download_start, &job_id);
    f.wait_for(&job_id, DF_STATUS_DOWNLOADING, Duration::from_secs(10));

    let parts_path = f.out.parent().unwrap().join("parts");
    let c_parts = CString::new(parts_path.to_str().unwrap()).unwrap();

    // Simulate crash / restart mid-transfer
    let handle1 = f.handle;
    let out_dir = f.out.clone();
    unsafe { df_engine_destroy(handle1) };
    std::mem::forget(f);

    // Recreate engine: recovery must rebuild JobKind::Adaptive
    let handle2 = unsafe { df_engine_create(c_parts.as_ptr()) };
    assert!(!handle2.is_null());

    // df_download_list must return the parent adaptive download, not child rows!
    let mut list: *mut DfJobInfo = std::ptr::null_mut();
    let mut count: u32 = 0;
    unsafe {
        assert_eq!(df_download_list(handle2, &mut list, &mut count), DF_OK);
        assert_eq!(
            count, 1,
            "Expected only 1 parent download in df_download_list"
        );
        let item = &*list;
        let item_id = CStr::from_ptr(item.id).to_str().unwrap();
        assert_eq!(item_id, job_id);
        df_download_list_free(list, count);
    }

    // Set callback on handle2
    let log: &'static Log = Box::leak(Box::new(Mutex::new(Vec::new())));
    unsafe {
        df_set_progress_callback(handle2, Some(on_progress), log as *const Log as *mut c_void);
    }

    // Resume the download on handle2
    let c_jid = CString::new(job_id.clone()).unwrap();
    unsafe {
        assert_eq!(df_download_start(handle2, c_jid.as_ptr()), DF_OK);
    }

    // Wait for completion (which includes muxing)
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        if Instant::now() >= deadline {
            let entries = log.lock().unwrap().clone();
            panic!(
                "Adaptive resume timed out waiting for complete; logged entries: {:?}",
                entries
            );
        }
        let has_complete = log
            .lock()
            .unwrap()
            .iter()
            .any(|e| e.job == job_id && e.status == DF_STATUS_COMPLETE);
        if has_complete {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }

    // Exactly one muxed output file must exist in out_dir
    let final_files: Vec<_> = std::fs::read_dir(&out_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().is_some_and(|ext| ext == "mp4"))
        .collect();
    assert_eq!(
        final_files.len(),
        1,
        "Expected exactly 1 muxed mp4 output file"
    );

    unsafe {
        df_engine_destroy(handle2);
    }
}

#[test]
fn test_sabr_persistence_recovers_as_session_expired() {
    let f = Fixture::new("sabr_rec");
    let valid_sabr_json = r#"{
        "videoId": "dQw4w9WgXcQ",
        "serverAbrStreamingUrl": "https://rr1---sn-dummy.googlevideo.com/videoplayback?sabr=1",
        "videoPlaybackUstreamerConfig": "ZHVtbXlfdXN0cmVhbWVyX2NvbmZpZ3VyYXRpb25fcGF5bG9hZA==",
        "audioItag": 140,
        "videoItag": 137,
        "formats": [
            {
                "itag": 140,
                "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"",
                "contentLength": "3456789",
                "approxDurationMs": "212000"
            },
            {
                "itag": 137,
                "mimeType": "video/mp4; codecs=\"avc1.640028\"",
                "contentLength": "12345678",
                "approxDurationMs": "212000",
                "width": 1920,
                "height": 1080,
                "fps": 30
            }
        ]
    }"#;
    let c_sabr = CString::new(valid_sabr_json).unwrap();
    let c_fname = CString::new("sabr_video.mp4").unwrap();
    let c_dest = CString::new(f.out.to_str().unwrap()).unwrap();
    let mut job_id_buf = [0 as c_char; 64];

    unsafe {
        assert_eq!(
            df_download_add_sabr(
                f.handle,
                c_sabr.as_ptr(),
                c_fname.as_ptr(),
                c_dest.as_ptr(),
                std::ptr::null(),
                job_id_buf.as_mut_ptr(),
                job_id_buf.len() as u32,
            ),
            DF_OK
        );
    }
    let job_id = unsafe { CStr::from_ptr(job_id_buf.as_ptr()).to_str().unwrap() }.to_string();

    let parts_path = f.out.parent().unwrap().join("parts");
    let c_parts = CString::new(parts_path.to_str().unwrap()).unwrap();

    // Destroy engine, simulate restart
    let handle1 = f.handle;
    unsafe { df_engine_destroy(handle1) };
    std::mem::forget(f);

    // Recreate engine: recovery must load SABR as SESSION_EXPIRED
    let handle2 = unsafe { df_engine_create(c_parts.as_ptr()) };
    assert!(!handle2.is_null());

    let mut list: *mut DfJobInfo = std::ptr::null_mut();
    let mut count: u32 = 0;
    unsafe {
        assert_eq!(df_download_list(handle2, &mut list, &mut count), DF_OK);
        assert_eq!(count, 1);
        let item = &*list;
        let item_id = CStr::from_ptr(item.id).to_str().unwrap();
        assert_eq!(item_id, job_id);
        assert_eq!(item.status, DF_STATUS_ERROR);
        assert!(!item.error_code.is_null());
        assert_eq!(
            CStr::from_ptr(item.error_code).to_str().unwrap(),
            "SESSION_EXPIRED"
        );
        df_download_list_free(list, count);

        df_engine_destroy(handle2);
    }
}

#[test]
fn test_storage_failure_surfaces_via_api() {
    let base = std::env::temp_dir().join(format!("df_ro_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&base, std::fs::Permissions::from_mode(0o444)).unwrap();
    }

    let parts_dir = base.join("unwritable_parts");
    let c_parts = CString::new(parts_dir.to_str().unwrap()).unwrap();

    let handle = unsafe { df_engine_create(c_parts.as_ptr()) };
    assert!(!handle.is_null());

    let mut err_buf = [0 as c_char; 256];
    let res =
        unsafe { df_engine_storage_error(handle, err_buf.as_mut_ptr(), err_buf.len() as u32) };
    assert_eq!(res, 1, "Expected storage error to be reported");
    let err_str = unsafe { CStr::from_ptr(err_buf.as_ptr()).to_str().unwrap() };
    assert!(
        !err_str.is_empty(),
        "Expected non-empty storage error message"
    );

    unsafe { df_engine_destroy(handle) };

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&base, std::fs::Permissions::from_mode(0o777));
    }
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn test_error_catalogue_messages() {
    use std::ffi::CStr;
    use std::ffi::CString;

    let codes = [
        ("SESSION_EXPIRED", "expired"),
        ("DATABASE", "database"),
        ("ENGINE_DB", "database"),
        ("NOT_FOUND", "not found"),
        ("INTEGRITY", "checksum"),
    ];

    for (code, expected_substr) in codes {
        let c_code = CString::new(code).unwrap();
        let ptr = unsafe { df_error_catalog_message(c_code.as_ptr()) };
        assert!(!ptr.is_null(), "Expected catalog message for {}", code);
        let msg = unsafe { CStr::from_ptr(ptr).to_str().unwrap() };
        assert!(
            msg.to_lowercase().contains(expected_substr),
            "Message for {} was '{}', expected to contain '{}'",
            code,
            msg,
            expected_substr
        );
    }

    let invalid = CString::new("NON_EXISTENT_CODE").unwrap();
    let ptr = unsafe { df_error_catalog_message(invalid.as_ptr()) };
    assert!(ptr.is_null(), "Expected NULL for unknown error code");
}
