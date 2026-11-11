use aes::cipher::{block_padding::Pkcs7, BlockEncryptMut, KeyIvInit};
use download_hls::{HlsDownloader, MockHlsServer};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

type Aes128CbcEnc = cbc::Encryptor<aes::Aes128>;

fn encrypt_aes_128(data: &[u8], key: &[u8; 16], iv: &[u8; 16]) -> Vec<u8> {
    let mut buf = vec![0u8; data.len() + 32];
    buf[..data.len()].copy_from_slice(data);
    let encryptor = Aes128CbcEnc::new(key.into(), iv.into());
    let ct = encryptor
        .encrypt_padded_mut::<Pkcs7>(&mut buf, data.len())
        .expect("encryption error");
    ct.to_vec()
}

#[tokio::test]
async fn test_hls_download_plain_segments_sha256() {
    let seg1 = b"SEGMENT_ONE_DATA_12345".to_vec();
    let seg2 = b"SEGMENT_TWO_DATA_67890".to_vec();
    let seg3 = b"SEGMENT_THREE_DATA_ABCDE".to_vec();

    let mut expected = Vec::new();
    expected.extend_from_slice(&seg1);
    expected.extend_from_slice(&seg2);
    expected.extend_from_slice(&seg3);

    let expected_sha256 = format!("{:x}", Sha256::digest(&expected));

    let server = MockHlsServer::start(vec![seg1, seg2, seg3], None, false, None).await;

    let temp_dir = tempfile::tempdir().unwrap();
    let dest_dir = temp_dir.path().to_path_buf();
    let parts_dir = temp_dir.path().join("parts");

    let playlist_url = format!("{}/master.m3u8", server.base_url);
    let downloader = HlsDownloader::new(
        playlist_url,
        dest_dir,
        "test_hls.ts".to_string(),
        HashMap::new(),
        false, // public_only
        4,
    );

    let (tx, mut rx) = mpsc::channel(100);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });

    let final_path = downloader
        .execute("job1", &parts_dir, CancellationToken::new(), tx)
        .await
        .expect("HLS download should succeed");

    let downloaded_bytes = tokio::fs::read(&final_path).await.unwrap();
    let actual_sha256 = format!("{:x}", Sha256::digest(&downloaded_bytes));

    assert_eq!(actual_sha256, expected_sha256);
}

#[tokio::test]
async fn test_hls_download_aes_128_encrypted() {
    let key = *b"0123456789abcdef";
    let iv = [0u8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1];

    let p1 = b"ENCRYPTED_CHUNK_1_HELLOWORLD".to_vec();
    let p2 = b"ENCRYPTED_CHUNK_2_SECUREDATA".to_vec();

    let mut expected = Vec::new();
    expected.extend_from_slice(&p1);
    expected.extend_from_slice(&p2);
    let expected_sha256 = format!("{:x}", Sha256::digest(&expected));

    let c1 = encrypt_aes_128(&p1, &key, &iv);
    let c2 = encrypt_aes_128(&p2, &key, &iv);

    let server = MockHlsServer::start(vec![c1, c2], Some(key), false, None).await;

    let temp_dir = tempfile::tempdir().unwrap();
    let dest_dir = temp_dir.path().to_path_buf();
    let parts_dir = temp_dir.path().join("parts");

    let playlist_url = format!("{}/master.m3u8", server.base_url);
    let downloader = HlsDownloader::new(
        playlist_url,
        dest_dir,
        "test_aes.ts".to_string(),
        HashMap::new(),
        false,
        2,
    );

    let (tx, mut rx) = mpsc::channel(100);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });

    let final_path = downloader
        .execute("job_aes", &parts_dir, CancellationToken::new(), tx)
        .await
        .expect("AES HLS download should succeed");

    let downloaded_bytes = tokio::fs::read(&final_path).await.unwrap();
    let actual_sha256 = format!("{:x}", Sha256::digest(&downloaded_bytes));

    assert_eq!(actual_sha256, expected_sha256);
}

#[tokio::test]
async fn test_hls_byte_ranges_and_ext_x_map() {
    let init = b"INIT_HEADER_DATA_BOX".to_vec();
    let seg1 = b"RANGE_SEG_1_CONTENT".to_vec();
    let seg2 = b"RANGE_SEG_2_CONTENT_XYZ".to_vec();

    let mut expected = Vec::new();
    expected.extend_from_slice(&init);
    expected.extend_from_slice(&seg1);
    expected.extend_from_slice(&seg2);
    let expected_sha256 = format!("{:x}", Sha256::digest(&expected));

    let server = MockHlsServer::start(vec![seg1, seg2], None, true, Some(init)).await;

    let temp_dir = tempfile::tempdir().unwrap();
    let dest_dir = temp_dir.path().to_path_buf();
    let parts_dir = temp_dir.path().join("parts");

    let playlist_url = format!("{}/master.m3u8", server.base_url);
    let downloader = HlsDownloader::new(
        playlist_url,
        dest_dir,
        "test_range.mp4".to_string(),
        HashMap::new(),
        false,
        2,
    );

    let (tx, mut rx) = mpsc::channel(100);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });

    let final_path = downloader
        .execute("job_range", &parts_dir, CancellationToken::new(), tx)
        .await
        .expect("Byte range HLS download should succeed");

    let downloaded_bytes = tokio::fs::read(&final_path).await.unwrap();
    let actual_sha256 = format!("{:x}", Sha256::digest(&downloaded_bytes));

    assert_eq!(actual_sha256, expected_sha256);
}

