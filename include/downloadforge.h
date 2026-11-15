/**
 * @file downloadforge.h
 * @brief Canonical C/C++ Interface Header for DownloadForge Native Engine
 *
 * Provides a stable C-ABI boundary connecting native desktop interfaces
 * (C++ / Qt / Win32 / GTK) to the high-performance Rust download engine.
 *
 * Threading contract (ABI version 2):
 * - No df_download_* call performs network I/O on the calling thread; they return immediately.
 *   The only blocking call is df_probe_url (never call it from a UI thread).
 * - The progress callback runs on an engine worker thread. Marshal to your UI thread
 *   (e.g. a queued Qt signal). Every pointer inside df_progress_data_t is valid only for the
 *   duration of the callback; copy what you need.
 * - Job lifecycle: add -> PROBING -> (QUEUED | ERROR) ; start -> DOWNLOADING ->
 *   (ASSEMBLING ->) COMPLETE | ERROR | PAUSED | CANCELLED. start may be called while PROBING.
 */

#ifndef DOWNLOADFORGE_H
#define DOWNLOADFORGE_H

#include <stdint.h>
#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Dynamic library export/import macros */
#if defined(_WIN32) || defined(__CYGWIN__)
  #if defined(DOWNLOADFORGE_EXPORTS)
    #define DF_API __declspec(dllexport)
  #else
    #define DF_API __declspec(dllimport)
  #endif
#else
  #if defined(__GNUC__) && __GNUC__ >= 4
    #define DF_API __attribute__((visibility("default")))
  #else
    #define DF_API
  #endif
#endif

/* --- Status & Error Codes --- */
#define DF_OK                  0
#define DF_ERR_NULL_PTR       -1
#define DF_ERR_INVALID_UTF8   -2
#define DF_ERR_ENGINE         -3
#define DF_ERR_NOT_FOUND      -4
#define DF_ERR_PANIC          -5
#define DF_ERR_ALREADY_RUNNING -6  /**< df_download_start on a job that is already downloading */

/**
 * Version of this C contract; compare with df_abi_version() at startup.
 * v13 (Phase 12F): playlist batch downloads and flat playlist extraction (df_download_add_playlist_batch, df_playlist_resolve).
 */
#define DF_ABI_VERSION         13

/* --- Download Job State Codes --- */
typedef enum df_download_status {
    DF_STATUS_QUEUED       = 0,
    DF_STATUS_PROBING      = 1,
    DF_STATUS_DOWNLOADING  = 2,
    DF_STATUS_PAUSED       = 3,
    DF_STATUS_ASSEMBLING   = 4,
    DF_STATUS_COMPLETE     = 5,
    DF_STATUS_ERROR        = 6,
    DF_STATUS_CANCELLED    = 7,
    DF_STATUS_RETRY_WAIT   = 8,
    DF_STATUS_VERIFYING    = 9,
    DF_STATUS_CREATED      = 10,
    DF_STATUS_REMOVED      = 11
} df_download_status_t;

/* --- Download Job Info Snapshot --- */
typedef struct df_job_info {
    const char* id;
    const char* url;
    const char* filename;
    const char* directory;
    const char* final_path;
    uint64_t total_bytes;
    uint64_t downloaded_bytes;
    int32_t status;
    const char* error_code;
    const char* error_message;
    const char* category;
} df_job_info_t;

/* --- Opaque Engine Handle --- */
typedef void* df_engine_handle_t;

/* --- Segment Visualization Data --- */
typedef struct df_segment_info {
    uint32_t index;       /**< 0-based index of the segment */
    uint64_t start;       /**< Absolute starting byte offset (inclusive) */
    uint64_t end;         /**< Absolute ending byte offset (inclusive) */
    uint64_t downloaded;  /**< Number of bytes downloaded in this chunk */
    int32_t done;         /**< 1 if finished, 0 if still downloading */
} df_segment_info_t;

/* --- Live Progress Event Data --- */
typedef struct df_progress_data {
    const char* job_id;                 /**< UUID of the download job */
    uint64_t total_bytes;               /**< Total file size in bytes (0 if unknown) */
    uint64_t downloaded_bytes;          /**< Total bytes downloaded across all segments */
    uint64_t speed_bytes_per_sec;       /**< Current transfer rate in bytes per second */
    double percent;                     /**< Download completion percentage (0.0 - 100.0) */
    int32_t status;                     /**< df_download_status_t code */
    uint32_t active_connections;        /**< Number of active parallel TCP connections */
    uint32_t segment_count;             /**< Number of segment items in the segments array */
    const df_segment_info_t* segments;  /**< Real-time segment visualizer data (NULL if segment_count is 0) */
    const char* error_code;             /**< Stable code when status is ERROR (e.g. "HTTP_404", "NET_TIMEOUT",
                                             "INTEGRITY", "IO_DISK_FULL"); NULL otherwise */
    const char* error_message;          /**< Human-readable error description when status is ERROR; NULL otherwise */
    const char* filename;               /**< ABI v6: the engine's current name for the file (resolved from
                                             Content-Disposition, URL or MIME type when the job was added
                                             without one); NULL when the event carries no name */
    const char* final_path;             /**< ABI v6: absolute path of the finished file (after the file-exists
                                             policy); set only when status is COMPLETE, NULL otherwise */
} df_progress_data_t;

/**
 * @brief Progress callback invoked when download progress or segment state changes.
 * @param data Real-time progress and per-connection segment information.
 * @param user_data User-supplied context pointer passed to df_set_progress_callback.
 */
typedef void (*df_progress_callback_t)(const df_progress_data_t* data, void* user_data);

