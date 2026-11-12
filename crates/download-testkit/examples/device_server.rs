//! Serves the deterministic testkit fixture for on-device checks (Android, Phase 10 review).
//!
//! ```text
//! cargo run -p download-testkit --example device_server -- <bytes> [throttle_ms_per_64k]
//! adb reverse tcp:<port> tcp:<port>
//! ```
//! The phone then downloads `http://127.0.0.1:<port>/files/fixture.bin`, and the SHA-256 printed
//! here is compared with the file the app wrote.

use download_testkit::{fixture, sha256_hex, Faults, MockServer};
use std::time::Duration;

#[tokio::main]
async fn main() {
    let mut args = std::env::args().skip(1);
    let size: usize = args.next().and_then(|v| v.parse().ok()).unwrap_or(32 << 20);
    let throttle = args
        .next()
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|ms| *ms > 0)
        .map(Duration::from_millis);
    let body = fixture(size);
    let sha = sha256_hex(&body);
    let server = MockServer::start(
        body,
        Faults {
            throttle_per_64k: throttle,
            ..Default::default()
        },
    )
    .await;
    println!("url {}", server.url);
    println!("size {size}");
    println!("sha256 {sha}");
    tokio::signal::ctrl_c().await.ok();
}
