//! DownloadForge FFI: Stable C-ABI interface for native C++/Qt desktop integration.

use download_core::engine::{DownloadEngine, ProgressEvent};
use download_core::muxer::{extract_audio_to_mp3, mux_video_and_audio};
use download_core::scheduler::{PowerAction, QueueScheduler};
use download_core::state::DownloadStatus;
use download_http::{HttpClient, RequestAuth};
use download_storage::{SiteCredential, Storage};
use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_double, c_int, c_void};
use std::panic::catch_unwind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tokio::runtime::Runtime;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

// --- Error Codes ---
pub const DF_OK: c_int = 0;
pub const DF_ERR_NULL_PTR: c_int = -1;
pub const DF_ERR_INVALID_UTF8: c_int = -2;
pub const DF_ERR_ENGINE: c_int = -3;
pub const DF_ERR_NOT_FOUND: c_int = -4;
pub const DF_ERR_PANIC: c_int = -5;

// --- C-ABI Data Structures ---

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct DfSegmentInfo {
    pub index: u32,
    pub start: u64,
    pub end: u64,
    pub downloaded: u64,
    pub done: c_int, // 1 for true, 0 for false
}

#[repr(C)]
pub struct DfProgressData {
    pub job_id: *const c_char,
    pub total_bytes: u64,
    pub downloaded_bytes: u64,
    pub speed_bytes_per_sec: u64,
    pub percent: c_double,
    pub status: c_int,
    pub active_connections: u32,
    pub segment_count: u32,
    pub segments: *const DfSegmentInfo,
}

pub type DfProgressCallback = unsafe extern "C" fn(data: *const DfProgressData, user_data: *mut c_void);

#[repr(C)]
pub struct DfProbeResult {
    pub success: c_int,
    pub total_bytes: u64,
    pub ranges_supported: c_int,
    pub validator: *mut c_char,
    pub error_message: *mut c_char,
}

// --- Engine Context ---

struct ActiveJob {
    cancel_token: CancellationToken,
    stop_mode: Arc<std::sync::atomic::AtomicU8>,
}

#[derive(Clone)]
struct AdaptiveJobInfo {
    video_job_id: String,
    audio_job_id: String,
    final_output_path: PathBuf,
}

struct EngineContext {
    runtime: Runtime,
    engine: DownloadEngine,
    http_client: HttpClient,
    scheduler: QueueScheduler,
    storage: Arc<Mutex<Storage>>,
    active_jobs: Arc<Mutex<HashMap<String, ActiveJob>>>,
    adaptive_jobs: Arc<Mutex<HashMap<String, AdaptiveJobInfo>>>,
    sabr_jobs: Arc<Mutex<HashMap<String, Arc<download_sabr::SabrDownloader>>>>,
    callback: Arc<Mutex<Option<(DfProgressCallback, usize)>>>, // function pointer and user_data as usize
}

// Opaque handle for C/C++
pub type DfEngineHandle = *mut c_void;

// --- Exported C-ABI Functions ---

/// Returns the DownloadForge core library version.
#[no_mangle]
pub extern "C" fn df_version() -> *const c_char {
    static VERSION: &str = concat!(env!("CARGO_PKG_VERSION"), "\0");
    VERSION.as_ptr() as *const c_char
}

/// Frees a string previously allocated by this library.
#[no_mangle]
pub unsafe extern "C" fn df_string_free(s: *mut c_char) {
    if !s.is_null() {
        let _ = CString::from_raw(s);
    }
}

/// Initializes a new DownloadForge engine instance and background async runtime.
/// Returns an opaque pointer handle, or NULL on error.
#[no_mangle]
pub unsafe extern "C" fn df_engine_create(parts_dir: *const c_char) -> DfEngineHandle {
    let result = catch_unwind(|| {
        if parts_dir.is_null() {
            return std::ptr::null_mut();
        }

        let parts_path_str = match CStr::from_ptr(parts_dir).to_str() {
            Ok(s) => s,
            Err(_) => return std::ptr::null_mut(),
        };

        let runtime = match Runtime::new() {
            Ok(rt) => rt,
            Err(_) => return std::ptr::null_mut(),
        };

        let parts_path = PathBuf::from(parts_path_str);
        let db_path = parts_path.join("downloads.db");
        let storage = match Storage::open(&db_path) {
            Ok(s) => Arc::new(Mutex::new(s)),
            Err(_) => match Storage::open(":memory:") {
                Ok(s) => Arc::new(Mutex::new(s)),
                Err(_) => return std::ptr::null_mut(),
            },
        };

        let engine = match DownloadEngine::new(&parts_path) {
            Ok(eng) => eng,
            Err(_) => return std::ptr::null_mut(),
        };

        let http_client = match HttpClient::new() {
            Ok(hc) => hc,
            Err(_) => return std::ptr::null_mut(),
        };

        let ctx = Box::new(EngineContext {
            runtime,
            engine,
            http_client,
            scheduler: QueueScheduler::new(),
            storage,
            active_jobs: Arc::new(Mutex::new(HashMap::new())),
            adaptive_jobs: Arc::new(Mutex::new(HashMap::new())),
            sabr_jobs: Arc::new(Mutex::new(HashMap::new())),
            callback: Arc::new(Mutex::new(None)),
        });

        Box::into_raw(ctx) as DfEngineHandle
    });

    result.unwrap_or(std::ptr::null_mut())
}

/// Destroys a DownloadForge engine instance and cancels any running downloads.
#[no_mangle]
pub unsafe extern "C" fn df_engine_destroy(handle: DfEngineHandle) {
    if handle.is_null() {
        return;
    }

    let _ = catch_unwind(|| {
        let ctx = Box::from_raw(handle as *mut EngineContext);
        let jobs_arc = Arc::clone(&ctx.active_jobs);
        if let Ok(mut jobs) = jobs_arc.lock() {
            for (_, job) in jobs.drain() {
                job.cancel_token.cancel();
            }
        };
        drop(ctx);
        // ctx is dropped here, cleanly shutting down runtime
    });
}

/// Registers a progress callback for real-time progress events and segment visualization.
#[no_mangle]
pub unsafe extern "C" fn df_set_progress_callback(
    handle: DfEngineHandle,
    callback: Option<DfProgressCallback>,
    user_data: *mut c_void,
) -> c_int {
    if handle.is_null() {
        return DF_ERR_NULL_PTR;
    }

    let ctx = &*(handle as *const EngineContext);
    let mut cb_guard = match ctx.callback.lock() {
        Ok(g) => g,
        Err(_) => return DF_ERR_ENGINE,
    };

    *cb_guard = callback.map(|cb| (cb, user_data as usize));
    DF_OK
}

