# ADR 0003: Site Adapters & Access-Control Boundary (YouTube SABR & Instagram)

## Status
**Accepted** (user decision, 2026-11-05, recorded at the Phase 2 review).

## Context
Original Implementation Plan §1.1 sets boundaries between protocol handling and access control: DownloadForge aims to accelerate user-authorized media transfers without bypassing access controls, solving CAPTCHAs, or violating service integrity boundaries.

Two specific site mechanisms require explicit architectural decisions:
1. **YouTube SABR (Streaming Adaptive Bitrate):** YouTube dynamically generates protobuf-wrapped streaming chunks tied to ephemeral playback sessions and po-tokens. Re-fetching chunks after a connection interruption requires either session reuse or re-initiating playback.
2. **Instagram Media Extraction:** Instagram renders media through dynamic React-Fiber DOM structures. Sniffing video and audio streams requires either reading the in-page Fiber node properties or intercepting network fetch/XHR responses for `.mp4` URLs.

## Architectural Options for User Decision

### Option A: Clean DOM & Network Interception Only
- Sniff direct video element `src` and network requests for `.mp4` / `.m4a` URLs emitted by the browser player.
- Do not inspect internal React Fiber state; do not forge or renew SABR playback tokens.
- **Pros:** Completely clean architectural boundary, zero risk of brittle site-internal reverse engineering.
- **Cons:** If YouTube SABR or Instagram isolates streams without exposing standard URLs, downloads cannot be initiated natively.

### Option B: Ephemeral User-Initiated Context Forwarding
- When the user explicitly clicks the DownloadForge floating grabber on an active video, the extension forwards the active media URL, current session cookies, and User-Agent headers directly to the Rust engine.
- Stored SABR sessions expire on engine restart (handled via `SESSION_EXPIRED` failure status requiring user refresh).
- **Pros:** Works seamlessly for user-initiated active downloads; respects user authorization.
- **Cons:** Download tasks cannot resume days later if the server invalidates ephemeral session URLs.

### Option C: External Helper Delegation
- Delegate complex signature extraction for protected sites to external tools (e.g. yt-dlp) while using DownloadForge for transfer acceleration.
- **Pros:** Keeps DownloadForge codebase focused entirely on core download engine performance.

## Decision
**Option B + Option C** (chosen by the user).

1. **User-initiated session forwarding (B).** Site media is downloaded only when the user clicks Download on media they are viewing. The extension forwards the media URL and the user's own request context (cookies, User-Agent, Referer) to the engine for that job.
2. **yt-dlp as an optional helper (C).** For sites whose media cannot be taken from what the player openly requests, DownloadForge may call a `yt-dlp` the user has installed (see ADR-0004). DownloadForge never bundles or downloads it silently.
3. **Instagram** media is taken from the player's network requests and `<video>` sources. The extension does **not** read React-Fiber internals.
4. **YouTube SABR** jobs keep working while the session is live. After a restart they recover as `SESSION_EXPIRED` (D4); the user re-opens the video to restart.

**Hard limits (from the original plan §1.1, unchanged by this decision):**
- no DRM circumvention;
- no forging, minting or renewing of tokens (including YouTube PO tokens);
- no CAPTCHA solving;
- no bypassing logins or paywalls.

## Consequences
- Cookies and other secrets are held in memory for the job only. They are never persisted, consistent with Phase 1 D2; the keyring (P7-5) is the only future exception.
- Site-specific code lives behind an adapter interface that falls back to generic sniffing (rule R3).
- A yt-dlp integration must treat yt-dlp output as untrusted input. It must also keep `public_only` SSRF checks on every URL it returns.
