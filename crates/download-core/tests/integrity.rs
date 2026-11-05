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
    let dir = scratch();
    let engine = DownloadEngine::new(dir.join("parts")).unwrap();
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
