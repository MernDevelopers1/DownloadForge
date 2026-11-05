# ADR 0005: Mobile (Android) Platform Scope

## Status
**pending user decision**

## Context
The project goals specify creating a native replacement for Internet Download Manager (IDM). The primary platform focus is Linux and Windows desktop environments using a C++/Qt6 user interface linking to the Rust core engine via `libdownload_ffi`.

There is a consideration whether an Android version (using JNI bindings to `crates/download-api` / `crates/download-core` and an Android native/Kotlin UI) should be maintained in active project scope.

## Options for User Decision

### Option A: Out of Scope (Desktop Only)
- Focus 100% of engineering bandwidth on Linux and Windows desktop parity with IDM (browser extensions, desktop toolbar, segment visualizer, queue scheduler, packaging `.deb` and NSIS `.exe`).
- Do not build Android JNI wrappers, Android scoped-storage adapters, or mobile UIs.
- **Pros:** Faster delivery of core IDM features; zero maintenance overhead for mobile OS lifecycle and app store policies.

### Option B: In Scope for Later Phases (Phase 5+)
- Keep crate boundaries mobile-ready (e.g. `crates/download-api` with serde data structures separated from C-FFI and OS desktop hooks).
- Plan Android JNI wrappers and background service support after desktop features and packaging are fully mature.
- **Pros:** Preserves future expansion to mobile platforms without refactoring the core engine.

## Current State
**pending user decision**
