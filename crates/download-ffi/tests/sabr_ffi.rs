//! SABR download lifecycle, offline end-to-end testing, and browser session refresh.

use download_ffi::*;
use download_sabr::{MockSabrOptions, MockSabrServer};
use sha2::{Digest, Sha256};
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::path::PathBuf;
use std::time::Duration;

struct Fixture {
    handle: DfEngineHandle,
    out: PathBuf,
    parts: PathBuf,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir()
            .join("df_ffi_sabr_test")
            .join(name)
            .join(uuid::Uuid::new_v4().to_string());
        std::fs::create_dir_all(&dir).unwrap();
        let parts = dir.join("parts");
        std::fs::create_dir_all(&parts).unwrap();
        let parts_c = CString::new(parts.to_str().unwrap()).unwrap();
        let handle = unsafe { df_engine_create(parts_c.as_ptr()) };
        assert!(!handle.is_null());
        no_ytdlp_fallback(handle);
        Self {
            handle,
            out: dir.join("out"),
            parts,
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe { df_engine_destroy(self.handle) };
            self.handle = std::ptr::null_mut();
        }
        let _ = std::fs::remove_dir_all(self.out.parent().unwrap());
    }
}

fn sample_sabr_json(url: &str) -> String {
    format!(
        r#"{{
        "videoId": "dQw4w9WgXcQ",
        "serverAbrStreamingUrl": "{}",
        "videoPlaybackUstreamerConfig": "ZHVtbXlfdXN0cmVhbWVyX2NvbmZpZw==",
        "audioItag": 140,
        "formats": [
            {{
                "itag": 140,
                "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"",
                "contentLength": "128",
                "approxDurationMs": "2000"
            }}
        ]
    }}"#,
        url
    )
}