/// Probes a remote URL for Range support, Content-Length, and validators.
#[no_mangle]
pub unsafe extern "C" fn df_probe_url(
    handle: DfEngineHandle,
    url: *const c_char,
    out_result: *mut DfProbeResult,
) -> c_int {
    if handle.is_null() || url.is_null() || out_result.is_null() {
        return DF_ERR_NULL_PTR;
    }

    let url_str = match CStr::from_ptr(url).to_str() {
        Ok(s) => s,
        Err(_) => return DF_ERR_INVALID_UTF8,
    };

    let ctx = &*(handle as *const EngineContext);

    let probe_res = ctx.runtime.block_on(async {
        ctx.http_client.probe(url_str).await
    });

    match probe_res {
        Ok(info) => {
            (*out_result).success = 1;
            (*out_result).total_bytes = info.total_bytes.unwrap_or(0);
            (*out_result).ranges_supported = if info.ranges { 1 } else { 0 };
            (*out_result).validator = match info.validator {
                Some(v) => CString::new(v).map(|cs| cs.into_raw()).unwrap_or(std::ptr::null_mut()),
                None => std::ptr::null_mut(),
            };
            (*out_result).error_message = std::ptr::null_mut();
            DF_OK
        }
        Err(e) => {
            (*out_result).success = 0;
            (*out_result).total_bytes = 0;
            (*out_result).ranges_supported = 0;
            (*out_result).validator = std::ptr::null_mut();
            (*out_result).error_message = CString::new(e.to_string())
                .map(|cs| cs.into_raw())
                .unwrap_or(std::ptr::null_mut());
            DF_OK
        }
    }
}

/// Frees memory allocated within a DfProbeResult.
#[no_mangle]
pub unsafe extern "C" fn df_probe_result_free(result: *mut DfProbeResult) {
    if !result.is_null() {
        if !(*result).validator.is_null() {
            let _ = CString::from_raw((*result).validator);
            (*result).validator = std::ptr::null_mut();
        }
        if !(*result).error_message.is_null() {
            let _ = CString::from_raw((*result).error_message);
            (*result).error_message = std::ptr::null_mut();
        }
    }
}

fn parse_auth_from_headers_json(url: &str, headers_json: *const c_char) -> Option<RequestAuth> {
    let mut custom_headers = HashMap::new();

    if !headers_json.is_null() {
        if let Ok(json_str) = unsafe { CStr::from_ptr(headers_json).to_str() } {
            if let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(json_str) {
                for (k, v) in map {
                    let k_lower = k.to_lowercase();
                    // Never forward transport or range headers into custom auth headers:
                    // IDM multi-connection chunking generates its own byte ranges!
                    if k_lower == "range" || k_lower == "if-range" || k_lower == "content-length" || k_lower == "host" || k_lower == "connection" {
                        continue;
                    }
                    if let Some(s) = v.as_str() {
                        if !s.is_empty() {
                            custom_headers.insert(k, s.to_string());
                        }
                    }
                }
            }
        }
    }

    // Platform-specific headers for video streaming CDNs
    let url_lower = url.to_lowercase();
    let is_tiktok = url_lower.contains("tiktok.com")
        || url_lower.contains("tiktokcdn.com")
        || url_lower.contains("byteoversea.com")
        || url_lower.contains("ibytedtos.com");
    let is_instagram = url_lower.contains("cdninstagram.com")
        || url_lower.contains("fbcdn.net")
        || url_lower.contains("instagram.com");

    let has_referer = custom_headers.keys().any(|k| k.eq_ignore_ascii_case("referer"));
    let has_origin = custom_headers.keys().any(|k| k.eq_ignore_ascii_case("origin"));

    if is_tiktok {
        if !has_referer {
            custom_headers.insert("Referer".to_string(), "https://www.tiktok.com/".to_string());
        }
        if !has_origin {
            custom_headers.insert("Origin".to_string(), "https://www.tiktok.com".to_string());
        }
        if !custom_headers.keys().any(|k| k.eq_ignore_ascii_case("sec-fetch-dest")) {
            custom_headers.insert("Sec-Fetch-Dest".to_string(), "video".to_string());
        }
        if !custom_headers.keys().any(|k| k.eq_ignore_ascii_case("sec-fetch-mode")) {
            custom_headers.insert("Sec-Fetch-Mode".to_string(), "no-cors".to_string());
        }
        if !custom_headers.keys().any(|k| k.eq_ignore_ascii_case("sec-fetch-site")) {
            custom_headers.insert("Sec-Fetch-Site".to_string(), "cross-site".to_string());
        }
        if !custom_headers.keys().any(|k| k.eq_ignore_ascii_case("accept")) {
            custom_headers.insert("Accept".to_string(), "*/*".to_string());
        }
    } else if is_instagram {
        if !has_referer {
            custom_headers.insert("Referer".to_string(), "https://www.instagram.com/".to_string());
        }
        if !has_origin {
            custom_headers.insert("Origin".to_string(), "https://www.instagram.com".to_string());
        }
        if !custom_headers.keys().any(|k| k.eq_ignore_ascii_case("sec-fetch-dest")) {
            custom_headers.insert("Sec-Fetch-Dest".to_string(), "video".to_string());
        }
        if !custom_headers.keys().any(|k| k.eq_ignore_ascii_case("sec-fetch-mode")) {
            custom_headers.insert("Sec-Fetch-Mode".to_string(), "no-cors".to_string());
        }
        if !custom_headers.keys().any(|k| k.eq_ignore_ascii_case("sec-fetch-site")) {
            custom_headers.insert("Sec-Fetch-Site".to_string(), "cross-site".to_string());
        }
    }

    let has_ua = custom_headers.keys().any(|k| k.eq_ignore_ascii_case("user-agent"));
    if !has_ua {
        custom_headers.insert(
            "User-Agent".to_string(),
            "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36".to_string(),
        );
    }

    if custom_headers.is_empty() {
        None
    } else {
        Some(RequestAuth {
            username: None,
            password: None,
            custom_headers,
        })
    }
}

/// Adds a new download job to the engine with custom HTTP request headers (JSON).
/// Writes the generated job_id into `out_job_id` buffer.
#[no_mangle]
pub unsafe extern "C" fn df_download_add_with_headers(
    handle: DfEngineHandle,
    url: *const c_char,
    filename: *const c_char,
    destination_dir: *const c_char,
    connections: u32,
    headers_json: *const c_char,
    out_job_id: *mut c_char,
    out_job_id_size: u32,
) -> c_int {
    if handle.is_null() || url.is_null() || destination_dir.is_null() {
        return DF_ERR_NULL_PTR;
    }

    let url_str = match CStr::from_ptr(url).to_str() {
        Ok(s) => s,
        Err(_) => return DF_ERR_INVALID_UTF8,
    };

    let filename_str = if !filename.is_null() {
        match CStr::from_ptr(filename).to_str() {
            Ok(s) => s,
            Err(_) => return DF_ERR_INVALID_UTF8,
        }
    } else {
        ""
    };

    let dest_dir_str = match CStr::from_ptr(destination_dir).to_str() {
        Ok(s) => s,
        Err(_) => return DF_ERR_INVALID_UTF8,
    };

    let ctx = &*(handle as *const EngineContext);
    let job_id = Uuid::new_v4().to_string();
    let auth = parse_auth_from_headers_json(url_str, headers_json);

    let mut clean_name = if filename_str.is_empty() {
        let derived = url_str.split('?').next().unwrap_or(url_str);
        let cand = derived.rsplit('/').next().unwrap_or("video.mp4");
        download_files::sanitize_filename(cand)
    } else {
        download_files::sanitize_filename(filename_str)
    };
    if clean_name.to_lowercase().ends_with(".m3u8") {
        let base = &clean_name[..clean_name.len() - 5];
        clean_name = format!("{}.mp4", if base.is_empty() { "video" } else { base });
    }
    if !clean_name.contains('.') {
        clean_name = format!("{}.mp4", clean_name);
    }

    let prep_res = ctx.runtime.block_on(async {
        ctx.engine.prepare_job_with_auth(
            &job_id,
            url_str,
            &clean_name,
            PathBuf::from(dest_dir_str),
            connections.max(1) as usize,
            auth,
        ).await
    });

    match prep_res {
        Ok(job) => {
            if !out_job_id.is_null() && out_job_id_size > 0 {
                let bytes = job.id.as_bytes();
                let copy_len = bytes.len().min((out_job_id_size - 1) as usize);
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), out_job_id as *mut u8, copy_len);
                *out_job_id.add(copy_len) = 0;
            }
            DF_OK
        }
        Err(e) => {
            eprintln!("[DownloadForge FFI] prepare_job_with_auth failed: {}", e);
            DF_ERR_ENGINE
        }
    }
}

