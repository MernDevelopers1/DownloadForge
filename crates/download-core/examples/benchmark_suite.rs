//! Benchmark Suite for DownloadForge Hardening (Phase 11)
//! Measures:
//! 1. Localhost throughput (MB/s)
//! 2. CPU per GB (seconds / GB)
//! 3. Memory with 50 jobs (RSS in MiB)
//! 4. UI stall latency (microseconds)
//! 5. DB latency (p50, p95, p99 in microseconds)

use download_core::{DownloadEngine, ProgressEvent};
use download_storage::{DownloadKind, DownloadRecord, SegmentRecord, Storage};
use download_testkit::{fixture, Faults, MockServer};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

#[cfg(unix)]
fn get_cpu_time() -> Duration {
    unsafe {
        let mut r = std::mem::zeroed::<libc::rusage>();
        libc::getrusage(libc::RUSAGE_SELF, &mut r);
        let u_sec = r.ru_utime.tv_sec as u64;
        let u_usec = r.ru_utime.tv_usec as u64;
        let s_sec = r.ru_stime.tv_sec as u64;
        let s_usec = r.ru_stime.tv_usec as u64;
        Duration::from_micros(u_sec * 1_000_000 + u_usec + s_sec * 1_000_000 + s_usec)
    }
}

#[cfg(windows)]
fn get_cpu_time() -> Duration {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let ticks = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
    let mut created = FILETIME::default();
    let mut exited = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // SAFETY: the pseudo-handle is valid for this process and outputs are distinct.
    let ok = unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut created,
            &mut exited,
            &mut kernel,
            &mut user,
        )
    };
    assert_ne!(ok, 0, "{}", std::io::Error::last_os_error());
    Duration::from_nanos((ticks(kernel) + ticks(user)) * 100)
}

#[cfg(windows)]
fn get_rss_bytes() -> usize {
    use windows_sys::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut counters = PROCESS_MEMORY_COUNTERS::default();
    let size = std::mem::size_of_val(&counters) as u32;
    // SAFETY: the buffer has the exact size passed to GetProcessMemoryInfo.
    let ok = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, size) };
    assert_ne!(ok, 0, "{}", std::io::Error::last_os_error());
    counters.WorkingSetSize
}

#[cfg(not(windows))]
fn get_rss_bytes() -> usize {
    #[cfg(target_os = "linux")]
    {
        if let Ok(statm) = std::fs::read_to_string("/proc/self/statm") {
            let parts: Vec<&str> = statm.split_whitespace().collect();
            if parts.len() >= 2 {
                if let Ok(pages) = parts[1].parse::<usize>() {
                    let page_size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) as usize };
                    return pages * page_size;
                }
            }
        }
    }
    0
}

