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

// ---- Review fixes (Phase 12F) ----

fn add_batch(e: &Env, json: &str, headers: Option<&str>) -> i32 {
    let batch_c = CString::new(json).unwrap();
    let headers_c = headers.map(|h| CString::new(h).unwrap());
    let mut out = [0 as c_char; 64];
    unsafe {
        df_download_add_playlist_batch(
            e.h,
            batch_c.as_ptr(),
            headers_c.as_ref().map_or(std::ptr::null(), |h| h.as_ptr()),
            out.as_mut_ptr(),
            64,
        )
    }
}

/// (id, url) of every job the engine lists.
fn listed_jobs(e: &Env) -> Vec<(String, String)> {
    let mut list: *mut DfJobInfo = std::ptr::null_mut();
    let mut n = 0u32;
    assert_eq!(unsafe { df_download_list(e.h, &mut list, &mut n) }, DF_OK);
    let s = |p: *const c_char| unsafe { CStr::from_ptr(p).to_string_lossy().into_owned() };
    let out = (0..n as usize)
        .map(|i| unsafe {
            let j = &*list.add(i);
            (s(j.id), s(j.url))
        })
        .collect();
    unsafe { df_download_list_free(list, n) };
    out
}

fn wait_complete(e: &Env, mark: usize, n: usize) -> Vec<String> {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let mut done: Vec<String> = e.log.lock().unwrap()[mark..]
            .iter()
            .filter(|ev| ev.status == DF_STATUS_COMPLETE)
            .filter_map(|ev| ev.final_path.clone())
            .collect();
        done.sort();
        done.dedup();
        if done.len() >= n {
            return done;
        }
        let errors: Vec<_> = e.log.lock().unwrap()[mark..]
            .iter()
            .filter(|ev| ev.status == DF_STATUS_ERROR)
            .cloned()
            .collect();
        assert!(Instant::now() < deadline, "timeout: {done:?} {errors:?}");
        std::thread::sleep(Duration::from_millis(25));
    }
}

/// A title with a dot ("Ep. 1 Pilot") made `Path::extension()` see " 1 Pilot" as the file's
/// extension, so the resolved ".mp4" was never added and the file had no extension.
#[test]
fn playlist_entry_titles_with_dots_keep_the_media_extension() {
    let rt = rt();
    let b1 = fixture(64 * 1024);
    let s1 = rt.block_on(MockServer::start(b1.clone(), Faults::default()));
    let e = Env::new("dotted-title");
    setup_fake_ytdlp(&e.root, &s1.url, &s1.url, &s1.url);
    let json = format!(
        r#"{{"playlist_title": "Show", "queue_name": "DotQueue", "destination_dir": "{dest}",
            "quality_rule": "720p", "number_files": true,
            "entries": [{{"id": "v1", "url": "https://video.example/watch?v=v1", "title": "Ep. 1 Pilot", "index": 1}}]}}"#,
        dest = e.root.join("out").display()
    );
    let mark = e.mark();
    assert_eq!(add_batch(&e, &json, None), DF_OK);
    let done = wait_complete(&e, mark, 1);
    assert!(done[0].ends_with("001 - Ep. 1 Pilot.mp4"), "{done:?}");
    assert_eq!(
        sha256_hex(&std::fs::read(&done[0]).unwrap()),
        sha256_hex(&b1)
    );
}

/// The app never picks a quality on its own (2026-11-13): an empty rule used to become yt-dlp's
/// "bv*+ba/b" (best). It is refused and no job is created.
#[test]
fn playlist_batch_without_a_quality_is_refused() {
    let e = Env::new("no-quality");
    let json = format!(
        r#"{{"playlist_title": "P", "destination_dir": "{dest}", "quality_rule": " ",
            "entries": [{{"id": "v1", "url": "https://video.example/watch?v=v1", "title": "T", "index": 1}}]}}"#,
        dest = e.root.join("out").display()
    );
    assert_ne!(add_batch(&e, &json, None), DF_OK);
    assert!(listed_jobs(&e).is_empty());
}

/// "Audio only (MP3)" must give MP3 files: each entry gets the engine's post-download MP3
/// conversion (P7-7), which survives a restart. It used to download whatever audio yt-dlp had.
#[test]
fn playlist_batch_audio_mp3_entries_are_converted_to_mp3() {
    let e = Env::new("mp3");
    // A missing yt-dlp keeps the entries from running; only the stored conversion is checked.
    e.set("ytdlp.path", e.root.join("bin/none").to_str().unwrap());
    let json = format!(
        r#"{{"playlist_title": "Songs", "queue_name": "SongQueue", "destination_dir": "{dest}",
            "quality_rule": "audio_mp3",
            "entries": [{{"id": "a1", "url": "https://video.example/watch?v=a1", "title": "Song A", "index": 1}},
                        {{"id": "a2", "url": "https://video.example/watch?v=a2", "title": "Song B", "index": 2}}]}}"#,
        dest = e.root.join("out").display()
    );
    assert_eq!(add_batch(&e, &json, None), DF_OK);
    let jobs = listed_jobs(&e);
    assert_eq!(jobs.len(), 2, "{jobs:?}");
    for (id, _) in &jobs {
        let id_c = CString::new(id.as_str()).unwrap();
        let mut out = [0 as c_char; 32];
        assert_eq!(
            unsafe { df_download_get_conversion(e.h, id_c.as_ptr(), out.as_mut_ptr(), 32) },
            DF_OK,
            "no conversion for {id}"
        );
        let fmt = unsafe { CStr::from_ptr(out.as_ptr()) }.to_string_lossy();
        assert!(fmt.starts_with("mp3"), "{fmt}");
    }
}