/// Adds a new download job to the engine.
/// Writes the generated job_id into `out_job_id` buffer.
#[no_mangle]
pub unsafe extern "C" fn df_download_add(
    handle: DfEngineHandle,
    url: *const c_char,
    filename: *const c_char,
    destination_dir: *const c_char,
    connections: u32,
    out_job_id: *mut c_char,
    out_job_id_size: u32,
) -> c_int {
    df_download_add_with_headers(
        handle,
        url,
        filename,
        destination_dir,
        connections,
        std::ptr::null(),
        out_job_id,
        out_job_id_size,
    )
}

/// Adds an adaptive video + audio download job to the engine with custom HTTP headers.
/// Writes the generated job_id into `out_job_id` buffer.
#[no_mangle]
pub unsafe extern "C" fn df_download_add_adaptive_with_headers(
    handle: DfEngineHandle,
    video_url: *const c_char,
    audio_url: *const c_char,
    filename: *const c_char,
    destination_dir: *const c_char,
    connections: u32,
    headers_json: *const c_char,
    out_job_id: *mut c_char,
    out_job_id_size: u32,
) -> c_int {
    if handle.is_null() || video_url.is_null() || audio_url.is_null() || destination_dir.is_null() {
        return DF_ERR_NULL_PTR;
    }

    let v_url_str = match CStr::from_ptr(video_url).to_str() {
        Ok(s) => s,
        Err(_) => return DF_ERR_INVALID_UTF8,
    };
    let a_url_str = match CStr::from_ptr(audio_url).to_str() {
        Ok(s) => s,
        Err(_) => return DF_ERR_INVALID_UTF8,
    };
    let filename_str = if !filename.is_null() {
        match CStr::from_ptr(filename).to_str() {
            Ok(s) => s,
            Err(_) => return DF_ERR_INVALID_UTF8,
        }
    } else {
        "video.mp4"
    };
    let dest_dir_str = match CStr::from_ptr(destination_dir).to_str() {
        Ok(s) => s,
        Err(_) => return DF_ERR_INVALID_UTF8,
    };

    let ctx = &*(handle as *const EngineContext);
    let job_id = Uuid::new_v4().to_string();
    let v_job_id = format!("{}-v", job_id);
    let a_job_id = format!("{}-a", job_id);

    let v_auth = parse_auth_from_headers_json(v_url_str, headers_json);
    let a_auth = parse_auth_from_headers_json(a_url_str, headers_json);

    let mut clean_name = download_files::sanitize_filename(filename_str);
    if clean_name.to_lowercase().ends_with(".m3u8") {
        let base = &clean_name[..clean_name.len() - 5];
        clean_name = format!("{}.mp4", if base.is_empty() { "video" } else { base });
    }
    if !clean_name.contains('.') {
        clean_name = format!("{}.mp4", clean_name);
    }

    let dest_dir = PathBuf::from(dest_dir_str);
    let final_output = dest_dir.join(&clean_name);
    let vid_temp_name = format!("{}.video.part", clean_name);
    let aud_temp_name = format!("{}.audio.part", clean_name);

    let (v_prep, a_prep) = ctx.runtime.block_on(async {
        let v_res = ctx.engine.prepare_job_with_auth(&v_job_id, v_url_str, &vid_temp_name, dest_dir.clone(), connections.max(1) as usize, v_auth).await;
        let a_res = ctx.engine.prepare_job_with_auth(&a_job_id, a_url_str, &aud_temp_name, dest_dir.clone(), connections.max(1) as usize, a_auth).await;
        (v_res, a_res)
    });

    if v_prep.is_ok() && a_prep.is_ok() {
        if let Ok(mut map) = ctx.adaptive_jobs.lock() {
            map.insert(job_id.clone(), AdaptiveJobInfo {
                video_job_id: v_job_id,
                audio_job_id: a_job_id,
                final_output_path: final_output,
            });
        }
        if !out_job_id.is_null() && out_job_id_size > 0 {
            let bytes = job_id.as_bytes();
            let copy_len = bytes.len().min((out_job_id_size - 1) as usize);
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), out_job_id as *mut u8, copy_len);
            *out_job_id.add(copy_len) = 0;
        }
        DF_OK
    } else {
        DF_ERR_ENGINE
    }
}

/// Adds an adaptive video + audio download job to the engine.
/// Writes the generated job_id into `out_job_id` buffer.
#[no_mangle]
pub unsafe extern "C" fn df_download_add_adaptive(
    handle: DfEngineHandle,
    video_url: *const c_char,
    audio_url: *const c_char,
    filename: *const c_char,
    destination_dir: *const c_char,
    connections: u32,
    out_job_id: *mut c_char,
    out_job_id_size: u32,
) -> c_int {
    df_download_add_adaptive_with_headers(
        handle,
        video_url,
        audio_url,
        filename,
        destination_dir,
        connections,
        std::ptr::null(),
        out_job_id,
        out_job_id_size,
    )
}

/// Adds a native YouTube SABR streaming download job to the engine.
/// Decodes protobuf wire packets, fetches UMP chunks in native Rust, and muxes video+audio losslessly.
#[no_mangle]
pub unsafe extern "C" fn df_download_add_sabr(
    handle: DfEngineHandle,
    sabr_json: *const c_char,
    filename: *const c_char,
    destination_dir: *const c_char,
    headers_json: *const c_char,
    out_job_id: *mut c_char,
    out_job_id_size: u32,
) -> c_int {
    if handle.is_null() || sabr_json.is_null() || destination_dir.is_null() {
        return DF_ERR_NULL_PTR;
    }

    let sabr_json_str = match CStr::from_ptr(sabr_json).to_str() {
        Ok(s) => s,
        Err(_) => return DF_ERR_INVALID_UTF8,
    };

    let session = match download_sabr::NormalizedSabrSession::parse_from_json(sabr_json_str) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("[download-ffi] Failed to parse SABR session JSON: {:?}", e);
            return DF_ERR_ENGINE;
        }
    };

    let fname = if !filename.is_null() {
        CStr::from_ptr(filename).to_str().unwrap_or("").to_string()
    } else {
        String::new()
    };

    let dest_dir_str = match CStr::from_ptr(destination_dir).to_str() {
        Ok(s) => s,
        Err(_) => return DF_ERR_INVALID_UTF8,
    };
    let dest_dir = PathBuf::from(dest_dir_str);

    let headers: HashMap<String, String> = if !headers_json.is_null() {
        if let Ok(s) = CStr::from_ptr(headers_json).to_str() {
            serde_json::from_str(s).unwrap_or_default()
        } else {
            HashMap::new()
        }
    } else {
        HashMap::new()
    };

    let ctx = &*(handle as *const EngineContext);
    let job_id = Uuid::new_v4().to_string();

    let downloader = Arc::new(download_sabr::SabrDownloader::new(
        session,
        dest_dir,
        fname,
        headers,
    ));

    if let Ok(mut map) = ctx.sabr_jobs.lock() {
        map.insert(job_id.clone(), downloader);
    }

    if !out_job_id.is_null() && out_job_id_size > 0 {
        let bytes = job_id.as_bytes();
        let copy_len = bytes.len().min((out_job_id_size - 1) as usize);
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), out_job_id as *mut u8, copy_len);
        *out_job_id.add(copy_len) = 0;
    }

    DF_OK
}

