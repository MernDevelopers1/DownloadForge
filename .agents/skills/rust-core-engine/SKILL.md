---
name: rust-core-engine
description: Structuring, coordinating, and testing modular Rust crates for the DownloadForge native download engine.
---

# Rust Core Engine Skill

## Workspace Crate Architecture
1. **`download-core`**:
   - `DownloadEngine`: Master coordinator.
   - `DownloadJob`: Job metadata, state machine, and segment collection.
   - `DynamicChunker`: Splits active byte ranges dynamically.
2. **`download-http`**:
   - `HttpClient`: Connection pool (HTTP/1.1 and HTTP/2).
   - `probe()`: Range and validator detection.
   - `RangeStream`: Stream reader with byte-level error propagation.
3. **`download-storage`**:
   - `Storage`: SQLite connection pool with WAL mode.
   - Schema migrations and recovery transactions.
4. **`download-files`**:
   - `FileManager`: Multi-part directory management, zero-copy streams, and safe atomic renames.

## Crate Dependency Direction
`download-core` depends on `download-http`, `download-storage`, and `download-files`. Subcrates NEVER depend back on `download-core`.

---

## Related documents
- Used in [Master Implementation Plan](../../../docs/planning/DownloadForge_Master_Implementation_Plan.md) phase(s): **0, 1, 3**
- [Documentation Index](../../../docs/planning/INDEX.md) · [Gap Analysis Report](../../../docs/planning/DownloadForge_Gap_Analysis_Report.md) · [AGENTS.md](../../../AGENTS.md)
