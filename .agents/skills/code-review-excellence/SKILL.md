---
name: code-review-excellence
description: >-
  Staff-level code review and static analysis skill. Apply by default before any code change is finalized: verifies thread safety, race conditions, memory safety, error handling, edge cases, and test assertions.
---

# Code Review Excellence Skill

## Mandatory Review Checklist

Before committing or declaring any code modification complete, systematically verify:

### 1. Correctness & Concurrency
- [ ] Are all shared resources guarded by appropriate synchronization primitives (`Mutex`, `RwLock`)?
- [ ] Is there any risk of deadlocks (e.g. nested lock acquisition order)?
- [ ] Are background async tasks (`tokio::spawn`) tracked or managed with `CancellationToken`?
- [ ] What happens on network timeout, packet drop, or connection reset? Is retry logic bounded with backoff?

### 2. Error Propagation & Failure Modes
- [ ] Are errors explicitly handled with `Result` and `Option` instead of unwrapped (`.unwrap()` / `.expect()`) in production paths?
- [ ] Does any failed sub-operation leave the system in an inconsistent or zombie state?
- [ ] Are partial writes cleaned up or quarantined on abort?
- [ ] Does the UI receive an explicit error event instead of freezing or staying stuck in indeterminate state?

### 3. Memory & Resource Leaks
- [ ] Are file descriptors, sockets, child processes, and temporary files closed or unlinked on both success and error branches?
- [ ] Are C-allocated strings (`CString::into_raw`) paired with corresponding deallocation routines?
- [ ] Are Qt QObjects properly parented for automatic hierarchical memory cleanup?

### 4. Edge Cases & Boundary Conditions
- [ ] Does the code handle: 0 bytes, empty strings, missing directories, offline network, and disk full?
- [ ] Does range request arithmetic guard against integer overflow on 64-bit offsets (`seg.start + chunk_len > seg.end`)?

---

## Related documents
- Used in [Master Implementation Plan](../../../docs/planning/DownloadForge_Master_Implementation_Plan.md) phase(s): **all**
- [Documentation Index](../../../docs/planning/INDEX.md) · [Gap Analysis Report](../../../docs/planning/DownloadForge_Gap_Analysis_Report.md) · [AGENTS.md](../../../AGENTS.md)
