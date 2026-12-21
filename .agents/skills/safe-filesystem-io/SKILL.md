---
name: safe-filesystem-io
description: Low-level file writing patterns, sparse pre-allocation, part file stitching, and collision prevention.
---

# Safe Filesystem I/O Skill

## Collision Prevention & Naming
- Sanitize filenames to remove reserved characters (`/ \ : * ? " < > | \x00-\x1f`).
- Avoid Windows-reserved names on all platforms (`CON`, `PRN`, `AUX`, `NUL`, `COM1-9`, `LPT1-9`).
- Use exclusive file creation (`wx` or `std::fs::OpenOptions::new().write(true).create_new(true)`).
- When a collision occurs, generate `filename (1).ext`, `filename (2).ext`.

## Multi-Part Storage
- Write active segments into `$PARTS_DIR/{job_id}/{segment_index}.part`.
- Write only bytes claimed against the segment's current end (see `dynamic-chunk-segmentation`).
- Before resuming a segment, reconcile its part file length with its `downloaded` counter
  (truncate the file or rewind the counter).
- On completion (`FileManager::assemble_parts_checked`):
  1. Verify every part file has exactly its segment length; a missing or wrong-length part is an error.
  2. Stream parts in start-offset order into a hidden temporary sibling, then `sync_all()`.
  3. Check the total length, then atomically rename into the collision-free final name.
  4. Clean up the `.part` directory.
- Planned (Master Plan P1-4): one preallocated file with positional writes instead of part files.

---

## Related documents
- Used in [Master Implementation Plan](../../../docs/planning/DownloadForge_Master_Implementation_Plan.md) phase(s): **0-B, 1**
- [Documentation Index](../../../docs/planning/INDEX.md) · [Gap Analysis Report](../../../docs/planning/DownloadForge_Gap_Analysis_Report.md) · [AGENTS.md](../../../AGENTS.md)
