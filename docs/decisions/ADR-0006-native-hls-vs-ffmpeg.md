# ADR 0006: Native HLS Chunk Fetching vs FFmpeg Muxing

## Status
Accepted

## Context
Streaming media often uses HTTP Live Streaming (HLS), consisting of master/media playlists (`.m3u8`) pointing to sequential transport stream segments (`.ts`). Downloading these streams can either be delegated entirely to an external tool like `ffmpeg -i <playlist.m3u8>` or handled natively within DownloadForge.

## Decision
1. **Parallel Segment Downloading**: DownloadForge's core Rust engine directly parses `.m3u8` playlists and downloads `.ts` chunks concurrently using its worker pool and dynamic rate limiter.
2. **Lossless Remuxing**: After all fragments are fetched to disk, DownloadForge invokes the system `/usr/bin/ffmpeg` executable with `-c copy` to remux the transport stream parts into a clean `.mp4` container.
3. If audio and video are delivered as separate adaptive streams, FFmpeg is similarly invoked to mux the two tracks losslessly into the final media file.

## Consequences
- **Maximum Throughput**: Downloading fragments natively leverages DownloadForge's multi-connection architecture, connection visualizer, and token bucket speed limiters.
- **Reliable Container Output**: Using FFmpeg `-c copy` guarantees standard container headers, keyframe indexing, and wide player compatibility without re-encoding CPU load.
