use download_dash::{DashDownloader, MockDashServer};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

#[tokio::test]
async fn test_dash_segment_template_download_sha256() {
    let mpd = r#"<?xml version="1.0" encoding="utf-8"?>
<MPD xmlns="urn:mpeg:dash:schema:mpd:2011" minBufferTime="PT1.5S" type="static" mediaPresentationDuration="PT10S">
  <Period>
    <AdaptationSet mimeType="video/mp4" contentType="video">
      <SegmentTemplate timescale="1000" initialization="video_init.mp4" media="video_seg_$Number$.m4s" startNumber="0">
        <SegmentTimeline>
          <S t="0" d="1000" r="1" />
        </SegmentTimeline>
      </SegmentTemplate>
      <Representation id="v1080" bandwidth="2000000" width="1920" height="1080" />
    </AdaptationSet>
  </Period>
</MPD>"#;

    let v_init = b"DASH_VIDEO_INIT_HEADER_BIN".to_vec();
    let v_seg0 = b"DASH_VIDEO_SEGMENT_CHUNK_0".to_vec();
    let v_seg1 = b"DASH_VIDEO_SEGMENT_CHUNK_1".to_vec();

    let mut expected_bytes = Vec::new();
    expected_bytes.extend_from_slice(&v_init);
    expected_bytes.extend_from_slice(&v_seg0);
    expected_bytes.extend_from_slice(&v_seg1);
    let expected_sha256 = format!("{:x}", Sha256::digest(&expected_bytes));

    let server =
        MockDashServer::start(mpd.to_string(), v_init, vec![v_seg0, v_seg1], None, vec![]).await;

    let temp_dir = tempfile::tempdir().unwrap();
    let parts_dir = temp_dir.path().join("parts");
    let out_dir = temp_dir.path().join("out");
    tokio::fs::create_dir_all(&parts_dir).await.unwrap();
    tokio::fs::create_dir_all(&out_dir).await.unwrap();

    let downloader = DashDownloader::new(
        format!("{}/manifest.mpd", server.base_url),
        out_dir.clone(),
        "video.mp4".to_string(),
        HashMap::new(),
        4,
        false, // not public only for local test server
    );

    let (tx, _rx) = mpsc::channel(32);
    let out_path = downloader
        .execute("test_dash_job", &parts_dir, CancellationToken::new(), tx)
        .await
        .expect("DASH download should succeed");

    assert!(out_path.exists());
    let actual_bytes = tokio::fs::read(&out_path).await.unwrap();
    let actual_sha256 = format!("{:x}", Sha256::digest(&actual_bytes));
    assert_eq!(actual_sha256, expected_sha256);
}

#[tokio::test]
async fn test_dash_public_only_refuses_loopback() {
    let temp_dir = tempfile::tempdir().unwrap();
    let parts_dir = temp_dir.path().join("parts");
    let out_dir = temp_dir.path().join("out");
    tokio::fs::create_dir_all(&parts_dir).await.unwrap();
    tokio::fs::create_dir_all(&out_dir).await.unwrap();

    let downloader = DashDownloader::new(
        "http://127.0.0.1:9999/manifest.mpd".to_string(),
        out_dir,
        "video.mp4".to_string(),
        HashMap::new(),
        4,
        true, // SSRF protection enabled
    );

    let (tx, _rx) = mpsc::channel(32);
    let res = downloader
        .execute("job_policy", &parts_dir, CancellationToken::new(), tx)
        .await;

    assert!(
        res.is_err(),
        "Public only policy must refuse loopback DASH manifest/segments"
    );
}

// ---- Phase 7 independent review: each failed before its fix. ----

