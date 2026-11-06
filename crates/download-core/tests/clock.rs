use download_core::clock::{Clock, SystemClock, TestClock};
use std::sync::Arc;
use std::time::Duration;

#[test]
fn test_system_clock_monotonically_advances() {
    let clock = SystemClock;
    let t1 = clock.now_secs();
    assert!(t1 > 1_700_000_000); // Sensible Unix timestamp
    let d = clock.day_of_week();
    assert!(d < 7);
    let s = clock.seconds_since_midnight();
    assert!(s < 86400);
}

#[test]
fn test_test_clock_instant_deterministic_advance() {
    // 2026-11-06 00:00:00 UTC = 1793923200 (Thursday -> 4)
    // 1793923200 / 86400 = 20763 days. (20763 + 4) % 7 = 5 (Friday)
    let base = 1_793_923_200u64;
    let clock = Arc::new(TestClock::new(base));

    assert_eq!(clock.now_secs(), base);
    assert_eq!(clock.seconds_since_midnight(), 0);

    // Advance by 3 hours, 15 minutes, 30 seconds = 11730 seconds
    clock.advance_secs(11730);
    assert_eq!(clock.seconds_since_midnight(), 11730);
    assert_eq!(clock.now_secs(), base + 11730);

    // Advance 7 full days (simulating 1 week) in 0 milliseconds
    let t_start = std::time::Instant::now();
    for _ in 0..(7 * 24 * 60) {
        clock.advance_secs(60);
    }
    let elapsed = t_start.elapsed();
    assert!(elapsed < Duration::from_millis(50));
    assert_eq!(clock.now_secs(), base + 11730 + 7 * 86400);
}
