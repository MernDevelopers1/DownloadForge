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
