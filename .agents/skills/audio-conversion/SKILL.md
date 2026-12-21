---
name: audio-conversion
description: Audio track extraction, re-sampling, and conversion to standard formats (MP3, M4A, FLAC) using FFmpeg.
---

# Audio Conversion Skill

## Fast Audio Extraction (No Re-encoding)
```bash
ffmpeg -nostdin -v error -y -i input.mp4 -vn -c:a copy output.m4a
```

## MP3 Conversion with LAME
```bash
ffmpeg -nostdin -v error -y -i input.mp4 -vn -c:a libmp3lame -q:a 2 output.mp3
```

## Error Handling
- Capture stderr to diagnose corrupted AAC bitstreams or missing codecs.
- Return structured error codes to engine state machine.

---

## Related documents
- Used in [Master Implementation Plan](../../../docs/planning/DownloadForge_Master_Implementation_Plan.md) phase(s): **7**
- [Documentation Index](../../../docs/planning/INDEX.md) · [Gap Analysis Report](../../../docs/planning/DownloadForge_Gap_Analysis_Report.md) · [AGENTS.md](../../../AGENTS.md)