/// Starts or resumes a download job asynchronously.
#[no_mangle]
pub unsafe extern "C" fn df_download_start(handle: DfEngineHandle, job_id: *const c_char) -> c_int {
    if handle.is_null() || job_id.is_null() {
        return DF_ERR_NULL_PTR;
    }

    let job_id_str = match CStr::from_ptr(job_id).to_str() {
        Ok(s) => s.to_string(),
        Err(_) => return DF_ERR_INVALID_UTF8,
    };

    let ctx = &*(handle as *const EngineContext);
    let cancel_token = CancellationToken::new();
    let stop_mode = Arc::new(std::sync::atomic::AtomicU8::new(3));

    // Register active job
    if let Ok(mut jobs) = ctx.active_jobs.lock() {
        jobs.insert(
            job_id_str.clone(),
            ActiveJob {
                cancel_token: cancel_token.clone(),
                stop_mode: Arc::clone(&stop_mode),
            },
        );
    }

    // Check if this is a YouTube SABR streaming job
    let maybe_sabr = {
        ctx.sabr_jobs.lock().ok().and_then(|m| m.get(&job_id_str).cloned())
    };

    if let Some(sabr_downloader) = maybe_sabr {
        let cb_holder = Arc::clone(&ctx.callback);
        let active_jobs_ref = Arc::clone(&ctx.active_jobs);
        let j_id = job_id_str.clone();

        ctx.runtime.spawn(async move {
            let (tx, mut rx) = mpsc::channel::<ProgressEvent>(100);
            let cb_task_jid = j_id.clone();
            let cb_holder_clone = Arc::clone(&cb_holder);

            let progress_collector = tokio::spawn(async move {
                while let Some(evt) = rx.recv().await {
                    let cb_opt = cb_holder_clone.lock().ok().and_then(|g| *g);
                    if let Some((cb, user_data_raw)) = cb_opt {
                        let c_jid = CString::new(cb_task_jid.clone()).unwrap_or_default();
                        let c_segments: Vec<DfSegmentInfo> = evt.segments.iter().map(|s| DfSegmentInfo {
                            index: s.index as u32,
                            start: s.start,
                            end: s.end,
                            downloaded: s.downloaded,
                            done: if s.done { 1 } else { 0 },
                        }).collect();

                        let status_int = match evt.status {
                            DownloadStatus::Queued | DownloadStatus::Probing => 1,
                            DownloadStatus::Downloading => 2,
                            DownloadStatus::Paused | DownloadStatus::Cancelled => 3,
                            DownloadStatus::Assembling => 4,
                            DownloadStatus::Complete => 5,
                            DownloadStatus::Error => 6,
                        };

                        let data = DfProgressData {
                            job_id: c_jid.as_ptr(),
                            total_bytes: evt.total_bytes.unwrap_or(0),
                            downloaded_bytes: evt.downloaded_bytes,
                            speed_bytes_per_sec: evt.speed_bytes_per_sec,
                            percent: evt.percent,
                            status: status_int,
                            active_connections: evt.active_connections as u32,
                            segment_count: c_segments.len() as u32,
                            segments: c_segments.as_ptr(),
                        };
                        cb(&data, user_data_raw as *mut c_void);
                    }
                }
            });

            let res = sabr_downloader.execute(&j_id, cancel_token.clone(), tx).await;
            let _ = progress_collector.await;
            if let Err(e) = res {
                if matches!(e, download_sabr::SabrStreamError::Cancelled) || cancel_token.is_cancelled() {
                    let cb_opt = cb_holder.lock().ok().and_then(|g| *g);
                    if let Some((cb, user_data_raw)) = cb_opt {
                        let c_jid = CString::new(j_id.clone()).unwrap_or_default();
                        let data = DfProgressData {
                            job_id: c_jid.as_ptr(),
                            total_bytes: 0,
                            downloaded_bytes: 0,
                            speed_bytes_per_sec: 0,
                            percent: 0.0,
                            status: 3, // Paused
                            active_connections: 0,
                            segment_count: 0,
                            segments: std::ptr::null(),
                        };
                        cb(&data, user_data_raw as *mut c_void);
                    }
                } else {
                    eprintln!("[download-ffi] SABR download error: {:?}", e);
                    let cb_opt = cb_holder.lock().ok().and_then(|g| *g);
                    if let Some((cb, user_data_raw)) = cb_opt {
                        let c_jid = CString::new(j_id.clone()).unwrap_or_default();
                        let data = DfProgressData {
                            job_id: c_jid.as_ptr(),
                            total_bytes: 0,
                            downloaded_bytes: 0,
                            speed_bytes_per_sec: 0,
                            percent: 0.0,
                            status: 6, // Error
                            active_connections: 0,
                            segment_count: 0,
                            segments: std::ptr::null(),
                        };
                        cb(&data, user_data_raw as *mut c_void);
                    }
                }
            }

            if let Ok(mut jobs) = active_jobs_ref.lock() {
                jobs.remove(&j_id);
            }
        });

        return DF_OK;
    }

    // Check if this is an adaptive video + audio job
    let maybe_adaptive = {
        ctx.adaptive_jobs.lock().ok().and_then(|m| m.get(&job_id_str).cloned())
    };

    if let Some(adaptive_info) = maybe_adaptive {
        let engine = ctx.engine.clone();
        let cb_holder = Arc::clone(&ctx.callback);
        let active_jobs_ref = Arc::clone(&ctx.active_jobs);
        let j_id = job_id_str.clone();

        ctx.runtime.spawn(async move {
            let (v_tx, mut v_rx) = mpsc::channel::<ProgressEvent>(100);
            let (a_tx, mut a_rx) = mpsc::channel::<ProgressEvent>(100);

            let cb_task_jid = j_id.clone();
            let cb_holder_clone = Arc::clone(&cb_holder);
            let v_fwd = tokio::spawn(async move {
                while let Some(evt) = v_rx.recv().await {
                    let cb_opt = cb_holder_clone.lock().ok().and_then(|g| *g);
                    if let Some((cb, user_data_raw)) = cb_opt {
                        let c_jid = CString::new(cb_task_jid.clone()).unwrap_or_default();
                        let c_segments: Vec<DfSegmentInfo> = evt.segments.iter().map(|s| DfSegmentInfo {
                            index: s.index as u32,
                            start: s.start,
                            end: s.end,
                            downloaded: s.downloaded,
                            done: if s.done { 1 } else { 0 },
                        }).collect();

                        let status_code = match evt.status {
                            DownloadStatus::Queued => 0,
                            DownloadStatus::Probing => 1,
                            DownloadStatus::Downloading => 2,
                            DownloadStatus::Paused => 3,
                            DownloadStatus::Assembling => 4,
                            DownloadStatus::Complete => 5,
                            DownloadStatus::Error => 6,
                            DownloadStatus::Cancelled => 7,
                        };

                        let data = DfProgressData {
                            job_id: c_jid.as_ptr(),
                            total_bytes: evt.total_bytes.unwrap_or(0),
                            downloaded_bytes: evt.downloaded_bytes,
                            speed_bytes_per_sec: evt.speed_bytes_per_sec,
                            percent: evt.percent,
                            status: status_code,
                            active_connections: evt.active_connections as u32,
                            segment_count: c_segments.len() as u32,
                            segments: c_segments.as_ptr(),
                        };
                        cb(&data, user_data_raw as *mut c_void);
                    }
                }
            });

            let a_fwd = tokio::spawn(async move { while let Some(_) = a_rx.recv().await {} });

            let v_down = engine.start_download(&adaptive_info.video_job_id, cancel_token.clone(), v_tx);
            let a_down = engine.start_download(&adaptive_info.audio_job_id, cancel_token.clone(), a_tx);

            let (v_res, a_res) = tokio::join!(v_down, a_down);
            let _ = v_fwd.await;
            let _ = a_fwd.await;

            if let (Ok(ref v_path), Ok(ref a_path)) = (&v_res, &a_res) {
                // Fire assembling status (status 4)
                let cb_opt = cb_holder.lock().ok().and_then(|g| *g);
                if let Some((cb, user_data_raw)) = cb_opt {
                    let c_jid = CString::new(j_id.clone()).unwrap_or_default();
                    let data = DfProgressData {
                        job_id: c_jid.as_ptr(),
                        total_bytes: 0,
                        downloaded_bytes: 0,
                        speed_bytes_per_sec: 0,
                        percent: 99.0,
                        status: 4, // Assembling
                        active_connections: 0,
                        segment_count: 0,
                        segments: std::ptr::null(),
                    };
                    cb(&data, user_data_raw as *mut c_void);
                }

                if let Ok(()) = mux_video_and_audio(&v_path, &a_path, &adaptive_info.final_output_path) {
                    let final_size = std::fs::metadata(&adaptive_info.final_output_path)
                        .map(|m| m.len())
                        .unwrap_or(0);
                    let _ = std::fs::remove_file(v_path);
                    let _ = std::fs::remove_file(a_path);

                    // Fire Complete status (status 5)
                    let cb_opt = cb_holder.lock().ok().and_then(|g| *g);
                    if let Some((cb, user_data_raw)) = cb_opt {
                        let c_jid = CString::new(j_id.clone()).unwrap_or_default();
                        let data = DfProgressData {
                            job_id: c_jid.as_ptr(),
                            total_bytes: final_size,
                            downloaded_bytes: final_size,
                            speed_bytes_per_sec: 0,
                            percent: 100.0,
                            status: 5, // Complete
                            active_connections: 0,
                            segment_count: 0,
                            segments: std::ptr::null(),
                        };
                        cb(&data, user_data_raw as *mut c_void);
                    }
                } else {
                    let cb_opt = cb_holder.lock().ok().and_then(|g| *g);
                    if let Some((cb, user_data_raw)) = cb_opt {
                        let c_jid = CString::new(j_id.clone()).unwrap_or_default();
                        let data = DfProgressData {
                            job_id: c_jid.as_ptr(),
                            total_bytes: 0,
                            downloaded_bytes: 0,
                            speed_bytes_per_sec: 0,
                            percent: 0.0,
                            status: 6, // Error
                            active_connections: 0,
                            segment_count: 0,
                            segments: std::ptr::null(),
                        };
                        cb(&data, user_data_raw as *mut c_void);
                    }
                }
            } else {
                if cancel_token.is_cancelled()
                    || matches!(&v_res, Err(download_core::EngineError::Cancelled))
                    || matches!(&a_res, Err(download_core::EngineError::Cancelled))
                {
                    let mode = stop_mode.load(std::sync::atomic::Ordering::SeqCst) as i32;
                    let cb_opt = cb_holder.lock().ok().and_then(|g| *g);
                    if let Some((cb, user_data_raw)) = cb_opt {
                        let c_jid = CString::new(j_id.clone()).unwrap_or_default();
                        let data = DfProgressData {
                            job_id: c_jid.as_ptr(),
                            total_bytes: 0,
                            downloaded_bytes: 0,
                            speed_bytes_per_sec: 0,
                            percent: 0.0,
                            status: mode, // 3 (Paused) or 7 (Stopped)
                            active_connections: 0,
                            segment_count: 0,
                            segments: std::ptr::null(),
                        };
                        cb(&data, user_data_raw as *mut c_void);
                    }
                } else {
                    let cb_opt = cb_holder.lock().ok().and_then(|g| *g);
                    if let Some((cb, user_data_raw)) = cb_opt {
                        let c_jid = CString::new(j_id.clone()).unwrap_or_default();
                        let data = DfProgressData {
                            job_id: c_jid.as_ptr(),
                            total_bytes: 0,
                            downloaded_bytes: 0,
                            speed_bytes_per_sec: 0,
                            percent: 0.0,
                            status: 6, // Error
                            active_connections: 0,
                            segment_count: 0,
                            segments: std::ptr::null(),
                        };
                        cb(&data, user_data_raw as *mut c_void);
                    }
                }
            }

            if let Ok(mut jobs) = active_jobs_ref.lock() {
                jobs.remove(&j_id);
            }
        });

        return DF_OK;
    }

    let engine = ctx.engine.clone();
    let cb_holder = Arc::clone(&ctx.callback);
    let active_jobs_ref = Arc::clone(&ctx.active_jobs);
    let j_id = job_id_str.clone();

    ctx.runtime.spawn(async move {
        let (tx, mut rx) = mpsc::channel::<ProgressEvent>(100);

        // Forward progress events to C-ABI callback
        let cb_task_jid = j_id.clone();
        let cb_holder_task = Arc::clone(&cb_holder);
        let progress_forwarder = tokio::spawn(async move {
            while let Some(evt) = rx.recv().await {
                let cb_opt = {
                    cb_holder_task.lock().ok().and_then(|g| *g)
                };

                if let Some((cb, user_data_raw)) = cb_opt {
                    let c_jid = CString::new(evt.job_id).unwrap_or_default();
                    let c_segments: Vec<DfSegmentInfo> = evt
                        .segments
                        .iter()
                        .map(|s| DfSegmentInfo {
                            index: s.index as u32,
                            start: s.start,
                            end: s.end,
                            downloaded: s.downloaded,
                            done: if s.done { 1 } else { 0 },
                        })
                        .collect();

                    let status_code = match evt.status {
                        DownloadStatus::Queued => 0,
                        DownloadStatus::Probing => 1,
                        DownloadStatus::Downloading => 2,
                        DownloadStatus::Paused => 3,
                        DownloadStatus::Assembling => 4,
                        DownloadStatus::Complete => 5,
                        DownloadStatus::Error => 6,
                        DownloadStatus::Cancelled => 7,
                    };

                    let data = DfProgressData {
                        job_id: c_jid.as_ptr(),
                        total_bytes: evt.total_bytes.unwrap_or(0),
                        downloaded_bytes: evt.downloaded_bytes,
                        speed_bytes_per_sec: evt.speed_bytes_per_sec,
                        percent: evt.percent,
                        status: status_code,
                        active_connections: evt.active_connections as u32,
                        segment_count: c_segments.len() as u32,
                        segments: c_segments.as_ptr(),
                    };

                    cb(&data, user_data_raw as *mut c_void);
                }
            }
        });

        let dl_res = engine.start_download(&j_id, cancel_token.clone(), tx).await;
        let _ = progress_forwarder.await;

        if let Err(err) = dl_res {
            if matches!(err, download_core::EngineError::Cancelled) || cancel_token.is_cancelled() {
                let mode = stop_mode.load(std::sync::atomic::Ordering::SeqCst) as i32;
                if mode == 7 {
                    let cb_opt = { cb_holder.lock().ok().and_then(|g| *g) };
                    if let Some((cb, user_data_raw)) = cb_opt {
                        let c_jid = CString::new(j_id.clone()).unwrap_or_default();
                        let data = DfProgressData {
                            job_id: c_jid.as_ptr(),
                            total_bytes: 0,
                            downloaded_bytes: 0,
                            speed_bytes_per_sec: 0,
                            percent: 0.0,
                            status: 7, // DF_STATUS_CANCELLED (Stopped)
                            active_connections: 0,
                            segment_count: 0,
                            segments: std::ptr::null(),
                        };
                        cb(&data, user_data_raw as *mut c_void);
                    }
                }
                return;
            }

            eprintln!("[DownloadForge FFI] Download job {} failed: {}", j_id, err);
            let cb_opt = {
                cb_holder.lock().ok().and_then(|g| *g)
            };
            if let Some((cb, user_data_raw)) = cb_opt {
                let c_jid = CString::new(j_id.clone()).unwrap_or_default();
                let data = DfProgressData {
                    job_id: c_jid.as_ptr(),
                    total_bytes: 0,
                    downloaded_bytes: 0,
                    speed_bytes_per_sec: 0,
                    percent: 0.0,
                    status: 6, // DF_STATUS_ERROR
                    active_connections: 0,
                    segment_count: 0,
                    segments: std::ptr::null(),
                };
                cb(&data, user_data_raw as *mut c_void);
            }
        }

        // Cleanup active job entry on termination
        if let Ok(mut jobs) = active_jobs_ref.lock() {
            jobs.remove(&cb_task_jid);
        }
    });

    DF_OK
}

