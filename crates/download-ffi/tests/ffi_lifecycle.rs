//! P0-D1..D5: C-ABI lifecycle tests driven through the exported functions, as the Qt app does.

use download_ffi::*;
use download_testkit::{fixture, sha256_hex, Faults, MockServer};
use std::ffi::{c_void, CStr, CString};
use std::os::raw::c_char;
use std::sync::atomic::Ordering;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
struct Ev {
    job: String,
    status: i32,
    downloaded: u64,
    code: Option<String>,
    message: Option<String>,
    name: Option<String>,
    final_path: Option<String>,
}

type Log = Mutex<Vec<Ev>>;

unsafe extern "C" fn on_progress(d: *const DfProgressData, user: *mut c_void) {
    let d = &*d;
    let log = &*(user as *const Log);
    let s =
        |p: *const c_char| (!p.is_null()).then(|| CStr::from_ptr(p).to_string_lossy().into_owned());
    if let Ok(mut l) = log.lock() {
        l.push(Ev {
            job: s(d.job_id).unwrap_or_default(),
            status: d.status,
            downloaded: d.downloaded_bytes,
            code: s(d.error_code),
            message: s(d.error_message),
            name: s(d.filename),
            final_path: s(d.final_path),
        });
    }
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
    fn root(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("df-ffi-{}-{}", std::process::id(), name))
    }

    fn new(name: &str) -> Self {
        let root = Self::root(name);
        let _ = std::fs::remove_dir_all(&root);
        Self::at(&root)
    }

    /// Opens an engine on an existing data directory (used to simulate a restart).
    fn at(root: &std::path::Path) -> Self {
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
        self.add_named(url, "fixture.bin", conns)
    }

    fn add_named(&self, url: &str, name: &str, conns: u32) -> String {
        let url = CString::new(url).unwrap();
        let dir = CString::new(self.out.to_str().unwrap()).unwrap();
        let name = CString::new(name).unwrap();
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
            let mut err_to_panic = None;
            {
                let log = self.log.lock().unwrap();
                if let Some(e) = log.iter().rev().find(|e| e.job == id && e.status == status) {
                    return e.clone();
                }
                if status != DF_STATUS_ERROR {
                    let last_queued = log
                        .iter()
                        .rposition(|e| e.job == id && e.status == DF_STATUS_QUEUED);
                    let last_error = log
                        .iter()
                        .rposition(|e| e.job == id && e.status == DF_STATUS_ERROR);
                    if let Some(err_idx) = last_error {
                        if last_queued.is_none() || Some(err_idx) > last_queued {
                            let e = &log[err_idx];
                            err_to_panic = Some((e.code.clone(), e.message.clone()));
                        }
                    }
                }
            }
            if let Some((code, message)) = err_to_panic {
                panic!(
                    "job {id} failed with error (code: {:?}, message: {:?}) while waiting for status {status}",
                    code, message
                );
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
fn abi_version_is_13() {
    assert_eq!(df_abi_version(), 13);
    assert_eq!(DF_ABI_VERSION, 13);
}

#[test]
fn speed_limiter_ffi_calls() {
    let f = Fixture::new("speed_limiter");
    unsafe {
        assert_eq!(df_set_global_speed_limit(f.handle, 256), DF_OK);
        assert_eq!(df_set_global_speed_limit(f.handle, 0), DF_OK);
        let fake_id = CString::new("00000000-0000-0000-0000-000000000000").unwrap();
        assert_eq!(
            df_set_job_speed_limit(f.handle, fake_id.as_ptr(), 128),
            DF_ERR_NOT_FOUND
        );
    }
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

    // `DOWNLOADING` is emitted before the first body byte; wait for real progress so that the
    // pause below has bytes to report (under load the pause could otherwise win the race).
    let deadline = Instant::now() + Duration::from_secs(10);
    while !f
        .log
        .lock()
        .unwrap()
        .iter()
        .any(|e| e.job == id && e.downloaded > 0)
    {
        assert!(Instant::now() < deadline, "no progress within 10 s");
        std::thread::sleep(Duration::from_millis(5));
    }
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
    // Phase 7 review: the Complete event names the muxed file (it had no path), and the record
    // is already complete when the UI receives it.
    let done = log
        .lock()
        .unwrap()
        .iter()
        .find(|e| e.job == job_id && e.status == DF_STATUS_COMPLETE)
        .cloned()
        .unwrap();
    assert_eq!(
        done.final_path.as_deref().map(std::path::PathBuf::from),
        Some(final_files[0].path()),
        "Complete without the muxed file's path"
    );
    unsafe {
        let mut list: *mut DfJobInfo = std::ptr::null_mut();
        let mut count: u32 = 0;
        assert_eq!(df_download_list(handle2, &mut list, &mut count), DF_OK);
        assert_eq!((*list).status, DF_STATUS_COMPLETE);
        df_download_list_free(list, count);
    }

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
        ("DATABASE", "could not be saved"),
        ("ENGINE_DB", "could not be saved"),
        ("NOT_FOUND", "no longer exists"),
        ("INTEGRITY", "expected size"),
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

/// Phase 2 review: a browser-originated job (public_only) recovered after a restart in the
/// Failed phase is re-probed on start. It must keep its SSRF policy; before the fix the FFI
/// rebuilt it with `auth: None` and the loopback download went through.
#[test]
fn recovered_browser_job_keeps_public_only_policy() {
    let srv = server(fixture(256 * 1024), Faults::default());
    let root = Fixture::root("recover-public-only");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("parts")).unwrap();
    std::fs::create_dir_all(root.join("out")).unwrap();
    {
        let st = download_storage::Storage::open(root.join("parts").join("downloads.db")).unwrap();
        st.upsert_download(&download_storage::DownloadRecord {
            id: "browser-job".into(),
            kind: download_storage::DownloadKind::Plain,
            parent_id: None,
            url: srv.url.clone(),
            filename: "f.bin".into(),
            directory: root.join("out").to_string_lossy().into_owned(),
            category: "General".into(),
            connections: 2,
            total_bytes: Some(256 * 1024),
            status: "error".into(),
            validator: None,
            ranges: true,
            safe_headers_json: r#"{"Referer":"https://example.com/"}"#.into(),
            public_only: true,
            error_code: Some("NET_IO".into()),
            error_message: Some("connection reset".into()),
            final_path: None,
            created_at: "2026-11-05T00:00:00Z".into(),
            updated_at: "2026-11-05T00:00:00Z".into(),
            completed_at: None,
            speed_limit: 0,
            file_exists_policy: None,
            queue_name: None,
        })
        .unwrap();
    }
    let fx = Fixture::at(&root);
    assert_eq!(fx.call(df_download_start, "browser-job"), DF_OK);
    let ev = fx.wait_for("browser-job", DF_STATUS_ERROR, Duration::from_secs(20));
    assert_eq!(ev.code.as_deref(), Some("POLICY_BLOCKED"));
    assert!(
        !fx.log
            .lock()
            .unwrap()
            .iter()
            .any(|e| e.job == "browser-job" && e.status == DF_STATUS_COMPLETE),
        "a public_only job reached a loopback server after restart"
    );
}

/// Phase 2 review: the catalogue must cover the codes the engine *actually emits*
/// (`HttpError::code`, `EngineError::code`, FFI outcomes), not only its own names.
/// When you add a code anywhere, add it here.
#[test]
fn catalogue_covers_every_engine_code() {
    let emitted = [
        // download-http: HttpError::code
        "NET_TIMEOUT",
        "NET_CONNECT",
        "NET_IO",
        "NET_STALLED",
        "NET_EOF",
        "URL_INVALID",
        "HTTP_401",
        "HTTP_403",
        "HTTP_404",
        "HTTP_410",
        "HTTP_416",
        "HTTP_429",
        "HTTP_500",
        "HTTP_503",
        "HTTP_418",
        "RANGE_IGNORED",
        "RANGE_MISMATCH",
        "REMOTE_CHANGED",
        "CONTENT_ENCODING",
        "POLICY_BLOCKED",
        // download-core: EngineError::code
        "IO_DISK_FULL",
        "IO_PERMISSION",
        "IO_NOT_FOUND",
        "IO",
        "INTEGRITY",
        "CANCELLED",
        "NOT_FOUND",
        "ENGINE_DB",
        "INVALID_STATE",
        // download-ffi outcomes
        "MUX_FAILED",
        "SABR_ERROR",
        "SESSION_EXPIRED",
        "PROBE_FAILED",
        "ALREADY_RUNNING",
        "SKIPPED",
    ];
    let mut seen = std::collections::HashSet::new();
    for code in emitted {
        let c = CString::new(code).unwrap();
        let ptr = unsafe { df_error_catalog_message(c.as_ptr()) };
        assert!(
            !ptr.is_null(),
            "no catalogue message for engine code {code}"
        );
        let msg = unsafe { CStr::from_ptr(ptr) }.to_str().unwrap().to_string();
        assert!(!msg.is_empty());
        seen.insert(msg);
    }
    // Specific failures get specific messages, not one generic line.
    let msg = |c: &str| {
        let c = CString::new(c).unwrap();
        unsafe { CStr::from_ptr(df_error_catalog_message(c.as_ptr())) }
            .to_str()
            .unwrap()
            .to_lowercase()
    };
    assert!(msg("IO_DISK_FULL").contains("disk"));
    assert!(msg("HTTP_404").contains("no longer"));
    assert!(msg("POLICY_BLOCKED").contains("private"));
    assert_ne!(msg("HTTP_404"), msg("HTTP_503"));
    assert!(
        seen.len() >= 15,
        "catalogue is too coarse: {} distinct messages",
        seen.len()
    );
}

/// P3-5: Refreshing an expired URL keeps partial bytes and finishes exact file.
#[test]
fn test_refresh_expired_url_resumes_and_finishes_exact_file() {
    let body = fixture(256 * 1024);
    let srv_expired = server(
        body.clone(),
        Faults {
            expire_after: Some(1), // probe succeeds, subsequent GET returns 403
            ..Default::default()
        },
    );
    let srv_fresh = server(body.clone(), Faults::default());

    let f = Fixture::new("refresh");
    let job_id = f.add(&srv_expired.url, 1);
    f.call(df_download_start, &job_id);

    // Wait until it encounters 403 error
    f.wait_for(&job_id, DF_STATUS_ERROR, Duration::from_secs(10));

    // Refresh with fresh URL
    let c_job = CString::new(job_id.clone()).unwrap();
    let c_fresh_url = CString::new(srv_fresh.url.clone()).unwrap();
    let rc = unsafe {
        df_download_refresh_url(
            f.handle,
            c_job.as_ptr(),
            c_fresh_url.as_ptr(),
            std::ptr::null(),
        )
    };
    assert_eq!(rc, DF_OK);

    // Resume/start download
    f.call(df_download_start, &job_id);
    f.wait_for(&job_id, DF_STATUS_COMPLETE, Duration::from_secs(10));

    // Assert final file matches exact body hash
    let out_file = f.out.join("fixture.bin");
    let downloaded_bytes = std::fs::read(&out_file).unwrap();
    assert_eq!(sha256_hex(&downloaded_bytes), sha256_hex(&body));
}

/// P3-5: Refreshed URL with mismatched size or validator reports REFRESH_MISMATCH.
#[test]
fn test_refresh_url_mismatch_reports_refresh_mismatch() {
    let body1 = fixture(128 * 1024);
    let body2 = fixture(256 * 1024); // different size

    let srv1 = server(
        body1,
        Faults {
            expire_after: Some(1),
            ..Default::default()
        },
    );
    let srv2 = server(body2, Faults::default());

    let f = Fixture::new("mismatch");
    let job_id = f.add(&srv1.url, 1);
    f.call(df_download_start, &job_id);
    f.wait_for(&job_id, DF_STATUS_ERROR, Duration::from_secs(10));

    let c_job = CString::new(job_id.clone()).unwrap();
    let c_mismatch_url = CString::new(srv2.url.clone()).unwrap();
    let rc = unsafe {
        df_download_refresh_url(
            f.handle,
            c_job.as_ptr(),
            c_mismatch_url.as_ptr(),
            std::ptr::null(),
        )
    };
    assert_ne!(rc, DF_OK);

    // Check error code in events
    let events = f.log.lock().unwrap().clone();
    let mismatch_ev = events
        .iter()
        .find(|e| e.code.as_deref() == Some("REFRESH_MISMATCH"));
    assert!(mismatch_ev.is_some(), "expected REFRESH_MISMATCH event");
}

/// Phase 6: refreshing a prepared adaptive video+audio job with new track URLs succeeds and puts
/// the same job back in the queue. (The policy is covered by
/// `adaptive_browser_job_records_public_only_and_refresh_keeps_it`.)
#[test]
fn refresh_adaptive_requeues_a_prepared_job() {
    let srv_v_old = server(fixture(64 * 1024), Faults::default());
    let srv_a_old = server(fixture(32 * 1024), Faults::default());
    let srv_v_fresh = server(fixture(64 * 1024), Faults::default());
    let srv_a_fresh = server(fixture(32 * 1024), Faults::default());

    let f = Fixture::new("refresh_adaptive");

    let c_v_old = CString::new(srv_v_old.url.clone()).unwrap();
    let c_a_old = CString::new(srv_a_old.url.clone()).unwrap();
    let c_name = CString::new("stream.mp4").unwrap();
    let c_out = CString::new(f.out.to_str().unwrap()).unwrap();
    let mut id_buf = [0 as c_char; 64];

    let rc = unsafe {
        df_download_add_adaptive(
            f.handle,
            c_v_old.as_ptr(),
            c_a_old.as_ptr(),
            c_name.as_ptr(),
            c_out.as_ptr(),
            2,
            id_buf.as_mut_ptr(),
            id_buf.len() as u32,
        )
    };
    assert_eq!(rc, DF_OK);
    let job_id = unsafe {
        CStr::from_ptr(id_buf.as_ptr())
            .to_str()
            .unwrap()
            .to_string()
    };

    // Wait until probe finishes and job becomes ready/queued
    f.wait_for(&job_id, DF_STATUS_QUEUED, Duration::from_secs(10));

    // Refresh with fresh URLs
    let c_v_fresh = CString::new(srv_v_fresh.url.clone()).unwrap();
    let c_a_fresh = CString::new(srv_a_fresh.url.clone()).unwrap();
    let c_job = CString::new(job_id.clone()).unwrap();

    let rc_refresh = unsafe {
        df_download_refresh_adaptive(
            f.handle,
            c_job.as_ptr(),
            c_v_fresh.as_ptr(),
            c_a_fresh.as_ptr(),
            std::ptr::null(),
        )
    };
    assert_eq!(rc_refresh, DF_OK);

    // Verify progress event emitted queued status
    let events = f.log.lock().unwrap().clone();
    let queued_ev = events
        .iter()
        .rev()
        .find(|e| e.job == job_id && e.status == DF_STATUS_QUEUED);
    assert!(
        queued_ev.is_some(),
        "expected queued event for refreshed job"
    );
}

/// P6 review: df_download_refresh_adaptive keeps public_only by reading the adaptive *parent*
/// record, but that record was always saved with public_only = false, so a browser video job
/// refreshed without headers lost the policy (A5.15). The parent must record the policy, and a
/// refresh must not clear it.
#[test]
fn adaptive_browser_job_records_public_only_and_refresh_keeps_it() {
    let srv_v = server(fixture(64 * 1024), Faults::default());
    let srv_a = server(fixture(32 * 1024), Faults::default());
    let f = Fixture::new("refresh-adaptive-policy");
    let db = Fixture::root("refresh-adaptive-policy")
        .join("parts")
        .join("downloads.db");
    let v = CString::new(srv_v.url.as_str()).unwrap();
    let a = CString::new(srv_a.url.as_str()).unwrap();
    let name = CString::new("clip.mp4").unwrap();
    let dir = CString::new(f.out.to_str().unwrap()).unwrap();
    let mut id = [0 as c_char; 64];
    let add = |headers: Option<&CString>, id: &mut [c_char; 64]| unsafe {
        df_download_add_adaptive_with_headers(
            f.handle,
            v.as_ptr(),
            a.as_ptr(),
            name.as_ptr(),
            dir.as_ptr(),
            2,
            headers.map_or(std::ptr::null(), |h| h.as_ptr()),
            id.as_mut_ptr(),
            64,
        )
    };
    let public_only = |job: &str| {
        let r = download_storage::Storage::open(&db)
            .unwrap()
            .get_download(job)
            .unwrap()
            .expect("parent record");
        r.public_only
    };

    let headers = CString::new("{}").unwrap();
    assert_eq!(add(Some(&headers), &mut id), DF_OK);
    let browser = unsafe { CStr::from_ptr(id.as_ptr()) }
        .to_string_lossy()
        .into_owned();
    assert!(
        public_only(&browser),
        "browser adaptive parent saved without public_only"
    );

    // A job the user added by hand stays unrestricted; its refresh works and keeps that.
    assert_eq!(add(None, &mut id), DF_OK);
    let local = unsafe { CStr::from_ptr(id.as_ptr()) }
        .to_string_lossy()
        .into_owned();
    assert!(!public_only(&local));
    f.wait_for(&local, DF_STATUS_QUEUED, Duration::from_secs(10));
    let c_local = CString::new(local.as_str()).unwrap();
    let rc = unsafe {
        df_download_refresh_adaptive(
            f.handle,
            c_local.as_ptr(),
            v.as_ptr(),
            a.as_ptr(),
            std::ptr::null(),
        )
    };
    assert_eq!(rc, DF_OK);
    assert!(!public_only(&local));
}

static LAST_CHANGED_SETTING: Mutex<Option<(String, String)>> = Mutex::new(None);

unsafe extern "C" fn on_setting_changed(
    key: *const c_char,
    val: *const c_char,
    _user_data: *mut c_void,
) {
    let k = CStr::from_ptr(key).to_str().unwrap().to_string();
    let v = CStr::from_ptr(val).to_str().unwrap().to_string();
    *LAST_CHANGED_SETTING.lock().unwrap() = Some((k, v));
}

/// P3-6: Typed settings service with SQLite persistence, defaults fallback, and change events.
#[test]
fn test_settings_service_roundtrip_defaults_and_callback() {
    let f = Fixture::new("settings");

    // 1. Verify default fallback for known setting key
    let c_srv_key = CString::new("connection.max_connections_per_server").unwrap();
    let mut buf = [0 as c_char; 128];
    let rc = unsafe {
        df_setting_get(
            f.handle,
            c_srv_key.as_ptr(),
            buf.as_mut_ptr(),
            buf.len() as u32,
        )
    };
    assert_eq!(rc, DF_OK);
    let val_str = unsafe { CStr::from_ptr(buf.as_ptr()).to_str().unwrap() };
    assert_eq!(val_str, "4");

    // 2. Unknown key returns DF_ERR_NOT_FOUND
    let c_unknown = CString::new("non_existent_setting_xyz").unwrap();
    let rc_unknown = unsafe {
        df_setting_get(
            f.handle,
            c_unknown.as_ptr(),
            buf.as_mut_ptr(),
            buf.len() as u32,
        )
    };
    assert_eq!(rc_unknown, DF_ERR_NOT_FOUND);

    // 3. Register change callback
    unsafe {
        df_settings_set_change_callback(f.handle, Some(on_setting_changed), std::ptr::null_mut());
    }

    // 4. Update setting
    let c_new_val = CString::new("8").unwrap();
    let rc_set = unsafe { df_setting_set(f.handle, c_srv_key.as_ptr(), c_new_val.as_ptr()) };
    assert_eq!(rc_set, DF_OK);

    // 5. Verify callback was notified
    let changed = LAST_CHANGED_SETTING.lock().unwrap().take();
    assert_eq!(
        changed,
        Some((
            "connection.max_connections_per_server".to_string(),
            "8".to_string()
        ))
    );

    // 6. Read back updated value
    let mut buf2 = [0 as c_char; 128];
    let rc_get = unsafe {
        df_setting_get(
            f.handle,
            c_srv_key.as_ptr(),
            buf2.as_mut_ptr(),
            buf2.len() as u32,
        )
    };
    assert_eq!(rc_get, DF_OK);
    let val2_str = unsafe { CStr::from_ptr(buf2.as_ptr()).to_str().unwrap() };
    assert_eq!(val2_str, "8");
}

fn refresh(f: &Fixture, id: &str, url: &str) -> i32 {
    let c_job = CString::new(id).unwrap();
    let c_url = CString::new(url).unwrap();
    unsafe { df_download_refresh_url(f.handle, c_job.as_ptr(), c_url.as_ptr(), std::ptr::null()) }
}

/// Phase 3 review: the refreshed link must *keep the bytes already downloaded* (P3-5). The
/// original test expired the link before any body byte arrived, so it never proved that.
#[test]
fn refresh_keeps_partial_bytes_and_fetches_only_the_rest() {
    let size = 512 * 1024u64;
    let body = fixture(size as usize);
    // Probe works, the first GET delivers 192 KiB and drops, every later request is 403.
    let srv_old = server(
        body.clone(),
        Faults {
            drop_after_bytes: Some(192 * 1024),
            drop_count: 1,
            expire_after: Some(2),
            ..Default::default()
        },
    );
    let srv_new = server(body.clone(), Faults::default());

    let f = Fixture::new("refresh-partial");
    let id = f.add(&srv_old.url, 1);
    f.call(df_download_start, &id);
    let err = f.wait_for(&id, DF_STATUS_ERROR, Duration::from_secs(20));
    assert!(
        f.log
            .lock()
            .unwrap()
            .iter()
            .any(|e| e.job == id && e.downloaded >= 192 * 1024),
        "the old link must have delivered part of the file before expiring ({err:?})"
    );

    assert_eq!(refresh(&f, &id, &srv_new.url), DF_OK);
    f.wait_for(&id, DF_STATUS_QUEUED, Duration::from_secs(5));
    assert_eq!(f.call(df_download_start, &id), DF_OK);
    f.wait_for(&id, DF_STATUS_COMPLETE, Duration::from_secs(20));

    let got = std::fs::read(f.out.join("fixture.bin")).unwrap();
    assert_eq!(sha256_hex(&got), sha256_hex(&body));
    let served = srv_new._srv.stats.body_bytes.load(Ordering::SeqCst);
    assert!(
        served <= size - 192 * 1024,
        "the new link re-sent {served} bytes; the kept {} bytes were thrown away",
        192 * 1024
    );
}

/// Phase 3 review: a job that is still transferring must not have its URL swapped under it.
#[test]
fn refresh_refuses_a_running_job() {
    let body = fixture(2 * 1024 * 1024);
    let srv = server(
        body.clone(),
        Faults {
            throttle_per_64k: Some(Duration::from_millis(40)),
            ..Default::default()
        },
    );
    let other = server(body, Faults::default());
    let f = Fixture::new("refresh-running");
    let id = f.add(&srv.url, 2);
    f.call(df_download_start, &id);
    f.wait_for(&id, DF_STATUS_DOWNLOADING, Duration::from_secs(10));
    assert_eq!(refresh(&f, &id, &other.url), DF_ERR_ALREADY_RUNNING);
    f.call(df_download_stop, &id);
}

/// Phase 3 review: refusing a new link whose size is unknown when the old size is known.
#[test]
fn refresh_with_unknown_size_is_a_mismatch() {
    let body = fixture(128 * 1024);
    let srv_old = server(
        body.clone(),
        Faults {
            expire_after: Some(1),
            ..Default::default()
        },
    );
    let srv_new = server(
        body,
        Faults {
            no_content_length: true,
            ignore_range: true,
            ..Default::default()
        },
    );
    let f = Fixture::new("refresh-nolen");
    let id = f.add(&srv_old.url, 1);
    f.call(df_download_start, &id);
    f.wait_for(&id, DF_STATUS_ERROR, Duration::from_secs(10));
    assert_ne!(refresh(&f, &id, &srv_new.url), DF_OK);
    assert!(f
        .log
        .lock()
        .unwrap()
        .iter()
        .any(|e| e.job == id && e.code.as_deref() == Some("REFRESH_MISMATCH")));
}

fn set(f: &Fixture, k: &str, v: &str) -> i32 {
    let (k, v) = (CString::new(k).unwrap(), CString::new(v).unwrap());
    unsafe { df_setting_set(f.handle, k.as_ptr(), v.as_ptr()) }
}

fn get(f: &Fixture, k: &str) -> String {
    let k = CString::new(k).unwrap();
    let mut buf = [0 as c_char; 256];
    assert_eq!(
        unsafe { df_setting_get(f.handle, k.as_ptr(), buf.as_mut_ptr(), 256) },
        DF_OK
    );
    unsafe { CStr::from_ptr(buf.as_ptr()) }
        .to_str()
        .unwrap()
        .to_string()
}

/// Phase 3 review: settings are typed, aliases land on the canonical key, and a persisted
/// limit is applied when the engine starts (before, it only applied on the next change).
#[test]
fn persisted_speed_limit_applies_after_restart() {
    let root = Fixture::root("settings-restart");
    let _ = std::fs::remove_dir_all(&root);
    {
        let f = Fixture::at(&root);
        assert_eq!(set(&f, "speed_limit", "128"), DF_OK); // legacy alias
        assert_eq!(get(&f, "connection.global_speed_limit_kbps"), "128");
        assert_eq!(set(&f, "speed_limit", "fast"), DF_ERR_ENGINE);
        assert_eq!(
            set(&f, "connection.max_connections_per_server", "0"),
            DF_ERR_ENGINE
        );
        assert_eq!(set(&f, "no.such.setting", "1"), DF_ERR_NOT_FOUND);
        assert_eq!(get(&f, "connection.global_speed_limit_kbps"), "128");
        unsafe { df_engine_destroy(f.handle) };
        std::mem::forget(f); // keep the data directory for the restart
    }

    let body = fixture(256 * 1024);
    let srv = server(body.clone(), Faults::default());
    let f = Fixture::at(&root);
    let id = f.add(&srv.url, 4);
    let t0 = Instant::now();
    f.call(df_download_start, &id);
    f.wait_for(&id, DF_STATUS_COMPLETE, Duration::from_secs(20));
    let secs = t0.elapsed().as_secs_f64();
    // 256 KiB at 128 KB/s is 2 s; unlimited it is a few milliseconds.
    assert!(
        secs >= 1.8,
        "persisted 128 KB/s limit not applied at start-up: finished in {secs:.3}s"
    );
    assert_eq!(
        sha256_hex(&std::fs::read(f.out.join("fixture.bin")).unwrap()),
        sha256_hex(&body)
    );
}

/// P4-5 review (ABI v6): with no name from the UI, the engine resolves one from the server and
/// every progress event carries it, so the table can replace its provisional label.
#[test]
fn progress_carries_the_engine_resolved_name() {
    let body = fixture(128 * 1024);
    let srv = server(
        body.clone(),
        Faults {
            content_disposition: Some("attachment; filename=\"server-name.iso\"".into()),
            ..Default::default()
        },
    );
    let f = Fixture::new("resolved-name");
    let id = f.add_named(&srv.url, "", 2);
    f.call(df_download_start, &id);
    let done = f.wait_for(&id, DF_STATUS_COMPLETE, Duration::from_secs(20));
    assert_eq!(done.name.as_deref(), Some("server-name.iso"));
    let path = f.out.join("server-name.iso");
    assert_eq!(done.final_path.as_deref(), path.to_str());
    assert_eq!(
        sha256_hex(&std::fs::read(&path).unwrap()),
        sha256_hex(&body)
    );
    // Only COMPLETE carries a final path.
    assert!(f
        .log
        .lock()
        .unwrap()
        .iter()
        .filter(|e| e.job == id && e.status != DF_STATUS_COMPLETE)
        .all(|e| e.final_path.is_none()));

    // The default rename policy picks another name; the COMPLETE event reports the real one.
    let id2 = f.add_named(&srv.url, "", 2);
    f.call(df_download_start, &id2);
    let done2 = f.wait_for(&id2, DF_STATUS_COMPLETE, Duration::from_secs(20));
    let renamed = f.out.join("server-name (1).iso");
    assert_eq!(done2.name.as_deref(), Some("server-name (1).iso"));
    assert_eq!(done2.final_path.as_deref(), renamed.to_str());
    assert_eq!(
        sha256_hex(&std::fs::read(&renamed).unwrap()),
        sha256_hex(&body)
    );
}

/// P4-3 review: a per-job limit set while the job is still probing (before the engine job
/// exists) must apply when it runs. Phase 4 applied it from a separately spawned task.
#[test]
fn job_speed_limit_set_before_start_applies() {
    let body = fixture(256 * 1024);
    let srv = server(body.clone(), Faults::default());
    let f = Fixture::new("job-limit-early");
    let id = f.add(&srv.url, 4);
    let cid = CString::new(id.as_str()).unwrap();
    assert_eq!(
        unsafe { df_set_job_speed_limit(f.handle, cid.as_ptr(), 128) },
        DF_OK
    );
    let unknown = CString::new("no-such-job").unwrap();
    assert_eq!(
        unsafe { df_set_job_speed_limit(f.handle, unknown.as_ptr(), 128) },
        DF_ERR_NOT_FOUND
    );
    let t0 = Instant::now();
    f.call(df_download_start, &id);
    f.wait_for(&id, DF_STATUS_COMPLETE, Duration::from_secs(20));
    let secs = t0.elapsed().as_secs_f64();
    assert!(secs >= 1.8, "128 KB/s job limit not applied: {secs:.3}s");
    assert_eq!(
        sha256_hex(&std::fs::read(f.out.join("fixture.bin")).unwrap()),
        sha256_hex(&body)
    );
}

/// P4-2 review: under the `ask` policy the dialog asks before the start. If the user picks
/// "Overwrite", the job must complete over the old file instead of failing at the end.
#[test]
fn answered_overwrite_completes_under_ask_policy() {
    let body = fixture(128 * 1024);
    let srv = server(body.clone(), Faults::default());
    let f = Fixture::new("ask-overwrite");
    let key = CString::new("downloads.duplicate_policy").unwrap();
    let ask = CString::new("ask").unwrap();
    assert_eq!(
        unsafe { df_setting_set(f.handle, key.as_ptr(), ask.as_ptr()) },
        DF_OK
    );
    std::fs::write(f.out.join("fixture.bin"), b"older copy").unwrap();

    let id = f.add(&srv.url, 2);
    let cid = CString::new(id.as_str()).unwrap();
    let bad = CString::new("shred").unwrap();
    assert_eq!(
        unsafe { df_download_set_file_exists_policy(f.handle, cid.as_ptr(), bad.as_ptr()) },
        DF_ERR_ENGINE
    );
    let ow = CString::new("overwrite").unwrap();
    assert_eq!(
        unsafe { df_download_set_file_exists_policy(f.handle, cid.as_ptr(), ow.as_ptr()) },
        DF_OK
    );
    f.call(df_download_start, &id);
    f.wait_for(&id, DF_STATUS_COMPLETE, Duration::from_secs(20));
    assert_eq!(
        sha256_hex(&std::fs::read(f.out.join("fixture.bin")).unwrap()),
        sha256_hex(&body)
    );

    // Without an answer the global `ask` still refuses to touch an existing file.
    let id2 = f.add(&srv.url, 2);
    f.call(df_download_start, &id2);
    let err = f.wait_for(&id2, DF_STATUS_ERROR, Duration::from_secs(20));
    assert_eq!(err.code.as_deref(), Some("FILE_ALREADY_EXISTS"));
}

/// P4-1 review: timeout and retry settings from the Options dialog reach the engine.
#[test]
fn retry_setting_reaches_the_engine() {
    let body = fixture(64 * 1024);
    let srv = server(
        body,
        Faults {
            transient: Some((503, 0, 3)),
            ..Default::default()
        },
    );
    let f = Fixture::new("retry-setting");
    let key = CString::new("connection.max_retries").unwrap();
    let one = CString::new("1").unwrap();
    assert_eq!(
        unsafe { df_setting_set(f.handle, key.as_ptr(), one.as_ptr()) },
        DF_OK
    );
    let id = f.add(&srv.url, 1);
    f.call(df_download_start, &id);
    f.wait_for(&id, DF_STATUS_ERROR, Duration::from_secs(20));
}

fn redownload(f: &Fixture, id: &str) -> (i32, String) {
    let cid = CString::new(id).unwrap();
    let mut out = [0 as c_char; 64];
    let rc = unsafe { df_download_redownload(f.handle, cid.as_ptr(), out.as_mut_ptr(), 64) };
    let new_id = unsafe { CStr::from_ptr(out.as_ptr()) }
        .to_string_lossy()
        .into_owned();
    (rc, new_id)
}

/// P4-5 review: "Redownload" makes a new job from the old one's spec and downloads it again.
#[test]
fn redownload_fetches_the_file_again() {
    let body = fixture(128 * 1024);
    let srv = server(body.clone(), Faults::default());
    let f = Fixture::new("redownload");
    let id = f.add(&srv.url, 2);
    f.call(df_download_start, &id);
    f.wait_for(&id, DF_STATUS_COMPLETE, Duration::from_secs(20));
    std::fs::remove_file(f.out.join("fixture.bin")).unwrap();

    let (rc, new_id) = redownload(&f, &id);
    assert_eq!(rc, DF_OK);
    assert_ne!(new_id, id);
    f.call(df_download_start, &new_id);
    f.wait_for(&new_id, DF_STATUS_COMPLETE, Duration::from_secs(20));
    assert_eq!(
        sha256_hex(&std::fs::read(f.out.join("fixture.bin")).unwrap()),
        sha256_hex(&body)
    );
    assert_eq!(redownload(&f, "no-such-job").0, DF_ERR_NOT_FOUND);
}

/// The desktop's Redownload used to re-add the URL through the *browser* path, which made every
/// copy public_only (blocking LAN downloads). The FFI copy keeps the original policy both ways.
#[test]
fn redownload_keeps_the_public_only_policy() {
    let srv = server(fixture(64 * 1024), Faults::default());
    let f = Fixture::new("redownload-policy");
    let url = CString::new(srv.url.as_str()).unwrap();
    let dir = CString::new(f.out.to_str().unwrap()).unwrap();
    let name = CString::new("b.bin").unwrap();
    let headers = CString::new("{}").unwrap();
    let mut id = [0 as c_char; 64];
    let rc = unsafe {
        df_download_add_with_headers(
            f.handle,
            url.as_ptr(),
            name.as_ptr(),
            dir.as_ptr(),
            2,
            headers.as_ptr(),
            id.as_mut_ptr(),
            64,
        )
    };
    assert_eq!(rc, DF_OK);
    let browser_id = unsafe { CStr::from_ptr(id.as_ptr()) }
        .to_string_lossy()
        .into_owned();
    let (rc, copy) = redownload(&f, &browser_id);
    assert_eq!(rc, DF_OK);
    f.call(df_download_start, &copy);
    let ev = f.wait_for(&copy, DF_STATUS_ERROR, Duration::from_secs(20));
    assert_eq!(ev.code.as_deref(), Some("POLICY_BLOCKED"));

    // A job the user added by hand (no headers) may reach the loopback server, and so may its copy.
    let local = f.add(&srv.url, 2);
    f.wait_for(&local, DF_STATUS_QUEUED, Duration::from_secs(5));
    let (rc, copy) = redownload(&f, &local);
    assert_eq!(rc, DF_OK);
    f.wait_for(&copy, DF_STATUS_QUEUED, Duration::from_secs(5));
    f.call(df_download_start, &copy);
    f.wait_for(&copy, DF_STATUS_COMPLETE, Duration::from_secs(20));
}

/// Phase 10 (P10-0): `wait_for` immediately surfaces error code and message when a job fails
/// unexpectedly instead of timing out silently.
#[test]
#[should_panic(expected = "failed with error (code: Some(\"POLICY_BLOCKED\"), message:")]
fn wait_for_panics_with_error_code_and_message_on_unexpected_error() {
    let srv = server(fixture(64 * 1024), Faults::default());
    let f = Fixture::new("wait-for-panic");
    let url = CString::new(srv.url.as_str()).unwrap();
    let dir = CString::new(f.out.to_str().unwrap()).unwrap();
    let name = CString::new("blocked.bin").unwrap();
    let headers = CString::new("{}").unwrap();
    let mut id = [0 as c_char; 64];
    let rc = unsafe {
        df_download_add_with_headers(
            f.handle,
            url.as_ptr(),
            name.as_ptr(),
            dir.as_ptr(),
            2,
            headers.as_ptr(),
            id.as_mut_ptr(),
            64,
        )
    };
    assert_eq!(rc, DF_OK);
    let job_id = unsafe { CStr::from_ptr(id.as_ptr()) }
        .to_string_lossy()
        .into_owned();
    f.call(df_download_start, &job_id);
    f.wait_for(&job_id, DF_STATUS_COMPLETE, Duration::from_secs(5));
}

/// Phase 5 (P5-6): Queues, queue membership, and per-job overrides (speed limit, file-exists policy)
/// survive an engine restart through SQLite persistence.
#[test]
fn test_queues_and_overrides_survive_restart() {
    let root = Fixture::root("queues-restart");
    let _ = std::fs::remove_dir_all(&root);
    let srv = server(fixture(64 * 1024), Faults::default());

    let job_id: String;
    {
        let f = Fixture::at(&root);
        job_id = f.add(&srv.url, 2);
        f.wait_for(&job_id, DF_STATUS_QUEUED, Duration::from_secs(5));

        // Set speed limit override
        let c_job = CString::new(job_id.as_str()).unwrap();
        assert_eq!(
            unsafe { df_set_job_speed_limit(f.handle, c_job.as_ptr(), 256) },
            DF_OK
        );

        // Set file-exists policy override
        let c_pol = CString::new("overwrite").unwrap();
        assert_eq!(
            unsafe { df_download_set_file_exists_policy(f.handle, c_job.as_ptr(), c_pol.as_ptr()) },
            DF_OK
        );

        // Create custom queue
        let c_q = CString::new("Nightly Batch").unwrap();
        assert_eq!(unsafe { df_queue_create(f.handle, c_q.as_ptr(), 3) }, DF_OK);

        // Configure schedule
        assert_eq!(
            unsafe {
                df_queue_configure_full(
                    f.handle,
                    c_q.as_ptr(),
                    2,    // Daily
                    3600, // start 01:00
                    7200, // stop 02:00
                    127,  // all days
                    3,    // max 3 simultaneous
                    2,    // 2 retries
                    3,    // Sleep
                )
            },
            DF_OK
        );

        // Add job to custom queue
        assert_eq!(
            unsafe { df_queue_add_job(f.handle, c_q.as_ptr(), c_job.as_ptr()) },
            DF_OK
        );

        unsafe { df_engine_destroy(f.handle) };
        std::mem::forget(f); // keep the data directory for the restart
    }

    // Restart engine on the same folder
    {
        let f = Fixture::at(&root);
        let c_job = CString::new(job_id.as_str()).unwrap();

        // 1. Verify speed limit persisted
        let mut speed_out = 0u64;
        assert_eq!(
            unsafe { df_download_get_speed_limit(f.handle, c_job.as_ptr(), &mut speed_out) },
            DF_OK
        );
        assert_eq!(speed_out, 256);

        // 2. Verify file exists policy persisted
        let mut pol_buf = [0 as c_char; 32];
        assert_eq!(
            unsafe {
                df_download_get_file_exists_policy(
                    f.handle,
                    c_job.as_ptr(),
                    pol_buf.as_mut_ptr(),
                    32,
                )
            },
            DF_OK
        );
        let pol_str = unsafe { CStr::from_ptr(pol_buf.as_ptr()).to_str().unwrap() };
        assert_eq!(pol_str, "overwrite");

        // 3. Verify queue name persisted for job
        let mut q_name_buf = [0 as c_char; 64];
        assert_eq!(
            unsafe {
                df_download_get_queue_name(f.handle, c_job.as_ptr(), q_name_buf.as_mut_ptr(), 64)
            },
            DF_OK
        );
        let q_name_str = unsafe { CStr::from_ptr(q_name_buf.as_ptr()).to_str().unwrap() };
        assert_eq!(q_name_str, "Nightly Batch");

        // 4. Verify queue configuration persisted
        let mut out_queues: *mut DfQueueInfo = std::ptr::null_mut();
        let mut out_count = 0u32;
        assert_eq!(
            unsafe { df_queue_list(f.handle, &mut out_queues, &mut out_count) },
            DF_OK
        );
        assert!(out_count >= 3); // Main download queue, Synchronization queue, Nightly Batch
        let slice = unsafe { std::slice::from_raw_parts(out_queues, out_count as usize) };
        let nightly = slice
            .iter()
            .find(|q| {
                let name = unsafe { CStr::from_ptr(q.name).to_str().unwrap() };
                name == "Nightly Batch"
            })
            .expect("Nightly Batch queue must be restored");

        assert_eq!(nightly.schedule_type, 2);
        assert_eq!(nightly.start_time_secs, 3600);
        assert_eq!(nightly.stop_time_secs, 7200);
        assert_eq!(nightly.max_simultaneous, 3);
        assert_eq!(nightly.retry_count, 2);
        assert_eq!(nightly.power_action, 3);
        assert_eq!(nightly.queued_count, 1);

        unsafe { df_queue_list_free(out_queues, out_count) };
    }

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn public_only_job_blocked_at_probe_persists_and_survives_restart_as_error() {
    let root = std::env::temp_dir().join(format!("df-probe-block-{}", uuid::Uuid::new_v4()));
    let parts_dir = root.join("parts");
    let out_dir = root.join("out");
    std::fs::create_dir_all(&parts_dir).unwrap();
    std::fs::create_dir_all(&out_dir).unwrap();
    let parts_c = CString::new(parts_dir.to_str().unwrap()).unwrap();

    let job_id_str;
    {
        let h = unsafe { df_engine_create(parts_c.as_ptr()) };
        assert!(!h.is_null());

        let url = CString::new("http://127.0.0.1:54321/blocked.bin").unwrap();
        let fname = CString::new("blocked.bin").unwrap();
        let dest = CString::new(out_dir.to_str().unwrap()).unwrap();
        let headers = CString::new("{}").unwrap(); // non-null -> public_only = true
        let mut id_buf = vec![0u8; 64];

        let rc = unsafe {
            df_download_add_with_headers(
                h,
                url.as_ptr(),
                fname.as_ptr(),
                dest.as_ptr(),
                2,
                headers.as_ptr(),
                id_buf.as_mut_ptr() as *mut c_char,
                id_buf.len() as u32,
            )
        };
        assert_eq!(rc, DF_OK);
        job_id_str = unsafe { CStr::from_ptr(id_buf.as_ptr() as *const c_char) }
            .to_str()
            .unwrap()
            .to_string();

        // Wait up to 3s for background probe to fail closed
        let start = std::time::Instant::now();
        let mut found_error = false;
        while start.elapsed() < std::time::Duration::from_secs(3) {
            let mut list: *mut DfJobInfo = std::ptr::null_mut();
            let mut count = 0u32;
            if unsafe { df_download_list(h, &mut list, &mut count) } == DF_OK && !list.is_null() {
                let slice = unsafe { std::slice::from_raw_parts(list, count as usize) };
                if let Some(item) = slice.iter().find(|i| {
                    let id = unsafe { CStr::from_ptr(i.id).to_str().unwrap() };
                    id == job_id_str
                }) {
                    if item.status == DF_STATUS_ERROR {
                        found_error = true;
                        unsafe { df_download_list_free(list, count) };
                        break;
                    }
                }
                unsafe { df_download_list_free(list, count) };
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(
            found_error,
            "blocked job must appear as DF_STATUS_ERROR before restart"
        );
        unsafe { df_engine_destroy(h) };
    }

    // Now restart the engine from the same database and parts directory
    {
        let h2 = unsafe { df_engine_create(parts_c.as_ptr()) };
        assert!(!h2.is_null());

        let mut list: *mut DfJobInfo = std::ptr::null_mut();
        let mut count = 0u32;
        assert_eq!(
            unsafe { df_download_list(h2, &mut list, &mut count) },
            DF_OK
        );
        assert!(!list.is_null());
        let slice = unsafe { std::slice::from_raw_parts(list, count as usize) };
        let item = slice
            .iter()
            .find(|i| {
                let id = unsafe { CStr::from_ptr(i.id).to_str().unwrap() };
                id == job_id_str
            })
            .expect("blocked job must persist in SQLite and appear in the list after restart");

        assert_eq!(
            item.status, DF_STATUS_ERROR,
            "persisted status must remain Error"
        );
        unsafe { df_download_list_free(list, count) };
        unsafe { df_engine_destroy(h2) };
    }

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn test_ffi_guard_catches_panics() {
    extern "C" {
        fn df_test_panic_hook(should_panic: std::os::raw::c_int) -> std::os::raw::c_int;
    }

    // Normal invocation without panic returns DF_OK
    let ok_rc = unsafe { df_test_panic_hook(0) };
    assert_eq!(ok_rc, DF_OK, "normal execution must return DF_OK");

    // Invocation with panic triggers catch_unwind and returns DF_ERR_PANIC without crashing
    let panic_rc = unsafe { df_test_panic_hook(1) };
    assert_eq!(
        panic_rc, DF_ERR_PANIC,
        "panic across FFI boundary must be caught by ffi_guard! and return DF_ERR_PANIC (-5)"
    );
}

/// P12F-5 (F-7): If the same URL is already actively downloading or preparing, adding it
/// again returns the existing job ID rather than creating a duplicate.
#[test]
fn adding_duplicate_active_url_returns_existing_job_id() {
    let srv = server(fixture(64 * 1024), Faults::default());
    let f = Fixture::new("duplicate-active-url");
    let url = CString::new(srv.url.as_str()).unwrap();
    let dir = CString::new(f.out.to_str().unwrap()).unwrap();
    let name = CString::new("test.bin").unwrap();

    let mut id1 = [0 as c_char; 64];
    let rc1 = unsafe {
        df_download_add(
            f.handle,
            url.as_ptr(),
            name.as_ptr(),
            dir.as_ptr(),
            2,
            id1.as_mut_ptr(),
            64,
        )
    };
    assert_eq!(rc1, DF_OK);
    let job_id1 = unsafe { CStr::from_ptr(id1.as_ptr()) }
        .to_str()
        .unwrap()
        .to_string();

    // Start job 1
    f.wait_for(&job_id1, DF_STATUS_QUEUED, Duration::from_secs(5));
    f.call(df_download_start, &job_id1);

    // While job 1 is active, adding the same URL returns the same ID
    let mut id2 = [0 as c_char; 64];
    let rc2 = unsafe {
        df_download_add(
            f.handle,
            url.as_ptr(),
            name.as_ptr(),
            dir.as_ptr(),
            2,
            id2.as_mut_ptr(),
            64,
        )
    };
    assert_eq!(rc2, DF_OK);
    let job_id2 = unsafe { CStr::from_ptr(id2.as_ptr()) }
        .to_str()
        .unwrap()
        .to_string();
    assert_eq!(
        job_id2, job_id1,
        "duplicate URL must return the existing active job ID"
    );

    f.wait_for(&job_id1, DF_STATUS_COMPLETE, Duration::from_secs(20));
}

/// Review fix (Phase 12F): the root cause of the `redownload_keeps_the_public_only_policy` flake
/// (since Phase 9). Adding a URL that an active job already downloads returned that job (P3-4),
/// whatever its public_only policy: under load a hand-added job came back as the browser's
/// public-only copy and was blocked. Only a job with the same policy is reused.
#[test]
fn an_active_duplicate_is_reused_only_with_the_same_public_only_policy() {
    let srv = server(
        fixture(512 * 1024),
        Faults {
            throttle_per_64k: Some(Duration::from_millis(300)),
            ..Default::default()
        },
    );
    let f = Fixture::new("duplicate-policy");
    let manual = f.add(&srv.url, 1);
    f.wait_for(&manual, DF_STATUS_QUEUED, Duration::from_secs(5));
    f.call(df_download_start, &manual);
    f.wait_for(&manual, DF_STATUS_DOWNLOADING, Duration::from_secs(5));

    // The same URL from a page (headers given: public-only) is a job of its own.
    let url = CString::new(srv.url.as_str()).unwrap();
    let dir = CString::new(f.out.to_str().unwrap()).unwrap();
    let headers = CString::new("{}").unwrap();
    let mut id = [0 as c_char; 64];
    let rc = unsafe {
        df_download_add_with_headers(
            f.handle,
            url.as_ptr(),
            std::ptr::null(),
            dir.as_ptr(),
            1,
            headers.as_ptr(),
            id.as_mut_ptr(),
            64,
        )
    };
    assert_eq!(rc, DF_OK);
    let from_page = unsafe { CStr::from_ptr(id.as_ptr()) }
        .to_string_lossy()
        .into_owned();
    assert_ne!(
        from_page, manual,
        "a page's request reused a job that is not public-only"
    );

    // Another hand-added copy of the same URL still reuses the running job (P3-4).
    assert_eq!(f.add(&srv.url, 1), manual);
}
