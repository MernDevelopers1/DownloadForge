---
name: hls-ts-stream-assembly
description: Parsing HLS master/media playlists, downloading .ts fragments concurrently, and lossless MP4 container packaging.
---

# HLS TS Stream Assembly Skill

## Flow
1. Fetch and parse `.m3u8` master playlist.
2. Select highest resolution or user-specified stream bitrate.
3. If separate audio group is declared (`#EXT-X-MEDIA:TYPE=AUDIO`), resolve audio playlist as well.
4. Download media segments in parallel:
   - Cap maximum concurrent segment requests to 8-16.
   - Retry individual failed segments with exponential backoff (e.g. 250ms, 500ms, 1000ms).
5. Stitch sequential `.ts` segments into unified temporary tracks.
6. Mux audio and video tracks into final `.mp4` container using FFmpeg (`-c copy -movflags +faststart`).

---

## Related documents
- Used in [Master Implementation Plan](../../../docs/planning/DownloadForge_Master_Implementation_Plan.md) phase(s): **7**
- [Documentation Index](../../../docs/planning/INDEX.md) · [Gap Analysis Report](../../../docs/planning/DownloadForge_Gap_Analysis_Report.md) · [AGENTS.md](../../../AGENTS.md)