#[tokio::test]
async fn test_hls_public_only_refuses_loopback_segments() {
    let seg1 = b"DATA".to_vec();
    let server = MockHlsServer::start(vec![seg1], None, false, None).await;

    let temp_dir = tempfile::tempdir().unwrap();
    let dest_dir = temp_dir.path().to_path_buf();
    let parts_dir = temp_dir.path().join("parts");

    let playlist_url = format!("{}/master.m3u8", server.base_url);
    let downloader = HlsDownloader::new(
        playlist_url,
        dest_dir,
        "test_policy.ts".to_string(),
        HashMap::new(),
        true, // public_only = true -> 127.0.0.1 must be refused!
        2,
    );

    let (tx, mut rx) = mpsc::channel(100);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });

    let res = downloader
        .execute("job_policy", &parts_dir, CancellationToken::new(), tx)
        .await;

    assert!(
        res.is_err(),
        "Public only policy must refuse loopback playlist/segments"
    );
}

// ---- Phase 7 review (independent): each test failed before its fix. ----

async fn run_opts(
    segments: Vec<Vec<u8>>,
    key: Option<[u8; 16]>,
    ranges: bool,
    init: Option<Vec<u8>>,
    opts: download_hls::MockHlsOptions,
    entry: &str,
    prepare: impl FnOnce(&std::path::Path),
) -> (
    Result<std::path::PathBuf, download_hls::HlsError>,
    MockHlsServer,
) {
    let server = MockHlsServer::start_opts(segments, key, ranges, init, opts).await;
    let temp_dir = tempfile::tempdir().unwrap().keep();
    let parts_dir = temp_dir.join("parts");
    std::fs::create_dir_all(&parts_dir).unwrap();
    prepare(&parts_dir);
    let downloader = HlsDownloader::new(
        format!("{}{entry}", server.base_url),
        temp_dir.clone(),
        "review.ts".to_string(),
        HashMap::new(),
        false,
        2,
    );
    let (tx, mut rx) = mpsc::channel(100);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    let res = downloader
        .execute("job_review", &parts_dir, CancellationToken::new(), tx)
        .await;
    (res, server)
}

fn sha(b: &[u8]) -> String {
    format!("{:x}", Sha256::digest(b))
}

/// RFC 8216 §5.2: without an IV attribute, each segment's IV is its own media sequence number
/// (the IV of the first segment was reused for all of them: wrong first block, silently).
#[tokio::test]
async fn aes_128_without_iv_uses_each_segments_media_sequence_number() {
    let key = *b"0123456789abcdef";
    let seq = 7u64;
    let plain: Vec<Vec<u8>> = (0..3)
        .map(|i| format!("TS_PACKET_HEADER_AND_PAYLOAD_{i}_xxxxxxxxxxxxxxxx").into_bytes())
        .collect();
    let cipher: Vec<Vec<u8>> = plain
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let mut iv = [0u8; 16];
            iv[8..].copy_from_slice(&(seq + i as u64).to_be_bytes());
            encrypt_aes_128(p, &key, &iv)
        })
        .collect();
    let opts = download_hls::MockHlsOptions {
        explicit_iv: false,
        media_sequence: seq,
        ..Default::default()
    };
    let (res, _s) = run_opts(cipher, Some(key), false, None, opts, "/master.m3u8", |_| {}).await;
    let out = std::fs::read(res.expect("download")).unwrap();
    assert_eq!(sha(&out), sha(&plain.concat()));
}

/// Relative segment URIs resolve against the playlist URL after redirects.
#[tokio::test]
async fn relative_uris_resolve_against_the_redirected_playlist_url() {
    let segs = vec![b"REL_A".to_vec(), b"REL_B".to_vec()];
    let opts = download_hls::MockHlsOptions {
        relative_uris: true,
        ..Default::default()
    };
    let (res, _s) = run_opts(
        segs.clone(),
        None,
        false,
        None,
        opts,
        "/moved/media.m3u8",
        |_| {},
    )
    .await;
    let out = std::fs::read(res.expect("download")).unwrap();
    assert_eq!(out, segs.concat());
}

