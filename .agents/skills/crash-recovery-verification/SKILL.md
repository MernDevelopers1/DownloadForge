---
name: crash-recovery-verification
description: Reconciling SQLite download state against on-disk partial files after ungraceful shutdowns or system crashes.
---

# Crash Recovery Verification Skill

## Startup Recovery Workflow
1. Query SQLite database for active jobs where `status IN ('downloading', 'probing', 'assembling')`.
2. Transition jobs to `paused` state.
3. For each unfinished job:
   - Inspect `$PARTS_DIR/{job_id}/`.
   - Read actual file length on disk for each `{index}.part`.
   - If `actual_size < segment.downloaded`: rewind `segment.downloaded = actual_size`.
   - If `actual_size > segment.length`: clamp or mark segment corrupted and reset to 0.
4. On resume, send ranged `GET` with `If-Range: {validator}` to verify server representation has not changed.

---

## Related documents
- Used in [Master Implementation Plan](../../../docs/planning/DownloadForge_Master_Implementation_Plan.md) phase(s): **1**
- [Documentation Index](../../../docs/planning/INDEX.md) · [Gap Analysis Report](../../../docs/planning/DownloadForge_Gap_Analysis_Report.md) · [AGENTS.md](../../../AGENTS.md)
