use download_files::checksum::{
    compute_bytes_checksum, verify_file_checksum, ChecksumAlgorithm, ExpectedChecksum,
};
use std::fs;

#[test]
fn test_checksum_algorithms_known_vectors() {
    let data = b"The quick brown fox jumps over the lazy dog";

    // 1. SHA-256
    let sha256 = compute_bytes_checksum(data, ChecksumAlgorithm::Sha256);
    assert_eq!(
        sha256,
        "d7a8fbb307d7809469ca9abcb0082e4f8d5651e46d3cdb762d02d0bf37c9e592"
    );

    // 2. SHA-1
    let sha1 = compute_bytes_checksum(data, ChecksumAlgorithm::Sha1);
    assert_eq!(sha1, "2fd4e1c67a2d28fced849ee1bb76e7391b93eb12");

    // 3. MD5
    let md5 = compute_bytes_checksum(data, ChecksumAlgorithm::Md5);
    assert_eq!(md5, "9e107d9d372bb6826bd81d3542a419d6");

    // 4. CRC32
    let crc32 = compute_bytes_checksum(data, ChecksumAlgorithm::Crc32);
    assert_eq!(crc32, "414fa339");
}

#[tokio::test]
async fn test_verify_file_checksum_matching_and_mismatching() {
    let temp_dir = std::env::temp_dir().join(format!(
        "df_checksum_test_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&temp_dir).unwrap();
    let file_path = temp_dir.join("sample.txt");
    fs::write(&file_path, b"The quick brown fox jumps over the lazy dog").unwrap();

    // Matching SHA-256 (uppercase or lowercase should match)
    let matching = ExpectedChecksum {
        algorithm: ChecksumAlgorithm::Sha256,
        expected_hex: "D7A8FBB307D7809469CA9ABCB0082E4F8D5651E46D3CDB762D02D0BF37C9E592"
            .to_string(),
    };
    let ok = verify_file_checksum(&file_path, &matching).await.unwrap();
    assert!(ok);

    // Mismatching SHA-256
    let mismatching = ExpectedChecksum {
        algorithm: ChecksumAlgorithm::Sha256,
        expected_hex: "0000000000000000000000000000000000000000000000000000000000000000"
            .to_string(),
    };
    let bad = verify_file_checksum(&file_path, &mismatching)
        .await
        .unwrap();
    assert!(!bad);
}
