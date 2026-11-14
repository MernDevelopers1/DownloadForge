//! P0-T2: byte-integrity matrix. Every successful download must be SHA-256 identical to the
//! served fixture; a mismatching file must never be reported as complete.

use download_core::{DownloadEngine, DownloadStatus, ProgressEvent};
use download_testkit::{fixture, sha256_hex, Faults, MockServer};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

static SEQ: AtomicU32 = AtomicU32::new(0);

struct Run {
    result: Result<Vec<u8>, String>,
    events: Vec<ProgressEvent>,
}

fn scratch() -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("df-integrity-{}-{}", std::process::id(), n));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("parts")).unwrap();
    std::fs::create_dir_all(dir.join("out")).unwrap();
    dir
}

async fn download(url: &str, conns: usize) -> Run {
    download_limited(url, conns, 0).await
}

/// `download` with the global speed limiter set to `limit_kbps` (0 = unlimited).
async fn download_limited(url: &str, conns: usize, limit_kbps: u64) -> Run {
    let dir = scratch();
    let engine = DownloadEngine::new(dir.join("parts")).unwrap();
    engine.set_global_speed_limit(limit_kbps);
    let job = match engine
        .prepare_job("job", url, "fixture.bin", dir.join("out"), conns)
        .await
    {
        Ok(j) => j,
        Err(e) => {
            return Run {
                result: Err(format!("prepare: {e}")),
                events: vec![],
            }
        }
    };
    let (tx, mut rx) = mpsc::channel(10_000);
    let collector = tokio::spawn(async move {
        let mut v = Vec::new();
        while let Some(e) = rx.recv().await {
            v.push(e);
        }
        v
    });
    let res = tokio::time::timeout(
        Duration::from_secs(90),
        engine.start_download(&job.id, CancellationToken::new(), tx),
    )
    .await;
    let events = collector.await.unwrap();
    let result = match res {
        Err(_) => Err("timed out".into()),
        Ok(Err(e)) => Err(e.to_string()),
        Ok(Ok(path)) => Ok(std::fs::read(path).unwrap()),
    };
    let _ = std::fs::remove_dir_all(&dir);
    Run { result, events }
}

/// Asserts the download succeeded and is byte-identical; also checks the no-false-complete invariant.
fn assert_exact(run: &Run, expected: &[u8], case: &str) {
    let got = run
        .result
        .as_ref()
        .unwrap_or_else(|e| panic!("[{case}] download failed: {e}"));
    assert_eq!(got.len(), expected.len(), "[{case}] length mismatch");
    assert_eq!(
        sha256_hex(got),
        sha256_hex(expected),
        "[{case}] SHA-256 mismatch"
    );
    let last = run.events.last().expect("at least one event");
    assert_eq!(
        last.status,
        DownloadStatus::Complete,
        "[{case}] last event must be Complete"
    );
}

/// If the engine reports success, the bytes must match. Failures are allowed (but never false success).
fn assert_never_false_complete(run: &Run, expected: &[u8], case: &str) {
    if let Ok(got) = &run.result {
        assert_eq!(
            sha256_hex(got),
            sha256_hex(expected),
            "[{case}] engine reported success for corrupt data"
        );
    }
    let completes = run
        .events
        .iter()
        .filter(|e| e.status == DownloadStatus::Complete)
        .count();
    if run.result.is_err() {
        assert_eq!(
            completes, 0,
            "[{case}] Complete event emitted for a failed download"
        );
    }
}

#[tokio::test]
async fn matrix_sizes_and_connections() {
    for &size in &[1usize, 255 * 1024, 8 * 1024 * 1024] {
        let body = fixture(size);
        let srv = MockServer::start(body.clone(), Faults::default()).await;
        for &conns in &[1usize, 4, 8, 16, 32] {
            let run = download(&srv.url, conns).await;
            assert_exact(&run, &body, &format!("size={size} conns={conns}"));
        }
    }
}