/// Pauses an active download job (sets status to Paused, keeps progress).
#[no_mangle]
pub unsafe extern "C" fn df_download_pause(handle: DfEngineHandle, job_id: *const c_char) -> c_int {
    if handle.is_null() || job_id.is_null() {
        return DF_ERR_NULL_PTR;
    }

    let job_id_str = match CStr::from_ptr(job_id).to_str() {
        Ok(s) => s,
        Err(_) => return DF_ERR_INVALID_UTF8,
    };

    let ctx = &*(handle as *const EngineContext);

    let mut found = false;

    if let Ok(mut jobs) = ctx.active_jobs.lock() {
        if let Some(job) = jobs.remove(job_id_str) {
            job.stop_mode.store(3, std::sync::atomic::Ordering::SeqCst);
            job.cancel_token.cancel();
            found = true;
        }
    }

    // Also pause child jobs if this is an adaptive job
    if let Ok(adaptive_map) = ctx.adaptive_jobs.lock() {
        if let Some(info) = adaptive_map.get(job_id_str) {
            if let Ok(mut jobs) = ctx.active_jobs.lock() {
                if let Some(j) = jobs.remove(&info.video_job_id) {
                    j.stop_mode.store(3, std::sync::atomic::Ordering::SeqCst);
                    j.cancel_token.cancel();
                    found = true;
                }
                if let Some(j) = jobs.remove(&info.audio_job_id) {
                    j.stop_mode.store(3, std::sync::atomic::Ordering::SeqCst);
                    j.cancel_token.cancel();
                    found = true;
                }
            }
        }
    }

    if found {
        DF_OK
    } else {
        DF_ERR_NOT_FOUND
    }
}

