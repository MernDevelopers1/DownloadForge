---
name: performance-profiling
description: >-
  Systems performance profiling and low-latency optimization skill. Apply when optimizing download bandwidth, zero-copy buffer handling, reducing lock contention, minimizing CPU overhead, or measuring I/O throughput.
---

# Systems Performance & Low-Latency Profiling Skill

## Optimization Guidelines for DownloadForge

### 1. Zero-Copy & High-Throughput I/O
- Use pre-allocated buffers (64 KiB to 256 KiB) rather than allocating small byte vectors on every chunk.
- Leverage sparse file pre-allocation (`fallocate` on Linux, `SetFileValidData` on Windows) so dynamic chunk writes do not incur filesystem fragmentation.
- Stream data directly into disk write buffers without intermediate memory copies or unnecessary string encoding.

### 2. Lock Contention Minimization
- Never hold a mutex guard across async `.await` boundaries unless strictly required.
- Isolate per-connection state inside individual worker tasks, reporting progress via non-blocking channels (`mpsc::Sender::try_send` or bounded channels) to avoid slowing down high-speed network loops.
- Use atomic counters (`AtomicU64`, `AtomicUsize`) for aggregate metrics like transfer speed and active connection count.

### 3. Rate-Limiting & Precision Timing
- Implement token-bucket bandwidth throttling with microsecond precision (`tokio::time::Instant`).
- Batch UI progress callbacks at 200ms–250ms intervals so rendering the progress bar does not starve the CPU or block the Qt event queue.

### 4. Benchmarking & Verification
- Measure throughput with realistic multi-megabyte payloads.
- Verify that maximum network line speed (e.g. 100 Mbps to 1 Gbps) is reached without saturated single-core CPU spikes.

---

## Related documents
- Used in [Master Implementation Plan](../../../docs/planning/DownloadForge_Master_Implementation_Plan.md) phase(s): **0-C5, 11**
- [Documentation Index](../../../docs/planning/INDEX.md) · [Gap Analysis Report](../../../docs/planning/DownloadForge_Gap_Analysis_Report.md) · [AGENTS.md](../../../AGENTS.md)
