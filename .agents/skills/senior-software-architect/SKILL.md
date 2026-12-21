---
name: senior-software-architect
description: >-
  Staff & Principal Software Architect skill. Apply on every design decision, component boundary, C-ABI FFI contract, modular crate structuring, cross-platform architecture, and zero-compromise system integrity.
---

# Senior Software Architect Skill

## Core Engineering Principles

1. **Explicit Architecture Boundaries**:
   - Keep crate and library responsibilities strictly separated (e.g. `download-core`, `download-http`, `download-storage`, `download-bridge`, `download-ffi`).
   - The UI layer (`desktop/`) must never contain core protocol or networking logic; it communicates solely through clean C-ABI FFI (`include/downloadforge.h`).
   - Domain logic must remain independent of framework idiosyncrasies (pure Rust Tokio engine, native Qt C++ presentation).

2. **Defensive API & FFI Design**:
   - All C-ABI functions must guard against null pointers, invalid UTF-8 strings, and panics using `std::panic::catch_unwind`.
   - Never expose raw Rust pointers or complex structs across FFI boundaries; use opaque handles (`DfEngineHandle`) and plain C-compatible POD structs (`df_progress_data_t`).
   - Error codes must be explicit integer returns (`DF_OK`, `DF_ERR_NULL_PTR`, `DF_ERR_ENGINE`).

3. **Concurrency & Resource Lifecycle**:
   - Favor ownership over shared mutation; use `Arc<tokio::sync::RwLock>` or channel message passing (`mpsc::Sender` / `mpsc::Receiver`) rather than raw locks.
   - Every background task spawned must be associated with a `CancellationToken` for deterministic and graceful shutdown.
   - Sockets, temporary files, and partially downloaded segments must have explicit RAII cleanup and tombstone recovery.

4. **Zero-Bloat & Zero-Waste (YAGNI & KISS)**:
   - Reject unnecessary dependencies, wrappers, or indirection layers.
   - If a problem can be solved with a 20-line clean function, do not add a heavy external crate or runtime framework.
   - Avoid Electron or web view wrappers for desktop tooling when native C++ Qt provides superior 10x performance, instantaneous cold-boot, and 15MB RAM usage.

---

## Related documents
- Used in [Master Implementation Plan](../../../docs/planning/DownloadForge_Master_Implementation_Plan.md) phase(s): **2, all**
- [Documentation Index](../../../docs/planning/INDEX.md) · [Gap Analysis Report](../../../docs/planning/DownloadForge_Gap_Analysis_Report.md) · [AGENTS.md](../../../AGENTS.md)