const TWO_SEG_MPD: &str = r#"<?xml version="1.0"?>
<MPD xmlns="urn:mpeg:dash:schema:mpd:2011" type="static" mediaPresentationDuration="PT2S">
  <Period><AdaptationSet mimeType="video/mp4" contentType="video">
    <SegmentTemplate timescale="1000" initialization="video_init.mp4" media="video_seg_$Number$.m4s" startNumber="0">
      <SegmentTimeline><S t="0" d="1000" r="1" /></SegmentTimeline>
    </SegmentTemplate>
    <Representation id="v" bandwidth="1" width="1" height="1" />
  </AdaptationSet></Period>
</MPD>"#;

async fn run_two(
    prepare: impl FnOnce(&std::path::Path, &std::path::Path),
) -> (std::path::PathBuf, Vec<u8>, std::path::PathBuf) {
    let init = b"INIT".to_vec();
    let segs = vec![b"SEG_ZERO".to_vec(), b"SEG_ONE".to_vec()];
    let expected = [init.clone(), segs.concat()].concat();
    let server = MockDashServer::start(TWO_SEG_MPD.into(), init, segs, None, vec![]).await;
    let root = tempfile::tempdir().unwrap().keep();
    let (parts, out) = (root.join("parts"), root.join("out"));
    std::fs::create_dir_all(&parts).unwrap();
    std::fs::create_dir_all(&out).unwrap();
    prepare(&parts, &out);
    let d = DashDownloader::new(
        format!("{}/manifest.mpd", server.base_url),
        out.clone(),
        "clip.mp4".into(),
        HashMap::new(),
        2,
        false,
    );
    let (tx, mut rx) = mpsc::channel(32);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    let path = d
        .execute("job_review", &parts, CancellationToken::new(), tx)
        .await
        .expect("download");
    (path, expected, out)
}

/// A track file left by an earlier run (finished track, then a pause or a failed mux) is
/// rebuilt: it used to be downloaded again and appended, doubling the track.
#[tokio::test]
async fn a_track_left_by_an_earlier_run_is_not_appended_to() {
    let (path, expected, _) = run_two(|parts, _| {
        std::fs::write(parts.join("job_review.video.mp4"), b"INITSEG_ZEROSEG_ONE").unwrap()
    })
    .await;
    assert_eq!(std::fs::read(path).unwrap(), expected);
}

/// An existing file with the output's name is kept; the download gets a new name.
#[tokio::test]
async fn an_existing_file_is_never_overwritten() {
    let (path, expected, out) =
        run_two(|_, out| std::fs::write(out.join("clip.mp4"), b"USER FILE").unwrap()).await;
    assert_eq!(std::fs::read(out.join("clip.mp4")).unwrap(), b"USER FILE");
    assert_ne!(path, out.join("clip.mp4"));
    assert_eq!(std::fs::read(path).unwrap(), expected);
}

#[tokio::test]
async fn test_dash_with_manifest_content_inline() {
    let mpd = r#"<?xml version="1.0" encoding="utf-8"?>
<MPD xmlns="urn:mpeg:dash:schema:mpd:2011" minBufferTime="PT1.5S" type="static" mediaPresentationDuration="PT10S">
  <Period>
    <AdaptationSet mimeType="video/mp4" contentType="video">
      <SegmentTemplate timescale="1000" initialization="video_init.mp4" media="video_seg_$Number$.m4s" startNumber="0">
        <SegmentTimeline>
          <S t="0" d="1000" r="1" />
        </SegmentTimeline>
      </SegmentTemplate>
      <Representation id="v1080" bandwidth="2000000" width="1920" height="1080" />
    </AdaptationSet>
  </Period>
</MPD>"#;

    let v_init = b"DASH_VIDEO_INIT_HEADER_BIN".to_vec();
    let v_seg0 = b"DASH_VIDEO_SEGMENT_CHUNK_0".to_vec();
    let v_seg1 = b"DASH_VIDEO_SEGMENT_CHUNK_1".to_vec();

    let mut expected_bytes = Vec::new();
    expected_bytes.extend_from_slice(&v_init);
    expected_bytes.extend_from_slice(&v_seg0);
    expected_bytes.extend_from_slice(&v_seg1);

    let server =
        MockDashServer::start(mpd.to_string(), v_init, vec![v_seg0, v_seg1], None, vec![]).await;

    let temp_dir = tempfile::tempdir().unwrap();
    let parts_dir = temp_dir.path().join("parts");
    let out_dir = temp_dir.path().join("out");
    tokio::fs::create_dir_all(&parts_dir).await.unwrap();
    tokio::fs::create_dir_all(&out_dir).await.unwrap();

    let downloader = DashDownloader::with_manifest_content(
        mpd.to_string(),
        format!("{}/manifest.mpd", server.base_url),
        out_dir.clone(),
        "inline_video.mp4".to_string(),
        HashMap::new(),
        4,
        false,
    );

    let (tx, mut rx) = mpsc::channel(32);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });

    let path = downloader
        .execute("job_inline_dash", &parts_dir, CancellationToken::new(), tx)
        .await
        .expect("download with inline manifest");

    assert_eq!(std::fs::read(path).unwrap(), expected_bytes);
}

