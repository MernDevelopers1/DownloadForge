//! P12F-2: Instagram photo and carousel post downloads through the C-ABI.

#![cfg(unix)]

use download_ffi::*;
use download_testkit::{fixture, sha256_hex, Faults, MockServer};
use std::ffi::{c_void, CStr, CString};
use std::os::raw::c_char;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[allow(dead_code)]
#[derive(Debug, Clone)]
struct Ev {
    job: String,
    status: i32,
    code: Option<String>,
    msg: Option<String>,
    final_path: Option<String>,
}
type Log = Mutex<Vec<Ev>>;

unsafe extern "C" fn on_progress(d: *const DfProgressData, user: *mut c_void) {
    let d = &*d;
    let s =
        |p: *const c_char| (!p.is_null()).then(|| CStr::from_ptr(p).to_string_lossy().into_owned());
    (*(user as *const Log)).lock().unwrap().push(Ev {
        job: s(d.job_id).unwrap_or_default(),
        status: d.status,
        code: s(d.error_code),
        msg: s(d.error_message),
        final_path: s(d.final_path),
    });
}

struct Env {
    root: PathBuf,
    h: DfEngineHandle,
    log: &'static Log,
}

impl Env {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("df-ig-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("bin")).unwrap();
        Self::open(root)
    }

    fn open(root: PathBuf) -> Self {
        let parts = CString::new(root.join("parts").to_str().unwrap()).unwrap();
        let h = unsafe { df_engine_create(parts.as_ptr()) };
        assert!(!h.is_null());
        let log: &'static Log = Box::leak(Box::new(Mutex::new(Vec::new())));
        unsafe { df_set_progress_callback(h, Some(on_progress), log as *const Log as *mut c_void) };
        let e = Self { root, h, log };
        e.set("ytdlp.path", e.root.join("bin/yt-dlp").to_str().unwrap());
        e.set("connection.max_retries", "1");
        e
    }

    fn set(&self, k: &str, v: &str) {
        let (k, v) = (CString::new(k).unwrap(), CString::new(v).unwrap());
        assert_eq!(
            unsafe { df_setting_set(self.h, k.as_ptr(), v.as_ptr()) },
            DF_OK
        );
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        unsafe { df_engine_destroy(self.h) };
    }
}

fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap()
}

fn setup_failing_ytdlp(dir: &Path) {
    let script = r#"#!/bin/sh
echo "ERROR: [Instagram] There is no video in this post" >&2
exit 1
"#;
    let path = dir.join("bin/yt-dlp");
    std::fs::write(&path, script).unwrap();
    let mut perms = std::fs::metadata(&path).unwrap().permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(&path, perms).unwrap();
}

