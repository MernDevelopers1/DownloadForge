# Component Boundaries & Responsibilities

DownloadForge enforces strict modular crate boundaries in Rust and isolated component responsibilities across the desktop UI and browser extension.

---

## 1. Rust Crate Boundaries

| Crate | Responsibilities | Disallowed Dependencies / Patterns |
|---|---|---|
| `download-api` | Pure data contracts, serialization models (`JobInfo`, `ProgressSnapshot`, `VisualizerSegment`), `API_VERSION`, and central `ErrorCode` catalogue. | Zero I/O, zero networking, zero tokio runtime dependencies. |
| `download-core` | Lifecycle coordinator, formal download state machine (`transition()`), dynamic range re-segmentation orchestrator (`DynamicChunker`), queue scheduler, and worker task management. | No direct C-FFI exports, no Qt or GUI concepts. |
| `download-http` | HTTP/1.1 and HTTP/2 range requests, TLS configuration, retry backoff calculation, header parsing, connection pooling. | No file writing or database storage logic. |
| `download-files` | Low-level disk I/O, sparse file pre-allocation, positional parallel writes, cross-device atomic rename fallback (`<dest>.dfpart` -> rename), checksum calculation. | No HTTP networking or business logic. |
| `download-storage` | SQLite persistence (`downloads.db`), connection pooling with WAL mode, parent/child job queries, crash recovery reconciliation. | No network calls. |
| `download-sabr` | Video stream capture, protobuf payload demuxing, adaptive video/audio chunk processing. | No desktop GUI dependencies. |
| `download-bridge` | Native messaging host binary parsing 4-byte LE framing from browser stdio, input sanitization, IPC delegation. | No direct UI rendering. |
| `download-ffi` | Stable C-ABI interface (`extern "C"`), managing the background Tokio runtime, converting internal events to C callbacks, ABI stability checks. | Must not panic across FFI boundaries; all errors return negative integer codes. |

---

## 2. Desktop Application Layer (`desktop/`)

- Built with **CMake + Native C++ / Qt6**.
- Strictly communicates with the Rust engine through the stable C-ABI header `include/downloadforge.h` linking to `libdownload_ffi.so`.
- **Zero Web Technologies**: No Electron, HTML, CSS, or Node.js.
- Implements:
  - Pixel-accurate IDM toolbar and categories sidebar.
  - Downloads table with sorting, search, and category filtering.
  - Multi-connection progress visualizer (`SegmentVisualizerWidget`) plotting real-time active connection streams.
  - System tray icon and native OS notifications.

---

## 3. WebExtension (`extension/`)

- Cross-browser Manifest V3 extension supporting Chrome, Brave, Edge, and Firefox.
- Injects non-intrusive floating video download buttons over HTML5 `<video>` elements.
- Intercepts media downloads and forwards target URL, Referer, User-Agent, and session cookies to the native messaging host.
