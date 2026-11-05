use download_core::engine::DownloadEngine;
use download_testkit::{fixture, Faults, MockServer};
use std::sync::atomic::{AtomicU32, Ordering};

static SEQ: AtomicU32 = AtomicU32::new(0);

fn scratch() -> std::path::PathBuf {
    let n = SEQ.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("df-filenames-{}-{}", std::process::id(), n));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("parts")).unwrap();
    std::fs::create_dir_all(dir.join("out")).unwrap();
    dir
}

#[tokio::test]
async fn test_rfc_5987_filename_star_precedence_over_fallback() {
    let server = MockServer::start(
        fixture(1024),
        Faults {
            content_disposition: Some(
                "attachment; filename*=UTF-8''%e2%82%ac%20rates%202026.pdf; filename=\"fallback.txt\""
                    .to_string(),
            ),
            ..Default::default()
        },
    )
    .await;

    let dir = scratch();
    let engine = DownloadEngine::new(dir.join("parts")).unwrap();

    let job = engine
        .prepare_job("job-rfc5987", &server.url, "", dir.join("out"), 1)
        .await
        .unwrap();

    assert_eq!(job.filename, "€ rates 2026.pdf");
}

#[tokio::test]
async fn test_content_disposition_standard_quoted_filename() {
    let server = MockServer::start(
        fixture(1024),
        Faults {
            content_disposition: Some("attachment; filename=\"custom_report_v1.zip\"".to_string()),
            ..Default::default()
        },
    )
    .await;

    let dir = scratch();
    let engine = DownloadEngine::new(dir.join("parts")).unwrap();

    let job = engine
        .prepare_job("job-cd-quoted", &server.url, "", dir.join("out"), 1)
        .await
        .unwrap();

    assert_eq!(job.filename, "custom_report_v1.zip");
}

#[tokio::test]
async fn test_final_url_after_redirects() {
    let server = MockServer::start(
        fixture(1024),
        Faults {
            redirect_hops: 2,
            ..Default::default()
        },
    )
    .await;

    let dir = scratch();
    let engine = DownloadEngine::new(dir.join("parts")).unwrap();

    // Request to a redirected path with hops
    let redirect_url = format!("{}/r/0/files/redirected_archive.tar.gz", server.base);
    let job = engine
        .prepare_job("job-redirect", &redirect_url, "", dir.join("out"), 1)
        .await
        .unwrap();

    assert_eq!(job.filename, "redirected_archive.tar.gz");
}

#[tokio::test]
async fn test_180_character_limit_preserves_extension() {
    let long_stem = "a".repeat(200);
    let long_name = format!("{}.mp4", long_stem);

    let server = MockServer::start(
        fixture(1024),
        Faults {
            content_disposition: Some(format!("attachment; filename=\"{}\"", long_name)),
            ..Default::default()
        },
    )
    .await;

    let dir = scratch();
    let engine = DownloadEngine::new(dir.join("parts")).unwrap();

    let job = engine
        .prepare_job("job-long", &server.url, "", dir.join("out"), 1)
        .await
        .unwrap();

    assert!(
        job.filename.len() <= 180,
        "filename length {} > 180",
        job.filename.len()
    );
    assert!(
        job.filename.ends_with(".mp4"),
        "expected .mp4 extension, got {}",
        job.filename
    );
}

#[tokio::test]
async fn test_mime_type_extension_inference() {
    let server = MockServer::start(
        fixture(1024),
        Faults {
            content_type: Some("application/pdf".to_string()),
            ..Default::default()
        },
    )
    .await;

    let dir = scratch();
    let engine = DownloadEngine::new(dir.join("parts")).unwrap();

    // URL without extension
    let url = format!("{}/api/documents/fetch-report", server.base);
    let job = engine
        .prepare_job("job-mime", &url, "", dir.join("out"), 1)
        .await
        .unwrap();

    assert_eq!(job.filename, "fetch-report.pdf");
}

/// Review fix: a name the user typed must never be replaced by the server's suggestion.
#[tokio::test]
async fn explicit_filename_beats_content_disposition() {
    let server = MockServer::start(
        fixture(1024),
        Faults {
            content_disposition: Some("attachment; filename=\"server_name.zip\"".to_string()),
            ..Default::default()
        },
    )
    .await;
    let dir = scratch();
    let engine = DownloadEngine::new(dir.join("parts")).unwrap();
    let job = engine
        .prepare_job(
            "job-explicit",
            &server.url,
            "my name.zip",
            dir.join("out"),
            1,
        )
        .await
        .unwrap();
    assert_eq!(job.filename, "my name.zip");
}
