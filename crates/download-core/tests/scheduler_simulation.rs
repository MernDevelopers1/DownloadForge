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

fn cfg(kind: ScheduleType, start: u64, stop: Option<u32>, mask: u8) -> QueueScheduleConfig {
    QueueScheduleConfig {
        schedule_type: kind,
        start_time_secs: Some(start),
        stop_time_secs: stop,
        days_mask: mask,
        max_simultaneous: 1,
        retry_count_on_failure: 0,
        power_action: PowerAction::None,
        is_sync: false,
        sync_interval_secs: 0,
    }
}

/// Phase 5 review: one simulated week in local time (UTC+5), minute by minute, with every start
/// and stop checked against the exact local day and time. Jobs never finish, so each window's
/// stop must pause the running job and put it back for the next window.
#[test]
fn one_week_runs_every_schedule_at_the_right_local_times() {
    let offset = 5 * 3600; // UTC+5
    let local_monday = 1_793_577_600u64; // Monday 2026-11-02 00:00 local
    let clock = Arc::new(TestClock::new(local_monday - offset as u64));
    let s = QueueScheduler::with_clock(clock.clone());
    s.set_utc_offset_secs(offset);

    for (name, c) in [
        (
            "Daily",
            cfg(ScheduleType::Daily, 2 * 3600, Some(4 * 3600), 127),
        ),
        // Mon..Fri = bits 1..=5
        (
            "Weekdays",
            cfg(ScheduleType::Weekly, 3 * 3600, Some(5 * 3600), 0b0011_1110),
        ),
        // Friday only (bit 5), 23:00 -> 06:00: the Saturday-morning tail belongs to Friday.
        (
            "FridayNight",
            cfg(ScheduleType::Weekly, 23 * 3600, Some(6 * 3600), 0b0010_0000),
        ),
        (
            "Once",
            cfg(
                ScheduleType::Once,
                local_monday + 86400 + 10 * 3600,
                None,
                127,
            ),
        ),
    ] {
        s.create_or_update_queue(name, 1);
        s.configure_full_schedule(name, c);
        s.add_to_queue(name, &format!("{name}-job"));
    }

    let mut log: Vec<(String, &'static str, u64, u64)> = Vec::new(); // (queue, kind, day, minute)
    for minute in 0..(7 * 24 * 60u64) {
        for ev in s.tick() {
            let (day, min) = (minute / 1440, minute % 1440);
            if !ev.started_jobs.is_empty() {
                assert_eq!(ev.started_jobs, vec![format!("{}-job", ev.queue_name)]);
                log.push((ev.queue_name.clone(), "start", day, min));
            }
            if ev.stopped {
                assert_eq!(ev.stopped_jobs, vec![format!("{}-job", ev.queue_name)]);
                log.push((ev.queue_name.clone(), "stop", day, min));
            }
        }
        clock.advance_secs(60);
    }
    let of = |q: &str, kind: &str| -> Vec<(u64, u64)> {
        log.iter()
            .filter(|e| e.0 == q && e.1 == kind)
            .map(|e| (e.2, e.3))
            .collect()
    };
    let every = |days: &[u64], min: u64| days.iter().map(|d| (*d, min)).collect::<Vec<_>>();
    assert_eq!(of("Daily", "start"), every(&[0, 1, 2, 3, 4, 5, 6], 120));
    assert_eq!(of("Daily", "stop"), every(&[0, 1, 2, 3, 4, 5, 6], 240));
    assert_eq!(of("Weekdays", "start"), every(&[0, 1, 2, 3, 4], 180));
    assert_eq!(of("Weekdays", "stop"), every(&[0, 1, 2, 3, 4], 300));
    assert_eq!(of("FridayNight", "start"), vec![(4, 23 * 60)]);
    assert_eq!(of("FridayNight", "stop"), vec![(5, 6 * 60)]);
    assert_eq!(of("Once", "start"), vec![(1, 600)]);
    assert!(of("Once", "stop").is_empty());
}

/// A manual Stop inside the window holds until the window ends; a manual Start outside the window
/// is not stopped by it; a queue that drains reports it once, also without a power action.
#[test]
fn manual_start_and_stop_beat_the_window_and_drain_reports_once() {
    let clock = Arc::new(TestClock::new(1_793_577_600 + 2 * 3600 + 60)); // 02:01 UTC, offset 0
    let s = QueueScheduler::with_clock(clock.clone());
    s.create_or_update_queue("Q", 1);
    s.configure_full_schedule("Q", cfg(ScheduleType::Daily, 2 * 3600, Some(4 * 3600), 127));
    s.add_to_queue("Q", "a");
    s.add_to_queue("Q", "b");

    assert_eq!(s.tick()[0].started_jobs, vec!["a"]);
    assert_eq!(s.stop_queue("Q"), vec!["a"]); // paused, back at the front
    for _ in 0..60 {
        clock.advance_secs(60);
        assert!(
            s.tick().is_empty(),
            "window restarted a queue the user stopped"
        );
    }
    // 04:01: window over. Start by hand: it must keep running outside the window.
    clock.advance_secs(60);
    s.tick();
    assert_eq!(s.start_queue("Q"), vec!["a"]);
    clock.advance_secs(3600);
    assert!(s.tick().is_empty());
    assert_eq!(s.on_job_completed("Q", "a"), (vec!["b".to_string()], None));
    assert_eq!(
        s.on_job_completed("Q", "b"),
        (vec![], Some(PowerAction::None)),
        "draining must be reported even without a power action"
    );
    assert_eq!(
        s.on_job_completed("Q", "b"),
        (vec![], None),
        "reported once"
    );
}