/* --- Remote URL Probe Data --- */
typedef struct df_probe_result {
    int32_t success;             /**< 1 if probe succeeded, 0 on network/HTTP error */
    uint64_t total_bytes;        /**< Content-Length in bytes (0 if unspecified) */
    int32_t ranges_supported;    /**< 1 if server supports HTTP 206 Range requests */
    char* validator;             /**< ETag or Last-Modified validator string (free with df_probe_result_free) */
    char* error_message;         /**< Error description if probe failed (free with df_probe_result_free) */
} df_probe_result_t;

/* --- Core API Functions --- */

/**
 * @brief Returns the DownloadForge core library version string.
 */
DF_API const char* df_version(void);

/**
 * @brief Returns the C-ABI contract version implemented by the loaded library (DF_ABI_VERSION).
 */
DF_API uint32_t df_abi_version(void);

/**
 * @brief Frees a string previously allocated by DownloadForge FFI.
 */
DF_API void df_string_free(char* s);

/**
 * @brief Initializes a new DownloadForge engine instance and background async runtime.
 * @param parts_dir Directory path used for storing active chunk .part files.
 * @return An opaque engine handle pointer, or NULL on initialization error.
 */
DF_API df_engine_handle_t df_engine_create(const char* parts_dir);

/**
 * @brief Destroys an engine instance, terminates worker pools, and releases all resources.
 * @param handle Opaque handle returned by df_engine_create.
 */
DF_API void df_engine_destroy(df_engine_handle_t handle);

/**
 * @brief Checks if the engine encountered a persistent storage / database initialization failure.
 * @param handle Engine handle.
 * @param out_buf Buffer to receive the error message string (NUL-terminated).
 * @param out_size Size of out_buf in bytes.
 * @return 1 if a storage failure is present, 0 if healthy, or a negative error code.
 */
DF_API int32_t df_engine_storage_error(
    df_engine_handle_t handle,
    char* out_buf,
    uint32_t out_size
);

/**
 * Resolves a standardized error code string (e.g. "SESSION_EXPIRED", "DATABASE", "NOT_FOUND")
 * to its human-readable catalogue message from download-api.
 *
 * @param error_code NUL-terminated error code string.
 * @return Static pointer to NUL-terminated message, or NULL if unknown.
 */
DF_API const char* df_error_catalog_message(const char* error_code);

/**
 * @brief Registers a global callback for download progress and segment visualizer updates.
 * @param handle Engine handle.
 * @param callback Function pointer to receive progress events.
 * @param user_data Custom pointer forwarded to the callback.
 * @return DF_OK on success.
 */
DF_API int32_t df_set_progress_callback(
    df_engine_handle_t handle,
    df_progress_callback_t callback,
    void* user_data
);

/**
 * @brief Probes a remote URL for Range support, Content-Length, and validators.
 * @warning BLOCKING: performs network I/O on the calling thread. Never call from a UI thread.
 * @param handle Engine handle.
 * @param url Remote target URL to probe.
 * @param out_result Output struct populated with probe findings. Must be freed with df_probe_result_free.
 * @return DF_OK on success.
 */
DF_API int32_t df_probe_url(
    df_engine_handle_t handle,
    const char* url,
    df_probe_result_t* out_result
);

/**
 * @brief Frees allocated strings within a df_probe_result_t.
 */
DF_API void df_probe_result_free(df_probe_result_t* result);

/**
 * @brief Adds a new download job. Returns immediately; the URL is probed in the background and
 *        the job reports PROBING, then QUEUED (ready) or ERROR (with error_code).
 * @param handle Engine handle.
 * @param url HTTP/HTTPS download URL.
 * @param filename Target filename (or NULL to auto-detect from server headers/URL).
 * @param destination_dir Destination directory on disk.
 * @param connections Number of parallel connections (1 - 32, typically 8).
 * @param out_job_id Buffer to receive the generated UUID job identifier.
 * @param out_job_id_size Size of out_job_id buffer in bytes (at least 37 bytes).
 * @return DF_OK on success.
 */
DF_API int32_t df_download_add(
    df_engine_handle_t handle,
    const char* url,
    const char* filename,
    const char* destination_dir,
    uint32_t connections,
    char* out_job_id,
    uint32_t out_job_id_size
);

/**
 * @brief Adds a new download job to the engine queue with custom HTTP request headers (JSON).
 * @param headers_json JSON string of key-value headers (e.g. "{\"Referer\":\"...\",\"Cookie\":\"...\"}"), or NULL.
 *        A non-NULL value marks the job as browser-originated: destinations on loopback, private
 *        or link-local networks are refused (error_code "POLICY_BLOCKED"), including via redirects.
 *        Pass "{}" for browser downloads without headers. NULL = manual add (LAN allowed).
 * @return DF_OK on success.
 */
DF_API int32_t df_download_add_with_headers(
    df_engine_handle_t handle,
    const char* url,
    const char* filename,
    const char* destination_dir,
    uint32_t connections,
    const char* headers_json,
    char* out_job_id,
    uint32_t out_job_id_size
);

/**
 * @brief Adds an adaptive video + separate audio stream download job.
 * Downloads both streams concurrently and losslessly muxes them on completion.
 * @return DF_OK on success.
 */
DF_API int32_t df_download_add_adaptive(
    df_engine_handle_t handle,
    const char* video_url,
    const char* audio_url,
    const char* filename,
    const char* destination_dir,
    uint32_t connections,
    char* out_job_id,
    uint32_t out_job_id_size
);

/**
 * @brief Adds an adaptive video + separate audio stream download job with custom HTTP headers.
 * @return DF_OK on success.
 */
DF_API int32_t df_download_add_adaptive_with_headers(
    df_engine_handle_t handle,
    const char* video_url,
    const char* audio_url,
    const char* filename,
    const char* destination_dir,
    uint32_t connections,
    const char* headers_json,
    char* out_job_id,
    uint32_t out_job_id_size
);

