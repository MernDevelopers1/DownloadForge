# ADR 0004: yt-dlp as an Optional External Fallback Backend

## Status
Accepted

## Context
Video streaming platforms frequently change client-side signatures, obfuscate streaming URLs, and rotate codecs. While DownloadForge provides a high-throughput native multi-connection engine and HLS stream capture, maintaining custom reverse-engineered scrapers for hundreds of individual video platforms within the core Rust codebase would introduce substantial maintenance churn.

## Decision
1. DownloadForge implements native DOM sniffing, HTTP range acceleration, and HLS `.ts` assembly as its primary, zero-dependency engine.
2. DownloadForge optionally supports `yt-dlp` as an external resolution helper if present on the user's system (`PATH` or configurable setting).
3. When invoked, `yt-dlp` is used strictly in extraction mode (`--dump-single-json` / `-g`) to resolve final direct stream URLs and HTTP headers; all actual byte downloading and dynamic range chunking remain handled by DownloadForge's native engine.
4. If `yt-dlp` is not installed, DownloadForge operates normally without warning or degradation for standard direct downloads and browser-sniffed streams.

## Consequences
- **Decoupled Maintenance**: Site scraper updates can occur independently via `yt-dlp` package updates without requiring rebuilds of DownloadForge binaries.
- **Zero Heavy Dependencies**: DownloadForge core remains lightweight Rust without bundled Python or node runtimes.
- **Full Engine Acceleration**: The native dynamic chunker, visualizer, and SQLite storage manage all data transfers.
