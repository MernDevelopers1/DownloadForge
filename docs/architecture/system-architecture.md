# DownloadForge System Architecture

## 1. High-Level Architecture Overview

DownloadForge is a native, high-performance Internet Download Manager (IDM) replacement built with a modular Rust core engine (`crates/`) and a native C++/Qt desktop UI (`desktop/`). The architecture strictly enforces a clean separation of concerns: zero web technologies (no Electron, HTML, or webviews) are used in the desktop GUI, while all networking, dynamic range re-segmentation, atomic disk assembly, and crash recovery are managed by the Rust core.

```mermaid
graph TD
    subgraph Browser Context
        Ext[WebExtension MV3]
        Bridge[Native Messaging Host]
    end

    subgraph Native Desktop UI
        QtApp[Qt6 C++ Desktop App]
        Visualizer[Segment Visualizer]
    end

    subgraph Rust Core Engine
        FFI[download-ffi: C-ABI Interface]
        API[download-api: Models & Error Codes]
        Core[download-core: Dynamic Orchestrator]
        HTTP[download-http: Hyper / TLS / Range Engine]
        Files[download-files: Sparse I/O & Assembly]
        Storage[download-storage: SQLite WAL]
        SABR[download-sabr: Media Stream Engine]
    end

    Ext -->|4-byte LE stdio IPC| Bridge
    Bridge -->|Local IPC / FFI| FFI
    QtApp -->|libdownload_ffi.so| FFI
    FFI --> API
    FFI --> Core
    Core --> HTTP
    Core --> Files
    Core --> Storage
    Core --> SABR
```

---

## 2. Process Boundaries & Concurrency Model

DownloadForge operates across distinct execution environments:
1. **WebExtension Process**: Isolated browser sandbox (Chromium / Firefox MV3) sniffing media elements and intercepting network requests.
2. **Native Messaging Bridge**: A lightweight standalone binary communicating with the browser over standard I/O using 4-byte little-endian length prefixes.
3. **Desktop Process**: A native C++/Qt6 desktop process linking dynamically to `libdownload_ffi.so`.
4. **Tokio Multi-Threaded Runtime**: Spawned and managed internally by `download-ffi`. Workers execute asynchronously across CPU cores without blocking the UI main thread.

---

## 3. Core Engine Data Flow

1. **Job Ingestion & Probing**:
   - The engine receives a download request (`url`, headers, destination).
   - Probing determines HTTP/1.1 or HTTP/2 Range header support, `ETag`, `Last-Modified`, and total Content-Length.
2. **Dynamic Range Segmentation**:
   - `DynamicChunker` allocates initial segments based on connection limit settings (default 8, up to 32).
   - Segments are not statically partitioned upfront: fast workers dynamically re-split the largest unfinished byte ranges of slower workers in real-time.
3. **Concurrent Transfer & Throttling**:
   - Workers download claimed segments into pre-allocated sparse positional files (`.dfpart`).
   - Global and per-job token bucket limiters govern byte consumption.
4. **Assembly, Verification, and Atomic Rename**:
   - Once all segments reach `100%`, `finalize()` verifies byte boundaries.
   - For same-device targets, an atomic filesystem `rename()` finalizes the file.
   - For cross-device targets (`EXDEV`), data is staged to `<dest>.dfpart`, flushed via `sync_all()`, and atomically renamed into place.
5. **ACID Persistence & Crash Recovery**:
   - Download status and chunk progress are persisted into SQLite (`downloads.db`) with WAL mode enabled.
   - On ungraceful termination or crash, startup reconciliation reconstructs valid byte ranges from disk without data corruption.
