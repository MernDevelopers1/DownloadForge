---
name: automated-testing-qa
description: End-to-end integration tests using local mock HTTP servers simulating Range headers, network failures, and byte verification.
---

# Automated Testing QA Skill

## Mock Server Testing
1. **Mock Range Server**:
   Spawn a local HTTP server (`127.0.0.1:0`) that responds with configurable behavior:
   - Full byte-range support (`206 Partial Content`).
   - Sudden connection drops halfway through a chunk.
   - 429 Too Many Requests with `Retry-After: 1`.
2. **Deterministic Verification**:
   - Compute SHA256 checksum of generated random test file fixture before and after download.
   - Assert `checksum(downloaded) == checksum(original)`.

---

## Related documents
- Used in [Master Implementation Plan](../../../docs/planning/DownloadForge_Master_Implementation_Plan.md) phase(s): **0-T, all**
- [Documentation Index](../../../docs/planning/INDEX.md) · [Gap Analysis Report](../../../docs/planning/DownloadForge_Gap_Analysis_Report.md) · [AGENTS.md](../../../AGENTS.md)