#[tokio::test]
async fn zero_byte_file() {
    let srv = MockServer::start(Vec::new(), Faults::default()).await;
    let run = download(&srv.url, 8).await;
    assert_exact(&run, &[], "zero-byte");
}

/// Gap §2.1: a segment that is split while its worker is still streaming must not overrun.
#[tokio::test]
async fn dynamic_split_of_inflight_segment() {
    let size = 8 * 1024 * 1024;
    let body = fixture(size);
    let half = (size / 2) as u64;
    let faults = Faults {
        slow_range: Some((half, half + 1024, Duration::from_millis(30))),
        ..Default::default()
    };
    let srv = MockServer::start(body.clone(), faults).await;
    let run = download(&srv.url, 2).await;
    assert_exact(&run, &body, "split-inflight");
}

/// Same, with many connections and every connection throttled so splits happen constantly.
#[tokio::test]
async fn dynamic_split_under_throttle_16_conns() {
    let body = fixture(16 * 1024 * 1024);
    let faults = Faults {
        throttle_per_64k: Some(Duration::from_millis(2)),
        slow_range: Some((0, 1024, Duration::from_millis(25))),
        ..Default::default()
    };
    let srv = MockServer::start(body.clone(), faults).await;
    let run = download(&srv.url, 16).await;
    assert_exact(&run, &body, "split-throttle-16");
}

/// Gap §2.2: server answers 200 + full body to ranged requests.
#[tokio::test]
async fn server_ignores_range() {
    let body = fixture(4 * 1024 * 1024);
    let srv = MockServer::start(
        body.clone(),
        Faults {
            ignore_range: true,
            ..Default::default()
        },
    )
    .await;
    let run = download(&srv.url, 8).await;
    assert_exact(&run, &body, "ignore-range");
}

/// Gap §2.3: HEAD blocked, probe falls back to `Range: bytes=0-0` (Content-Length: 1).
#[tokio::test]
async fn head_blocked_probe_size() {
    let body = fixture(3 * 1024 * 1024);
    let srv = MockServer::start(
        body.clone(),
        Faults {
            head_status: Some(405),
            ..Default::default()
        },
    )
    .await;
    let run = download(&srv.url, 8).await;
    assert_exact(&run, &body, "head-blocked");
}

/// Phase 12 review: a YouTube watch page answers HEAD with `Content-Length: 0` while GET streams
/// the page without a length. The engine trusted the HEAD and finished an empty file as complete.
#[tokio::test]
async fn a_zero_length_head_is_not_trusted() {
    let body = fixture(900 * 1024);
    let srv = MockServer::start(
        body.clone(),
        Faults {
            head_zero_length: true,
            no_content_length: true,
            no_range_headers: true,
            ..Default::default()
        },
    )
    .await;
    let run = download(&srv.url, 8).await;
    assert_exact(&run, &body, "zero-length HEAD, chunked GET");

    // The same HEAD in front of a GET that does send its length and ranges.
    let srv = MockServer::start(
        body.clone(),
        Faults {
            head_zero_length: true,
            ..Default::default()
        },
    )
    .await;
    let run = download(&srv.url, 8).await;
    assert_exact(&run, &body, "zero-length HEAD, ranged GET");
}

/// A file that really is empty still completes, as an empty file.
#[tokio::test]
async fn a_really_empty_file_completes_empty() {
    let body: Vec<u8> = Vec::new();
    let srv = MockServer::start(body.clone(), Faults::default()).await;
    let run = download(&srv.url, 8).await;
    assert_exact(&run, &body, "empty file");
}

/// Persistent keep-alive connections must not hang workers at 100 %.
#[tokio::test]
async fn keep_alive_server() {
    let body = fixture(4 * 1024 * 1024);
    let srv = MockServer::start(
        body.clone(),
        Faults {
            keep_alive: true,
            ..Default::default()
        },
    )
    .await;
    let run = download(&srv.url, 8).await;
    assert_exact(&run, &body, "keep-alive");
}