/**
 * @brief Adds a native HLS stream download job to the engine queue.
 * Fetches master and media playlists, downloads segments in parallel, handles AES-128
 * decryption, per-segment resume, and container remuxing.
 * @param handle Engine handle.
 * @param playlist_url URL of the master or media .m3u8 playlist.
 * @param filename Target filename (or NULL to auto-detect/infer .mp4).
 * @param destination_dir Destination directory on disk.
 * @param connections Number of concurrent segment download connections (1 - 16).
 * @param headers_json JSON string of custom HTTP headers, or NULL.
 * @param out_job_id Buffer to receive the generated UUID job identifier.
 * @param out_job_id_size Size of out_job_id buffer in bytes (at least 37 bytes).
 * @return DF_OK on success.
 */
DF_API int32_t df_download_add_hls(
    df_engine_handle_t handle,
    const char* playlist_url,
    const char* filename,
    const char* destination_dir,
    uint32_t connections,
    const char* headers_json,
    char* out_job_id,
    uint32_t out_job_id_size
);

/**
 * @brief Adds a native MPEG-DASH stream download job to the engine queue.
 * Parses MPD manifest, downloads video and audio tracks in parallel, and muxes them via FFmpeg.
 * @param handle Engine handle.
 * @param mpd_url URL of the .mpd manifest.
 * @param filename Target filename (or NULL to auto-detect/infer .mp4).
 * @param destination_dir Destination directory on disk.
 * @param connections Number of concurrent segment download connections (1 - 16).
 * @param headers_json JSON string of custom HTTP headers, or NULL.
 * @param out_job_id Buffer to receive the generated UUID job identifier.
 * @param out_job_id_size Size of out_job_id buffer in bytes (at least 37 bytes).
 * @return DF_OK on success.
 */
DF_API int32_t df_download_add_dash(
    df_engine_handle_t handle,
    const char* mpd_url,
    const char* filename,
    const char* destination_dir,
    uint32_t connections,
    const char* headers_json,
    char* out_job_id,
    uint32_t out_job_id_size
);

/**
 * @brief Adds a native MPEG-DASH stream download job with an inline MPD manifest string.
 * Stores the manifest XML text in the engine's parts directory so the job survives restarts.
 * @param handle Engine handle.
 * @param manifest_xml Raw MPD XML manifest text.
 * @param base_url Base URL used to resolve relative segment URLs in the manifest.
 * @param filename Target filename (or NULL to auto-detect/infer .mp4).
 * @param destination_dir Destination directory on disk.
 * @param connections Number of concurrent segment download connections (1 - 16).
 * @param headers_json JSON string of custom HTTP headers, or NULL.
 * @param out_job_id Buffer to receive the generated UUID job identifier.
 * @param out_job_id_size Size of out_job_id buffer in bytes (at least 37 bytes).
 * @return DF_OK on success.
 */
DF_API int32_t df_download_add_dash_manifest(
    df_engine_handle_t handle,
    const char* manifest_xml,
    const char* base_url,
    const char* filename,
    const char* destination_dir,
    uint32_t connections,
    const char* headers_json,
    char* out_job_id,
    uint32_t out_job_id_size
);

/**
 * @brief Adds a native YouTube SABR streaming download job to the engine queue.
 * Decodes the Protobuf binary streaming session and fetches UMP media chunks natively in Rust.
 * @param handle Engine handle.
 * @param sabr_json JSON string containing the SABR session object (videoId, serverAbrStreamingUrl, ustreamerConfig, etc.).
 * @param filename Target filename (or NULL to auto-detect).
 * @param destination_dir Destination directory on disk.
 * @param headers_json JSON string of custom HTTP headers (Cookie, Referer, User-Agent), or NULL.
 * @param out_job_id Buffer to receive the generated UUID job identifier.
 * @param out_job_id_size Size of out_job_id buffer in bytes (at least 37 bytes).
 * @return DF_OK on success.
 */
DF_API int32_t df_download_add_sabr(
    df_engine_handle_t handle,
    const char* sabr_json,
    const char* filename,
    const char* destination_dir,
    const char* headers_json,
    char* out_job_id,
    uint32_t out_job_id_size
);

/**
 * @brief Starts or resumes a download job asynchronously.
 *        If the job is still PROBING it starts when the probe completes; if its last probe failed
 *        it is probed again; if it is still winding down after pause/stop it restarts afterwards.
 * @param handle Engine handle.
 * @param job_id UUID of the job to start.
 * @return DF_OK, DF_ERR_ALREADY_RUNNING if it is downloading, or DF_ERR_NOT_FOUND.
 */
DF_API int32_t df_download_start(df_engine_handle_t handle, const char* job_id);

/**
 * @brief Pauses an active download job.
 * @param handle Engine handle.
 * @param job_id UUID of the job to pause.
 * @return DF_OK on success, or DF_ERR_NOT_FOUND if job is not active.
 */
DF_API int32_t df_download_pause(df_engine_handle_t handle, const char* job_id);

/**
 * @brief Stops an active download job.
 * @param handle Engine handle.
 * @param job_id UUID of the job to stop.
 * @return DF_OK on success, or DF_ERR_NOT_FOUND if job is not active.
 */
DF_API int32_t df_download_stop(df_engine_handle_t handle, const char* job_id);

/**
 * @brief Stops every running or pending job (each reports CANCELLED).
 * @return Number of jobs signalled, or a negative error code.
 */
DF_API int32_t df_download_stop_all(df_engine_handle_t handle);

/**
 * @brief Removes a job: stops it if running, forgets it and deletes its partial (.part) data.
 *        Completed output files are never deleted by this call.
 * @return DF_OK on success, or DF_ERR_NOT_FOUND.
 */