#[tokio::test]
async fn test_dash_segment_retries_transient_error_and_succeeds() {
    let mpd = r#"<?xml version="1.0" encoding="utf-8"?>
<MPD xmlns="urn:mpeg:dash:schema:mpd:2011" minBufferTime="PT1.5S" type="static" mediaPresentationDuration="PT10S">
  <Period>
    <AdaptationSet mimeType="video/mp4" contentType="video">
      <SegmentTemplate timescale="1000" initialization="video_init.mp4" media="video_seg_$Number$.m4s" startNumber="0">
        <SegmentTimeline>
          <S t="0" d="1000" r="0" />
        </SegmentTimeline>
      </SegmentTemplate>
      <Representation id="v1080" bandwidth="2000000" width="1920" height="1080" />
    </AdaptationSet>
  </Period>
</MPD>"#;

    let v_init = b"DASH_VIDEO_INIT".to_vec();
    let v_seg0 = b"DASH_VIDEO_SEG0".to_vec();
    let v_seg1 = b"DASH_VIDEO_SEG1".to_vec();

    let server = MockDashServer::start_with_retries(
        mpd.to_string(),
        v_init.clone(),
        vec![v_seg0.clone(), v_seg1.clone()],
        None,
        vec![],
        2, // fail first 2 attempts with 503
    )
    .await;

    let temp_dir = tempfile::tempdir().unwrap();
    let parts_dir = temp_dir.path().join("parts");
    let out_dir = temp_dir.path().join("out");
    tokio::fs::create_dir_all(&parts_dir).await.unwrap();
    tokio::fs::create_dir_all(&out_dir).await.unwrap();

    let downloader = DashDownloader::new(
        format!("{}/manifest.mpd", server.base_url),
        out_dir.clone(),
        "retry_video.mp4".to_string(),
        HashMap::new(),
        1,
        false,
    );

    let (tx, _rx) = mpsc::channel(32);
    let out_path = downloader
        .execute(
            "test_dash_retry_job",
            &parts_dir,
            CancellationToken::new(),
            tx,
        )
        .await
        .expect("DASH download should succeed after retries");

    assert!(out_path.exists());
    assert_eq!(
        server
            .segment_requests
            .load(std::sync::atomic::Ordering::SeqCst),
        3
    );
}

