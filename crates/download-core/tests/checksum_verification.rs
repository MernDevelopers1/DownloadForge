use download_core::engine::{DownloadEngine, ProgressEvent};
use download_core::state::DownloadStatus;
use download_files::checksum::{compute_bytes_checksum, ChecksumAlgorithm, ExpectedChecksum};
use download_testkit::{fixture, Faults, MockServer};
use std::sync::atomic::{AtomicU32, Ordering};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

static SEQ: AtomicU32 = AtomicU32::new(0);

#[tokio::test]
async fn failed_overwrite_keeps_the_previous_file() {
    let dir = scratch();
    let engine = DownloadEngine::new(dir.join("parts")).unwrap();
    let server = MockServer::start(fixture(8192), Faults::default()).await;
    let out = dir.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let original = out.join("old.bin");
    std::fs::write(&original, b"original").unwrap();
    let job = engine
        .prepare_job("replace", &server.url, "old.bin", out, 1)
        .await
        .unwrap();
    engine
        .set_job_file_exists_policy(&job.id, Some(download_files::FileExistsPolicy::Overwrite))
        .await;
    engine
        .set_job_checksum(
            &job.id,
            ExpectedChecksum::new(ChecksumAlgorithm::Sha256, &"0".repeat(64)),
        )
        .await
        .unwrap();
    let (tx, mut rx) = mpsc::channel::<ProgressEvent>(100);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    let error = engine
        .start_download(&job.id, CancellationToken::new(), tx)
        .await
        .unwrap_err();
    assert_eq!(error.code(), "CHECKSUM_MISMATCH");
    assert_eq!(std::fs::read(original).unwrap(), b"original");
    let _ = std::fs::remove_dir_all(dir);
}

fn scratch() -> std::path::PathBuf {
    let n = SEQ.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("df-checksum-{}-{}", std::process::id(), n));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("parts")).unwrap();
    std::fs::create_dir_all(dir.join("out")).unwrap();
    dir
}

#[tokio::test]
async fn test_checksum_verification_matching_and_mismatching() {
    let body = fixture(64 * 1024);
    let server = MockServer::start(body.clone(), Faults::default()).await;

    let dir = scratch();
    let engine = DownloadEngine::new(dir.join("parts")).unwrap();

    // --- Case 1: Matching SHA-256 completes successfully ---
    let matching_sha256 = compute_bytes_checksum(&body, ChecksumAlgorithm::Sha256);
    let job1 = engine
        .prepare_job(
            "job-matching",
            &server.url,
            "matching.bin",
            dir.join("out"),
            2,
        )
        .await
        .unwrap();

    engine
        .set_job_checksum(
            &job1.id,
            ExpectedChecksum::new(ChecksumAlgorithm::Sha256, matching_sha256),
        )
        .await
        .unwrap();

    let (tx1, mut rx1) = mpsc::channel::<ProgressEvent>(100);
    let rx_task = tokio::spawn(async move {
        let mut last_status = DownloadStatus::Created;
        while let Some(ev) = rx1.recv().await {
            last_status = ev.status;
            if matches!(
                last_status,
                DownloadStatus::Complete | DownloadStatus::Error
            ) {
                return last_status;
            }
        }
        last_status
    });

    let res1 = engine
        .start_download(&job1.id, CancellationToken::new(), tx1)
        .await;
    assert!(res1.is_ok(), "matching checksum transfer must succeed");
    let terminal1 = rx_task.await.unwrap();
    assert_eq!(terminal1, DownloadStatus::Complete);

    let out_file1 = dir.join("out").join("matching.bin");
    assert!(out_file1.exists());
    assert_eq!(std::fs::read(&out_file1).unwrap(), body);

    // --- Case 2: Mismatching SHA-256 fails with CHECKSUM_MISMATCH and never completes ---
    let job2 = engine
        .prepare_job(
            "job-mismatch",
            &server.url,
            "mismatch.bin",
            dir.join("out"),
            2,
        )
        .await
        .unwrap();

    engine
        .set_job_checksum(
            &job2.id,
            ExpectedChecksum::new(
                ChecksumAlgorithm::Sha256,
                "0000000000000000000000000000000000000000000000000000000000000000",
            ),
        )
        .await
        .unwrap();

    let (tx2, mut rx2) = mpsc::channel::<ProgressEvent>(100);
    let rx_task2 = tokio::spawn(async move {
        let mut st = DownloadStatus::Created;
        while let Some(ev) = rx2.recv().await {
            st = ev.status;
            if matches!(st, DownloadStatus::Complete | DownloadStatus::Error) {
                return st;
            }
        }
        st
    });

    let res2 = engine
        .start_download(&job2.id, CancellationToken::new(), tx2)
        .await;
    assert!(res2.is_err(), "mismatching checksum transfer must fail");
    let err = res2.err().unwrap();
    assert_eq!(err.code(), "CHECKSUM_MISMATCH");

    let terminal2 = rx_task2.await.unwrap();
    assert_eq!(terminal2, DownloadStatus::Error);

    let out_file2 = dir.join("out").join("mismatch.bin");
    assert!(
        !out_file2.exists(),
        "corrupted/mismatched file must not remain at destination"
    );
}

/// Phase 3 review: after CHECKSUM_MISMATCH the job must be startable again and download the
/// file afresh. Before the fix the mismatched file was deleted while every segment stayed
/// "done", so a retry failed on missing data forever.
#[tokio::test]
async fn checksum_mismatch_job_can_be_retried() {
    let body = fixture(96 * 1024);
    let server = MockServer::start(body.clone(), Faults::default()).await;
    let dir = scratch();
    let engine = DownloadEngine::new(dir.join("parts")).unwrap();
    engine
        .prepare_job("retry", &server.url, "retry.bin", dir.join("out"), 3)
        .await
        .unwrap();
    engine
        .set_job_checksum("retry", ExpectedChecksum::new(ChecksumAlgorithm::Md5, "00"))
        .await
        .unwrap();
    let (tx, mut rx) = mpsc::channel::<ProgressEvent>(256);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    let err = engine
        .start_download("retry", CancellationToken::new(), tx)
        .await
        .unwrap_err();
    assert_eq!(err.code(), "CHECKSUM_MISMATCH");

    // The user corrects the expected value (e.g. a typo) and starts again.
    let good = compute_bytes_checksum(&body, ChecksumAlgorithm::Md5);
    engine
        .set_job_checksum("retry", ExpectedChecksum::new(ChecksumAlgorithm::Md5, good))
        .await
        .unwrap();
    let (tx, mut rx) = mpsc::channel::<ProgressEvent>(256);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    let dest = engine
        .start_download("retry", CancellationToken::new(), tx)
        .await
        .expect("retry after a checksum mismatch must download again");
    assert_eq!(std::fs::read(dest).unwrap(), body);
}