/// Stops an active download job (sets status to Stopped, closes connections without error).
#[no_mangle]
pub unsafe extern "C" fn df_download_stop(handle: DfEngineHandle, job_id: *const c_char) -> c_int {
    if handle.is_null() || job_id.is_null() {
        return DF_ERR_NULL_PTR;
    }

    let job_id_str = match CStr::from_ptr(job_id).to_str() {
        Ok(s) => s,
        Err(_) => return DF_ERR_INVALID_UTF8,
    };

    let ctx = &*(handle as *const EngineContext);

    let mut found = false;

    if let Ok(mut jobs) = ctx.active_jobs.lock() {
        if let Some(job) = jobs.remove(job_id_str) {
            job.stop_mode.store(7, std::sync::atomic::Ordering::SeqCst);
            job.cancel_token.cancel();
            found = true;
        }
    }

    // Also stop child jobs if this is an adaptive job
    if let Ok(adaptive_map) = ctx.adaptive_jobs.lock() {
        if let Some(info) = adaptive_map.get(job_id_str) {
            if let Ok(mut jobs) = ctx.active_jobs.lock() {
                if let Some(j) = jobs.remove(&info.video_job_id) {
                    j.stop_mode.store(7, std::sync::atomic::Ordering::SeqCst);
                    j.cancel_token.cancel();
                    found = true;
                }
                if let Some(j) = jobs.remove(&info.audio_job_id) {
                    j.stop_mode.store(7, std::sync::atomic::Ordering::SeqCst);
                    j.cancel_token.cancel();
                    found = true;
                }
            }
        }
    }

    if found {
        DF_OK
    } else {
        DF_ERR_NOT_FOUND
    }
}

/// Creates or updates a named queue with a concurrency limit.
#[no_mangle]
pub unsafe extern "C" fn df_queue_create(
    handle: DfEngineHandle,
    name: *const c_char,
    max_simultaneous: u32,
) -> c_int {
    if handle.is_null() || name.is_null() {
        return DF_ERR_NULL_PTR;
    }
    let name_str = match CStr::from_ptr(name).to_str() {
        Ok(s) => s,
        Err(_) => return DF_ERR_INVALID_UTF8,
    };
    let ctx = &*(handle as *const EngineContext);
    ctx.scheduler.create_or_update_queue(name_str, max_simultaneous as usize);
    DF_OK
}

