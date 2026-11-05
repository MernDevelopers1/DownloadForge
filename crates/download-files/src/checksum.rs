//! Cryptographic and integrity checksum verification (SHA-256, SHA-1, MD5, CRC32).

use ring::digest::{Context, SHA1_FOR_LEGACY_USE_ONLY, SHA256};
use std::path::Path;
use tokio::fs::File;
use tokio::io::AsyncReadExt;

/// Supported checksum algorithms for download verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChecksumAlgorithm {
    Sha256,
    Sha1,
    Md5,
    Crc32,
}

impl ChecksumAlgorithm {
    pub fn as_str(&self) -> &'static str {
        match self {
            ChecksumAlgorithm::Sha256 => "sha256",
            ChecksumAlgorithm::Sha1 => "sha1",
            ChecksumAlgorithm::Md5 => "md5",
            ChecksumAlgorithm::Crc32 => "crc32",
        }
    }

    pub fn from_str_opt(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "sha256" | "sha-256" => Some(ChecksumAlgorithm::Sha256),
            "sha1" | "sha-1" => Some(ChecksumAlgorithm::Sha1),
            "md5" => Some(ChecksumAlgorithm::Md5),
            "crc32" | "crc-32" => Some(ChecksumAlgorithm::Crc32),
            _ => None,
        }
    }
}

/// An expected checksum specification for a download job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpectedChecksum {
    pub algorithm: ChecksumAlgorithm,
    pub expected_hex: String,
}

impl ExpectedChecksum {
    pub fn new(algorithm: ChecksumAlgorithm, expected_hex: impl Into<String>) -> Self {
        Self {
            algorithm,
            expected_hex: expected_hex.into().trim().to_ascii_lowercase(),
        }
    }

    pub fn matches(&self, actual_hex: &str) -> bool {
        self.expected_hex.eq_ignore_ascii_case(actual_hex.trim())
    }
}

/// Streaming hasher supporting all 4 checksum formats.
pub enum StreamingHasher {
    Sha256(Context),
    Sha1(Context),
    Md5(Md5Context),
    Crc32(Crc32Context),
}

impl StreamingHasher {
    pub fn new(algo: ChecksumAlgorithm) -> Self {
        match algo {
            ChecksumAlgorithm::Sha256 => StreamingHasher::Sha256(Context::new(&SHA256)),
            ChecksumAlgorithm::Sha1 => {
                StreamingHasher::Sha1(Context::new(&SHA1_FOR_LEGACY_USE_ONLY))
            }
            ChecksumAlgorithm::Md5 => StreamingHasher::Md5(Md5Context::new()),
            ChecksumAlgorithm::Crc32 => StreamingHasher::Crc32(Crc32Context::new()),
        }
    }

    pub fn update(&mut self, chunk: &[u8]) {
        match self {
            StreamingHasher::Sha256(ctx) => ctx.update(chunk),
            StreamingHasher::Sha1(ctx) => ctx.update(chunk),
            StreamingHasher::Md5(ctx) => ctx.update(chunk),
            StreamingHasher::Crc32(ctx) => ctx.update(chunk),
        }
    }

    pub fn finalize(self) -> String {
        match self {
            StreamingHasher::Sha256(ctx) => {
                let digest = ctx.finish();
                digest
                    .as_ref()
                    .iter()
                    .map(|b| format!("{:02x}", b))
                    .collect()
            }
            StreamingHasher::Sha1(ctx) => {
                let digest = ctx.finish();
                digest
                    .as_ref()
                    .iter()
                    .map(|b| format!("{:02x}", b))
                    .collect()
            }
            StreamingHasher::Md5(ctx) => ctx.finalize(),
            StreamingHasher::Crc32(ctx) => ctx.finalize(),
        }
    }
}

/// Computes the checksum string for an in-memory byte slice.
pub fn compute_bytes_checksum(data: &[u8], algo: ChecksumAlgorithm) -> String {
    let mut hasher = StreamingHasher::new(algo);
    hasher.update(data);
    hasher.finalize()
}

/// Streams and computes the checksum of a file on disk asynchronously.
pub async fn compute_file_checksum(
    path: &Path,
    algo: ChecksumAlgorithm,
) -> Result<String, std::io::Error> {
    let mut file = File::open(path).await?;
    let mut hasher = StreamingHasher::new(algo);
    let mut buf = [0u8; 64 * 1024];

    loop {
        let n = file.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }

    Ok(hasher.finalize())
}

/// Verifies whether the file at `path` matches the `expected` checksum.
pub async fn verify_file_checksum(
    path: &Path,
    expected: &ExpectedChecksum,
) -> Result<bool, std::io::Error> {
    let actual_hex = compute_file_checksum(path, expected.algorithm).await?;
    Ok(expected.matches(&actual_hex))
}