DF_API int32_t df_download_remove(df_engine_handle_t handle, const char* job_id);

/**
 * @brief Returns an array of snapshots for all downloads (both active and persisted).
 * @param handle Engine handle.
 * @param out_list Output pointer to receive the allocated array of df_job_info_t. Free with df_download_list_free.
 * @param out_count Output pointer to receive the number of items in out_list.
 * @return DF_OK on success.
 */
DF_API int32_t df_download_list(
    df_engine_handle_t handle,
    df_job_info_t** out_list,
    uint32_t* out_count
);

/**
 * @brief Frees a download list allocated by df_download_list.
 * @param list Pointer to array of df_job_info_t.
 * @param count Number of items in list.
 */
DF_API void df_download_list_free(df_job_info_t* list, uint32_t count);

/**
 * @brief Updates the category of a download job in database storage.
 * @param handle Engine handle.
 * @param job_id Job UUID.
 * @param category Category name (e.g. "Compressed", "Video", "Documents").
 * @return DF_OK on success.
 */
DF_API int32_t df_download_set_category(
    df_engine_handle_t handle,
    const char* job_id,
    const char* category
);

/* --- Speed Limiter API --- */

/**
 * @brief Sets the global download speed limit across all active downloads in KB/s.
 * Pass 0 for unlimited speed.
 * @param handle Engine handle.
 * @param kbps Rate limit in kilobytes per second (0 = unlimited).
 * @return DF_OK on success.
 */
DF_API int32_t df_set_global_speed_limit(df_engine_handle_t handle, uint64_t kbps);

/**
 * @brief Sets the speed limit for a specific download job in KB/s.
 * Pass 0 for unlimited speed.
 * @param handle Engine handle.
 * @param job_id UUID of the download job.
 * A limit set before the job starts (even while it is still probing) is applied when it runs.
 * Held in memory only until Phase 5 persists it.
 * @param kbps Rate limit in kilobytes per second (0 = unlimited).
 * @return DF_OK on success, or DF_ERR_NOT_FOUND if the job does not exist.
 */
DF_API int32_t df_set_job_speed_limit(df_engine_handle_t handle, const char* job_id, uint64_t kbps);

/**
 * @brief Overrides the file-exists policy for one job (ABI v6). Used when the user already
 * answered the "ask" prompt before the download started: "overwrite" or "rename" then wins over
 * the downloads.duplicate_policy setting. An empty string removes the override. In memory only.
 * @param policy "rename", "overwrite", "ask" or "".
 * @return DF_OK; DF_ERR_NOT_FOUND for an unknown job; DF_ERR_ENGINE for an unknown policy.
 */
DF_API int32_t df_download_set_file_exists_policy(df_engine_handle_t handle, const char* job_id, const char* policy);

/**
 * @brief Retrieves the speed limit for a job in KB/s (0 = unlimited).
 * @return DF_OK on success, DF_ERR_NOT_FOUND if unknown job.
 */
DF_API int32_t df_download_get_speed_limit(df_engine_handle_t handle, const char* job_id, uint64_t* out_kbps);

/**
 * @brief Retrieves the file-exists policy for a job ("rename", "overwrite", "ask", or "" if none).
 * @return DF_OK on success, DF_ERR_NOT_FOUND if unknown job.
 */
DF_API int32_t df_download_get_file_exists_policy(df_engine_handle_t handle, const char* job_id, char* out_buf, uint32_t out_size);

/**
 * @brief Retrieves the queue name assigned to a job (or "" if not in a queue).
 * @return DF_OK on success, DF_ERR_NOT_FOUND if unknown job.
 */
DF_API int32_t df_download_get_queue_name(df_engine_handle_t handle, const char* job_id, char* out_buf, uint32_t out_size);

/**
 * @brief Adds a fresh copy of an existing plain job (ABI v6): same URL, folder, requested name,
 * connections and request context, including the browser-origin restriction to public
 * destinations. The new job is probed in the background; call df_download_start to run it.
 * The original job is left untouched.
 * @return DF_OK and the new id in out_job_id; DF_ERR_NOT_FOUND; DF_ERR_ENGINE for an
 *         adaptive or SABR job.
 */
DF_API int32_t df_download_redownload(df_engine_handle_t handle, const char* job_id,
                                      char* out_job_id, uint32_t out_job_id_size);

/* --- Download URL Refresh API --- */

/**
 * @brief Gives an idle plain download a new address (e.g. after its link expired) and keeps the
 * bytes already downloaded. The new link is probed first: its size must be known and equal to
 * the job's, and its validator (ETag/Last-Modified) must match when both sides send one;
 * otherwise a DF_STATUS_ERROR event with code REFRESH_MISMATCH is emitted and nothing changes.
 * On success the job is DF_STATUS_QUEUED; call df_download_start to resume. A public_only
 * (browser) job stays public_only.
 * @param handle Engine handle.
 * @param job_id UUID of the job to refresh.
 * @param new_url New valid download address.
 * @param headers_json Optional JSON object of HTTP headers (or NULL).
 * @return DF_OK; DF_ERR_ALREADY_RUNNING while the job is transferring; DF_ERR_NOT_FOUND;
 *         DF_ERR_ENGINE on mismatch, probe failure, a finished job, or an adaptive/SABR job.
 */
DF_API int32_t df_download_refresh_url(
    df_engine_handle_t handle,
    const char* job_id,
    const char* new_url,
    const char* headers_json
);

/**
 * @brief Refreshes the streaming links for an adaptive video+audio job while preserving downloaded bytes.
 * @param handle Engine handle.
 * @param job_id UUID of the adaptive job to refresh.
 * @param new_video_url New video stream URL.
 * @param new_audio_url New audio stream URL.
 * @param headers_json Optional JSON headers or NULL.
 * @return DF_OK, DF_ERR_ALREADY_RUNNING, DF_ERR_NOT_FOUND, or DF_ERR_ENGINE.
 */