/// Assigns a download job to a specific named queue.
#[no_mangle]
pub unsafe extern "C" fn df_queue_add_job(
    handle: DfEngineHandle,
    queue_name: *const c_char,
    job_id: *const c_char,
) -> c_int {
    if handle.is_null() || queue_name.is_null() || job_id.is_null() {
        return DF_ERR_NULL_PTR;
    }
    let queue_name_str = match CStr::from_ptr(queue_name).to_str() {
        Ok(s) => s,
        Err(_) => return DF_ERR_INVALID_UTF8,
    };
    let job_id_str = match CStr::from_ptr(job_id).to_str() {
        Ok(s) => s,
        Err(_) => return DF_ERR_INVALID_UTF8,
    };
    let ctx = &*(handle as *const EngineContext);
    if ctx.scheduler.add_to_queue(queue_name_str, job_id_str) {
        DF_OK
    } else {
        DF_ERR_NOT_FOUND
    }
}

/// Starts processing downloads in a named queue.
#[no_mangle]
pub unsafe extern "C" fn df_queue_start(
    handle: DfEngineHandle,
    queue_name: *const c_char,
) -> c_int {
    if handle.is_null() || queue_name.is_null() {
        return DF_ERR_NULL_PTR;
    }
    let queue_name_str = match CStr::from_ptr(queue_name).to_str() {
        Ok(s) => s,
        Err(_) => return DF_ERR_INVALID_UTF8,
    };
    let ctx = &*(handle as *const EngineContext);
    let jobs_to_start = ctx.scheduler.start_queue(queue_name_str);
    for job in jobs_to_start {
        let job_c = CString::new(job).unwrap();
        df_download_start(handle, job_c.as_ptr());
    }
    DF_OK
}

/// Pauses a named download queue.
#[no_mangle]
pub unsafe extern "C" fn df_queue_stop(
    handle: DfEngineHandle,
    queue_name: *const c_char,
) -> c_int {
    if handle.is_null() || queue_name.is_null() {
        return DF_ERR_NULL_PTR;
    }
    let queue_name_str = match CStr::from_ptr(queue_name).to_str() {
        Ok(s) => s,
        Err(_) => return DF_ERR_INVALID_UTF8,
    };
    let ctx = &*(handle as *const EngineContext);
    ctx.scheduler.stop_queue(queue_name_str);
    DF_OK
}

/// Configures schedule triggers and post-completion power actions for a queue.
#[no_mangle]
pub unsafe extern "C" fn df_queue_configure_schedule(
    handle: DfEngineHandle,
    queue_name: *const c_char,
    start_at_sec: u64,
    stop_at_sec: u64,
    power_action: c_int,
) -> c_int {
    if handle.is_null() || queue_name.is_null() {
        return DF_ERR_NULL_PTR;
    }
    let queue_name_str = match CStr::from_ptr(queue_name).to_str() {
        Ok(s) => s,
        Err(_) => return DF_ERR_INVALID_UTF8,
    };
    let action = match power_action {
        1 => PowerAction::Shutdown,
        2 => PowerAction::Sleep,
        3 => PowerAction::ExitApp,
        _ => PowerAction::None,
    };
    let start_opt = if start_at_sec > 0 { Some(start_at_sec) } else { None };
    let stop_opt = if stop_at_sec > 0 { Some(stop_at_sec) } else { None };

    let ctx = &*(handle as *const EngineContext);
    if ctx.scheduler.configure_schedule(queue_name_str, start_opt, stop_opt, action) {
        DF_OK
    } else {
        DF_ERR_NOT_FOUND
    }
}

/// Losslessly muxes separate video and audio streams using system FFmpeg.
#[no_mangle]
pub unsafe extern "C" fn df_media_mux(
    video_path: *const c_char,
    audio_path: *const c_char,
    output_path: *const c_char,
) -> c_int {
    if video_path.is_null() || audio_path.is_null() || output_path.is_null() {
        return DF_ERR_NULL_PTR;
    }
    let v_str = match CStr::from_ptr(video_path).to_str() {
        Ok(s) => s,
        Err(_) => return DF_ERR_INVALID_UTF8,
    };
    let a_str = match CStr::from_ptr(audio_path).to_str() {
        Ok(s) => s,
        Err(_) => return DF_ERR_INVALID_UTF8,
    };
    let o_str = match CStr::from_ptr(output_path).to_str() {
        Ok(s) => s,
        Err(_) => return DF_ERR_INVALID_UTF8,
    };

    match mux_video_and_audio(Path::new(v_str), Path::new(a_str), Path::new(o_str)) {
        Ok(()) => DF_OK,
        Err(_) => DF_ERR_ENGINE,
    }
}

/// Extracts audio track from video and encodes to high-quality MP3.
#[no_mangle]
pub unsafe extern "C" fn df_media_extract_audio(
    input_path: *const c_char,
    output_path: *const c_char,
) -> c_int {
    if input_path.is_null() || output_path.is_null() {
        return DF_ERR_NULL_PTR;
    }
    let in_str = match CStr::from_ptr(input_path).to_str() {
        Ok(s) => s,
        Err(_) => return DF_ERR_INVALID_UTF8,
    };
    let out_str = match CStr::from_ptr(output_path).to_str() {
        Ok(s) => s,
        Err(_) => return DF_ERR_INVALID_UTF8,
    };

    match extract_audio_to_mp3(Path::new(in_str), Path::new(out_str)) {
        Ok(()) => DF_OK,
        Err(_) => DF_ERR_ENGINE,
    }
}

// --- Site Credential C-ABI Types & Functions ---

#[repr(C)]
pub struct DfSiteCredential {
    pub pattern: *mut c_char,
    pub username: *mut c_char,
    pub password: *mut c_char,
    pub custom_headers_json: *mut c_char,
}

/// Saves or updates a site login credential in SQLite.
#[no_mangle]
pub unsafe extern "C" fn df_site_credential_save(
    handle: DfEngineHandle,
    pattern: *const c_char,
    username: *const c_char,
    password: *const c_char,
    custom_headers_json: *const c_char,
) -> c_int {
    if handle.is_null() || pattern.is_null() || username.is_null() || password.is_null() {
        return DF_ERR_NULL_PTR;
    }
    let ctx = &*(handle as *const EngineContext);

    let pat_str = match CStr::from_ptr(pattern).to_str() {
        Ok(s) => s,
        Err(_) => return DF_ERR_INVALID_UTF8,
    };
    let user_str = match CStr::from_ptr(username).to_str() {
        Ok(s) => s,
        Err(_) => return DF_ERR_INVALID_UTF8,
    };
    let pass_str = match CStr::from_ptr(password).to_str() {
        Ok(s) => s,
        Err(_) => return DF_ERR_INVALID_UTF8,
    };
    let headers_json_opt = if !custom_headers_json.is_null() {
        match CStr::from_ptr(custom_headers_json).to_str() {
            Ok(s) => Some(s.to_string()),
            Err(_) => return DF_ERR_INVALID_UTF8,
        }
    } else {
        None
    };

    let cred = SiteCredential {
        pattern: pat_str.to_string(),
        username: user_str.to_string(),
        password: pass_str.to_string(),
        custom_headers_json: headers_json_opt,
    };

    let storage = ctx.storage.lock().unwrap();
    match storage.save_site_credential(&cred) {
        Ok(()) => DF_OK,
        Err(_) => DF_ERR_ENGINE,
    }
}

