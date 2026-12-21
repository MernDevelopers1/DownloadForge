---
name: sqlite-persistence
description: Schema design, transaction boundaries, and crash recovery patterns using SQLite for DownloadForge.
---

# SQLite Persistence Skill

## Core Principles
1. **Database Location**: `<data dir>/parts/downloads.db`, where `<data dir>` is
   `~/.local/share/DownloadForge` (Linux) or `%LOCALAPPDATA%\DownloadForge` (Windows), as resolved by
   `desktop/src/AppPaths.cpp` (QStandardPaths::GenericDataLocation). Never hard-code paths.
2. **PRAGMA Settings**:
   - `PRAGMA journal_mode = WAL;` (Write-Ahead Logging for high concurrent read/write throughput without blocking UI).
   - `PRAGMA synchronous = NORMAL;` (Safe across process crashes).
   - `PRAGMA foreign_keys = ON;`

## Core Schema Structure
```sql
CREATE TABLE IF NOT EXISTS downloads (
    id TEXT PRIMARY KEY,
    url TEXT NOT NULL,
    filename TEXT NOT NULL,
    directory TEXT NOT NULL,
    category TEXT NOT NULL,
    total_bytes INTEGER,
    downloaded_bytes INTEGER DEFAULT 0,
    status TEXT NOT NULL, -- 'queued', 'downloading', 'paused', 'complete', 'error'
    validator TEXT,       -- ETag or Last-Modified
    resumable INTEGER DEFAULT 1,
    created_at TEXT NOT NULL,
    completed_at TEXT
);

CREATE TABLE IF NOT EXISTS segments (
    id TEXT PRIMARY KEY,
    download_id TEXT NOT NULL REFERENCES downloads(id) ON DELETE CASCADE,
    segment_index INTEGER NOT NULL,
    start_offset INTEGER NOT NULL,
    end_offset INTEGER,
    downloaded_offset INTEGER DEFAULT 0,
    status TEXT NOT NULL
);
```

## Crash Recovery Routine
On application startup:
1. Scan for downloads with status `downloading` or `assembling`.
2. Mark them as `paused`.
3. Verify partial `.part` file sizes on disk against `downloaded_offset`.
4. If a partial file is missing or corrupted, rewind that segment safely.

---

## Related documents
- Used in [Master Implementation Plan](../../../docs/planning/DownloadForge_Master_Implementation_Plan.md) phase(s): **1**
- [Documentation Index](../../../docs/planning/INDEX.md) · [Gap Analysis Report](../../../docs/planning/DownloadForge_Gap_Analysis_Report.md) · [AGENTS.md](../../../AGENTS.md)
