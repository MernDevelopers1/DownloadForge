# C-ABI & FFI Boundaries

DownloadForge exposes a stable C-ABI library (`libdownload_ffi.so` on Linux, `download_ffi.dll` on Windows) defined by the canonical C header `include/downloadforge.h`.

---

## 1. Core Principles

1. **Panic Safety**:
   - Rust panics must **never** unwind across the C-ABI boundary (undefined behavior in C/C++).
   - All exported `extern "C"` functions wrap internal operations in `std::panic::catch_unwind`.
   - On panic, the FFI returns `DF_ERR_PANIC` (-1) or `DF_ERR_INVALID_ARG` (-2).

2. **Error Conventions**:
   - Success returns `DF_OK` (0) or a non-negative count/size.
   - Failures return negative error codes defined in `downloadforge.h` (e.g., `DF_ERR_STORAGE_FAIL` = -7).
   - Functions returning pointer handles return `NULL` on failure.

3. **Opaque Pointer Handles**:
   - Internal Rust objects (`EngineShared`, `DownloadEngine`, Tokio runtime) are held behind opaque pointers:
     ```c
     typedef struct df_engine df_engine_t;
     ```
   - Callers create the engine via `df_engine_create(...)` and must release it using `df_engine_destroy(df_engine_t* engine)`.

4. **Memory Ownership & Buffer Management**:
   - **Strings passed into Rust**: Null-terminated `const char*`. Rust borrows via `std::ffi::CStr` without taking ownership.
   - **Data returned to C**: Returned via caller-allocated buffers with explicit capacity parameters (e.g., `df_download_add(..., char* out_job_id, size_t out_job_id_size)`).
   - **Dynamic string arrays / structs**: If Rust allocates memory returned to C, a corresponding `df_free_*` function is provided.

5. **Callback Contracts**:
   - `df_progress_cb`: Called asynchronously by Tokio worker threads. Callers (such as Qt) must safely marshal updates to the UI main thread via signal/slot or thread-safe message queues.
   - `df_log_cb`: Thread-safe logging callback invoked on diagnostic events.

---

## 2. ABI Versioning

- `df_abi_version()` returns `DF_ABI_VERSION` (currently **5**: Phase 3 added speed limiter `df_set_global_speed_limit` / `df_set_job_speed_limit`, URL refresh `df_download_refresh_url`, settings, and checksums).
- Callers must verify `df_abi_version() == DF_ABI_VERSION` during startup before invoking any other functions.
- **Any** change to `downloadforge.h` bumps `DF_ABI_VERSION`: a new function, a new enum value, or a changed struct or signature (contract A5.4). New enum values do not change the layout, but a desktop built against the older header cannot interpret them. The desktop refuses to start on a version mismatch.
