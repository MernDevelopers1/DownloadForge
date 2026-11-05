# ADR 0003: Site Adapters & Access-Control Boundary (YouTube SABR & Instagram)

## Status
**Pending user decision**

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

## Current State
**pending user decision**