#[test]
fn instagram_single_photo_post_resolves_and_downloads_full_size() {
    let _rt = rt();
    let env = Env::new("single-photo");
    setup_failing_ytdlp(&env.root);

    let photo_body = fixture(100_986);
    let photo_srv = _rt.block_on(MockServer::start(photo_body.clone(), Faults::default()));

    // Serve mock Instagram media info JSON
    let ig_json = format!(
        r#"{{
            "items": [{{
                "code": "PHOTO123",
                "user": {{ "username": "alice" }},
                "image_versions2": {{
                    "candidates": [
                        {{ "url": "{}/small.jpg", "width": 320, "height": 320 }},
                        {{ "url": "{}/full.jpg?stp=dst-jpg", "width": 1080, "height": 1080 }}
                    ]
                }}
            }}]
        }}"#,
        photo_srv.url, photo_srv.url
    );
    let ig_srv = _rt.block_on(MockServer::start(ig_json.into_bytes(), Faults::default()));
    env.set("instagram.api_base", &ig_srv.url);

    let out_dir = env.root.join("out");
    std::fs::create_dir_all(&out_dir).unwrap();

    let post_url = CString::new("https://www.instagram.com/p/PHOTO123/").unwrap();
    let dest_dir = CString::new(out_dir.to_str().unwrap()).unwrap();
    let mut job_id = vec![0u8; 64];

    let rc = unsafe {
        df_download_add_resolved_with_format(
            env.h,
            post_url.as_ptr(),
            std::ptr::null(),
            dest_dir.as_ptr(),
            4,
            std::ptr::null(),
            std::ptr::null(),
            job_id.as_mut_ptr() as *mut c_char,
            job_id.len() as u32,
        )
    };
    assert_eq!(rc, DF_OK);
    let id_str = unsafe { CStr::from_ptr(job_id.as_ptr() as *const c_char) }
        .to_str()
        .unwrap();

    unsafe { df_download_start(env.h, job_id.as_ptr() as *const c_char) };

    let start = Instant::now();
    let mut finished = false;
    while start.elapsed() < Duration::from_secs(15) {
        let events = env.log.lock().unwrap().clone();
        if events
            .iter()
            .any(|e| e.job == id_str && e.status == DF_STATUS_COMPLETE)
        {
            finished = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(finished, "photo download did not complete");

    let dest_file = out_dir.join("alice_PHOTO123.jpg");
    assert!(
        dest_file.exists(),
        "target file {dest_file:?} does not exist"
    );
    let downloaded_bytes = std::fs::read(&dest_file).unwrap();
    assert_eq!(
        sha256_hex(&downloaded_bytes),
        sha256_hex(&photo_body),
        "SHA-256 mismatch for downloaded Instagram photo"
    );
}

#[test]
fn instagram_carousel_post_downloads_every_item_numbered() {
    let _rt = rt();
    let env = Env::new("carousel-2");
    setup_failing_ytdlp(&env.root);

    let item1_body = fixture(150_000);
    let srv1 = _rt.block_on(MockServer::start(item1_body.clone(), Faults::default()));

    let item2_body = fixture(220_000);
    let srv2 = _rt.block_on(MockServer::start(item2_body.clone(), Faults::default()));

    let ig_json = format!(
        r#"{{
            "items": [{{
                "code": "CAROUSEL2",
                "user": {{ "username": "bob" }},
                "carousel_media": [
                    {{
                        "image_versions2": {{
                            "candidates": [
                                {{ "url": "{}/c1.jpg?stp=dst-jpg", "width": 1080, "height": 1080 }}
                            ]
                        }}
                    }},
                    {{
                        "image_versions2": {{
                            "candidates": [
                                {{ "url": "{}/c2.webp?stp=dst-webp", "width": 1080, "height": 1080 }}
                            ]
                        }}
                    }}
                ]
            }}]
        }}"#,
        srv1.url, srv2.url
    );
    let ig_srv = _rt.block_on(MockServer::start(ig_json.into_bytes(), Faults::default()));
    env.set("instagram.api_base", &ig_srv.url);

    let out_dir = env.root.join("out");
    std::fs::create_dir_all(&out_dir).unwrap();

    let post_url = CString::new("https://www.instagram.com/p/CAROUSEL2/").unwrap();
    let dest_dir = CString::new(out_dir.to_str().unwrap()).unwrap();
    let mut job_id = vec![0u8; 64];

    let rc = unsafe {
        df_download_add_resolved_with_format(
            env.h,
            post_url.as_ptr(),
            std::ptr::null(),
            dest_dir.as_ptr(),
            4,
            std::ptr::null(),
            std::ptr::null(),
            job_id.as_mut_ptr() as *mut c_char,
            job_id.len() as u32,
        )
    };
    assert_eq!(rc, DF_OK);

    unsafe { df_download_start(env.h, job_id.as_ptr() as *const c_char) };

    let start = Instant::now();
    let mut completed_count = 0;
    while start.elapsed() < Duration::from_secs(15) {
        let events = env.log.lock().unwrap().clone();
        completed_count = events
            .iter()
            .filter(|e| e.status == DF_STATUS_COMPLETE)
            .count();
        if completed_count >= 2 {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(
        completed_count >= 2,
        "expected 2 completed jobs, got {completed_count}"
    );

    let file1 = out_dir.join("001 - bob_CAROUSEL2.jpg");
    let file2 = out_dir.join("002 - bob_CAROUSEL2.webp");
    assert!(file1.exists(), "item 1 file {file1:?} not found");
    assert!(file2.exists(), "item 2 file {file2:?} not found");

    assert_eq!(
        sha256_hex(&std::fs::read(&file1).unwrap()),
        sha256_hex(&item1_body),
        "SHA-256 mismatch for carousel item 1"
    );
    assert_eq!(
        sha256_hex(&std::fs::read(&file2).unwrap()),
        sha256_hex(&item2_body),
        "SHA-256 mismatch for carousel item 2"
    );
}

#[test]
fn instagram_login_required_reports_friendly_error() {
    let _rt = rt();
    let env = Env::new("login-required");
    setup_failing_ytdlp(&env.root);

    // Faults with 403 fail status
    let faults = Faults {
        fail_status: Some(403),
        ..Default::default()
    };
    let ig_srv = _rt.block_on(MockServer::start(b"forbidden".to_vec(), faults));
    env.set("instagram.api_base", &ig_srv.url);

    let out_dir = env.root.join("out");
    std::fs::create_dir_all(&out_dir).unwrap();

    let post_url = CString::new("https://www.instagram.com/p/PRIVATE123/").unwrap();
    let dest_dir = CString::new(out_dir.to_str().unwrap()).unwrap();
    let mut job_id = vec![0u8; 64];

    let rc = unsafe {
        df_download_add_resolved_with_format(
            env.h,
            post_url.as_ptr(),
            std::ptr::null(),
            dest_dir.as_ptr(),
            4,
            std::ptr::null(),
            std::ptr::null(),
            job_id.as_mut_ptr() as *mut c_char,
            job_id.len() as u32,
        )
    };
    assert_eq!(rc, DF_OK);
    let id_str = unsafe { CStr::from_ptr(job_id.as_ptr() as *const c_char) }
        .to_str()
        .unwrap();

    unsafe { df_download_start(env.h, job_id.as_ptr() as *const c_char) };

    let start = Instant::now();
    let mut failed_event = None;
    while start.elapsed() < Duration::from_secs(15) {
        let events = env.log.lock().unwrap().clone();
        if let Some(ev) = events
            .iter()
            .find(|e| e.job == id_str && e.status == DF_STATUS_ERROR)
        {
            failed_event = Some(ev.clone());
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let ev = failed_event.expect("job should fail with error");
    assert_eq!(ev.code.as_deref(), Some("LOGIN_REQUIRED"));
    assert!(
        ev.msg.as_deref().unwrap_or("").contains("login required"),
        "error message should mention login required: {:?}",
        ev.msg
    );
}

/// Review fix (Phase 12F): a carousel whose first item failed is resolved again when the user
/// retries it (P7-9). Every resolution used to add the other items again, so each retry left
/// one more copy of item 2 in the list and on disk.
#[test]
fn retrying_a_failed_carousel_does_not_add_its_items_again() {
    let rt = rt();
    let env = Env::new("carousel-retry");
    setup_failing_ytdlp(&env.root);
    env.set("connection.max_retries", "1");
    let broken = rt.block_on(MockServer::start(
        fixture(1000),
        Faults {
            fail_status: Some(404),
            ..Default::default()
        },
    ));
    let item2 = fixture(90_000);
    let srv2 = rt.block_on(MockServer::start(item2.clone(), Faults::default()));
    let ig_json = format!(
        r#"{{"items": [{{"code": "CAROUSEL3", "user": {{"username": "eve"}}, "carousel_media": [
            {{"image_versions2": {{"candidates": [{{"url": "{}/r1.jpg?stp=dst-jpg", "width": 1080, "height": 1080}}]}}}},
            {{"image_versions2": {{"candidates": [{{"url": "{}/r2.jpg?stp=dst-jpg", "width": 1080, "height": 1080}}]}}}}
        ]}}]}}"#,
        broken.url, srv2.url
    );
    let ig_srv = rt.block_on(MockServer::start(ig_json.into_bytes(), Faults::default()));
    env.set("instagram.api_base", &ig_srv.url);
    let out_dir = env.root.join("out");
    std::fs::create_dir_all(&out_dir).unwrap();
    let post_url = CString::new("https://www.instagram.com/p/CAROUSEL3/").unwrap();
    let dest_dir = CString::new(out_dir.to_str().unwrap()).unwrap();
    let mut job_id = vec![0u8; 64];
    assert_eq!(
        unsafe {
            df_download_add_resolved_with_format(
                env.h,
                post_url.as_ptr(),
                std::ptr::null(),
                dest_dir.as_ptr(),
                4,
                std::ptr::null(),
                std::ptr::null(),
                job_id.as_mut_ptr() as *mut c_char,
                job_id.len() as u32,
            )
        },
        DF_OK
    );
    let id = unsafe { CStr::from_ptr(job_id.as_ptr() as *const c_char) }
        .to_str()
        .unwrap()
        .to_string();
    let errors_of_parent = || {
        env.log
            .lock()
            .unwrap()
            .iter()
            .filter(|e| e.job == id && e.status == DF_STATUS_ERROR)
            .count()
    };
    let completes = || {
        env.log
            .lock()
            .unwrap()
            .iter()
            .filter(|e| e.status == DF_STATUS_COMPLETE)
            .count()
    };
    for attempt in 1..=2 {
        unsafe { df_download_start(env.h, job_id.as_ptr() as *const c_char) };
        let t = Instant::now();
        while errors_of_parent() < attempt || completes() < 1 {
            assert!(t.elapsed() < Duration::from_secs(15), "attempt {attempt}");
            std::thread::sleep(Duration::from_millis(25));
        }
    }
    std::thread::sleep(Duration::from_millis(500));

    let mut completed_jobs: Vec<String> = env
        .log
        .lock()
        .unwrap()
        .iter()
        .filter(|e| e.status == DF_STATUS_COMPLETE)
        .map(|e| e.job.clone())
        .collect();
    completed_jobs.sort();
    completed_jobs.dedup();
    assert_eq!(completed_jobs.len(), 1, "item 2 was added again on retry");
    let files: Vec<_> = std::fs::read_dir(&out_dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        files,
        vec!["002 - eve_CAROUSEL3.jpg".to_string()],
        "{files:?}"
    );
    assert_eq!(
        sha256_hex(&std::fs::read(out_dir.join("002 - eve_CAROUSEL3.jpg")).unwrap()),
        sha256_hex(&item2)
    );
}