/// Gap §2.5: connections drop mid-body; the engine must retry and resume from the segment offset.
#[tokio::test]
async fn connection_drops_are_retried() {
    let body = fixture(4 * 1024 * 1024);
    let faults = Faults {
        drop_after_bytes: Some(100 * 1024),
        drop_count: 6,
        ..Default::default()
    };
    let srv = MockServer::start(body.clone(), faults).await;
    let run = download(&srv.url, 4).await;
    assert_exact(&run, &body, "drops");
}

/// Gap §2.5: 503 + Retry-After on the first requests.
#[tokio::test]
async fn transient_503_is_retried() {
    let body = fixture(1024 * 1024);
    let srv = MockServer::start(
        body.clone(),
        Faults {
            transient: Some((503, 1, 2)),
            ..Default::default()
        },
    )
    .await;
    let run = download(&srv.url, 4).await;
    assert_exact(&run, &body, "503-retry");
}

/// Permanent errors must fail (not hang, not complete).
#[tokio::test]
async fn permanent_404_fails() {
    let body = fixture(1024);
    let srv = MockServer::start(
        body.clone(),
        Faults {
            fail_status: Some(404),
            head_status: Some(404),
            ..Default::default()
        },
    )
    .await;
    let run = download(&srv.url, 4).await;
    assert!(run.result.is_err(), "404 must fail");
    assert_never_false_complete(&run, &body, "404");
}

/// The remote file changes mid-download (If-Range mismatch => 200). Output must be the new file
/// entirely, or an error; never a mix of both versions.
#[tokio::test]
async fn remote_file_changes_midway() {
    let v1 = fixture(4 * 1024 * 1024);
    let mut v2 = v1.clone();
    v2.iter_mut().for_each(|b| *b = b.wrapping_add(1));
    let faults = Faults {
        change_after: Some(2),
        alt_body: Some(std::sync::Arc::new(v2.clone())),
        ..Default::default()
    };
    let srv = MockServer::start(v1.clone(), faults).await;
    let run = download(&srv.url, 4).await;
    if let Ok(got) = &run.result {
        assert!(
            sha256_hex(got) == sha256_hex(&v2) || sha256_hex(got) == sha256_hex(&v1),
            "mixed versions written"
        );
    }
    assert_never_false_complete(
        &run,
        if matches!(&run.result, Ok(g) if g == &v1) {
            &v1
        } else {
            &v2
        },
        "etag-change",
    );
}

/// Compressed transfer encodings make byte offsets meaningless; they must be rejected or avoided.
#[tokio::test]
async fn content_encoding_rejected() {
    let body = fixture(512 * 1024);
    let srv = MockServer::start(
        body.clone(),
        Faults {
            fake_gzip: true,
            ..Default::default()
        },
    )
    .await;
    let run = download(&srv.url, 4).await;
    assert!(
        run.result.is_err(),
        "gzip-encoded ranged body must be rejected"
    );
}

/// Redirect chains are followed and the bytes still match.
#[tokio::test]
async fn redirects_followed() {
    let body = fixture(1024 * 1024);
    let srv = MockServer::start(
        body.clone(),
        Faults {
            redirect_hops: 3,
            ..Default::default()
        },
    )
    .await;
    let run = download(&srv.url, 4).await;
    assert_exact(&run, &body, "redirects");
}

/// Large file, many splits. Ignored by default (slow); run with `cargo test -- --ignored`.
#[tokio::test]
#[ignore]
async fn large_256mib_32_connections() {
    let body = fixture(256 * 1024 * 1024);
    let srv = MockServer::start(
        body.clone(),
        Faults {
            slow_range: Some((0, 1024, Duration::from_millis(5))),
            ..Default::default()
        },
    )
    .await;
    let run = download(&srv.url, 32).await;
    assert_exact(&run, &body, "256MiB");
}

