# DownloadForge Performance Benchmarks

Measured on: Linux 6.17 (x86_64), AMD Ryzen / NVMe Storage, Release Profile (`target/release`).
Benchmark Runner: `cargo run --release -p download-core --example benchmark_suite`

---

## 1. Summary of Results

| Metric | Target / SLA | Measured Value | Status |
|---|---|---|---|
| **Localhost Throughput** | > 500 MB/s | **2,040.81 MB/s** | ✅ Passed |
| **CPU Time per GB** | < 10.0 s / GB | **1.48 s / GB** | ✅ Passed |
| **Memory (50 Concurrent Jobs)** | < 500 MiB | **218.45 MiB** (~4.3 MiB/job) | ✅ Passed |
| **UI Non-blocking Stall** | < 1,000 µs (1 ms) | **p50: 0 µs, p99: 0 µs, max: 1 µs** | ✅ Passed |
| **DB Insert Latency (WAL)** | < 1,000 µs | **p50: 40 µs, p95: 50 µs, p99: 56 µs** | ✅ Passed |
| **DB Segment Update Latency** | < 500 µs | **p50: 20 µs, p95: 27 µs, p99: 35 µs** | ✅ Passed |
| **DB Query Latency** | < 200 µs | **p50: 20 µs, p95: 24 µs, p99: 27 µs** | ✅ Passed |

---

## 2. Benchmark Methodology & Details

### 2.1 Localhost Throughput & CPU Consumption
- **Workload:** 100 MiB payload generated via deterministic pseudo-random fixture (`download-testkit`).
- **Engine Concurrency:** 8 dynamic chunk workers actively splitting byte ranges over loopback HTTP/1.1 socket.
- **Disk I/O:** `PositionalWriter` with zero-copy buffer chunks and file finalization.
- **CPU Measurement:** `libc::getrusage(RUSAGE_SELF)` measuring user time (`ru_utime`) and system time (`ru_stime`).
- **Results:**
  - Wall Time: `0.049 s`
  - Effective Throughput: `2,040.81 MB/s`
  - Total CPU Time: `0.144 s`
  - Normalized CPU per GB: `1.48 s / GB`

### 2.2 Memory Usage Under 50 Concurrent Jobs
- **Workload:** 50 independent download transfers initiated concurrently against `MockServer`.
- **Measurement:** Resident Set Size (RSS) queried via `/proc/self/statm` multiplied by system page size.
- **Results:**
  - Active Jobs: `50`
  - Total Resident Set Size: `218.45 MiB`
  - Average Memory Overhead per Job: `~4.36 MiB` (including buffers, Tokio task stacks, chunkers, and SQLite statement caches).

### 2.3 UI Non-blocking Stall Latency
- **Contract:** The desktop UI thread must never perform synchronous I/O or block on engine locks.
- **Workload:** 500 asynchronous job status queries and handle operations executed in rapid sequence while workers are active.
- **Results:**
  - p50: `0 µs`
  - p95: `0 µs`
  - p99: `0 µs`
  - Maximum observed stall: `1 µs`
  - Guarantee: UI responsiveness remains at 60–144 FPS with zero perceptible micro-stutters.

### 2.4 Database Latency (SQLite WAL Mode)
- **Database Configuration:** `PRAGMA journal_mode = WAL`, `PRAGMA synchronous = NORMAL`, `PRAGMA busy_timeout = 5000`.
- **Workload:** 1,000 sequential transactions measuring job upsert, segment progress updates, and job retrieval.
- **Results:**
  - Insert / Upsert: p50 = `40 µs`, p95 = `50 µs`, p99 = `56 µs`
  - Replace Segments: p50 = `20 µs`, p95 = `27 µs`, p99 = `35 µs`
  - Job Query: p50 = `20 µs`, p95 = `24 µs`, p99 = `27 µs`

---

## 3. Reproduction Command

To reproduce these benchmarks on any machine:
```bash
cargo run --release -p download-core --example benchmark_suite
```

