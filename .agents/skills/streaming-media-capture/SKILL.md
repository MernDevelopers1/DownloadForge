---
name: streaming-media-capture
description: Techniques for DOM media sniffing, floating video button injection, and YouTube SABR/HLS stream capture.
---

# Streaming Media Capture Skill

## 1. DOM Sniffing & Floating Button
- Inject a content script with `run_at: document_idle` to scan for HTML5 `<video>`, `<audio>`, and dynamically created media elements.
- When media playback or source loading is detected:
  - Query current video dimensions and bounding box.
  - Position an IDM-style floating panel button at the top-right corner of the video player.
  - Provide a dropdown menu listing available resolutions and qualities (1080p, 720p, 480p, Audio Only).

## 2. YouTube SABR (Server-Adaptive Bitrate) Capture
- YouTube delivers modern 1080p+ streams via GoogleVideo SABR protocol.
- Intercept the `videoplayback?sabr=1` stream request and the `playerResponse` format catalog.
- Normalize `videoItag` and `audioItag` pairings.
- Forward the authorized browser session parameters to the native host so the desktop engine can stream both tracks simultaneously.

## 3. HLS (HTTP Live Streaming) Capture
- Intercept Master Playlist (`.m3u8`) URLs via `webRequest`.
- Extract variant streams, bandwidths, and codecs.
- Pair separate `#EXT-X-MEDIA:TYPE=AUDIO` groups with video variants.

---

## Related documents
- Used in [Master Implementation Plan](../../../docs/planning/DownloadForge_Master_Implementation_Plan.md) phase(s): **6, 7**
- [Documentation Index](../../../docs/planning/INDEX.md) · [Gap Analysis Report](../../../docs/planning/DownloadForge_Gap_Analysis_Report.md) · [AGENTS.md](../../../AGENTS.md)
