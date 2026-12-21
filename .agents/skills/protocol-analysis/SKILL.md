---
name: protocol-analysis
description: HTTP/1.1 and HTTP/2 protocol analysis for Range headers, conditional validators, and server capabilities.
---

# Protocol Analysis Skill

## Key Request & Response Headers for IDM
1. **Initial Probe**:
   - `HEAD` or `GET Range: bytes=0-0`
   - Response check: `Accept-Ranges: bytes` (status 206)
   - `Content-Length`: Total resource byte length
   - `ETag` / `Last-Modified`: Resource validator token
2. **Segment Request**:
   - `Range: bytes={start}-{end}`
   - `If-Range: {validator}` — forces 200 OK full reload if resource changed mid-download
3. **Response Validation**:
   - Expect `206 Partial Content`
   - Header `Content-Range: bytes {start}-{end}/{total}`
   - `Content-Encoding` must NOT be compressed (e.g. gzip) when byte ranges are requested
4. **Transient vs Permanent Status Codes**:
   - 429 Too Many Requests / 503 Service Unavailable: Read `Retry-After` header and back off.
   - 403 Forbidden / 404 Not Found / 416 Range Not Satisfiable: Non-retryable error.

---

## Related documents
- Used in [Master Implementation Plan](../../../docs/planning/DownloadForge_Master_Implementation_Plan.md) phase(s): **0-B, 0-C, 3, 7**
- [Documentation Index](../../../docs/planning/INDEX.md) · [Gap Analysis Report](../../../docs/planning/DownloadForge_Gap_Analysis_Report.md) · [AGENTS.md](../../../AGENTS.md)
