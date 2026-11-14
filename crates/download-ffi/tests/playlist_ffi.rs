//! P12F-1: playlist batch downloads through the C-ABI.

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
        let root = std::env::temp_dir().join(format!("df-playlist-{}-{name}", std::process::id()));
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

    fn mark(&self) -> usize {
        self.log.lock().unwrap().len()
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

fn progressive(url: &str, title: &str) -> String {
    format!(
        r#"{{"title": "{title}", "ext": "mp4", "url": "{url}", "http_headers": {{"User-Agent": "Mozilla/5.0 (test)"}}}}"#
    )
}

/// Setup a smart fake yt-dlp that handles both flat playlist listing and per-video extraction.
fn setup_fake_ytdlp(dir: &Path, srv1_url: &str, srv2_url: &str, srv3_url: &str) {
    let script = format!(
        r#"#!/bin/sh
for arg in "$@"; do
    if [ "$arg" = "--flat-playlist" ]; then
        cat <<'EOF'
{{
    "_type": "playlist",
    "id": "PLmock",
    "title": "Mock Batch Playlist",
    "entries": [
        {{"id": "v1", "title": "Track 1", "url": "https://video.example/watch?v=v1", "duration": 100}},
        {{"id": "v2", "title": "Track 2", "url": "https://video.example/watch?v=v2", "duration": 120}},
        {{"id": "v3", "title": "Track 3", "url": "https://video.example/watch?v=v3", "duration": 140}}
    ]
}}
EOF
        exit 0
    fi
done

# Resolve single entry based on URL
URL="$1"
while [ $# -gt 1 ]; do shift; URL="$1"; done

case "$URL" in
    *v=v1*)
        cat <<'EOF'
{prog1}
EOF
        exit 0
        ;;
    *v=v2*)
        cat <<'EOF'
{prog2}
EOF
        exit 0
        ;;
    *v=v3*)
        cat <<'EOF'
{prog3}
EOF
        exit 0
        ;;
    *fail*)
        echo "ERROR: [generic] Video unavailable (Private or removed)" >&2
        exit 1
        ;;
    *)
        echo "ERROR: unsupported URL $URL" >&2
        exit 1
        ;;
esac
"#,
        prog1 = progressive(srv1_url, "Track 1"),
        prog2 = progressive(srv2_url, "Track 2"),
        prog3 = progressive(srv3_url, "Track 3")
    );

    let bin = dir.join("bin/yt-dlp");
    std::fs::write(&bin, script).unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn playlist_batch_of_3_completes_with_right_sha256() {
    let rt = rt();
    let b1 = fixture(100 * 1024);
    let b2 = fixture(150 * 1024);
    let b3 = fixture(200 * 1024);

    let s1 = rt.block_on(MockServer::start(b1.clone(), Faults::default()));
    let s2 = rt.block_on(MockServer::start(b2.clone(), Faults::default()));
    let s3 = rt.block_on(MockServer::start(b3.clone(), Faults::default()));

    let e = Env::new("batch-sha256");
    setup_fake_ytdlp(&e.root, &s1.url, &s2.url, &s3.url);

    let batch_json = format!(
        r#"{{
            "playlist_title": "Ambient Collection",
            "queue_name": "AmbientQueue",
            "destination_dir": "{dest}",
            "quality_rule": "720p",
            "number_files": true,
            "entries": [
                {{"id": "v1", "url": "https://video.example/watch?v=v1", "title": "Track 1", "index": 1}},
                {{"id": "v2", "url": "https://video.example/watch?v=v2", "title": "Track 2", "index": 2}},
                {{"id": "v3", "url": "https://video.example/watch?v=v3", "title": "Track 3", "index": 3}}
            ]
        }}"#,
        dest = e.root.join("out").display()
    );

    let batch_c = CString::new(batch_json).unwrap();
    let mut out_batch_id = [0 as c_char; 64];
    let mark = e.mark();
    let rc = unsafe {
        df_download_add_playlist_batch(
            e.h,
            batch_c.as_ptr(),
            std::ptr::null(), // plain public
            out_batch_id.as_mut_ptr(),
            64,
        )
    };
    assert_eq!(rc, DF_OK);

    // Wait for all 3 downloads to complete
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut completed_files = Vec::new();
    loop {
        let events = e.log.lock().unwrap()[mark..].to_vec();
        for ev in &events {
            if ev.status == DF_STATUS_COMPLETE {
                if let Some(ref path) = ev.final_path {
                    if !completed_files.contains(path) {
                        completed_files.push(path.clone());
                    }
                }
            }
        }
        if completed_files.len() == 3 {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "Timeout waiting for 3 files: {completed_files:?}"
        );
        std::thread::sleep(Duration::from_millis(25));
    }

    // Verify filenames are numbered: "001 - Track 1.mp4", "002 - Track 2.mp4", "003 - Track 3.mp4"
    completed_files.sort();
    assert_eq!(completed_files.len(), 3);
    assert!(
        completed_files[0].ends_with("001 - Track 1.mp4"),
        "Got: {}",
        completed_files[0]
    );
    assert!(
        completed_files[1].ends_with("002 - Track 2.mp4"),
        "Got: {}",
        completed_files[1]
    );
    assert!(
        completed_files[2].ends_with("003 - Track 3.mp4"),
        "Got: {}",
        completed_files[2]
    );

    // Verify SHA-256 byte exactness
    assert_eq!(
        sha256_hex(&std::fs::read(&completed_files[0]).unwrap()),
        sha256_hex(&b1)
    );
    assert_eq!(
        sha256_hex(&std::fs::read(&completed_files[1]).unwrap()),
        sha256_hex(&b2)
    );
    assert_eq!(
        sha256_hex(&std::fs::read(&completed_files[2]).unwrap()),
        sha256_hex(&b3)
    );
}

