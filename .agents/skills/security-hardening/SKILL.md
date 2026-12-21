---
name: security-hardening
description: Defensive controls against SSRF, path traversal, malicious native messages, and credential leakage.
---

# Security Hardening Skill

## Rules & Defenses
1. **Path Traversal Prevention**:
   - Disallow filenames containing `../` or `..\`.
   - Resolve final output path using `std::fs::canonicalize` and verify it resides inside approved destination directory.
2. **SSRF Mitigation**:
   - Reject private IP ranges (`127.0.0.1`, `10.0.0.0/8`, `192.168.0.0/16`, `169.254.169.254`) on redirected download URLs.
3. **Native Messaging Hardening**:
   - Reject native messages over 1MB.
   - Enforce JSON schema validation before passing inputs to core engine.

---

## Related documents
- Used in [Master Implementation Plan](../../../docs/planning/DownloadForge_Master_Implementation_Plan.md) phase(s): **0-F, 11**
- [Documentation Index](../../../docs/planning/INDEX.md) · [Gap Analysis Report](../../../docs/planning/DownloadForge_Gap_Analysis_Report.md) · [AGENTS.md](../../../AGENTS.md)
