---
name: async-concurrency-tokio
description: Tokio async runtime task spawning, cancellation tokens, worker synchronization, and graceful shutdown.
---

# Async Concurrency Tokio Skill

## Concurrency Patterns
1. **Worker Pool with Cancellation**:
   Use `tokio_util::sync::CancellationToken` to cancel all workers of a download simultaneously:
   ```rust
   let cancel_token = CancellationToken::new();
   let mut set = tokio::task::JoinSet::new();
   for segment in segments {
       let token = cancel_token.clone();
       set.spawn(async move {
           tokio::select! {
               _ = token.cancelled() => Err("Cancelled"),
               res = download_segment(segment) => res,
           }
       });
   }
   ```
2. **Channel-based Event Delivery**:
   Use bounded `tokio::sync::mpsc::channel(100)` for progress events to UI.
3. **Graceful Shutdown**:
   When application closes, trigger `cancel_token.cancel()` and await `set.join_next()` before syncing SQLite database.

---

## Related documents
- Used in [Master Implementation Plan](../../../docs/planning/DownloadForge_Master_Implementation_Plan.md) phase(s): **0-C, 0-D, 1**
- [Documentation Index](../../../docs/planning/INDEX.md) · [Gap Analysis Report](../../../docs/planning/DownloadForge_Gap_Analysis_Report.md) · [AGENTS.md](../../../AGENTS.md)