/// Phase 1 review fix: a server with no `Content-Length` and no range support stalls mid-body;
/// the retry restarts from byte 0 and the second response is *shorter*. The old bytes past the
/// new end must not survive as a stale tail in the data file.
#[tokio::test]
async fn unknown_length_restart_leaves_no_stale_tail() {
    let first = fixture(1024 * 1024);
    let second: Vec<u8> = fixture(256 * 1024).iter().map(|b| b ^ 0x5a).collect();
    let srv = MockServer::start(
        first,
        Faults {
            no_range_headers: true,
            no_content_length: true,
            stall_after_bytes: Some((512 * 1024, Duration::from_secs(10))),
            drop_count: 1,
            change_after: Some(1),
            alt_body: Some(std::sync::Arc::new(second.clone())),
            ..Default::default()
        },
    )
    .await;

    let dir = scratch();
    let config = download_core::EngineConfig {
        idle_timeout: Duration::from_millis(500),
        ..Default::default()
    };
    let engine = DownloadEngine::with_config(dir.join("parts"), config).unwrap();
    let job = engine
        .prepare_job("job", &srv.url, "fixture.bin", dir.join("out"), 1)
        .await
        .unwrap();
    assert_eq!(job.total_bytes, None, "fixture must have unknown length");
    let (tx, mut rx) = mpsc::channel(10_000);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    let path = tokio::time::timeout(
        Duration::from_secs(60),
        engine.start_download(&job.id, CancellationToken::new(), tx),
    )
    .await
    .expect("timed out")
    .expect("download");
    let got = std::fs::read(path).unwrap();
    assert_eq!(got.len(), second.len(), "stale tail left in output");
    assert_eq!(sha256_hex(&got), sha256_hex(&second));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Phase 1 review fix: every segment row the store has committed must describe bytes that are
/// really in the data file. Progress may lag the file, never lead it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn persisted_progress_never_leads_written_bytes() {
    let body = fixture(8 * 1024 * 1024);
    let srv = MockServer::start(
        body.clone(),
        Faults {
            throttle_per_64k: Some(Duration::from_millis(150)),
            ..Default::default()
        },
    )
    .await;
    let dir = scratch();
    let db = dir.join("downloads.db");
    let store = download_core::persist::JobStore::spawn(&db).unwrap();
    let engine = std::sync::Arc::new(
        DownloadEngine::new(dir.join("parts"))
            .unwrap()
            .with_store(store),
    );
    let job = engine
        .prepare_job("job", &srv.url, "fixture.bin", dir.join("out"), 4)
        .await
        .unwrap();
    let data_path = engine.file_manager().data_part_path(&job.id);
    let (tx, mut rx) = mpsc::channel(10_000);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    let e2 = std::sync::Arc::clone(&engine);
    let id = job.id.clone();
    let task =
        tokio::spawn(async move { e2.start_download(&id, CancellationToken::new(), tx).await });

    let reader = download_storage::Storage::open(&db).unwrap();
    let mut checked = 0usize;
    while !task.is_finished() {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let Ok(file) = std::fs::read(&data_path) else {
            continue; // not created yet, or already renamed into place
        };
        for (_, segs) in reader.load_all().unwrap() {
            for s in segs.iter().filter(|s| s.downloaded > 0) {
                let (a, b) = (s.start as usize, (s.start + s.downloaded) as usize);
                assert_eq!(
                    &file[a..b],
                    &body[a..b],
                    "segment {} claims {} bytes not present in the data file",
                    s.idx,
                    s.downloaded
                );
                checked += 1;
            }
        }
    }
    let path = task.await.unwrap().expect("download");
    assert_eq!(sha256_hex(&std::fs::read(path).unwrap()), sha256_hex(&body));
    assert!(checked > 0, "no persisted segment progress was observed");
    let _ = std::fs::remove_dir_all(&dir);
}