#[test]
fn test_sabr_offline_end_to_end_and_parts_location() {
    let rt = tokio::runtime::Runtime::new().unwrap();

    let audio_chunk1 = b"SABR_AUDIO_CHUNK_PART_1_HELLO_WORLD_TEST".to_vec();
    let audio_chunk2 = b"_SABR_AUDIO_CHUNK_PART_2_FINISHED".to_vec();
    let mut expected_audio = Vec::new();
    expected_audio.extend_from_slice(&audio_chunk1);
    expected_audio.extend_from_slice(&audio_chunk2);

    let expected_sha256 = format!("{:x}", Sha256::digest(&expected_audio));

    let server = rt.block_on(MockSabrServer::start(MockSabrOptions {
        audio_chunks: vec![audio_chunk1, audio_chunk2],
        ..Default::default()
    }));

    let f = Fixture::new("sabr_e2e");
    let sabr_json = sample_sabr_json(&server.base_url);
    let c_sabr = CString::new(sabr_json).unwrap();
    let c_dest = CString::new(f.out.to_str().unwrap()).unwrap();
    let c_name = CString::new("song.mp4").unwrap();

    let mut id_buf = [0 as c_char; 64];
    let rc = unsafe {
        df_download_add_sabr(
            f.handle,
            c_sabr.as_ptr(),
            c_name.as_ptr(),
            c_dest.as_ptr(),
            std::ptr::null(),
            id_buf.as_mut_ptr(),
            id_buf.len() as u32,
        )
    };
    assert_eq!(rc, DF_OK);
    let job_id = unsafe { CStr::from_ptr(id_buf.as_ptr()).to_str().unwrap() }.to_string();

    let c_job_id = CString::new(job_id.clone()).unwrap();
    let start_rc = unsafe { df_download_start(f.handle, c_job_id.as_ptr()) };
    assert_eq!(start_rc, DF_OK);

    // Wait until download completes
    let mut finished = false;
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while std::time::Instant::now() < deadline {
        let mut list: *mut DfJobInfo = std::ptr::null_mut();
        let mut count: u32 = 0;
        let rc = unsafe { df_download_list(f.handle, &mut list, &mut count) };
        if rc == DF_OK && count > 0 {
            let item = unsafe { &*list };
            if item.status == DF_STATUS_COMPLETE {
                finished = true;
                unsafe { df_download_list_free(list, count) };
                break;
            }
            if item.status == DF_STATUS_ERROR {
                let err_msg = if item.error_message.is_null() {
                    "null"
                } else {
                    unsafe { CStr::from_ptr(item.error_message).to_str().unwrap() }
                };
                panic!("SABR job failed unexpectedly with error: {}", err_msg);
            }
            unsafe { df_download_list_free(list, count) };
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(finished, "SABR job did not complete within deadline");

    // Verify final file
    let final_file = f.out.join("song.mp4");
    assert!(final_file.exists(), "Final downloaded file does not exist");
    let downloaded_bytes = std::fs::read(&final_file).unwrap();

    let actual_sha256 = format!("{:x}", Sha256::digest(&downloaded_bytes));
    assert_eq!(actual_sha256, expected_sha256);

    // Verify R18: partial parts lived in the engine parts dir during transfer and are cleaned up on completion
    let audio_part_path = f.parts.join(format!("{}.audio.mp4", job_id));
    assert!(
        !audio_part_path.exists(),
        "Part file should have been moved/cleaned after completion"
    );
    // Ensure no files were leaked in /tmp
    let tmp_audio = std::path::Path::new("/tmp").join(format!("{}.audio.mp4", job_id));
    assert!(!tmp_audio.exists(), "Part file was leaked in /tmp");
}

#[test]
fn test_sabr_browser_session_refresh_and_resume() {
    let rt = tokio::runtime::Runtime::new().unwrap();

    // Server 1 returns SABR error SESSION_EXPIRED
    let server_expired = rt.block_on(MockSabrServer::start(MockSabrOptions {
        return_sabr_error: true,
        ..Default::default()
    }));

    let audio_chunk1 = b"REFRESHED_SABR_AUDIO_PART_DATA_123456789".to_vec();
    let expected_sha256 = format!("{:x}", Sha256::digest(&audio_chunk1));

    // Server 2 delivers the audio successfully
    let server_fresh = rt.block_on(MockSabrServer::start(MockSabrOptions {
        audio_chunks: vec![audio_chunk1],
        ..Default::default()
    }));

    let f = Fixture::new("sabr_refresh");
    let sabr_json_expired = sample_sabr_json(&server_expired.base_url);
    let c_sabr = CString::new(sabr_json_expired).unwrap();
    let c_dest = CString::new(f.out.to_str().unwrap()).unwrap();
    let c_name = CString::new("refreshed_video.mp4").unwrap();

    let mut id_buf = [0 as c_char; 64];
    let rc = unsafe {
        df_download_add_sabr(
            f.handle,
            c_sabr.as_ptr(),
            c_name.as_ptr(),
            c_dest.as_ptr(),
            std::ptr::null(),
            id_buf.as_mut_ptr(),
            id_buf.len() as u32,
        )
    };
    assert_eq!(rc, DF_OK);
    let job_id = unsafe { CStr::from_ptr(id_buf.as_ptr()).to_str().unwrap() }.to_string();
    let c_job_id = CString::new(job_id.clone()).unwrap();

    // Start job against expired server
    let start_rc = unsafe { df_download_start(f.handle, c_job_id.as_ptr()) };
    assert_eq!(start_rc, DF_OK);

    // Wait until it transitions to ERROR
    let mut saw_error = false;
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while std::time::Instant::now() < deadline {
        let mut list: *mut DfJobInfo = std::ptr::null_mut();
        let mut count: u32 = 0;
        let rc = unsafe { df_download_list(f.handle, &mut list, &mut count) };
        if rc == DF_OK && count > 0 {
            let item = unsafe { &*list };
            if item.status == DF_STATUS_ERROR {
                saw_error = true;
                unsafe { df_download_list_free(list, count) };
                break;
            }
            unsafe { df_download_list_free(list, count) };
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(saw_error, "SABR job did not fail with error as expected");

    // Now perform browser refresh: df_download_refresh_sabr with fresh session JSON
    let sabr_json_fresh = sample_sabr_json(&server_fresh.base_url);
    let c_fresh_sabr = CString::new(sabr_json_fresh).unwrap();

    let refresh_rc = unsafe {
        df_download_refresh_sabr(
            f.handle,
            c_job_id.as_ptr(),
            c_fresh_sabr.as_ptr(),
            std::ptr::null(),
        )
    };
    assert_eq!(refresh_rc, DF_OK);

    // Restart the refreshed job
    let restart_rc = unsafe { df_download_start(f.handle, c_job_id.as_ptr()) };
    assert_eq!(restart_rc, DF_OK);

    // Wait until it completes
    let mut finished = false;
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while std::time::Instant::now() < deadline {
        let mut list: *mut DfJobInfo = std::ptr::null_mut();
        let mut count: u32 = 0;
        let rc = unsafe { df_download_list(f.handle, &mut list, &mut count) };
        if rc == DF_OK && count > 0 {
            let item = unsafe { &*list };
            if item.status == DF_STATUS_COMPLETE {
                finished = true;
                unsafe { df_download_list_free(list, count) };
                break;
            }
            unsafe { df_download_list_free(list, count) };
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(
        finished,
        "Refreshed SABR job did not complete within deadline"
    );

    // Verify downloaded content and checksum
    let final_file = f.out.join("refreshed_video.mp4");
    assert!(final_file.exists());
    let downloaded_bytes = std::fs::read(&final_file).unwrap();

    let actual_sha256 = format!("{:x}", Sha256::digest(&downloaded_bytes));
    assert_eq!(actual_sha256, expected_sha256);
}

fn job_status(h: DfEngineHandle, id: &str) -> Option<i32> {
    let mut list: *mut DfJobInfo = std::ptr::null_mut();
    let mut count: u32 = 0;
    if unsafe { df_download_list(h, &mut list, &mut count) } != DF_OK {
        return None;
    }
    let mut out = None;
    for i in 0..count as usize {
        let item = unsafe { &*list.add(i) };
        if unsafe { CStr::from_ptr(item.id) }.to_str().unwrap() == id {
            out = Some(item.status);
        }
    }
    unsafe { df_download_list_free(list, count) };
    out
}

fn wait_status(h: DfEngineHandle, id: &str, want: i32) {
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while std::time::Instant::now() < deadline {
        if job_status(h, id) == Some(want) {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!(
        "job {id} never reached status {want}: {:?}",
        job_status(h, id)
    );
}

fn add_sabr(
    h: DfEngineHandle,
    json: &str,
    dest: &std::path::Path,
    headers: Option<&str>,
) -> String {
    let c_sabr = CString::new(json).unwrap();
    let c_dest = CString::new(dest.to_str().unwrap()).unwrap();
    let c_name = CString::new("resent.mp4").unwrap();
    let c_headers = headers.map(|s| CString::new(s).unwrap());
    let mut id_buf = [0 as c_char; 64];
    let rc = unsafe {
        df_download_add_sabr(
            h,
            c_sabr.as_ptr(),
            c_name.as_ptr(),
            c_dest.as_ptr(),
            c_headers.as_ref().map_or(std::ptr::null(), |c| c.as_ptr()),
            id_buf.as_mut_ptr(),
            id_buf.len() as u32,
        )
    };
    assert_eq!(rc, DF_OK);
    unsafe { CStr::from_ptr(id_buf.as_ptr()) }
        .to_str()
        .unwrap()
        .to_string()
}

// P8-0b through the production path: the desktop calls `df_download_add_sabr` whenever the
// browser sends a YouTube video. After the session expired (and here, after a restart, where a
// SABR job comes back with no session at all), the browser's fresh session must continue the
// same job instead of creating a duplicate that leaves the failed one behind.
#[test]
fn browser_resend_continues_the_failed_sabr_job_after_a_restart() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let expired = rt.block_on(MockSabrServer::start(MockSabrOptions {
        return_sabr_error: true,
        ..Default::default()
    }));
    let audio = b"RESENT_FROM_BROWSER_AUDIO_BYTES_0123456789".to_vec();
    let expected_sha256 = format!("{:x}", Sha256::digest(&audio));
    let fresh = rt.block_on(MockSabrServer::start(MockSabrOptions {
        audio_chunks: vec![audio],
        ..Default::default()
    }));

    let mut f = Fixture::new("sabr_resend");
    let id = add_sabr(f.handle, &sample_sabr_json(&expired.base_url), &f.out, None);
    let c_id = CString::new(id.clone()).unwrap();
    assert_eq!(unsafe { df_download_start(f.handle, c_id.as_ptr()) }, DF_OK);
    wait_status(f.handle, &id, DF_STATUS_ERROR);

    // Restart the engine on the same data.
    unsafe { df_engine_destroy(f.handle) };
    f.handle = std::ptr::null_mut();
    let parts_c = CString::new(f.parts.to_str().unwrap()).unwrap();
    let h = unsafe { df_engine_create(parts_c.as_ptr()) };
    no_ytdlp_fallback(h);
    assert!(!h.is_null());
    f.handle = h;

    let again = add_sabr(h, &sample_sabr_json(&fresh.base_url), &f.out, None);
    assert_eq!(
        again, id,
        "the re-sent video must continue the existing job"
    );
    assert_eq!(unsafe { df_download_start(h, c_id.as_ptr()) }, DF_OK);
    wait_status(h, &id, DF_STATUS_COMPLETE);

    let bytes = std::fs::read(f.out.join("resent.mp4")).unwrap();
    assert_eq!(format!("{:x}", Sha256::digest(&bytes)), expected_sha256);

    let mut list: *mut DfJobInfo = std::ptr::null_mut();
    let mut count: u32 = 0;
    assert_eq!(unsafe { df_download_list(h, &mut list, &mut count) }, DF_OK);
    unsafe { df_download_list_free(list, count) };
    assert_eq!(count, 1, "no duplicate job");
}

#[test]
fn browser_sabr_job_is_public_only_and_rejects_loopback_streaming_url() {
    let f = Fixture::new("sabr_public_only");
    // Passing non-null headers (simulating browser context handoff) enforces public_only
    let sabr_loopback = sample_sabr_json("http://127.0.0.1:9999/videoplayback");
    let fname = CString::new("test_sabr.mp4").unwrap();
    let dest = CString::new(f.out.to_str().unwrap()).unwrap();
    let sabr_c = CString::new(sabr_loopback).unwrap();
    let headers_c = CString::new(r#"{"Referer":"https://www.youtube.com/"}"#).unwrap();
    let mut out_id = vec![0u8; 64];

    let rc = unsafe {
        df_download_add_sabr(
            f.handle,
            sabr_c.as_ptr(),
            fname.as_ptr(),
            dest.as_ptr(),
            headers_c.as_ptr(),
            out_id.as_mut_ptr() as *mut c_char,
            out_id.len() as u32,
        )
    };
    assert_eq!(rc, DF_OK);
    let job_id = unsafe { CStr::from_ptr(out_id.as_ptr() as *const c_char) }
        .to_str()
        .unwrap();
    let c_id = CString::new(job_id).unwrap();
    assert_eq!(unsafe { df_download_start(f.handle, c_id.as_ptr()) }, DF_OK);

    // Wait for the job to complete or fail
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        let mut list: *mut DfJobInfo = std::ptr::null_mut();
        let mut count: u32 = 0;
        assert_eq!(
            unsafe { df_download_list(f.handle, &mut list, &mut count) },
            DF_OK
        );
        for i in 0..count as usize {
            let info = unsafe { &*list.add(i) };
            let id = unsafe { CStr::from_ptr(info.id) }.to_str().unwrap();
            if id == job_id && (info.status == DF_STATUS_ERROR || info.status == DF_STATUS_COMPLETE)
            {
                assert_eq!(info.status, DF_STATUS_ERROR, "browser SABR job must fail");
                let err_code = if info.error_code.is_null() {
                    ""
                } else {
                    unsafe { CStr::from_ptr(info.error_code) }.to_str().unwrap()
                };
                assert_eq!(
                    err_code, "POLICY_BLOCKED",
                    "error code must be POLICY_BLOCKED"
                );
                unsafe { df_download_list_free(list, count) };
                return;
            }
        }
        unsafe { df_download_list_free(list, count) };
        assert!(
            std::time::Instant::now() < deadline,
            "job never reached error state"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[test]
fn browser_resend_preserves_public_only_after_a_restart() {
    let mut f = Fixture::new("sabr_resend_pub");
    let sabr_first = sample_sabr_json("http://127.0.0.1:9998/videoplayback");
    let dest = f.out.clone();
    let headers_json = r#"{"Referer":"https://www.youtube.com/"}"#;

    // 1. Initial non-browser add without headers -> public_only = false
    let id = add_sabr(f.handle, &sabr_first, &dest, None);

    // Verify storage has public_only = false initially
    let db_path = f.parts.join("downloads.db");
    {
        let storage = download_storage::Storage::open(&db_path).unwrap();
        let rec = storage.get_download(&id).unwrap().unwrap();
        assert!(
            !rec.public_only,
            "initial non-browser SABR must not be public_only"
        );
    }

    // 2. Restart the engine
    unsafe { df_engine_destroy(f.handle) };
    f.handle = std::ptr::null_mut();
    let parts_c = CString::new(f.parts.to_str().unwrap()).unwrap();
    let h = unsafe { df_engine_create(parts_c.as_ptr()) };
    no_ytdlp_fallback(h);
    assert!(!h.is_null());
    f.handle = h;

    // 3. Browser re-sends with headers -> refresh_sabr_job must upgrade to public_only = true (A5.15)
    let sabr_second = sample_sabr_json("http://127.0.0.1:9997/videoplayback");
    let again = add_sabr(h, &sabr_second, &dest, Some(headers_json));
    assert_eq!(again, id, "must continue the existing job");

    // Verify that storage was upgraded to public_only by refresh_sabr_job
    {
        let storage = download_storage::Storage::open(&db_path).unwrap();
        let rec2 = storage.get_download(&id).unwrap().unwrap();
        assert!(
            rec2.public_only,
            "browser re-sent SABR job with headers must upgrade to public_only (A5.15)"
        );
    }

    // 4. Subsequent re-send without headers must NOT downgrade public_only back to false
    let sabr_third = sample_sabr_json("http://127.0.0.1:9996/videoplayback");
    let third = add_sabr(h, &sabr_third, &dest, None);
    assert_eq!(third, id);
    {
        let storage = download_storage::Storage::open(&db_path).unwrap();
        let rec3 = storage.get_download(&id).unwrap().unwrap();
        assert!(
            rec3.public_only,
            "subsequent re-send without headers must preserve public_only (A5.15)"
        );
    }

    // 5. Starting the re-sent job against loopback streaming URL must be blocked by policy
    let c_id = CString::new(id.clone()).unwrap();
    assert_eq!(unsafe { df_download_start(h, c_id.as_ptr()) }, DF_OK);

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let mut failed_with_policy = false;
    while std::time::Instant::now() < deadline {
        let mut list: *mut DfJobInfo = std::ptr::null_mut();
        let mut count: u32 = 0;
        assert_eq!(unsafe { df_download_list(h, &mut list, &mut count) }, DF_OK);
        for i in 0..count as usize {
            let info = unsafe { &*list.add(i) };
            let jid = unsafe { CStr::from_ptr(info.id) }.to_str().unwrap();
            if jid == id && info.status == DF_STATUS_ERROR {
                let err_code = if info.error_code.is_null() {
                    ""
                } else {
                    unsafe { CStr::from_ptr(info.error_code) }.to_str().unwrap()
                };
                assert_eq!(err_code, "POLICY_BLOCKED");
                failed_with_policy = true;
                break;
            }
        }
        unsafe { df_download_list_free(list, count) };
        if failed_with_policy {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(
        failed_with_policy,
        "resumed SABR job must enforce public_only"
    );
}

// User report 2026-11-12: a YouTube download sent ~5000 requests that returned no media (the
// server wanted a PO token), then merged two empty files and failed in FFmpeg ("moov atom not
// found"). It must stop after a few empty answers, say why, and leave no output file.
#[test]
fn a_session_that_gets_no_media_fails_fast_with_the_reason() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let server = rt.block_on(MockSabrServer::start(MockSabrOptions {
        no_media: true,
        ..Default::default()
    }));
    let f = Fixture::new("sabr_no_media");
    let c_sabr = CString::new(sample_sabr_json(&server.base_url)).unwrap();
    let c_dest = CString::new(f.out.to_str().unwrap()).unwrap();
    let c_name = CString::new("nothing.mp4").unwrap();
    let mut id_buf = [0 as c_char; 64];
    let rc = unsafe {
        df_download_add_sabr(
            f.handle,
            c_sabr.as_ptr(),
            c_name.as_ptr(),
            c_dest.as_ptr(),
            std::ptr::null(),
            id_buf.as_mut_ptr(),
            64,
        )
    };
    assert_eq!(rc, DF_OK);
    let id = unsafe { CStr::from_ptr(id_buf.as_ptr()) }.to_owned();
    assert_eq!(unsafe { df_download_start(f.handle, id.as_ptr()) }, DF_OK);
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    let mut message = None;
    while std::time::Instant::now() < deadline && message.is_none() {
        let mut list: *mut DfJobInfo = std::ptr::null_mut();
        let mut count: u32 = 0;
        if unsafe { df_download_list(f.handle, &mut list, &mut count) } == DF_OK && count > 0 {
            let item = unsafe { &*list };
            assert_ne!(item.status, DF_STATUS_COMPLETE, "an empty stream completed");
            if item.status == DF_STATUS_ERROR && !item.error_message.is_null() {
                message = Some(
                    unsafe { CStr::from_ptr(item.error_message) }
                        .to_string_lossy()
                        .into_owned(),
                );
            }
            unsafe { df_download_list_free(list, count) };
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let message = message.expect("the job never failed");
    assert!(message.to_lowercase().contains("no media"), "{message}");
    assert!(message.contains("PO token"), "{message}");
    assert!(
        !message.contains("moov"),
        "it still ran the muxer: {message}"
    );
    let requests = server
        .request_count
        .load(std::sync::atomic::Ordering::SeqCst);
    assert!(requests <= 5, "kept asking: {requests} requests");
    assert!(!f.out.join("nothing.mp4").exists());
}

/// These tests check SABR itself; with yt-dlp installed on the machine a refused stream would
/// otherwise continue through yt-dlp (ytdlp_ffi.rs covers that path with a fake yt-dlp).
fn no_ytdlp_fallback(h: DfEngineHandle) {
    let (k, v) = (
        CString::new("ytdlp.youtube_fallback").unwrap(),
        CString::new("false").unwrap(),
    );
    assert_eq!(unsafe { df_setting_set(h, k.as_ptr(), v.as_ptr()) }, DF_OK);
}