DF_API int32_t df_download_refresh_adaptive(
    df_engine_handle_t handle,
    const char* job_id,
    const char* new_video_url,
    const char* new_audio_url,
    const char* headers_json
);

/**
 * @brief Refreshes an expired or failed YouTube SABR streaming download job with a fresh session JSON.
 * Replaces the SABR session configuration and resumes the download preserving existing partial progress.
 * @param handle Engine handle.
 * @param job_id UUID of the SABR job to refresh.
 * @param sabr_json Fresh SABR session JSON from the browser.
 * @param headers_json Optional JSON headers (Cookie, Referer, User-Agent) or NULL.
 * @return DF_OK, DF_ERR_ALREADY_RUNNING, DF_ERR_NOT_FOUND, or DF_ERR_ENGINE.
 */
DF_API int32_t df_download_refresh_sabr(
    df_engine_handle_t handle,
    const char* job_id,
    const char* sabr_json,
    const char* headers_json
);

/* --- Settings Service API --- */

/**
 * @brief Callback invoked when a setting value is changed.
 * @param key The canonical setting key (aliases are reported under their canonical key).
 * @param value The new value as stored (normalised, e.g. "true"/"false", "rename").
 * @param user_data User-supplied context pointer.
 */
typedef void (*df_settings_change_callback_t)(const char* key, const char* value, void* user_data);

/**
 * @brief Registers a callback to be notified of setting changes.
 */
DF_API void df_settings_set_change_callback(
    df_engine_handle_t handle,
    df_settings_change_callback_t callback,
    void* user_data
);

/**
 * @brief Retrieves a setting value from SQLite storage by key, or its default when unset.
 * @param handle Engine handle.
 * @param key Canonical setting key (e.g. "connection.global_speed_limit_kbps") or an alias.
 * @param out_buf Buffer to receive the value string (NUL-terminated).
 * @param out_size Size of out_buf in bytes.
 * @return DF_OK on success, DF_ERR_NOT_FOUND if the key does not exist, or a negative error code.
 */
DF_API int32_t df_setting_get(
    df_engine_handle_t handle,
    const char* key,
    char* out_buf,
    uint32_t out_size
);

/**
 * @brief Validates, stores and applies a setting, then notifies the change callback.
 * Values are type-checked (integers in range, "true"/"false", "rename"/"overwrite"/"ask").
 * Engine settings (speed limit, connections per server, file-exists policy, post-download
 * actions) apply immediately and are also re-applied when the engine is created.
 * @param handle Engine handle.
 * @param key Canonical setting key or an alias; stored under the canonical key.
 * @param value Setting value string.
 * @return DF_OK; DF_ERR_NOT_FOUND for an unknown key; DF_ERR_ENGINE for an invalid value.
 */
DF_API int32_t df_setting_set(
    df_engine_handle_t handle,
    const char* key,
    const char* value
);

/* --- Checksum Verification API --- */

/**
 * @brief Sets the expected cryptographic checksum for a download job.
 * Supported algorithms: "sha256", "sha1", "md5", "crc32".
 * Verified during the final pass in Verifying state; mismatches report CHECKSUM_MISMATCH.
 * @param handle Engine handle.
 * @param job_id Job UUID.
 * @param algorithm Algorithm name ("sha256", "sha1", "md5", "crc32").
 * @param expected_hex Expected hash string in hex format.
 * @return DF_OK on success, or an error code.
 */
DF_API int32_t df_download_set_expected_checksum(
    df_engine_handle_t handle,
    const char* job_id,
    const char* algorithm,
    const char* expected_hex
);

/* --- Queue Scheduler API --- */

/**
 * @brief Power actions executable on queue completion.
 */
typedef enum df_power_action {
    DF_POWER_NONE      = 0,
    DF_POWER_SHUTDOWN  = 1,
    DF_POWER_SLEEP     = 2,
    DF_POWER_EXIT_APP  = 3,
    DF_POWER_HIBERNATE = 4,
    DF_POWER_EXIT      = 3
} df_power_action_t;

typedef enum df_schedule_type {
    DF_SCHEDULE_MANUAL = 0,
    DF_SCHEDULE_ONCE   = 1,
    DF_SCHEDULE_DAILY  = 2,
    DF_SCHEDULE_WEEKLY = 3
} df_schedule_type_t;

/** "Not set" for start/stop times (0 is midnight). Start: UINT64_MAX; stop: UINT32_MAX. */
#define DF_TIME_NONE   UINT64_MAX
#define DF_TIME_NONE32 UINT32_MAX

/**
 * @brief Queue snapshot information. Times are LOCAL wall-clock seconds after midnight
 * (0..86399), or a local epoch second for DF_SCHEDULE_ONCE; DF_TIME_NONE / DF_TIME_NONE32 when
 * unset. The local offset comes from df_scheduler_set_utc_offset.
 */
typedef struct df_queue_info {
    char* name;
    int32_t schedule_type;
    uint64_t start_time_secs;
    uint32_t stop_time_secs;
    uint32_t days_mask;
    uint32_t max_simultaneous;
    uint32_t retry_count;
    int32_t power_action;
    int32_t is_running;
    uint32_t queued_count;
    uint32_t active_count;
    uint32_t completed_count;
} df_queue_info_t;

typedef void (*df_queue_finished_callback_t)(
    const char* queue_name,
    int32_t power_action,
    void* user_data
);

/**
 * @brief Registers a callback invoked once each time a running queue drains (all its jobs
 * finished or failed for good). power_action is the queue's configured action, possibly
 * DF_POWER_NONE. Called on an engine thread; the desktop runs any action after a countdown.
 */