/// A byte-range segment answered with the whole resource (200) is an error, not a segment.
#[tokio::test]
async fn a_byte_range_answered_with_the_whole_file_is_refused() {
    let segs = vec![b"RANGE_ONE".to_vec(), b"RANGE_TWO".to_vec()];
    let opts = download_hls::MockHlsOptions {
        ignore_range: true,
        ..Default::default()
    };
    let (res, _s) = run_opts(segs, None, true, None, opts, "/master.m3u8", |_| {}).await;
    assert!(res.is_err(), "a 200 for a range was written as the segment");
}

/// A raw file left from an earlier run (stitched, then the remux or the app died) is rebuilt,
/// never appended to.
#[tokio::test]
async fn a_stale_raw_file_from_an_earlier_run_is_not_appended_to() {
    let init = b"INIT_BOX".to_vec();
    let segs = vec![b"STALE_A".to_vec(), b"STALE_B".to_vec()];
    let (res, _s) = run_opts(
        segs.clone(),
        None,
        false,
        Some(init.clone()),
        Default::default(),
        "/master.m3u8",
        |parts| std::fs::write(parts.join("job_review.raw.ts"), b"INIT_BOXSTALE_ASTALE_B").unwrap(),
    )
    .await;
    let out = std::fs::read(res.expect("download")).unwrap();
    assert_eq!(out, [init, segs.concat()].concat());
}

/// The engine's client (with its proxy) is used, not a fresh one (P7-4: HLS bypassed the proxy).
#[tokio::test]
async fn execute_with_uses_the_given_client_and_its_proxy() {
    let proxy = download_testkit::proxy::MockProxy::http().await;
    let client = download_http::HttpClient::with_proxy(download_http::ProxyConfig::from_settings(
        "manual",
        "http",
        "127.0.0.1",
        u64::from(proxy.port),
        "",
        None,
        "",
    ))
    .unwrap();
    let segs = vec![b"PROXIED_A".to_vec(), b"PROXIED_B".to_vec()];
    let server = MockHlsServer::start(segs.clone(), None, false, None).await;
    let dir = tempfile::tempdir().unwrap();
    let downloader = HlsDownloader::new(
        format!("{}/master.m3u8", server.base_url),
        dir.path().to_path_buf(),
        "proxied.ts".into(),
        HashMap::new(),
        false,
        2,
    );
    let (tx, mut rx) = mpsc::channel(100);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    let out = downloader
        .execute_with(
            &client,
            "job_proxy",
            &dir.path().join("parts"),
            CancellationToken::new(),
            tx,
        )
        .await
        .expect("download through the proxy");
    assert_eq!(std::fs::read(out).unwrap(), segs.concat());
    assert!(
        proxy
            .stats
            .connections
            .load(std::sync::atomic::Ordering::SeqCst)
            >= 3,
        "playlist and segments did not go through the proxy"
    );
}

#[tokio::test]
async fn transient_segment_http_error_retries_and_succeeds() {
    let seg1 = b"TEST_RETRY_SEGMENT_1".to_vec();
    let expected = seg1.clone();

    let server = MockHlsServer::start_opts(
        vec![seg1],
        None,
        false,
        None,
        download_hls::MockHlsOptions {
            segment_fail_first_n: 2,
            ..Default::default()
        },
    )
    .await;

    let dir = tempfile::tempdir().unwrap();
    let downloader = HlsDownloader::new(
        format!("{}/master.m3u8", server.base_url),
        dir.path().to_path_buf(),
        "retry.ts".into(),
        HashMap::new(),
        false,
        1,
    );

    let (tx, mut rx) = mpsc::channel(100);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    let out = downloader
        .execute(
            "job_retry",
            &dir.path().join("parts"),
            CancellationToken::new(),
            tx,
        )
        .await
        .expect("download succeeds after retries");

    assert_eq!(std::fs::read(out).unwrap(), expected);
    assert_eq!(
        server
            .segment_requests
            .load(std::sync::atomic::Ordering::SeqCst),
        3
    );
}

/// Phase 9 review: a `Retry-After` longer than the policy allows made the segment retry after a
/// fixed 250 ms instead of failing; the engine's rule is to give up and let the user retry.
#[tokio::test]
async fn a_retry_after_beyond_the_policy_fails_instead_of_hammering() {
    let server = MockHlsServer::start_opts(
        vec![b"SEGMENT".to_vec()],
        None,
        false,
        None,
        download_hls::MockHlsOptions {
            segment_fail_first_n: 1,
            segment_retry_after: Some(3600),
            ..Default::default()
        },
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    let downloader = HlsDownloader::new(
        format!("{}/master.m3u8", server.base_url),
        dir.path().to_path_buf(),
        "late.ts".into(),
        HashMap::new(),
        false,
        1,
    );
    let (tx, mut rx) = mpsc::channel(100);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    let r = downloader
        .execute(
            "job_late",
            &dir.path().join("parts"),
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