// --- IEEE 802.3 CRC32 Implementation ---

const CRC32_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut i = 0usize;
    while i < 256 {
        let mut c = i as u32;
        let mut j = 0;
        while j < 8 {
            if c & 1 != 0 {
                c = 0xEDB8_8320 ^ (c >> 1);
            } else {
                c >>= 1;
            }
            j += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
};

pub struct Crc32Context {
    state: u32,
}

impl Crc32Context {
    pub fn new() -> Self {
        Self { state: 0xFFFF_FFFF }
    }

    pub fn update(&mut self, data: &[u8]) {
        for &byte in data {
            let idx = ((self.state ^ (byte as u32)) & 0xFF) as usize;
            self.state = CRC32_TABLE[idx] ^ (self.state >> 8);
        }
    }

    pub fn finalize(self) -> String {
        format!("{:08x}", !self.state)
    }
}

impl Default for Crc32Context {
    fn default() -> Self {
        Self::new()
    }
}

// --- RFC 1321 MD5 Implementation ---

pub struct Md5Context {
    state: [u32; 4],
    count: u64,
    buffer: [u8; 64],
}

impl Md5Context {
    pub fn new() -> Self {
        Self {
            state: [0x6745_2301, 0xEFCD_AB89, 0x98BA_DCFE, 0x1032_5476],
            count: 0,
            buffer: [0u8; 64],
        }
    }

    pub fn update(&mut self, mut data: &[u8]) {
        let mut buf_idx = (self.count as usize) % 64;
        self.count += data.len() as u64;

        if buf_idx > 0 && buf_idx + data.len() >= 64 {
            let needed = 64 - buf_idx;
            self.buffer[buf_idx..64].copy_from_slice(&data[..needed]);
            let block = self.buffer;
            self.transform(&block);
            data = &data[needed..];
            buf_idx = 0;
        }

        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            self.transform(&block);
            data = &data[64..];
        }

        if !data.is_empty() {
            self.buffer[buf_idx..buf_idx + data.len()].copy_from_slice(data);
        }
    }

    pub fn finalize(mut self) -> String {
        let bit_count = self.count * 8;
        let buf_idx = (self.count as usize) % 64;
        let pad_len = if buf_idx < 56 {
            56 - buf_idx
        } else {
            120 - buf_idx
        };

        let mut padding = [0u8; 64];
        padding[0] = 0x80;
        self.update(&padding[..pad_len]);

        let bits = bit_count.to_le_bytes();
        self.update(&bits);

        let mut digest = [0u8; 16];
        for (i, &word) in self.state.iter().enumerate() {
            digest[i * 4..(i + 1) * 4].copy_from_slice(&word.to_le_bytes());
        }

        digest.iter().map(|b| format!("{:02x}", b)).collect()
    }

    fn transform(&mut self, block: &[u8; 64]) {
        let mut m = [0u32; 16];
        for i in 0..16 {
            m[i] = u32::from_le_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }

        let [mut a, mut b, mut c, mut d] = self.state;

        macro_rules! ff {
            ($a:expr, $b:expr, $c:expr, $d:expr, $k:expr, $s:expr, $i:expr) => {
                $a = $b.wrapping_add(
                    ($a.wrapping_add(($b & $c) | ((!$b) & $d))
                        .wrapping_add($k)
                        .wrapping_add($i))
                    .rotate_left($s),
                );
            };
        }
        macro_rules! gg {
            ($a:expr, $b:expr, $c:expr, $d:expr, $k:expr, $s:expr, $i:expr) => {
                $a = $b.wrapping_add(
                    ($a.wrapping_add(($b & $d) | ($c & (!$d)))
                        .wrapping_add($k)
                        .wrapping_add($i))
                    .rotate_left($s),
                );
            };
        }
        macro_rules! hh {
            ($a:expr, $b:expr, $c:expr, $d:expr, $k:expr, $s:expr, $i:expr) => {
                $a = $b.wrapping_add(
                    ($a.wrapping_add($b ^ $c ^ $d)
                        .wrapping_add($k)
                        .wrapping_add($i))
                    .rotate_left($s),
                );
            };
        }
        macro_rules! ii {
            ($a:expr, $b:expr, $c:expr, $d:expr, $k:expr, $s:expr, $i:expr) => {
                $a = $b.wrapping_add(
                    ($a.wrapping_add($c ^ ($b | (!$d)))
                        .wrapping_add($k)
                        .wrapping_add($i))
                    .rotate_left($s),
                );
            };
        }

        // Round 1
        ff!(a, b, c, d, m[0], 7, 0xd76aa478);
        ff!(d, a, b, c, m[1], 12, 0xe8c7b756);
        ff!(c, d, a, b, m[2], 17, 0x242070db);
        ff!(b, c, d, a, m[3], 22, 0xc1bdceee);
        ff!(a, b, c, d, m[4], 7, 0xf57c0faf);
        ff!(d, a, b, c, m[5], 12, 0x4787c62a);
        ff!(c, d, a, b, m[6], 17, 0xa8304613);
        ff!(b, c, d, a, m[7], 22, 0xfd469501);
        ff!(a, b, c, d, m[8], 7, 0x698098d8);
        ff!(d, a, b, c, m[9], 12, 0x8b44f7af);
        ff!(c, d, a, b, m[10], 17, 0xffff5bb1);
        ff!(b, c, d, a, m[11], 22, 0x895cd7be);
        ff!(a, b, c, d, m[12], 7, 0x6b901122);
        ff!(d, a, b, c, m[13], 12, 0xfd987193);
        ff!(c, d, a, b, m[14], 17, 0xa679438e);
        ff!(b, c, d, a, m[15], 22, 0x49b40821);

        // Round 2
        gg!(a, b, c, d, m[1], 5, 0xf61e2562);
        gg!(d, a, b, c, m[6], 9, 0xc040b340);
        gg!(c, d, a, b, m[11], 14, 0x265e5a51);
        gg!(b, c, d, a, m[0], 20, 0xe9b6c7aa);
        gg!(a, b, c, d, m[5], 5, 0xd62f105d);
        gg!(d, a, b, c, m[10], 9, 0x02441453);
        gg!(c, d, a, b, m[15], 14, 0xd8a1e681);
        gg!(b, c, d, a, m[4], 20, 0xe7d3fbc8);
        gg!(a, b, c, d, m[9], 5, 0x21e1cde6);
        gg!(d, a, b, c, m[14], 9, 0xc33707d6);
        gg!(c, d, a, b, m[3], 14, 0xf4d50d87);
        gg!(b, c, d, a, m[8], 20, 0x455a14ed);
        gg!(a, b, c, d, m[13], 5, 0xa9e3e905);
        gg!(d, a, b, c, m[2], 9, 0xfcefa3f8);
        gg!(c, d, a, b, m[7], 14, 0x676f02d9);
        gg!(b, c, d, a, m[12], 20, 0x8d2a4c8a);

        // Round 3
        hh!(a, b, c, d, m[5], 4, 0xfffa3942);
        hh!(d, a, b, c, m[8], 11, 0x8771f681);
        hh!(c, d, a, b, m[11], 16, 0x6d9d6122);
        hh!(b, c, d, a, m[14], 23, 0xfde5380c);
        hh!(a, b, c, d, m[1], 4, 0xa4beea44);
        hh!(d, a, b, c, m[4], 11, 0x4bdecfa9);
        hh!(c, d, a, b, m[7], 16, 0xf6bb4b60);
        hh!(b, c, d, a, m[10], 23, 0xbebfbc70);
        hh!(a, b, c, d, m[13], 4, 0x289b7ec6);
        hh!(d, a, b, c, m[0], 11, 0xeaa127fa);
        hh!(c, d, a, b, m[3], 16, 0xd4ef3085);
        hh!(b, c, d, a, m[6], 23, 0x04881d05);
        hh!(a, b, c, d, m[9], 4, 0xd9d4d039);
        hh!(d, a, b, c, m[12], 11, 0xe6db99e5);
        hh!(c, d, a, b, m[15], 16, 0x1fa27cf8);
        hh!(b, c, d, a, m[2], 23, 0xc4ac5665);

        // Round 4
        ii!(a, b, c, d, m[0], 6, 0xf4292244);
        ii!(d, a, b, c, m[7], 10, 0x432aff97);
        ii!(c, d, a, b, m[14], 15, 0xab9423a7);
        ii!(b, c, d, a, m[5], 21, 0xfc93a039);
        ii!(a, b, c, d, m[12], 6, 0x655b59c3);
        ii!(d, a, b, c, m[3], 10, 0x8f0ccc92);
        ii!(c, d, a, b, m[10], 15, 0xffeff47d);
        ii!(b, c, d, a, m[1], 21, 0x85845dd1);
        ii!(a, b, c, d, m[8], 6, 0x6fa87e4f);
        ii!(d, a, b, c, m[15], 10, 0xfe2ce6e0);
        ii!(c, d, a, b, m[6], 15, 0xa3014314);
        ii!(b, c, d, a, m[13], 21, 0x4e0811a1);
        ii!(a, b, c, d, m[4], 6, 0xf7537e82);
        ii!(d, a, b, c, m[11], 10, 0xbd3af235);
        ii!(c, d, a, b, m[2], 15, 0x2ad7d2bb);
        ii!(b, c, d, a, m[9], 21, 0xeb86d391);

        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
    }
}

impl Default for Md5Context {
    fn default() -> Self {
        Self::new()
    }
}