DF_API int32_t df_set_queue_finished_callback(
    df_engine_handle_t handle,
    df_queue_finished_callback_t cb,
    void* user_data
);

/**
 * @brief Creates or updates a named queue with a concurrency limit.
 */
DF_API int32_t df_queue_create(
    df_engine_handle_t handle,
    const char* name,
    uint32_t max_simultaneous
);

/**
 * @brief Moves a download job into a named queue (it leaves any other queue). A finished job is
 * listed as completed (a synchronization queue checks those) and is never downloaded again by
 * the queue; a running job keeps running and counts against the new queue.
 * @return DF_OK; DF_ERR_NOT_FOUND for an unknown queue or job.
 */
DF_API int32_t df_queue_add_job(
    df_engine_handle_t handle,
    const char* queue_name,
    const char* job_id
);

/**
 * @brief Removes a download job from a queue.
 */
DF_API int32_t df_queue_remove_job(
    df_engine_handle_t handle,
    const char* queue_name,
    const char* job_id
);

/**
 * @brief Reorders a pending download job within a queue.
 */
DF_API int32_t df_queue_reorder_job(
    df_engine_handle_t handle,
    const char* queue_name,
    const char* job_id,
    uint32_t new_position
);

/**
 * @brief Starts processing downloads in a named queue.
 */
DF_API int32_t df_queue_start(
    df_engine_handle_t handle,
    const char* queue_name
);

/**
 * @brief Stops a named queue: nothing new starts, and its running downloads are paused and wait
 * at the front of the queue. Inside a scheduled time window the window does not restart the
 * queue until the window has ended.
 */
DF_API int32_t df_queue_stop(
    df_engine_handle_t handle,
    const char* queue_name
);

/**
 * @brief Configures schedule triggers and post-completion power actions for a queue.
 */
DF_API int32_t df_queue_configure_schedule(
    df_engine_handle_t handle,
    const char* queue_name,
    uint64_t start_at_sec,
    uint64_t stop_at_sec,
    int32_t power_action
);

/**
 * @brief Configures full schedule parameters for a queue. Times are local (see df_queue_info_t);
 * pass DF_TIME_NONE / DF_TIME_NONE32 for "not set". Daily/weekly times must be below 86400.
 * days_mask: bit 0 = Sunday ... bit 6 = Saturday (weekly). A window that runs past midnight
 * belongs to the day it opens on.
 * @return DF_OK; DF_ERR_NOT_FOUND for an unknown queue; DF_ERR_ENGINE for an invalid time.
 */
DF_API int32_t df_queue_configure_full(
    df_engine_handle_t handle,
    const char* queue_name,
    int32_t schedule_type,
    uint64_t start_time_secs,
    uint32_t stop_time_secs,
    uint32_t days_mask,
    uint32_t max_simultaneous,
    uint32_t retry_count,
    int32_t power_action
);

/**
 * @brief Lists all queues and their configurations from the engine.
 */
DF_API int32_t df_queue_list(
    df_engine_handle_t handle,
    df_queue_info_t** out_queues,
    uint32_t* out_count
);

/**
 * @brief Frees memory allocated by df_queue_list.
 */
DF_API void df_queue_list_free(
    df_queue_info_t* queues,
    uint32_t count
);

/**
 * @brief Starts a background check of a synchronization queue's finished downloads and returns
 * immediately. Each file whose validator (ETag/Last-Modified) or size changed is downloaded again
 * over the same file; progress events report it. The engine also runs this check every
 * sync interval (300 s by default) on its own. Probes use the job's own request context, so a
 * browser job stays restricted to public destinations.
 * @return DF_OK; DF_ERR_NOT_FOUND for an unknown queue.
 */
DF_API int32_t df_queue_sync_check(
    df_engine_handle_t handle,
    const char* queue_name
);

/**
 * @brief Sets the local time zone's current offset from UTC in seconds (DST included), e.g.
 * +18000 for UTC+5. Schedules are local times; call at start-up and periodically.
 * @return DF_OK; DF_ERR_ENGINE outside -14 h .. +14 h.
 */
DF_API int32_t df_scheduler_set_utc_offset(df_engine_handle_t handle, int32_t offset_secs);

/**
 * @brief Executes a system power action now: Shutdown, Sleep or Hibernate (Linux: logind over
 * D-Bus; Windows: not supported until Phase 9). DF_POWER_EXIT_APP is handled by the app itself
 * and is a no-op here. Blocking; the desktop calls it after the cancellable countdown.
 * @return DF_OK; DF_ERR_ENGINE when the system refused or the action is not supported.
 */
DF_API int32_t df_power_execute(
    df_engine_handle_t handle,
    int32_t power_action
);

/**
 * @brief Sets whether power actions run in safe test mock mode.
 */
DF_API int32_t df_power_set_test_mode(
    df_engine_handle_t handle,
    int32_t enabled
);

/**
 * @brief Returns the last intercepted power action in test mode.
 */
DF_API int32_t df_power_get_last_test_action(
    df_engine_handle_t handle
);

/* --- Media Muxing & Extraction API --- */

/**
 * @brief Losslessly muxes separate video and audio streams using system FFmpeg.
 */
DF_API int32_t df_media_mux(
    const char* video_path,
    const char* audio_path,
    const char* output_path
);

/**
 * @brief Extracts audio track from video and encodes to high-quality MP3.
 */
DF_API int32_t df_media_extract_audio(
    const char* input_path,
    const char* output_path
);

/* --- Site Manager (Credential & Site Settings Vault) API --- */

/**
 * @brief Site login credential entry representation.
 */
