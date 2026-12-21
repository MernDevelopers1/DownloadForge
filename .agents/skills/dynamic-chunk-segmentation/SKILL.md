---
name: dynamic-chunk-segmentation
description: Implements IDM's core multi-connection acceleration algorithm by dynamically splitting active byte ranges during transfer.
---

# Dynamic Chunk Segmentation Skill

## Core Concept: The IDM Acceleration Secret
Basic downloaders split a file into $N$ fixed static segments upfront. If thread 1 gets throttled by the server or finishes early, the connection goes idle while thread 2 crawls slowly.

**IDM uses dynamic segmentation:**
1. When any worker connection finishes its allocated byte range:
   - It queries the pool of remaining active connections.
   - It finds the active connection with the **largest remaining un-downloaded byte range**.
   - If that remaining range is greater than a minimum threshold (e.g. 1MB), it **splits that range in half**:
     $$\text{new\_range\_start} = \text{current\_worker\_offset} + \left\lfloor \frac{\text{remaining}}{2} \right\rfloor$$
   - The idle connection issues an HTTP Range request for the second half:
     `Range: bytes=new_range_start-original_end`
   - The original worker's end boundary is clamped to $\text{new\_range\_start} - 1$.
2. This guarantees that all configured connections (e.g., 8, 16, or 32) remain 100% saturated until the very last byte is downloaded.

## Invariant Rules
- **Claim-before-write (the rule that prevents corruption):** a worker's HTTP request still asks for its
  *original* end after another connection splits its segment. Every received chunk must therefore be
  claimed from the chunker under its lock, bounded by the segment's **current** end
  (`DynamicChunker::claim`), and only the claimed prefix may be written. Never trust the request's range.
- A `206` must start exactly at the requested offset; a `200` for an offset > 0 means the server
  ignored `Range` → restart the job single-connection from byte 0. Never append a `200` body mid-file.
- Before assembly every part must hold exactly its segment's length; otherwise fail with `INTEGRITY`.
- Regression tests: `crates/download-core/tests/integrity.rs` (SHA-256 vs `download-testkit`).
- Validate `Accept-Ranges: bytes` and `Content-Length` on initial probe.
- Always include `If-Range: <validator>` (ETag or Last-Modified) so ranges abort if the remote file changes.
- Reject responses with `Content-Encoding` other than `identity`.
- Verify no gaps or overlaps when reassembling chunks.

---

## Related documents
- Used in [Master Implementation Plan](../../../docs/planning/DownloadForge_Master_Implementation_Plan.md) phase(s): **0-B, 0-C**
- [Documentation Index](../../../docs/planning/INDEX.md) · [Gap Analysis Report](../../../docs/planning/DownloadForge_Gap_Analysis_Report.md) · [AGENTS.md](../../../AGENTS.md)
