# DownloadForge Threat Model & Security Controls

This document specifies the security boundaries, assets, threat vectors, and defensive controls implemented across DownloadForge.

---

## 1. Trust Boundaries & Attack Surfaces

```
[ Untrusted Web / Public Internet ]
               |
               v
      [ Browser Sandbox ]
      (WebExtension MV3)
               |
         4-byte LE stdio
               v
  [ Native Messaging Host ]  <-- Boundary 1: Local Process Boundary
               |
          C-ABI / IPC
               v
      [ Rust Core Engine ]   <-- Boundary 2: Engine & Filesystem Boundary
               |
    Positional Disk Writes
               v
        [ Local Disk ]
```

---

## 2. Threat Vectors & Defenses

### Threat 1: Path Traversal & Arbitrary File Overwrite
- **Vector**: Malicious server sends `Content-Disposition: attachment; filename="../../etc/shadow"`, or browser sends a manipulated filename.
- **Defenses**:
  - `sanitize_filename` strips path delimiters (`/`, `\`), directory traversal tokens (`..`), control characters, and leading dots.
  - Target paths are strictly resolved inside configured download directories using canonical path verification.
  - Windows reserved device names (`CON`, `PRN`, `AUX`, `NUL`, `COM1-9`, `LPT1-9`) are sanitized.

### Threat 2: Server-Side Request Forgery (SSRF) from Browser Extension
- **Vector**: Malicious webpage tricks the extension into sending requests to internal infrastructure (e.g. `http://169.254.169.254` AWS metadata, `http://127.0.0.1:6379` Redis, router admin panels).
- **Defenses**:
  - `browser_jobs_cannot_reach_local_network` test and validation policy:
  - URLs originating from browser contexts are validated to block loopback (`127.0.0.0/8`, `::1`), RFC1918 private subnets (`10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`), and link-local addresses (`169.254.0.0/16`).
  - The policy is checked at the URL, at every redirect hop and at DNS resolution (`download-http/src/policy.rs`).
  - **The policy survives a restart.** `public_only` is persisted with the job, and `df_engine_create` rebuilds every recovered job's request context from it, so a re-probe after a restart is still restricted. Test: `ffi_lifecycle.rs::recovered_browser_job_keeps_public_only_policy`. This was a regression found at the Phase 2 review.
  - Any future URL source must apply the same policy to every URL it yields: yt-dlp output (ADR-0004), site adapters (ADR-0003), and batch or clipboard import.

### Threat 3: Native Messaging Host Hijacking & Arbitrary IPC
- **Vector**: Rogue local process attempts to execute commands against the native messaging host.
- **Defenses**:
  - Native messaging manifests restrict browser origins (`allowed_origins` for Chrome, `allowed_extensions` for Firefox).
  - Browser executes the host directly via standard I/O (stdio).
  - Stdio messages enforce strict 4-byte little-endian JSON framing with maximum message size caps (10 MiB) to prevent memory exhaustion attacks.

### Threat 4: Credential & Session Cookie Leakage
- **Vector**: User session cookies or Authorization headers forwarded for authenticated downloads get persisted or logged in plain text.
- **Defenses**:
  - Sensitive request headers (`Cookie`, `Authorization`) are handled in-memory only for the lifetime of the download transfer.
  - Headers are excluded from progress events, UI visualizers, and verbose diagnostic log outputs.
  - SQLite metadata tables store download URLs and non-sensitive options without persisting raw session tokens.

### Threat 5: Data Corruption from Network Manipulation
- **Vector**: Flaky or malicious server sends mismatched byte ranges or shifts content during transfer.
- **Defenses**:
  - Strict Range and Content-Range header validation.
  - HTTP `ETag` and `Last-Modified` validators must match on all concurrent chunk requests; if validators change midway, the transfer is restarted from byte 0 to preserve data integrity.
  - Dynamic chunk boundaries prevent worker overlap; bytes are written exclusively at verified offsets.