/// Retrieves credentials matching a specific hostname (exact or wildcard).
#[no_mangle]
pub unsafe extern "C" fn df_site_credential_get(
    handle: DfEngineHandle,
    host: *const c_char,
    out_cred: *mut DfSiteCredential,
) -> c_int {
    if handle.is_null() || host.is_null() || out_cred.is_null() {
        return DF_ERR_NULL_PTR;
    }
    let ctx = &*(handle as *const EngineContext);

    let host_str = match CStr::from_ptr(host).to_str() {
        Ok(s) => s,
        Err(_) => return DF_ERR_INVALID_UTF8,
    };

    let storage = ctx.storage.lock().unwrap();
    match storage.find_credential_for_host(host_str) {
        Ok(Some(cred)) => {
            let pat = CString::new(cred.pattern).unwrap_or_default().into_raw();
            let user = CString::new(cred.username).unwrap_or_default().into_raw();
            let pass = CString::new(cred.password).unwrap_or_default().into_raw();
            let headers = cred
                .custom_headers_json
                .map(|h| CString::new(h).unwrap_or_default().into_raw())
                .unwrap_or(std::ptr::null_mut());

            (*out_cred).pattern = pat;
            (*out_cred).username = user;
            (*out_cred).password = pass;
            (*out_cred).custom_headers_json = headers;
            DF_OK
        }
        Ok(None) => DF_ERR_NOT_FOUND,
        Err(_) => DF_ERR_ENGINE,
    }
}

/// Deletes a site login credential by pattern.
#[no_mangle]
pub unsafe extern "C" fn df_site_credential_delete(
    handle: DfEngineHandle,
    pattern: *const c_char,
) -> c_int {
    if handle.is_null() || pattern.is_null() {
        return DF_ERR_NULL_PTR;
    }
    let ctx = &*(handle as *const EngineContext);

    let pat_str = match CStr::from_ptr(pattern).to_str() {
        Ok(s) => s,
        Err(_) => return DF_ERR_INVALID_UTF8,
    };

    let storage = ctx.storage.lock().unwrap();
    match storage.delete_site_credential(pat_str) {
        Ok(true) => DF_OK,
        Ok(false) => DF_ERR_NOT_FOUND,
        Err(_) => DF_ERR_ENGINE,
    }
}

/// Frees strings allocated inside a DfSiteCredential.
#[no_mangle]
pub unsafe extern "C" fn df_site_credential_free(cred: *mut DfSiteCredential) {
    if !cred.is_null() {
        if !(*cred).pattern.is_null() {
            let _ = CString::from_raw((*cred).pattern);
            (*cred).pattern = std::ptr::null_mut();
        }
        if !(*cred).username.is_null() {
            let _ = CString::from_raw((*cred).username);
            (*cred).username = std::ptr::null_mut();
        }
        if !(*cred).password.is_null() {
            let _ = CString::from_raw((*cred).password);
            (*cred).password = std::ptr::null_mut();
        }
        if !(*cred).custom_headers_json.is_null() {
            let _ = CString::from_raw((*cred).custom_headers_json);
            (*cred).custom_headers_json = std::ptr::null_mut();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CStr;

    #[test]
    fn test_version_export() {
        let v_ptr = df_version();
        assert!(!v_ptr.is_null());
        let version_str = unsafe { CStr::from_ptr(v_ptr).to_str().unwrap() };
        assert_eq!(version_str, "0.1.0");
    }

    #[test]
    fn test_engine_lifecycle_c_abi() {
        let parts_dir = CString::new(std::env::temp_dir().join("df_ffi_test").to_str().unwrap()).unwrap();
        unsafe {
            let handle = df_engine_create(parts_dir.as_ptr());
            assert!(!handle.is_null());

            let mut out_job_id = [0 as c_char; 64];
            let url = CString::new("https://example.com/file.zip").unwrap();
            let dest_dir = CString::new(std::env::temp_dir().to_str().unwrap()).unwrap();

            // Note: probe will fail on mock, but function pointer and parameter passing must succeed
            let rc = df_download_add(
                handle,
                url.as_ptr(),
                std::ptr::null(),
                dest_dir.as_ptr(),
                4,
                out_job_id.as_mut_ptr(),
                64,
            );
            // Even if network probe fails in unit test without network, it handles it safely
            assert!(rc == DF_OK || rc == DF_ERR_ENGINE);

            df_engine_destroy(handle);
        }
    }

    #[test]
    fn test_queue_scheduler_c_abi() {
        let parts_dir = CString::new(std::env::temp_dir().join("df_ffi_q_test").to_str().unwrap()).unwrap();
        unsafe {
            let handle = df_engine_create(parts_dir.as_ptr());
            assert!(!handle.is_null());

            let q_name = CString::new("Night Batch").unwrap();
            let job_id = CString::new("job-uuid-1234").unwrap();

            // Create queue
            let rc = df_queue_create(handle, q_name.as_ptr(), 2);
            assert_eq!(rc, DF_OK);

            // Add job to queue
            let rc = df_queue_add_job(handle, q_name.as_ptr(), job_id.as_ptr());
            assert_eq!(rc, DF_OK);

            // Configure schedule with shutdown
            let rc = df_queue_configure_schedule(handle, q_name.as_ptr(), 3600, 7200, 1 /* DF_POWER_SHUTDOWN */);
            assert_eq!(rc, DF_OK);

            // Stop queue
            let rc = df_queue_stop(handle, q_name.as_ptr());
            assert_eq!(rc, DF_OK);

            df_engine_destroy(handle);
        }
    }

    #[test]
    fn test_site_manager_c_abi() {
        let parts_dir = CString::new(std::env::temp_dir().join("df_ffi_site_test").to_str().unwrap()).unwrap();
        unsafe {
            let handle = df_engine_create(parts_dir.as_ptr());
            assert!(!handle.is_null());

            let pattern = CString::new("members.premiumfiles.com").unwrap();
            let username = CString::new("poweruser").unwrap();
            let password = CString::new("hunter2").unwrap();
            let headers = CString::new(r#"{"Cookie":"sess=abc"}"#).unwrap();

            // 1. Save credential
            let rc = df_site_credential_save(
                handle,
                pattern.as_ptr(),
                username.as_ptr(),
                password.as_ptr(),
                headers.as_ptr(),
            );
            assert_eq!(rc, DF_OK);

            // 2. Get credential
            let host = CString::new("members.premiumfiles.com").unwrap();
            let mut out_cred = DfSiteCredential {
                pattern: std::ptr::null_mut(),
                username: std::ptr::null_mut(),
                password: std::ptr::null_mut(),
                custom_headers_json: std::ptr::null_mut(),
            };
            let rc_get = df_site_credential_get(handle, host.as_ptr(), &mut out_cred);
            assert_eq!(rc_get, DF_OK);
            assert!(!out_cred.username.is_null());
            let fetched_user = CStr::from_ptr(out_cred.username).to_str().unwrap();
            assert_eq!(fetched_user, "poweruser");

            df_site_credential_free(&mut out_cred);

            // 3. Delete credential
            let rc_del = df_site_credential_delete(handle, pattern.as_ptr());
            assert_eq!(rc_del, DF_OK);

            // 4. Verify not found
            let rc_not_found = df_site_credential_get(handle, host.as_ptr(), &mut out_cred);
            assert_eq!(rc_not_found, DF_ERR_NOT_FOUND);

            df_engine_destroy(handle);
        }
    }
}