typedef struct df_site_credential {
    char* pattern;               /**< Hostname or wildcard pattern (e.g. "rapidgator.net", "*.corp.local") */
    char* username;              /**< Account login username */
    char* password;              /**< Account login password */
    char* custom_headers_json;   /**< Optional custom Cookie/User-Agent JSON string */
    int allow_unencrypted_http;  /**< 1 to permit Basic authentication over unencrypted HTTP */
} df_site_credential_t;

/**
 * @brief Asynchronous completion callback for general operations.
 * @param user_data Caller context pointer.
 * @param rc Return code (DF_OK on success, or negative error code).
 */
typedef void (*df_async_op_callback_t)(void* user_data, int32_t rc);

/**
 * @brief Asynchronous completion callback for credential lookup.
 * @param user_data Caller context pointer.
 * @param rc Return code (DF_OK on success, DF_ERR_NOT_FOUND, or negative error code).
 * @param cred Credential struct (valid only during the callback invocation; copy if needed).
 */
typedef void (*df_site_credential_get_callback_t)(
    void* user_data,
    int32_t rc,
    const df_site_credential_t* cred
);

/**
 * @brief Saves or updates a site login credential (synchronous).
 * @param handle Engine handle.
 * @param pattern Domain or wildcard pattern.
 * @param username Account username.
 * @param password Account password.
 * @param custom_headers_json Optional custom headers JSON or NULL.
 * @param allow_unencrypted_http 1 to permit Basic auth over plain HTTP, 0 otherwise.
 * @return DF_OK on success.
 */
DF_API int32_t df_site_credential_save(
    df_engine_handle_t handle,
    const char* pattern,
    const char* username,
    const char* password,
    const char* custom_headers_json,
    int allow_unencrypted_http
);

/**
 * @brief Saves or updates a site login credential asynchronously without blocking the UI thread.
 */
DF_API int32_t df_site_credential_save_async(
    df_engine_handle_t handle,
    const char* pattern,
    const char* username,
    const char* password,
    const char* custom_headers_json,
    int allow_unencrypted_http,
    df_async_op_callback_t cb,
    void* user_data
);

/**
 * @brief Retrieves credentials matching a specific hostname (exact or wildcard).
 * @param handle Engine handle.
 * @param host Domain or host string.
 * @param out_cred Output struct populated with credentials (free with df_site_credential_free).
 * @return DF_OK if match found, DF_ERR_NOT_FOUND if no credential exists.
 */
DF_API int32_t df_site_credential_get(
    df_engine_handle_t handle,
    const char* host,
    df_site_credential_t* out_cred
);

/**
 * @brief Retrieves credentials matching a specific hostname asynchronously.
 */
DF_API int32_t df_site_credential_get_async(
    df_engine_handle_t handle,
    const char* host,
    df_site_credential_get_callback_t cb,
    void* user_data
);

/**
 * @brief Deletes a site login credential by pattern.
 * @param handle Engine handle.
 * @param pattern Domain or pattern to remove.
 * @return DF_OK on success.
 */
DF_API int32_t df_site_credential_delete(
    df_engine_handle_t handle,
    const char* pattern
);

/**
 * @brief Deletes a site login credential by pattern asynchronously.
 */
DF_API int32_t df_site_credential_delete_async(
    df_engine_handle_t handle,
    const char* pattern,
    df_async_op_callback_t cb,
    void* user_data
);

/**
 * @brief Frees heap strings allocated inside a df_site_credential_t.
 */
DF_API void df_site_credential_free(df_site_credential_t* cred);

/**
 * @brief Adds a BitTorrent download (P7-10): a magnet:? link or a local .torrent file.
 * Runs only in builds made with the `torrent` feature (see df_torrent_supported); otherwise the
 * job ends with TORRENT_UNSUPPORTED. Never listens for incoming connections; stops sharing once
 * complete. Magnet links are refused from the browser path.
 * @return DF_OK, DF_ERR_NOT_FOUND (missing .torrent file) or DF_ERR_ENGINE.
 */
DF_API int32_t df_download_add_torrent(
    df_engine_handle_t handle,
    const char* source,
    const char* destination_dir,
    char* out_job_id,
    uint32_t out_job_id_size
);

/** @brief 1 when this build downloads torrents (`torrent` feature), else 0. */
DF_API int32_t df_torrent_supported(void);

/**
 * @brief Converts the job's file when it completes (P7-7).
 * format: "mp3" / "m4a" (kbps 32..320, 0 = 192; `title` becomes the title tag), "mkv" / "mp4"
 * (remux, streams copied) or "srt" (WebVTT subtitles); NULL or "" removes a pending conversion.
 * The job's COMPLETE event reports the converted file; on failure the job ends in ERROR with
 * CONVERT_FAILED and the downloaded file is kept. Survives a restart.
 * @return DF_OK, DF_ERR_NOT_FOUND, or DF_ERR_ENGINE for an unknown format.
 */
DF_API int32_t df_download_set_conversion(
    df_engine_handle_t handle,
    const char* job_id,
    const char* format,
    uint32_t kbps,
    const char* title
);

/**
 * @brief The conversion pending for a job (P7-7), e.g. "mp3", written into `out`.
 * @return DF_OK, or DF_ERR_NOT_FOUND when the job has none.
 */
DF_API int32_t df_download_get_conversion(
    df_engine_handle_t handle,
    const char* job_id,
    char* out,
    uint32_t out_size
);

/**
 * @brief Path of the yt-dlp used for "extended site support" (setting ytdlp.path, else PATH).
 * Only looks for the file (fast, never runs it). P7-6.
 * @return DF_OK with the path in `out`, or DF_ERR_NOT_FOUND.
 */
DF_API int32_t df_ytdlp_find(df_engine_handle_t handle, char* out, uint32_t out_size);