/// P3 exit gate: the integrity matrix still holds with the speed limiter enabled (the limiter
/// sits between receiving a chunk and claiming/writing it, contract A5.10).
#[tokio::test]
async fn matrix_under_speed_limit() {
    const LIMIT: u64 = 8 * 1024; // 8 MB/s keeps the test short but every chunk is throttled
    let body = fixture(1024 * 1024 + 4321);
    let cases: Vec<(&str, Faults, usize)> = vec![
        ("plain-8", Faults::default(), 8),
        (
            "drops-4",
            Faults {
                drop_after_bytes: Some(64 * 1024),
                drop_count: 6,
                ..Default::default()
            },
            4,
        ),
        (
            "503-4",
            Faults {
                transient: Some((503, 1, 2)),
                ..Default::default()
            },
            4,
        ),
        (
            "ignore-range-4",
            Faults {
                ignore_range: true,
                ..Default::default()
            },
            4,
        ),
        (
            "keep-alive-6",
            Faults {
                keep_alive: true,
                ..Default::default()
            },
            6,
        ),
    ];
    for (name, faults, conns) in cases {
        let srv = MockServer::start(body.clone(), faults).await;
        let run = download_limited(&srv.url, conns, LIMIT).await;
        assert_exact(&run, &body, &format!("limited/{name}"));
    }
}

/// P4-1 review: the Options dialog's "max retries" reaches the engine at runtime. Three transient
/// 503s exhaust a budget of one retry, but a budget of eight completes with the right bytes.
#[tokio::test]
async fn max_retries_setting_applies_at_runtime() {
    let data = fixture(128 * 1024);
    let faults = || Faults {
        transient: Some((503, 0, 3)),
        ..Default::default()
    };

    let server = MockServer::start(data.clone(), faults()).await;
    let dir = scratch();
    let engine = DownloadEngine::new(dir.join("parts")).unwrap();
    engine.set_max_retries(1);
    assert_eq!(engine.max_retries(), 1);
    let job = engine
        .prepare_job("retry-low", &server.url, "f.bin", dir.join("out"), 1)
        .await
        .unwrap();
    let (tx, mut rx) = mpsc::channel(256);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    let res = engine
        .start_download(&job.id, CancellationToken::new(), tx)
        .await;
    assert!(res.is_err(), "one retry cannot survive three 503s");

    let server = MockServer::start(data.clone(), faults()).await;
    let dir = scratch();
    let engine = DownloadEngine::new(dir.join("parts")).unwrap();
    engine.set_max_retries(8);
    let job = engine
        .prepare_job("retry-high", &server.url, "f.bin", dir.join("out"), 1)
        .await
        .unwrap();
    let (tx, mut rx) = mpsc::channel(256);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    let dest = engine
        .start_download(&job.id, CancellationToken::new(), tx)
        .await
        .expect("eight retries survive three 503s");
    assert_eq!(sha256_hex(&std::fs::read(dest).unwrap()), sha256_hex(&data));
}

#[tokio::test]
async fn open_ended_zero_byte_body_fails_instead_of_completing() {
    let faults = Faults {
        no_content_length: true,
        no_range_headers: true,
        ..Default::default()
    };
    let srv = MockServer::start(Vec::new(), faults).await;
    let dir = scratch();
    let engine = DownloadEngine::new(dir.join("parts")).unwrap();
    engine.set_max_retries(2);
    let job = engine
        .prepare_job("zero-open", &srv.url, "watch.html", dir.join("out"), 1)
        .await
        .unwrap();
    let (tx, mut rx) = mpsc::channel(100);
    let collector = tokio::spawn(async move {
        let mut v = Vec::new();
        while let Some(e) = rx.recv().await {
            v.push(e);
        }
        v
    });
    let res = engine
        .start_download(&job.id, CancellationToken::new(), tx)
        .await;
    let events = collector.await.unwrap();
    assert!(
        res.is_err(),
        "a 0-byte body on an open-ended stream must not complete as success"
    );
    let completes = events
        .iter()
        .filter(|e| e.status == DownloadStatus::Complete)
        .count();
    assert_eq!(
        completes, 0,
        "Complete event must not be emitted for a 0-byte open-ended body"
    );
    let final_file = dir.join("out").join("watch.html");
    assert!(
        !final_file.exists(),
        "0-byte file must not be left in final location on disk"
    );
}

