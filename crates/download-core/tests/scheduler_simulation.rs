use download_core::clock::TestClock;
use download_core::scheduler::{PowerAction, QueueScheduleConfig, QueueScheduler, ScheduleType};
use std::sync::Arc;

#[test]
fn test_scheduler_one_week_simulation_with_test_clock() {
    // Start at Monday 00:00:00 UTC (1970-01-05 = Monday, 4 * 86400 = 345600)
    // 2026-11-02 00:00:00 UTC = 1793577600 (Monday)
    let monday_midnight = 1_793_577_600u64;
    let clock = Arc::new(TestClock::new(monday_midnight));
    let scheduler = QueueScheduler::with_clock(clock.clone());

    // 1. Queue A: Daily schedule 02:00:00 (7200s) to 04:00:00 (14400s)
    scheduler.create_or_update_queue("DailyQueue", 1);
    scheduler.configure_full_schedule(
        "DailyQueue",
        QueueScheduleConfig {
            schedule_type: ScheduleType::Daily,
            start_time_secs: Some(7200),
            stop_time_secs: Some(14400),
            days_mask: 127, // All days
            max_simultaneous: 1,
            retry_count_on_failure: 2,
            power_action: PowerAction::None,
            is_sync: false,
            sync_interval_secs: 0,
        },
    );
    scheduler.add_to_queue("DailyQueue", "daily-1");
    scheduler.add_to_queue("DailyQueue", "daily-2");

    // 2. Queue B: Weekday schedule (Mon-Fri only, mask = 0b00111110 = 62) at 03:00 (10800s)
    scheduler.create_or_update_queue("WorkQueue", 2);
    scheduler.configure_full_schedule(
        "WorkQueue",
        QueueScheduleConfig {
            schedule_type: ScheduleType::Weekly,
            start_time_secs: Some(10800),
            stop_time_secs: Some(18000),
            days_mask: 62, // Mon(1), Tue(2), Wed(3), Thu(4), Fri(5) -> bits 1..=5 = 2+4+8+16+32 = 62
            max_simultaneous: 2,
            retry_count_on_failure: 0,
            power_action: PowerAction::None,
            is_sync: false,
            sync_interval_secs: 0,
        },
    );
    scheduler.add_to_queue("WorkQueue", "work-1");

    // 3. Queue C: Once schedule at Tuesday 10:00:00 (monday + 86400 + 36000)
    let tuesday_10am = monday_midnight + 86400 + 36000;
    scheduler.create_or_update_queue("OnceQueue", 1);
    scheduler.configure_full_schedule(
        "OnceQueue",
        QueueScheduleConfig {
            schedule_type: ScheduleType::Once,
            start_time_secs: Some(tuesday_10am),
            stop_time_secs: None,
            days_mask: 127,
            max_simultaneous: 1,
            retry_count_on_failure: 1,
            power_action: PowerAction::Shutdown,
            is_sync: false,
            sync_interval_secs: 0,
        },
    );
    scheduler.add_to_queue("OnceQueue", "once-1");

    // Simulate 7 full days (7 * 24 hours = 168 hours) in 1-minute steps (10080 ticks)
    let mut daily_starts = 0;
    let mut work_starts = 0;
    let mut once_starts = 0;

    for _ in 0..(7 * 24 * 60) {
        let events = scheduler.tick();
        for ev in events {
            match ev.queue_name.as_str() {
                "DailyQueue" => daily_starts += ev.started_jobs.len(),
                "WorkQueue" => work_starts += ev.started_jobs.len(),
                "OnceQueue" => once_starts += ev.started_jobs.len(),
                _ => {}
            }
        }
        clock.advance_secs(60);
    }

    // DailyQueue had 2 jobs, should have started them
    assert!(daily_starts >= 1);
    // WorkQueue should have started on weekdays
    assert!(work_starts >= 1);
    // OnceQueue should start exactly once
    assert_eq!(once_starts, 1);
}

#[test]
fn test_scheduler_failure_retries_and_concurrency() {
    let scheduler = QueueScheduler::new();
    scheduler.create_or_update_queue("RetryQueue", 1);
    scheduler.configure_full_schedule(
        "RetryQueue",
        QueueScheduleConfig {
            schedule_type: ScheduleType::Manual,
            start_time_secs: None,
            stop_time_secs: None,
            days_mask: 127,
            max_simultaneous: 1,
            retry_count_on_failure: 2, // Allow 2 retries
            power_action: PowerAction::None,
            is_sync: false,
            sync_interval_secs: 0,
        },
    );

    scheduler.add_to_queue("RetryQueue", "flaky-job");
    scheduler.add_to_queue("RetryQueue", "next-job");

    let started = scheduler.start_queue("RetryQueue");
    assert_eq!(started, vec!["flaky-job"]);

    // Failure 1: retry count 1 <= 2 -> will retry flaky-job
    let (next, will_retry, action) = scheduler.on_job_failed("RetryQueue", "flaky-job");
    assert!(will_retry);
    assert_eq!(next, vec!["flaky-job"]);
    assert_eq!(action, None);

    // Failure 2: retry count 2 <= 2 -> will retry flaky-job again
    let (next, will_retry, action) = scheduler.on_job_failed("RetryQueue", "flaky-job");
    assert!(will_retry);
    assert_eq!(next, vec!["flaky-job"]);
    assert_eq!(action, None);

    // Failure 3: retry count 3 > 2 -> retries exhausted, marks failed and advances to next-job!
    let (next, will_retry, action) = scheduler.on_job_failed("RetryQueue", "flaky-job");
    assert!(!will_retry);
    assert_eq!(next, vec!["next-job"]);
    assert_eq!(action, None);

    // Check queue state
    let q = scheduler.get_queue("RetryQueue").unwrap();
    assert_eq!(q.failed_jobs, vec!["flaky-job"]);
    assert_eq!(q.active_jobs, vec!["next-job"]);
}
