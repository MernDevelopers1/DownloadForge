# DownloadForge agent instructions

Open the directory containing this file and Cargo.toml as the repository root.
See the [new machine guide](docs/agent-setup.md) and [documentation index](docs/planning/INDEX.md).

## 1. Project boundaries

Keep product changes in this repository. A surrounding workspace may include
`Sample/` and `awesome-downloader-main/`. Both are read-only references and
neither is required to build or use these skills. Keep credentials, local settings,
customer data, generated graphs and private transcripts out of version control.
Never add Co-Authored-By lines or other agent attribution to commits or PR descriptions.

## 2. Project skills

All 33 skills apply by default. Check this roster on each task and read the linked
instructions for the areas involved. Start with Graphify for code navigation.
Apply architecture review, root-cause analysis, concurrency safety, performance
and clean code standards throughout.

### Reverse Engineering & Protocol Analysis
1. [reverse-engineer](.agents/skills/reverse-engineer/SKILL.md) — Binary analysis and protocol triage.
2. [protocol-analysis](.agents/skills/protocol-analysis/SKILL.md) — HTTP/1.1 & HTTP/2 range requests, validators, and retry logic.
3. [streaming-media-capture](.agents/skills/streaming-media-capture/SKILL.md) — DOM floating video button & YouTube SABR/HLS stream capture.
4. [state-machine-modeling](.agents/skills/state-machine-modeling/SKILL.md) — Download state transitions (`queued` -> `downloading` -> `complete`).

### High-Performance Core Engine (Rust)
5. [rust-core-engine](.agents/skills/rust-core-engine/SKILL.md) — Modular crate boundaries and coordinator pattern.
6. [async-concurrency-tokio](.agents/skills/async-concurrency-tokio/SKILL.md) — Worker pool concurrency, cancellation tokens, and shutdown.
7. [dynamic-chunk-segmentation](.agents/skills/dynamic-chunk-segmentation/SKILL.md) — Real-time range re-splitting (IDM core acceleration mechanism).
8. [token-bucket-rate-limiter](.agents/skills/token-bucket-rate-limiter/SKILL.md) — Precision bandwidth throttling in KB/s.
9. [safe-filesystem-io](.agents/skills/safe-filesystem-io/SKILL.md) — Sparse writes, collision prevention, and segment assembly.

### Browser Extension & Native Messaging
10. [webextension-manifest-v3](.agents/skills/webextension-manifest-v3/SKILL.md) — Manifest V3 cross-browser rules (Chrome vs Firefox).
11. [native-messaging-bridge](.agents/skills/native-messaging-bridge/SKILL.md) — Linux & Windows browser IPC over stdio with 4-byte LE prefix.
12. [dom-media-sniffing](.agents/skills/dom-media-sniffing/SKILL.md) — Injected video element detection and floating button placement.
13. [cookie-context-forwarding](.agents/skills/cookie-context-forwarding/SKILL.md) — Session cookie and authentication header handoff.

### Media Processing & Muxing Pipeline
14. [ffmpeg-pipeline](.agents/skills/ffmpeg-pipeline/SKILL.md) — Lossless track muxing via system `/usr/bin/ffmpeg`.
15. [hls-ts-stream-assembly](.agents/skills/hls-ts-stream-assembly/SKILL.md) — Parallel .ts chunk fetching and container muxing.
16. [audio-conversion](.agents/skills/audio-conversion/SKILL.md) — Audio extraction and MP3/M4A encoding.

### Desktop UI & Native Integration
17. [idm-ui-recreation](.agents/skills/idm-ui-recreation/SKILL.md) — Pixel-accurate IDM toolbar, category tree, and dialog styling.
18. [connection-segment-visualizer](.agents/skills/connection-segment-visualizer/SKILL.md) — Multi-connection graphical progress bars.
19. [desktop-system-integration](.agents/skills/desktop-system-integration/SKILL.md) — Linux XDG desktop entry, system tray, and notifications.
20. [queue-scheduler-automation](.agents/skills/queue-scheduler-automation/SKILL.md) — Named queues, schedules, and power actions.