/// Phase 10 (P10-0): A `Retry-After` header longer than policy (120s) must fail immediately
/// rather than hammering the server.
#[tokio::test]
async fn a_retry_after_beyond_the_policy_fails_instead_of_hammering() {
    let mpd = r#"<?xml version="1.0" encoding="utf-8"?>
<MPD xmlns="urn:mpeg:dash:schema:mpd:2011" minBufferTime="PT1.5S" type="static" mediaPresentationDuration="PT10S">
  <Period>
    <AdaptationSet mimeType="video/mp4" contentType="video">
      <SegmentTemplate timescale="1000" initialization="video_init.mp4" media="video_seg_$Number$.m4s" startNumber="0">
        <SegmentTimeline>
          <S t="0" d="1000" r="0" />
        </SegmentTimeline>
      </SegmentTemplate>
      <Representation id="v1080" bandwidth="2000000" width="1920" height="1080" />
    </AdaptationSet>
  </Period>
</MPD>"#;

    let v_init = b"DASH_INIT".to_vec();
    let v_seg0 = b"DASH_SEG0".to_vec();

    let server = MockDashServer::start_with_retry_after(
        mpd.to_string(),
        v_init,
        vec![v_seg0],
        None,
        vec![],
        1,
        Some("3600".to_string()),
    )
    .await;

    let temp_dir = tempfile::tempdir().unwrap();
    let parts_dir = temp_dir.path().join("parts");
    let out_dir = temp_dir.path().join("out");
    tokio::fs::create_dir_all(&parts_dir).await.unwrap();
    tokio::fs::create_dir_all(&out_dir).await.unwrap();

    let downloader = DashDownloader::new(
        format!("{}/manifest.mpd", server.base_url),
        out_dir,
        "late_dash.mp4".to_string(),
        HashMap::new(),
        1,
        false,
    );

    let (tx, mut rx) = mpsc::channel(32);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    let r = downloader
        .execute(
            "test_dash_late_job",
            &parts_dir,
            CancellationToken::new(),
            tx,
        )
        .await;

    assert!(r.is_err(), "retried despite Retry-After: 3600");
    assert_eq!(
        server
            .segment_requests
            .load(std::sync::atomic::Ordering::SeqCst),
        1
    );
}

/// Phase 10 (P10-0): An HTTP-date `Retry-After` header beyond policy must also be parsed and fail immediately.
#[tokio::test]
async fn a_retry_after_http_date_beyond_the_policy_fails_instead_of_hammering() {
    let mpd = r#"<?xml version="1.0" encoding="utf-8"?>
<MPD xmlns="urn:mpeg:dash:schema:mpd:2011" minBufferTime="PT1.5S" type="static" mediaPresentationDuration="PT10S">
  <Period>
    <AdaptationSet mimeType="video/mp4" contentType="video">
      <SegmentTemplate timescale="1000" initialization="video_init.mp4" media="video_seg_$Number$.m4s" startNumber="0">
        <SegmentTimeline>
          <S t="0" d="1000" r="0" />
        </SegmentTimeline>
      </SegmentTemplate>
      <Representation id="v1080" bandwidth="2000000" width="1920" height="1080" />
    </AdaptationSet>
  </Period>
</MPD>"#;

    let v_init = b"DASH_INIT".to_vec();
    let v_seg0 = b"DASH_SEG0".to_vec();

    // Date far in the future
    let server = MockDashServer::start_with_retry_after(
        mpd.to_string(),
        v_init,
        vec![v_seg0],
        None,
        vec![],
        1,
        Some("Fri, 31 Dec 2030 23:59:59 GMT".to_string()),
    )
    .await;

    let temp_dir = tempfile::tempdir().unwrap();
    let parts_dir = temp_dir.path().join("parts");
    let out_dir = temp_dir.path().join("out");
    tokio::fs::create_dir_all(&parts_dir).await.unwrap();
    tokio::fs::create_dir_all(&out_dir).await.unwrap();

    let downloader = DashDownloader::new(
        format!("{}/manifest.mpd", server.base_url),
        out_dir,
        "late_date_dash.mp4".to_string(),
        HashMap::new(),
        1,
        false,
    );

    let (tx, mut rx) = mpsc::channel(32);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    let r = downloader
        .execute(
            "test_dash_late_date_job",
            &parts_dir,
            CancellationToken::new(),
            tx,
        )
        .await;

    assert!(r.is_err(), "retried despite future HTTP-date Retry-After");
    assert_eq!(
        server
            .segment_requests
            .load(std::sync::atomic::Ordering::SeqCst),
        1
    );
}