#[tokio::main]
async fn main() {
    println!("=== DownloadForge Performance Benchmark Suite ===");

    // 1. Localhost Throughput & CPU per GB
    println!("\n--- [1] Localhost Throughput & CPU Consumption ---");
    let size_bytes = 100 * 1024 * 1024; // 100 MiB
    let body = fixture(size_bytes);
    let srv = MockServer::start(body.clone(), Faults::default()).await;

    let root = std::env::temp_dir().join(format!("df-bench-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("parts")).unwrap();
    std::fs::create_dir_all(root.join("out")).unwrap();

    let engine = DownloadEngine::new(root.join("parts")).unwrap();
    let job = engine
        .prepare_job(
            "bench-throughput",
            &srv.url,
            "100mb.bin",
            root.join("out"),
            8,
        )
        .await
        .unwrap();

    let (tx, mut rx) = mpsc::channel::<ProgressEvent>(1000);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });

    let cpu_before = get_cpu_time();
    let wall_start = Instant::now();

    let dest = engine
        .start_download(&job.id, CancellationToken::new(), tx)
        .await
        .expect("download 100mb");

    let wall_elapsed = wall_start.elapsed();
    let cpu_elapsed = get_cpu_time().saturating_sub(cpu_before);

    let mb = (size_bytes as f64) / (1024.0 * 1024.0);
    let sec = wall_elapsed.as_secs_f64();
    let throughput_mb_s = mb / sec;

    let cpu_sec_per_gb = (cpu_elapsed.as_secs_f64() / mb) * 1024.0;

    println!("File size: {:.2} MiB written to {:?}", mb, dest);
    println!("Wall time: {:.3} s", sec);
    println!("Throughput: {:.2} MB/s", throughput_mb_s);
    println!("CPU time: {:.3} s", cpu_elapsed.as_secs_f64());
    println!("CPU per GB: {:.2} s / GB", cpu_sec_per_gb);

    // 2. Memory with 50 Concurrent Jobs
    println!("\n--- [2] Memory Usage with 50 Concurrent Jobs ---");
    let small_size = 1024 * 1024; // 1 MiB
    let small_body = fixture(small_size);
    let srv_small = MockServer::start(small_body.clone(), Faults::default()).await;

    let mut handles = Vec::with_capacity(50);
    let mut tokens = Vec::with_capacity(50);
    let active_counter = Arc::new(AtomicUsize::new(0));

    for i in 0..50 {
        let job_id = format!("mem-job-{}", i);
        let j = engine
            .prepare_job(
                &job_id,
                &srv_small.url,
                &format!("f-{}.bin", i),
                root.join("out"),
                4,
            )
            .await
            .unwrap();

        let tok = CancellationToken::new();
        tokens.push(tok.clone());
        let (tx, mut rx) = mpsc::channel::<ProgressEvent>(50);
        tokio::spawn(async move { while rx.recv().await.is_some() {} });

        let eng = engine.clone();
        let act = Arc::clone(&active_counter);
        handles.push(tokio::spawn(async move {
            act.fetch_add(1, Ordering::SeqCst);
            let _ = eng.start_download(&j.id, tok, tx).await;
        }));
    }

    // Wait until all 50 jobs are running concurrently
    tokio::time::sleep(Duration::from_millis(50)).await;
    let rss_50_jobs_bytes = get_rss_bytes();
    let rss_50_jobs_mib = (rss_50_jobs_bytes as f64) / (1024.0 * 1024.0);
    println!(
        "Resident Set Size (RSS) with 50 jobs: {:.2} MiB",
        rss_50_jobs_mib
    );

    // Cancel and wait for all jobs to exit
    for t in tokens {
        t.cancel();
    }
    for h in handles {
        let _ = h.await;
    }

    // 3. UI Stall Latency
    println!("\n--- [3] UI Non-blocking Stall Latency ---");
    let mut stall_samples = Vec::with_capacity(500);
    for i in 0..500 {
        let job_id = format!("stall-probe-{}", i);
        let t0 = Instant::now();
        let _ = engine.get_job(&job_id).await;
        let elapsed = t0.elapsed();
        stall_samples.push(elapsed.as_micros());
    }
    stall_samples.sort_unstable();
    let p50_stall = stall_samples[stall_samples.len() / 2];
    let p95_stall = stall_samples[(stall_samples.len() as f64 * 0.95) as usize];
    let p99_stall = stall_samples[(stall_samples.len() as f64 * 0.99) as usize];
    let max_stall = stall_samples.last().copied().unwrap_or(0);
    println!("UI Query Stall (p50): {} µs", p50_stall);
    println!("UI Query Stall (p95): {} µs", p95_stall);
    println!("UI Query Stall (p99): {} µs", p99_stall);
    println!("UI Query Stall (max): {} µs", max_stall);

    // 4. Database Latency (SQLite WAL Mode)
    println!("\n--- [4] Database Latency (SQLite WAL Mode) ---");
    let db_path = root.join("bench_downloads.db");
    let mut storage = Storage::open(&db_path).unwrap();

    let mut insert_times = Vec::with_capacity(1000);
    let mut update_times = Vec::with_capacity(1000);
    let mut query_times = Vec::with_capacity(1000);

    for i in 0..1000 {
        let job_id = format!("db-bench-{}", i);
        let rec = DownloadRecord {
            id: job_id.clone(),
            kind: DownloadKind::Plain,
            parent_id: None,
            url: format!("https://example.com/item/{}", i),
            filename: format!("item_{}.dat", i),
            directory: "/tmp".to_string(),
            category: "General".to_string(),
            connections: 8,
            total_bytes: Some(1024 * 1024),
            status: "queued".to_string(),
            validator: Some("\"etag123\"".to_string()),
            ranges: true,
            safe_headers_json: "{}".to_string(),
            public_only: false,
            error_code: None,
            error_message: None,
            final_path: Some(format!("/tmp/item_{}.dat", i)),
            created_at: "2026-11-12T00:00:00Z".to_string(),
            updated_at: "2026-11-12T00:00:00Z".to_string(),
            completed_at: None,
            speed_limit: 0,
            file_exists_policy: None,
            queue_name: None,
        };

        // Insert / upsert latency
        let t0 = Instant::now();
        storage.upsert_download(&rec).unwrap();
        insert_times.push(t0.elapsed().as_micros());

        // Update / replace segments latency
        let segs = vec![
            SegmentRecord {
                download_id: job_id.clone(),
                idx: 0,
                start: 0,
                end: 512 * 1024 - 1,
                downloaded: (i as u64 * 1024) % (512 * 1024),
                done: false,
            },
            SegmentRecord {
                download_id: job_id.clone(),
                idx: 1,
                start: 512 * 1024,
                end: 1024 * 1024 - 1,
                downloaded: (i as u64 * 512) % (512 * 1024),
                done: false,
            },
        ];
        let t1 = Instant::now();
        storage.replace_segments(&job_id, &segs).unwrap();
        update_times.push(t1.elapsed().as_micros());

        // Query latency
        let t2 = Instant::now();
        let _ = storage.get_download(&job_id).unwrap();
        query_times.push(t2.elapsed().as_micros());
    }

    insert_times.sort_unstable();
    update_times.sort_unstable();
    query_times.sort_unstable();

    println!(
        "DB Insert  (p50 / p95 / p99): {} µs / {} µs / {} µs",
        insert_times[500], insert_times[950], insert_times[990]
    );
    println!(
        "DB Update  (p50 / p95 / p99): {} µs / {} µs / {} µs",
        update_times[500], update_times[950], update_times[990]
    );
    println!(
        "DB Query   (p50 / p95 / p99): {} µs / {} µs / {} µs",
        query_times[500], query_times[950], query_times[990]
    );

    let _ = std::fs::remove_dir_all(&root);
    println!("\n=== Benchmark Completed Successfully ===");
}