/**
 * @brief Adds a download from a web page resolved with yt-dlp (P7-6, ADR-0004).
 * Returns at once; the job resolves in the background (PROBING, then QUEUED, or ERROR with
 * YTDLP_MISSING / RESOLVE_FAILED) and becomes a normal or video+audio download that the engine
 * downloads itself. A retry after the media URLs expired resolves the page again and keeps the
 * bytes already downloaded (P7-9). headers_json non-NULL marks a browser origin (public_only).
 */
DF_API int32_t df_download_add_resolved(
    df_engine_handle_t handle,
    const char* page_url,
    const char* filename,
    const char* destination_dir,
    uint32_t connections,
    const char* headers_json,
    char* out_job_id,
    uint32_t out_job_id_size
);

/**
 * @brief Adds a download from a web page resolved with yt-dlp using an explicit format selector.
 * format may be NULL or empty for best quality.
 */
DF_API int32_t df_download_add_resolved_with_format(
    df_engine_handle_t handle,
    const char* page_url,
    const char* filename,
    const char* destination_dir,
    uint32_t connections,
    const char* headers_json,
    const char* format,
    char* out_job_id,
    uint32_t out_job_id_size
);

/**
 * @brief Callback for asynchronous playlist flat-listing (df_playlist_resolve).
 *
 * @param status_code DF_OK on success, or a negative error code.
 * @param result_json UTF-8 JSON string of Playlist on success, or error details on failure.
 * @param user_data User-provided context pointer.
 */
typedef void (*df_playlist_resolve_cb_t)(
    int32_t status_code,
    const char* result_json,
    void* user_data
);

/**
 * @brief Resolves a playlist or channel URL into flat entries asynchronously (P12F-1).
 *
 * Runs yt-dlp with --flat-playlist --dump-single-json in the engine runtime.
 * Invokes cb on an engine worker thread when extraction finishes.
 * If headers_json is provided (non-NULL), public_only is enforced.
 */
DF_API int32_t df_playlist_resolve(
    df_engine_handle_t handle,
    const char* page_url,
    const char* headers_json,
    df_playlist_resolve_cb_t cb,
    void* user_data
);

/**
 * @brief Asynchronously adds a playlist batch of download jobs into a dedicated queue (P12F-1).
 *
 * Each entry job stores its source page URL and the quality rule format selector in the DB.
 * Jobs start in playlist order within their queue.
 *
 * @param handle Engine handle.
 * @param batch_json JSON describing the playlist batch (see PlaylistBatchRequest).
 * @param headers_json Non-NULL for browser-originated requests (enforces public_only on each entry).
 * @param out_batch_id Buffer to receive generated batch ID or first job ID.
 * @param out_batch_id_size Size of out_batch_id buffer.
 * @return DF_OK on success, negative error code on failure.
 */
DF_API int32_t df_download_add_playlist_batch(
    df_engine_handle_t handle,
    const char* batch_json,
    const char* headers_json,
    char* out_batch_id,
    uint32_t out_batch_id_size
);

/**
 * @brief Stores the proxy password in the OS keyring (P7-5); NULL or "" removes it.
 * The password is never written to the database and is applied to the proxy at once.
 * @return DF_OK, or DF_ERR_ENGINE when no system keyring is available.
 */
DF_API int32_t df_proxy_set_password(df_engine_handle_t handle, const char* password);

/**
 * @brief Whether a proxy password is stored (1) or not (0); negative on error.
 * The password itself is never returned.
 */
DF_API int32_t df_proxy_has_password(df_engine_handle_t handle);

/**
 * @brief Expands a wildcard URL template ([001-250], [a-z], step) into a JSON array of URLs (P8-1).
 * Returns DF_OK with allocated JSON string in *out_json (free with df_string_free), or DF_ERR_ENGINE.
 */
DF_API int32_t df_wildcard_expand(const char* pattern, char** out_json);

/**
 * @brief Imports URLs from text content (.txt, .lst, .csv) into a JSON array of objects (P8-2).
 * Each object contains: {"url": "...", "filename": "...", "directory": "...", "queue": "..."}.
 * Returns DF_OK with allocated JSON string in *out_json (free with df_string_free), or DF_ERR_ENGINE.
 */
DF_API int32_t df_urllist_import(const char* content, const char* format_hint, char** out_json);

/**
 * @brief Exports all downloads from storage as a JSON string (P8-2).
 * Returns DF_OK with allocated JSON string in *out_json (free with df_string_free), or DF_ERR_ENGINE.
 */
DF_API int32_t df_download_export_all_json(df_engine_handle_t handle, char** out_json);

/**
 * @brief Called once when a Site Grabber crawl ends (P8-5), on an engine thread.
 * @param rc DF_OK with @p json a JSON array of {url, file_type, depth, parent_page}, or
 *           DF_ERR_ENGINE with @p json = {"error_code", "message"} (e.g. POLICY_BLOCKED).
 * @param json Valid only during the call.
 */
typedef void (*df_spider_callback_t)(void* user_data, int32_t rc, const char* json);

/**
 * @brief Starts a Site Grabber crawl and returns immediately (A5.4).
 * @param config_json Serialized SpiderConfig: start_url, max_depth, same_domain_only,
 *        file_types, include_patterns, exclude_patterns, max_pages, max_files,
 *        crawl_delay (ms), respect_robots_txt, public_only.
 * @param callback Fires exactly once unless the engine is destroyed first.
 * @return DF_OK when the crawl started, DF_ERR_NULL_PTR, DF_ERR_INVALID_UTF8 or
 *         DF_ERR_ENGINE (config is not valid JSON).
 */
DF_API int32_t df_spider_crawl(df_engine_handle_t handle, const char* config_json,
                               df_spider_callback_t callback, void* user_data);

#ifdef __cplusplus
}
#endif

#endif /* DOWNLOADFORGE_H */
