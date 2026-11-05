//! Differential vectors for the hand-written MD5 / CRC32 (and ring SHA) hashers.
//! Expected values generated with Python hashlib / zlib over data[i] = (i*31+7) % 251.

use download_files::checksum::{compute_bytes_checksum, ChecksumAlgorithm, StreamingHasher};

fn data(n: usize) -> Vec<u8> {
    (0..n).map(|i| ((i * 31 + 7) % 251) as u8).collect()
}

const VECTORS: &[(usize, &str, &str, &str, &str)] = &[
    (
        0,
        "d41d8cd98f00b204e9800998ecf8427e",
        "da39a3ee5e6b4b0d3255bfef95601890afd80709",
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
        "00000000",
    ),
    (
        1,
        "89e74e640b8c46257a29de0616794d5d",
        "5d1be7e9dda1ee8896be5b7e34a85ee16452a7b4",
        "ca358758f6d27e6cf45272937977a748fd88391db679ceda7dc7bf1f005ee879",
        "4c667a2e",
    ),
    (
        3,
        "3b704fb2660febf62921a0caaa8de56b",
        "d2df16b976a43628c63ea246436fccf6d7635d09",
        "647674a296197442f518bcca323ec605dd8d098b2d4f22ee1fdcdd2bb753a189",
        "3f66f9ac",
    ),
    (
        55,
        "d39f7454bbe034082797e66c125a31ad",
        "c202e9e11f5bda66687974ab362835d5d87c9d62",
        "e40272620990d5f772101e014a0fe168d9ab13215739a04bdcb4b9cadc303c75",
        "2792dc5a",
    ),
    (
        56,
        "8e9dbcce67719f0304ad52c59ff3d743",
        "383f141cb0aacb1103b2f3f8bbddea6f2adfe9ef",
        "5b3154594d65c2a11e797576e2b4ece47f48373d8acfc0ae2cc3b87ca7adaedc",
        "25472a0c",
    ),
    (
        57,
        "a299b8643026995363f4eb94158bce68",
        "509763551da1a5968e32b6d6b2350109ae56c498",
        "bd73274967a968a1d4353b4096741c1c880d2356d44c63f0e7916c8efe59bccc",
        "052a7a49",
    ),
    (
        63,
        "19a31d9b1afbd6867266fd6cf4c8821f",
        "6302ea997467a0bc7fc262133682663723856355",
        "2caeed71c024d190f2f9633bdac2b8f283b1cb86dfe7709023ab70f11f747a1b",
        "5a6b41e4",
    ),
    (
        64,
        "8d9cfa334d4e690843fa68e59c798b84",
        "3667bcd4b1c361807c4e19aeb17dcaf39637dd07",
        "3483dc12a3fea6618642162f88124ea56e797597a97483d5ba597a42d98aaf6b",
        "7989b995",
    ),
    (
        65,
        "72d8b171f7f46898ee558ad1a86fb907",
        "153a75a42e6d24d7a2fc3652e961591cb18d88e9",
        "3a513663aae909c328f43e2d74265dc5ec35495c99dfde7b8f9dd37f297dfa40",
        "12c10a99",
    ),
    (
        119,
        "ae6c390e7155118a1660c98861bc0d69",
        "75741df01fde03a1f745df72092d87282286be60",
        "c06b1fcfb8d206bb4fe8e8cde10de7af236f619ff29c720de0083f7377491fd9",
        "a7e51ec3",
    ),
    (
        120,
        "b4a4ce125f8932c19665e554892473c4",
        "14d1d42d8e99cb283a9b157246eae6ca135319d2",
        "f425d2567f5c636c99335e5e8bb04669475b3b8b6f7523bbabbd11115cef8550",
        "f2ca8f20",
    ),
    (
        128,
        "8ce39ed43121181a0846c282c5ce287a",
        "90c5a30961e3b39065f3dbd1c3403e017b506c65",
        "43a42610c7b657d1ce21bf0255e86be7ea01aa9dddf0701f596e99a4c6f61001",
        "b9dcccf4",
    ),
    (
        1000,
        "e722bbb0c3185d08f1a31567e66a825b",
        "5ed35694ea7f5e781d0896a9d0c18f4ed1dcd537",
        "008549d94fa71e7a0a483d84380d05a923a4b18e79ba1f8a8ddac923956d32ef",
        "711ebe2b",
    ),
    (
        65537,
        "38708aed1ecdbc550d8de92139247363",
        "84e94db13fdce9e5e7fb2f963971d98a44d05d35",
        "186ecbca9e96dd4161bddd2a1b83578f69841c33036c83244c72e9d7ee1fd058",
        "211da6c0",
    ),
    (
        200003,
        "c96ef02e6f1fb92cf970edae0b6d2508",
        "88ccb90ba2de110892f90e9c39a366c05452a42c",
        "b290c2cd22ab835ef82f2f7673c4b04c6c3fde2835231afd6fc873a57ab057cf",
        "77a423e1",
    ),
];

const ALGOS: [ChecksumAlgorithm; 4] = [
    ChecksumAlgorithm::Md5,
    ChecksumAlgorithm::Sha1,
    ChecksumAlgorithm::Sha256,
    ChecksumAlgorithm::Crc32,
];

#[test]
fn hashers_match_reference_vectors_one_shot_and_streamed() {
    for &(n, md5, sha1, sha256, crc32) in VECTORS {
        let d = data(n);
        for (algo, want) in ALGOS.iter().zip([md5, sha1, sha256, crc32]) {
            assert_eq!(
                compute_bytes_checksum(&d, *algo),
                want,
                "{algo:?} one-shot, len {n}"
            );
            // Odd chunk sizes cross every 64-byte block boundary.
            for step in [1usize, 7, 63, 64, 65, 4096] {
                let mut h = StreamingHasher::new(*algo);
                for c in d.chunks(step) {
                    h.update(c);
                }
                assert_eq!(h.finalize(), want, "{algo:?} streamed by {step}, len {n}");
            }
        }
    }
}
