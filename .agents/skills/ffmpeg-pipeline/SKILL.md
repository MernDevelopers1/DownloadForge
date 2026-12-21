---
name: ffmpeg-pipeline
description: Best practices for invoking FFmpeg to mux separate video and audio streams, concatenate HLS chunks, and extract audio.
---

# FFmpeg Pipeline Skill

## Fast Lossless Track Muxing
When video and audio tracks are downloaded as separate streams (e.g. YouTube 1080p video + 128k AAC audio):
```bash
ffmpeg -nostdin -v error -y \
  -i video.mp4 -i audio.m4a \
  -map 0:v:0 -map 1:a:0 \
  -c copy \
  -movflags +faststart \
  output.mp4
```
- `-c copy`: Re-multiplexes streams without re-encoding, finishing a 1GB video in seconds.
- `-movflags +faststart`: Relocates the `moov` atom to the beginning of the MP4 file for instant seeking.

## Audio Extraction & Conversion
When user requests MP3 from a video stream:
```bash
ffmpeg -nostdin -v error -y \
  -i source.mp4 \
  -map 0:a:0 -vn \
  -c:a libmp3lame -q:a 2 \
  output.mp3
```
- `-vn`: Discards video track.
- `-q:a 2`: High-quality variable bitrate (VBR ~190 kbps).

## Binary Resolution on Linux
- Prefer system `/usr/bin/ffmpeg` before searching bundled paths.
- Always check exit code; parse `stderr` for meaningful error reporting.

---

## Related documents
- Used in [Master Implementation Plan](../../../docs/planning/DownloadForge_Master_Implementation_Plan.md) phase(s): **0-D6, 7**
- [Documentation Index](../../../docs/planning/INDEX.md) · [Gap Analysis Report](../../../docs/planning/DownloadForge_Gap_Analysis_Report.md) · [AGENTS.md](../../../AGENTS.md)