#[test]
fn playlist_batch_restart_midway_finishes_remaining_without_redownload() {
    let rt = rt();
    let b1 = fixture(100 * 1024);
    let b2 = fixture(150 * 1024);
    let b3 = fixture(200 * 1024);

    let s1 = rt.block_on(MockServer::start(b1.clone(), Faults::default()));
    let s2 = rt.block_on(MockServer::start(b2.clone(), Faults::default()));
    let s3 = rt.block_on(MockServer::start(b3.clone(), Faults::default()));

    let root = std::env::temp_dir().join(format!("df-playlist-restart-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("bin")).unwrap();

    let dest = root.join("out");
    let batch_json = format!(
        r#"{{
            "playlist_title": "Interrupted Playlist",
            "queue_name": "InterruptedQueue",
            "destination_dir": "{dest}",
            "quality_rule": "720p",
            "number_files": true,
            "entries": [
                {{"id": "v1", "url": "https://video.example/watch?v=v1", "title": "Track 1", "index": 1}},
                {{"id": "v2", "url": "https://video.example/watch?v=v2", "title": "Track 2", "index": 2}},
                {{"id": "v3", "url": "https://video.example/watch?v=v3", "title": "Track 3", "index": 3}}
            ]
        }}"#,
        dest = dest.display()
    );

    // Run first instance and stop after entry 1 finishes
    let entry1_path = {
        let e = Env::open(root.clone());
        setup_fake_ytdlp(&e.root, &s1.url, &s2.url, &s3.url);

        let batch_c = CString::new(batch_json.clone()).unwrap();
        let mut out_batch_id = [0 as c_char; 64];
        let mark = e.mark();
        let rc = unsafe {
            df_download_add_playlist_batch(
                e.h,
                batch_c.as_ptr(),
                std::ptr::null(),
                out_batch_id.as_mut_ptr(),
                64,
            )
        };
        assert_eq!(rc, DF_OK);

        // Wait specifically until entry 1 is complete
        let deadline = Instant::now() + Duration::from_secs(20);
        let f1;
        loop {
            let events = e.log.lock().unwrap()[mark..].to_vec();
            if let Some(done) = events.iter().find(|ev| ev.status == DF_STATUS_COMPLETE) {
                f1 = done.final_path.clone().unwrap();
                break;
            }
            assert!(Instant::now() < deadline, "Timeout waiting for entry 1");
            std::thread::sleep(Duration::from_millis(20));
        }

        f1
    };

    assert!(entry1_path.ends_with("001 - Track 1.mp4"));
    let mtime_before = std::fs::metadata(&entry1_path).unwrap().modified().unwrap();

    // Re-open engine (simulating process restart)
    {
        let e2 = Env::open(root.clone());
        setup_fake_ytdlp(&e2.root, &s1.url, &s2.url, &s3.url);

        let q_c = CString::new("InterruptedQueue").unwrap();
        // Start the queue again
        unsafe { df_queue_start(e2.h, q_c.as_ptr()) };

        // Wait for entries 2 and 3 to complete
        let deadline = Instant::now() + Duration::from_secs(30);
        let f2 = dest.join("002 - Track 2.mp4");
        let f3 = dest.join("003 - Track 3.mp4");
        loop {
            if f2.exists() && f3.exists() {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "Timeout waiting for remaining entries 2 and 3"
            );
            std::thread::sleep(Duration::from_millis(50));
        }

        // Verify entry 1 was NOT downloaded again (mtime unchanged)
        let mtime_after = std::fs::metadata(&entry1_path).unwrap().modified().unwrap();
        assert_eq!(
            mtime_before, mtime_after,
            "Entry 1 was redownloaded after restart!"
        );

        assert_eq!(sha256_hex(&std::fs::read(&f2).unwrap()), sha256_hex(&b2));
        assert_eq!(sha256_hex(&std::fs::read(&f3).unwrap()), sha256_hex(&b3));
    }
}