/// User report 2026-11-12 (YouTube via yt-dlp at ~28 KB/s): googlevideo paces one long range to
/// playback speed; yt-dlp asks for <= 10 MiB per request. With a request cap every range the
/// engine sends stays within it, a segment continues with the next range at once, and the file
/// is byte-identical.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn capped_requests_stay_within_the_cap_and_assemble_exactly() {
    const CAP: u64 = 64 * 1024;
    let body = fixture(1024 * 1024 + 123);
    let srv = MockServer::start(body.clone(), Faults::default()).await;
    let dir = scratch();
    let config = download_core::EngineConfig {
        max_request_bytes: Some(CAP),
        ..Default::default()
    };
    let engine = DownloadEngine::with_config(dir.join("parts"), config).unwrap();
    let job = engine
        .prepare_job("job", &srv.url, "fixture.bin", dir.join("out"), 2)
        .await
        .unwrap();
    let (tx, mut rx) = mpsc::channel(10_000);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    let started = std::time::Instant::now();
    let path = tokio::time::timeout(
        Duration::from_secs(60),
        engine.start_download(&job.id, CancellationToken::new(), tx),
    )
    .await
    .expect("timed out")
    .expect("download");
    assert_eq!(sha256_hex(&std::fs::read(path).unwrap()), sha256_hex(&body));
    let ranges = srv.stats.ranges.lock().unwrap().clone();
    let mut sized = 0;
    for r in &ranges {
        if let Some((a, b)) = r.trim_start_matches("bytes=").split_once('-') {
            if let (Ok(a), Ok(b)) = (a.parse::<u64>(), b.parse::<u64>()) {
                assert!(b - a < CAP, "range {r} exceeds the cap");
                sized += 1;
            }
        }
    }
    assert!(sized >= 16, "expected many capped requests, got {ranges:?}");
    // Continuing a capped segment is immediate, not a retry with back-off.
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "took {:?}",
        started.elapsed()
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// P12F-2: photo, carousel, and photo+music fixture downloads must assemble with exact SHA-256.
#[tokio::test]
async fn instagram_photo_and_carousel_fixtures_assemble_with_exact_sha256() {
    // 1. Single photo fixture (e.g. 100,986 bytes matching the user's Dfmz93XygN0 post).
    let photo_body = fixture(100_986);
    let photo_srv = MockServer::start(photo_body.clone(), Faults::default()).await;
    let run_photo = download(&photo_srv.url, 4).await;
    assert_exact(&run_photo, &photo_body, "single-photo-Dfmz93XygN0");

    // 2. Carousel item 1 and item 2.
    let item1_body = fixture(245_120);
    let srv1 = MockServer::start(item1_body.clone(), Faults::default()).await;
    let run1 = download(&srv1.url, 4).await;
    assert_exact(&run1, &item1_body, "carousel-item-1");

    let item2_body = fixture(312_890);
    let srv2 = MockServer::start(item2_body.clone(), Faults::default()).await;
    let run2 = download(&srv2.url, 4).await;
    assert_exact(&run2, &item2_body, "carousel-item-2");

    // 3. Attached music audio track for photo+music post.
    let audio_body = fixture(89_400);
    let srv_audio = MockServer::start(audio_body.clone(), Faults::default()).await;
    let run_audio = download(&srv_audio.url, 4).await;
    assert_exact(&run_audio, &audio_body, "photo-music-audio-track");
}