### Persistence & Security
21. [sqlite-persistence](.agents/skills/sqlite-persistence/SKILL.md) — ACID download metadata storage & crash recovery.
22. [crash-recovery-verification](.agents/skills/crash-recovery-verification/SKILL.md) — Reconciling database records with on-disk partial files.
23. [security-hardening](.agents/skills/security-hardening/SKILL.md) — Path traversal, SSRF prevention, and input sanitization.

### Packaging & Distribution
24. [linux-packaging](.agents/skills/linux-packaging/SKILL.md) — Debian `.deb` packages and standalone AppImage bundles.
25. [windows-packaging](.agents/skills/windows-packaging/SKILL.md) — Windows NSIS `.exe` installers.
26. [automated-testing-qa](.agents/skills/automated-testing-qa/SKILL.md) — Mock range server tests and byte-level checksum verification.

### Proprietary Design & Custom Assets
27. [native-design-system](.agents/skills/native-design-system/SKILL.md) — In-house Cyber-Industrial UI asset creation, vector SVGs, and AI image generation without external website scraping.

### Senior Software Engineer & Developer Excellence (Active By Default)
28. [senior-software-architect](.agents/skills/senior-software-architect/SKILL.md) — Staff/Principal architectural decision-making, modular crate boundaries, clean C-ABI FFI design, and zero-compromise system integrity.
29. [code-review-excellence](.agents/skills/code-review-excellence/SKILL.md) — Staff code review, concurrency race condition analysis, memory safety audit, edge cases, error propagation, and benchmark verification.
30. [root-cause-debugging](.agents/skills/root-cause-debugging/SKILL.md) — Scientific debugging, heap/stack memory profiling, deterministic reproduction, log triangulation, strace/gdb inspection, zero-guesswork troubleshooting.
31. [performance-profiling](.agents/skills/performance-profiling/SKILL.md) — Low-latency systems optimization, zero-copy buffer handling, CPU cache efficiency, Tokio task contention reduction, and micro-benchmarking.
32. [clean-code-refactoring](.agents/skills/clean-code-refactoring/SKILL.md) — Senior refactoring patterns (Fowler), clean code, defensive programming, eliminating debt, idiomatic modern Rust (2021) & C++20 conventions.
33. [graphify](.agents/skills/graphify/SKILL.md) — Codebase knowledge graph, community detection, architecture mapping, and symbol relationship querying.

## 3. Engineering and verification

- Preserve dynamic range re-splitting, resume safety and byte-for-byte SHA-256 integrity.
  Check cancellation, concurrent writes and crash recovery when changing the engine.
- Keep paths, launchers and browser host manifests portable across Linux and Windows.
  Keep Android compatible with the shared Rust engine.
- Run `cargo test --workspace` and, from `extension/`, `node --test` before calling a
  milestone complete. Run the relevant platform tests too. Report failures,
  skipped checks and unavailable platforms. Keep secret values out of logs.

## 4. Architecture

- Rust and Tokio live in `crates/`. Keep HTTP, storage, files and coordination
  responsibilities separate. Follow the [component boundaries](docs/architecture/component-boundaries.md).
- Build the native desktop with Qt 6, C++ and CMake in `desktop/`. Use the
  [C ABI](docs/architecture/ffi-boundaries.md). No Electron, HTML, CSS or JS for desktop UI.
- Keep browser code in `extension/` and native messaging in the Rust bridge.
  Use Kotlin, Compose and UniFFI for `android/`. The website is a separate build.

## 5. Visual assets

Create original assets. Never scrape or copy external UI kits, logos or icons.
Use [design tokens](design/tokens.json) and follow [the graphics pipeline](GRAPHICS_PIPELINE.md)
for sequential generation and review of one asset at a time.

## 6. Graphify

Before searching code for architecture, symbols or relationships, use
`graphify query "your question"`, `graphify explain "Symbol"` or the local
`graphify-out/graph.json`. If the graph is missing, generate it with
`graphify update .`. Read source directly for anything the graph cannot resolve.
If the CLI is unavailable, report that limitation and use the source.
After code changes and before concluding a milestone, refresh with
`graphify update .` from this repository. Hooks are local to each clone.
