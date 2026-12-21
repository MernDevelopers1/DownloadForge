---
name: state-machine-modeling
description: State transition modeling and lifecycle control for download tasks in DownloadForge.
---

# State Machine Modeling Skill

## Download Lifecycle States
```text
[Created] ---> [Queued] ---> [Probing] ---> [Downloading] ---> [Assembling] ---> [Complete]
                  |             |                 |                 |
                  v             v                 v                 v
               [Paused]      [Paused]          [Paused]          [Error]
                  |             |                 |                 ^
                  +-------------+-----------------+                 |
                                |                                   |
                                v                                   |
                            [Cancelled]                             |
                                |                                   |
                                v                                   |
                            [Removed] ------------------------------+
```

## State Invariants
- `Queued`: Awaiting concurrency capacity from scheduler.
- `Probing`: Inspecting `HEAD` / ranged `GET` metadata.
- `Downloading`: Multi-connection workers receiving stream chunks.
- `Paused`: Workers cleanly aborted via cancellation token; partial bytes synced to disk.
- `Assembling`: Workers finished; sequential stitch and/or FFmpeg container muxing in progress.
- `Complete`: File checksum validated and moved to final user destination.
- `Error`: Permanent failure or exceeded retry limit.

---

## Related documents
- Used in [Master Implementation Plan](../../../docs/planning/DownloadForge_Master_Implementation_Plan.md) phase(s): **2, 5**
- [Documentation Index](../../../docs/planning/INDEX.md) · [Gap Analysis Report](../../../docs/planning/DownloadForge_Gap_Analysis_Report.md) · [AGENTS.md](../../../AGENTS.md)