#[test]
fn playlist_batch_skipped_entry_does_not_block_remaining_entries() {
    let rt = rt();
    let b1 = fixture(100 * 1024);
    let b3 = fixture(200 * 1024);

    let s1 = rt.block_on(MockServer::start(b1.clone(), Faults::default()));
    let s3 = rt.block_on(MockServer::start(b3.clone(), Faults::default()));

    let e = Env::new("batch-skip");
    setup_fake_ytdlp(&e.root, &s1.url, "http://dummy", &s3.url);

    let dest = e.root.join("out");
    let batch_json = format!(
        r#"{{
            "playlist_title": "Skip Playlist",
            "queue_name": "SkipQueue",
            "destination_dir": "{dest}",
            "quality_rule": "720p",
            "number_files": true,
            "entries": [
                {{"id": "v1", "url": "https://video.example/watch?v=v1", "title": "Track 1", "index": 1}},
                {{"id": "vfail", "url": "https://video.example/watch?v=fail", "title": "Private Track", "index": 2}},
                {{"id": "v3", "url": "https://video.example/watch?v=v3", "title": "Track 3", "index": 3}}
            ]
        }}"#,
        dest = dest.display()
    );

    let batch_c = CString::new(batch_json).unwrap();
    let mut out_batch_id = [0 as c_char; 64];
    let mark = e.mark();
    let rc = unsafe {
        df_download_add_playlist_batch(
            e.h,
            batch_c.as_ptr(),
            std::ptr::null(),
            out_batch_id.as_mut_ptr(),
            64,
        )
    };
    assert_eq!(rc, DF_OK);

    // Track 1 must complete, Track 2 (fail) must be marked skipped/error, and Track 3 must complete!
    let deadline = Instant::now() + Duration::from_secs(30);
    let f1 = dest.join("001 - Track 1.mp4");
    let f3 = dest.join("003 - Track 3.mp4");

    let mut saw_skipped = false;
    loop {
        let events = e.log.lock().unwrap()[mark..].to_vec();
        for ev in &events {
            if ev.status == DF_STATUS_ERROR
                && (ev.code.as_deref() == Some("SKIPPED")
                    || ev.code.as_deref() == Some("RESOLVE_FAILED"))
            {
                saw_skipped = true;
            }
        }
        if f1.exists() && f3.exists() && saw_skipped {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "Timeout: f1={}, f3={}, saw_skipped={saw_skipped}",
            f1.exists(),
            f3.exists()
        );
        std::thread::sleep(Duration::from_millis(25));
    }

    assert_eq!(sha256_hex(&std::fs::read(&f1).unwrap()), sha256_hex(&b1));
    assert_eq!(sha256_hex(&std::fs::read(&f3).unwrap()), sha256_hex(&b3));
}