/// Adding a batch to a queue the user already has must not reset that queue's limit to 1.
#[test]
fn playlist_batch_keeps_an_existing_queue_limit() {
    let e = Env::new("queue-limit");
    e.set("ytdlp.path", e.root.join("bin/none").to_str().unwrap());
    let q = CString::new("Evening").unwrap();
    assert_eq!(unsafe { df_queue_create(e.h, q.as_ptr(), 3) }, DF_OK);
    let json = format!(
        r#"{{"playlist_title": "P", "queue_name": "Evening", "destination_dir": "{dest}", "quality_rule": "480p",
            "entries": [{{"id": "v1", "url": "https://video.example/watch?v=v1", "title": "T", "index": 1}}]}}"#,
        dest = e.root.join("out").display()
    );
    assert_eq!(add_batch(&e, &json, None), DF_OK);
    let mut qs: *mut DfQueueInfo = std::ptr::null_mut();
    let mut n = 0u32;
    assert_eq!(unsafe { df_queue_list(e.h, &mut qs, &mut n) }, DF_OK);
    let limit = (0..n as usize)
        .map(|i| unsafe { &*qs.add(i) })
        .find(|q| unsafe { CStr::from_ptr(q.name) }.to_str() == Ok("Evening"))
        .map(|q| q.max_simultaneous);
    unsafe { df_queue_list_free(qs, n) };
    assert_eq!(limit, Some(3));
}

/// Review check (Phase 12F): on the desktop a 6-entry batch stopped after its third entry.
/// Every entry of a longer batch must run, one after the other.
#[test]
fn playlist_batch_runs_every_entry_beyond_the_third() {
    let rt = rt();
    let b1 = fixture(40 * 1024);
    let s1 = rt.block_on(MockServer::start(b1.clone(), Faults::default()));
    let e = Env::new("six");
    // Entries v1..v3 resolve through the fake yt-dlp's cases; v1 is reused for 4..6 by URL suffix.
    setup_fake_ytdlp(&e.root, &s1.url, &s1.url, &s1.url);
    let entries: Vec<String> = (1..=6)
        .map(|i| {
            let v = ((i - 1) % 3) + 1;
            format!(r#"{{"id": "e{i}", "url": "https://video.example/watch?v=v{v}&n={i}", "title": "Clip {i}", "index": {i}}}"#)
        })
        .collect();
    let json = format!(
        r#"{{"playlist_title": "Six", "queue_name": "SixQueue", "destination_dir": "{dest}",
            "quality_rule": "480p", "entries": [{entries}]}}"#,
        dest = e.root.join("out").display(),
        entries = entries.join(",")
    );
    let mark = e.mark();
    assert_eq!(add_batch(&e, &json, None), DF_OK);
    let done = wait_complete(&e, mark, 6);
    assert_eq!(done.len(), 6, "{done:?}");
}

/// Review fix (Phase 12F): the desktop was killed mid-batch and, after it started again, the
/// remaining entries stayed "queued" for good. The queue's running state was never saved
/// (`is_running` was always written as false), so nothing resumed it; the old restart test
/// called `df_queue_start` by hand, which the app never does. Here nobody starts it again.
#[test]
fn playlist_batch_continues_after_a_restart_without_user_action() {
    let rt = rt();
    let b1 = fixture(32 * 1024);
    let b2 = fixture(256 * 1024);
    let b3 = fixture(48 * 1024);
    let s1 = rt.block_on(MockServer::start(b1.clone(), Faults::default()));
    // Entry 2 is slow, so the engine stops while it is still running.
    let slow = Faults {
        throttle_per_64k: Some(Duration::from_millis(400)),
        ..Default::default()
    };
    let s2 = rt.block_on(MockServer::start(b2.clone(), slow));
    let s3 = rt.block_on(MockServer::start(b3.clone(), Faults::default()));
    let root = std::env::temp_dir().join(format!("df-playlist-resume-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("bin")).unwrap();
    let dest = root.join("out");
    let json = format!(
        r#"{{"playlist_title": "Resume", "queue_name": "ResumeQueue", "destination_dir": "{dest}",
            "quality_rule": "720p", "entries": [
            {{"id": "v1", "url": "https://video.example/watch?v=v1", "title": "One", "index": 1}},
            {{"id": "v2", "url": "https://video.example/watch?v=v2", "title": "Two", "index": 2}},
            {{"id": "v3", "url": "https://video.example/watch?v=v3", "title": "Three", "index": 3}}]}}"#,
        dest = dest.display()
    );
    {
        let e = Env::open(root.clone());
        setup_fake_ytdlp(&e.root, &s1.url, &s2.url, &s3.url);
        let mark = e.mark();
        assert_eq!(add_batch(&e, &json, None), DF_OK);
        wait_complete(&e, mark, 1);
        assert!(!dest.join("003 - Three.mp4").exists());
    }
    let e2 = Env::open(root.clone());
    setup_fake_ytdlp(&e2.root, &s1.url, &s2.url, &s3.url);
    let deadline = Instant::now() + Duration::from_secs(30);
    while !(dest.join("002 - Two.mp4").exists() && dest.join("003 - Three.mp4").exists()) {
        assert!(
            Instant::now() < deadline,
            "the batch did not continue after the restart"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(
        sha256_hex(&std::fs::read(dest.join("002 - Two.mp4")).unwrap()),
        sha256_hex(&b2)
    );
    assert_eq!(
        sha256_hex(&std::fs::read(dest.join("003 - Three.mp4")).unwrap()),
        sha256_hex(&b3)
    );
}
