//! P7-1 / P7-2 exit gate: an HLS or DASH download interrupted by quitting the app resumes after
//! the restart, does not fetch the finished segments again, and the result matches by SHA-256.

use download_dash::MockDashServer;
use download_ffi::*;
use download_hls::MockHlsServer;
use download_testkit::sha256_hex;
use std::ffi::{c_void, CStr, CString};
use std::os::raw::c_char;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
struct Ev {
    job: String,
    status: i32,
    downloaded: u64,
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
        downloaded: d.downloaded_bytes,
        final_path: s(d.final_path),
    });
}

fn open(root: &Path) -> (DfEngineHandle, &'static Log) {
    let parts = CString::new(root.join("parts").to_str().unwrap()).unwrap();
    let h = unsafe { df_engine_create(parts.as_ptr()) };
    assert!(!h.is_null());
    let log: &'static Log = Box::leak(Box::new(Mutex::new(Vec::new())));
    unsafe { df_set_progress_callback(h, Some(on_progress), log as *const Log as *mut c_void) };
    (h, log)
}

fn wait(log: &Log, id: &str, pred: impl Fn(&Ev) -> bool, what: &str) -> Ev {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if let Some(e) = log.lock().unwrap().iter().find(|e| e.job == id && pred(e)) {
            return e.clone();
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn root(name: &str) -> PathBuf {
    let r = std::env::temp_dir().join(format!("df-streams-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&r);
    std::fs::create_dir_all(r.join("out")).unwrap();
    r
}

type AddFn = unsafe extern "C" fn(
    DfEngineHandle,
    *const c_char,
    *const c_char,
    *const c_char,
    u32,
    *const c_char,
    *mut c_char,
    u32,
) -> i32;

fn add(h: DfEngineHandle, f: AddFn, url: &str, name: &str, out: &Path) -> String {
    let (u, n, d) = (
        CString::new(url).unwrap(),
        CString::new(name).unwrap(),
        CString::new(out.to_str().unwrap()).unwrap(),
    );
    let mut id = [0 as c_char; 64];
    assert_eq!(
        unsafe {
            f(
                h,
                u.as_ptr(),
                n.as_ptr(),
                d.as_ptr(),
                1,
                std::ptr::null(),
                id.as_mut_ptr(),
                64,
            )
        },
        DF_OK
    );
    unsafe { CStr::from_ptr(id.as_ptr()) }
        .to_string_lossy()
        .into_owned()
}

fn start(h: DfEngineHandle, id: &str) -> i32 {
    let id = CString::new(id).unwrap();
    unsafe { df_download_start(h, id.as_ptr()) }
}

fn segments(n: usize, size: usize, tag: u8) -> Vec<Vec<u8>> {
    (0..n)
        .map(|i| {
            (0..size)
                .map(|j| (j as u8).wrapping_mul(31).wrapping_add(i as u8 ^ tag))
                .collect()
        })
        .collect()
}

#[test]
fn hls_resumes_after_a_restart_without_refetching_finished_segments() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let segs = segments(30, 16 * 1024, 0x5a);
    let expected: Vec<u8> = segs.concat();
    let srv = rt.block_on(MockHlsServer::start_with_delay(
        segs,
        None,
        false,
        None,
        Duration::from_millis(40),
    ));
    let r = root("hls");
    let id = {
        let (h, log) = open(&r);
        let id = add(
            h,
            df_download_add_hls,
            &format!("{}/master.m3u8", srv.base_url),
            "stream.ts",
            &r.join("out"),
        );
        assert_eq!(start(h, &id), DF_OK);
        wait(
            log,
            &id,
            |e| e.status == DF_STATUS_DOWNLOADING && e.downloaded >= 8 * 16 * 1024,
            "progress",
        );
        unsafe { df_engine_destroy(h) }; // the app quits mid-download
        id
    };
    let before = srv.segment_requests.load(Ordering::SeqCst);
    assert!(
        before < 30,
        "finished before the restart; the test proves nothing"
    );

    let (h, log) = open(&r);
    assert_eq!(start(h, &id), DF_OK, "the HLS job was not restored");
    let done = wait(log, &id, |e| e.status == DF_STATUS_COMPLETE, "complete");
    assert_eq!(
        sha256_hex(&std::fs::read(done.final_path.unwrap()).unwrap()),
        sha256_hex(&expected)
    );
    let total = srv.segment_requests.load(Ordering::SeqCst);
    assert!(
        total <= 30 + 2,
        "finished segments were fetched again: {total} requests for 30 segments"
    );
    unsafe { df_engine_destroy(h) };
    let _ = std::fs::remove_dir_all(&r);
}

#[test]
fn dash_resumes_after_a_restart_without_refetching_finished_segments() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let init = b"DASH-INIT-".to_vec();
    let segs = segments(30, 16 * 1024, 0x33);
    let mut expected = init.clone();
    expected.extend(segs.concat());
    let mpd = r#"<?xml version="1.0" encoding="utf-8"?>
<MPD xmlns="urn:mpeg:dash:schema:mpd:2011" type="static" mediaPresentationDuration="PT60S">
  <Period><AdaptationSet mimeType="video/mp4">
    <Representation id="v1" bandwidth="500000" width="640" height="360">
      <SegmentTemplate initialization="video_init.mp4" media="video_seg_$Number$.m4s" startNumber="0" duration="2" timescale="1"/>
    </Representation>
  </AdaptationSet></Period>
</MPD>"#;
    let srv = rt.block_on(MockDashServer::start_with_delay(
        mpd.to_string(),
        init,
        segs,
        None,
        vec![],
        Duration::from_millis(40),
    ));
    let r = root("dash");
    let id = {
        let (h, _log) = open(&r);
        let id = add(
            h,
            df_download_add_dash,
            &format!("{}/manifest.mpd", srv.base_url),
            "clip.mp4",
            &r.join("out"),
        );
        assert_eq!(start(h, &id), DF_OK);
        // Quit once 8 segments are finished on disk. Not on a progress event: the DASH
        // progress loop writes its state file before each event, so under disk load the
        // events lag the downloads and the whole stream could be fetched before the quit
        // (CI, 2026-11-22: "finished before the restart").
        let parts = r.join("parts");
        let deadline = Instant::now() + Duration::from_secs(60);
        while finished_segments(&parts, &id) < 8 {
            assert!(
                Instant::now() < deadline,
                "timed out waiting for 8 segments"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        unsafe { df_engine_destroy(h) };
        id
    };
    let before = srv.segment_requests.load(Ordering::SeqCst);
    {
        // Quitting mid-download must never record the job as complete.
        let st = download_storage::Storage::open(r.join("parts/downloads.db")).unwrap();
        assert_ne!(st.get_download(&id).unwrap().unwrap().status, "complete");
    }
    assert!(
        before < 30,
        "finished before the restart; the test proves nothing"
    );

    let (h, log) = open(&r);
    assert_eq!(start(h, &id), DF_OK, "the DASH job was not restored");
    let done = wait(log, &id, |e| e.status == DF_STATUS_COMPLETE, "complete");
    assert_eq!(
        sha256_hex(&std::fs::read(done.final_path.unwrap()).unwrap()),
        sha256_hex(&expected)
    );
    let total = srv.segment_requests.load(Ordering::SeqCst);
    assert!(
        total <= 30 + 2,
        "finished segments were fetched again: {total} requests for 30 segments"
    );
    unsafe { df_engine_destroy(h) };
    let _ = std::fs::remove_dir_all(&r);
}

fn own_files(parts: &Path, id: &str) -> Vec<String> {
    std::fs::read_dir(parts)
        .map(|d| {
            d.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.starts_with(&format!("{id}.")))
                .collect()
        })
        .unwrap_or_default()
}

/// Segment files the stream downloaders have finished (`<id>.….seg_<n>.tmp`; a segment
/// still being written is `.tmp.part`).
fn finished_segments(parts: &Path, id: &str) -> usize {
    own_files(parts, id)
        .iter()
        .filter(|n| n.contains(".seg_") && n.ends_with(".tmp"))
        .count()
}

/// Phase 7 review: deleting a stream job mid-download removes its partial files from the
/// parts directory (segment files of deleted HLS/DASH jobs stayed there for good).
#[test]
fn deleting_a_stream_job_removes_its_partial_files() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let srv = rt.block_on(MockHlsServer::start_with_delay(
        segments(30, 16 * 1024, 0x11),
        None,
        false,
        None,
        Duration::from_millis(40),
    ));
    let r = root("hls-delete");
    let (h, log) = open(&r);
    let id = add(
        h,
        df_download_add_hls,
        &format!("{}/master.m3u8", srv.base_url),
        "gone.ts",
        &r.join("out"),
    );
    assert_eq!(start(h, &id), DF_OK);
    wait(
        log,
        &id,
        |e| e.status == DF_STATUS_DOWNLOADING && e.downloaded >= 4 * 16 * 1024,
        "progress",
    );
    assert!(
        !own_files(&r.join("parts"), &id).is_empty(),
        "no partial files to test with"
    );
    let cid = CString::new(id.clone()).unwrap();
    assert_eq!(unsafe { df_download_remove(h, cid.as_ptr()) }, DF_OK);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !own_files(&r.join("parts"), &id).is_empty() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(own_files(&r.join("parts"), &id), Vec::<String>::new());
    unsafe { df_engine_destroy(h) };
    let _ = std::fs::remove_dir_all(&r);
}

/// Phase 7 review: HLS follows the proxy configured in Options (it built its own client and
/// went direct, leaking the user's address with a SOCKS proxy set).
#[test]
fn hls_goes_through_the_configured_proxy() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let segs = segments(3, 4 * 1024, 0x22);
    let expected = segs.concat();
    let srv = rt.block_on(MockHlsServer::start(segs, None, false, None));
    let proxy = rt.block_on(download_testkit::proxy::MockProxy::socks5(None));
    let r = root("hls-proxy");
    let (h, log) = open(&r);
    for (k, v) in [
        ("proxy.mode", "manual".to_string()),
        ("proxy.type", "socks5".to_string()),
        ("proxy.host", "127.0.0.1".to_string()),
        ("proxy.port", proxy.port.to_string()),
    ] {
        let (k, v) = (CString::new(k).unwrap(), CString::new(v).unwrap());
        assert_eq!(unsafe { df_setting_set(h, k.as_ptr(), v.as_ptr()) }, DF_OK);
    }
    let id = add(
        h,
        df_download_add_hls,
        &format!("{}/master.m3u8", srv.base_url),
        "proxied.ts",
        &r.join("out"),
    );
    assert_eq!(start(h, &id), DF_OK);
    let done = wait(log, &id, |e| e.status == DF_STATUS_COMPLETE, "complete");
    assert_eq!(
        sha256_hex(&std::fs::read(done.final_path.unwrap()).unwrap()),
        sha256_hex(&expected)
    );
    assert!(
        proxy.stats.connections.load(Ordering::SeqCst) >= 5,
        "HLS requests bypassed the proxy"
    );
    unsafe { df_engine_destroy(h) };
    let _ = std::fs::remove_dir_all(&r);
}
