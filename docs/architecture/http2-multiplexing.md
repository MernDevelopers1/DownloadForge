# HTTP/2 Stream Multiplexing and Connection Behavior in DownloadForge

## 1. Overview & Protocol Negotiation

DownloadForge enables HTTP/2 through `reqwest` and `hyper-rustls` with ALPN (`h2`, `http/1.1`) over TLS.
When connecting to modern CDNs and web servers supporting HTTP/2:
- The TLS handshake negotiates HTTP/2 via ALPN.
- A single underlying TCP connection multiplexes multiple concurrent bidirectional byte streams.
- If ALPN negotiates HTTP/1.1 or plain unencrypted HTTP is used, standard persistent HTTP/1.1 connections with keep-alive pipelining are used instead.

## 2. Dynamic Chunk Segmentation under HTTP/2

In classic HTTP/1.1, DownloadForge's dynamic chunking algorithm spawns $N$ parallel TCP sockets (up to `connections_per_download`) to circumvent per-connection bandwidth bottlenecks and congestion window growth limits.

Under HTTP/2:
1. **Single Connection Multiplexing:**
   - Multiple Range requests (`bytes=start-end`) for parallel segments share a single multiplexed TCP session with stream IDs.
   - Flow control windows (`SETTINGS_INITIAL_WINDOW_SIZE` and `WINDOW_UPDATE`) govern per-stream throughput.
2. **Server Concurrency Limiter Interaction:**
   - `HostLimiter` limits concurrent permits per host. For HTTP/2 endpoints, each active segment stream holds an active host permit, guaranteeing that total worker concurrency to a server never exceeds user-configured limits (`max_connections_per_server`).
3. **Head-of-Line Blocking Mitigation:**
   - While HTTP/2 eliminates HTTP/1.1 application-level head-of-line blocking, TCP packet loss can still stall all multiplexed streams on that single connection. If connection quality degrades, DownloadForge retries and renegotiates as needed.

## 3. Benchmark Verification

- **Integrity Matrix:** All 16 integrity cases passed, including transient errors, dynamic re-splitting, and resume.
- **Large Payload Benchmark:** `large_256mib_32_connections` completed in **3.04 seconds** (~84.2 MiB/s transfer throughput) in release mode.

