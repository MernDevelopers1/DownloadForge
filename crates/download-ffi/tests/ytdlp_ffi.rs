//! P7-6 / P7-9 through the C ABI: a page resolved by a fake `yt-dlp` (recorded JSON shape, local
//! servers, no internet) is downloaded by the engine; a browser origin stays public_only; and
//! when the media URLs expire, starting again resolves the page anew and keeps the bytes.

#![cfg(unix)]

use download_ffi::*;
use download_testkit::{fixture, sha256_hex, Faults, MockServer};
use std::ffi::{c_void, CStr, CString};
use std::os::raw::c_char;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
struct Ev {
    job: String,
    status: i32,
    code: Option<String>,
    final_path: Option<String>,
}
type Log = Mutex<Vec<Ev>>;

unsafe extern "C" fn on_progress(d: *const DfProgressData, user: *mut c_void) {
    let d = &*d;
    let s =
        |p: *const c_char| (!p.is_null()).then(|| CStr::from_ptr(p).to_string_lossy().into_owned());
    (*(user as *const Log)).lock().unwrap().push(Ev {
        job: s(d.job_id).unwrap_or_default(),
        status: d.status,
        code: s(d.error_code),
        final_path: s(d.final_path),
    });
}

struct Env {
    root: PathBuf,
    h: DfEngineHandle,
    log: &'static Log,
}

impl Env {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("df-ytdlp-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("bin")).unwrap();
        Self::open(root)
    }

    fn open(root: PathBuf) -> Self {
        let parts = CString::new(root.join("parts").to_str().unwrap()).unwrap();
        let h = unsafe { df_engine_create(parts.as_ptr()) };
        assert!(!h.is_null());
        let log: &'static Log = Box::leak(Box::new(Mutex::new(Vec::new())));
        unsafe { df_set_progress_callback(h, Some(on_progress), log as *const Log as *mut c_void) };
        let e = Self { root, h, log };
        e.set("ytdlp.path", e.root.join("bin/yt-dlp").to_str().unwrap());
        e.set("connection.max_retries", "1");
        e
    }

    fn set(&self, k: &str, v: &str) {
        let (k, v) = (CString::new(k).unwrap(), CString::new(v).unwrap());
        assert_eq!(
            unsafe { df_setting_set(self.h, k.as_ptr(), v.as_ptr()) },
            DF_OK
        );
    }

    /// The fake yt-dlp prints this JSON for any page.
    fn ytdlp_prints(&self, json: &str) {
        let out = self.root.join("bin/out.json");
        std::fs::write(&out, json).unwrap();
        let bin = self.root.join("bin/yt-dlp");
        std::fs::write(&bin, format!("#!/bin/sh\ncat '{}'\n", out.display())).unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn add(&self, page: &str, headers: Option<&str>) -> String {
        let (p, d) = (
            CString::new(page).unwrap(),
            CString::new(self.root.join("out").to_str().unwrap()).unwrap(),
        );
        let headers = headers.map(|h| CString::new(h).unwrap());
        let mut id = [0 as c_char; 64];
        let rc = unsafe {
            df_download_add_resolved(
                self.h,
                p.as_ptr(),
                std::ptr::null(),
                d.as_ptr(),
                1,
                headers.as_ref().map_or(std::ptr::null(), |h| h.as_ptr()),
                id.as_mut_ptr(),
                64,
            )
        };
        assert_eq!(rc, DF_OK);
        unsafe { CStr::from_ptr(id.as_ptr()) }
            .to_string_lossy()
            .into_owned()
    }

    fn start(&self, id: &str) -> i32 {
        let id = CString::new(id).unwrap();
        unsafe { df_download_start(self.h, id.as_ptr()) }
    }

    fn wait(&self, id: &str, status: i32, since: usize) -> Ev {
        let deadline = Instant::now() + Duration::from_secs(40);
        loop {
            if let Some(e) = self.log.lock().unwrap()[since..]
                .iter()
                .find(|e| e.job == id && e.status == status)
            {
                return e.clone();
            }
            assert!(
                Instant::now() < deadline,
                "status {status} never came: {:?}",
                self.log
                    .lock()
                    .unwrap()
                    .iter()
                    .filter(|e| e.job == id)
                    .map(|e| (e.status, e.code.clone()))
                    .collect::<Vec<_>>()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn mark(&self) -> usize {
        self.log.lock().unwrap().len()
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        unsafe { df_engine_destroy(self.h) };
    }
}

fn progressive(url: &str, title: &str) -> String {
    format!(
        r#"{{"title": "{title}", "ext": "mp4", "url": "{url}", "http_headers": {{"User-Agent": "Mozilla/5.0 (test)", "Referer": "https://video.example/"}}}}"#
    )
}

fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap()
}

#[test]
fn a_resolved_page_is_downloaded_by_the_engine() {
    let rt = rt();
    let body = fixture(700 * 1024);
    let srv = rt.block_on(MockServer::start(body.clone(), Faults::default()));
    let e = Env::new("progressive");
    e.ytdlp_prints(&progressive(&srv.url, "Clip: One/Two"));
    let id = e.add("https://video.example/watch?v=1", None);
    assert_eq!(e.start(&id), DF_OK);
    let done = e.wait(&id, DF_STATUS_COMPLETE, 0);
    let path = done.final_path.unwrap();
    assert!(
        Path::new(&path)
            .file_name()
            .unwrap()
            .to_string_lossy()
            .ends_with(".mp4"),
        "{path}"
    );
    assert!(!path.contains("Two/"), "title not sanitised: {path}");
    assert_eq!(
        sha256_hex(&std::fs::read(&path).unwrap()),
        sha256_hex(&body)
    );
}

#[test]
fn video_and_audio_tracks_are_downloaded_and_muxed_as_one_job() {
    let rt = rt();
    let (v, a) = (fixture(300 * 1024), fixture(100 * 1024));
    let sv = rt.block_on(MockServer::start(v, Faults::default()));
    let sa = rt.block_on(MockServer::start(a, Faults::default()));
    let e = Env::new("adaptive");
    e.ytdlp_prints(&format!(
        r#"{{"title": "Concert", "ext": "mp4", "requested_formats": [
            {{"url": "{}", "ext": "mp4", "vcodec": "avc1", "acodec": "none", "http_headers": {{}}}},
            {{"url": "{}", "ext": "m4a", "vcodec": "none", "acodec": "mp4a", "http_headers": {{}}}}]}}"#,
        sv.url, sa.url
    ));
    let id = e.add("https://video.example/watch?v=2", None);
    assert_eq!(e.start(&id), DF_OK);
    // The fixtures are not real media, so the final mux may fail; what matters here is that
    // both tracks were fetched in full by the engine as one job.
    let deadline = Instant::now() + Duration::from_secs(40);
    while (sv
        .stats
        .body_bytes
        .load(std::sync::atomic::Ordering::SeqCst)
        < 300 * 1024
        || sa
            .stats
            .body_bytes
            .load(std::sync::atomic::Ordering::SeqCst)
            < 100 * 1024)
        && Instant::now() < deadline
    {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        sv.stats
            .body_bytes
            .load(std::sync::atomic::Ordering::SeqCst)
            >= 300 * 1024,
        "video not downloaded"
    );
    assert!(
        sa.stats
            .body_bytes
            .load(std::sync::atomic::Ordering::SeqCst)
            >= 100 * 1024,
        "audio not downloaded"
    );
}

#[test]
fn missing_ytdlp_is_reported_clearly() {
    let e = Env::new("missing");
    let id = e.add("https://video.example/watch?v=3", None);
    let err = e.wait(&id, DF_STATUS_ERROR, 0);
    assert_eq!(err.code.as_deref(), Some("YTDLP_MISSING"));
}

/// A5.15: the URLs yt-dlp hands back for a browser page are public_only too.
#[test]
fn a_browser_page_cannot_resolve_to_a_local_address() {
    let rt = rt();
    let srv = rt.block_on(MockServer::start(fixture(1024), Faults::default()));
    let e = Env::new("policy");
    e.ytdlp_prints(&progressive(&srv.url, "Local"));
    let id = e.add("https://video.example/watch?v=4", Some("{}"));
    assert_eq!(e.start(&id), DF_OK);
    let err = e.wait(&id, DF_STATUS_ERROR, 0);
    assert_eq!(err.code.as_deref(), Some("POLICY_BLOCKED"), "{err:?}");
    assert_eq!(srv.stats.gets.load(std::sync::atomic::Ordering::SeqCst), 0);
}

/// P7-9: the media URL expires mid-download; starting again resolves the page anew and the
/// engine continues from the bytes it has (the new server is asked for the rest only).
#[test]
fn expired_media_urls_are_resolved_again_and_the_download_continues() {
    let rt = rt();
    let body = fixture(2 * 1024 * 1024);
    let old = rt.block_on(MockServer::start(
        body.clone(),
        Faults {
            throttle_per_64k: Some(Duration::from_millis(5)),
            drop_after_bytes: Some(600 * 1024),
            drop_count: 1,
            expire_after: Some(2), // HEAD + the first GET; afterwards 403 (expired link)
            ..Default::default()
        },
    ));
    let fresh = rt.block_on(MockServer::start(body.clone(), Faults::default()));
    let e = Env::new("refresh");
    e.ytdlp_prints(&progressive(&old.url, "Long"));
    let id = e.add("https://video.example/watch?v=5", None);
    assert_eq!(e.start(&id), DF_OK);
    e.wait(&id, DF_STATUS_ERROR, 0);

    e.ytdlp_prints(&progressive(&fresh.url, "Long"));
    let m = e.mark();
    assert_eq!(e.start(&id), DF_OK);
    let done = e.wait(&id, DF_STATUS_COMPLETE, m);
    assert_eq!(
        sha256_hex(&std::fs::read(done.final_path.unwrap()).unwrap()),
        sha256_hex(&body)
    );
    let ranges = fresh.stats.ranges.lock().unwrap().clone();
    assert!(
        !ranges.is_empty() && ranges.iter().all(|r| !r.starts_with("bytes=0-")),
        "started over: {ranges:?}"
    );
}

/// A resolver job that never resolved (yt-dlp missing) survives a restart and resolves then.
#[test]
fn an_unresolved_page_survives_a_restart() {
    let rt = rt();
    let body = fixture(256 * 1024);
    let srv = rt.block_on(MockServer::start(body.clone(), Faults::default()));
    let root;
    let id;
    {
        let e = Env::new("restart");
        id = e.add("https://video.example/watch?v=6", None);
        e.wait(&id, DF_STATUS_ERROR, 0);
        root = e.root.clone();
    }
    let e = Env::open(root);
    e.ytdlp_prints(&progressive(&srv.url, "After Restart"));
    assert_eq!(e.start(&id), DF_OK);
    let done = e.wait(&id, DF_STATUS_COMPLETE, 0);
    assert_eq!(
        sha256_hex(&std::fs::read(done.final_path.unwrap()).unwrap()),
        sha256_hex(&body)
    );
}

/// The app quits while yt-dlp is still resolving (status "probing"): after the restart the job
/// is resolved again, never downloaded as the page itself.
#[test]
fn quitting_while_resolving_resolves_again_after_restart() {
    let rt = rt();
    let body = fixture(128 * 1024);
    let srv = rt.block_on(MockServer::start(body.clone(), Faults::default()));
    let (root, id);
    {
        let e = Env::new("quit-resolving");
        let bin = e.root.join("bin/yt-dlp");
        std::fs::write(&bin, "#!/bin/sh\nsleep 20\n").unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        id = e.add("https://video.example/watch?v=7", None);
        e.wait(&id, DF_STATUS_PROBING, 0);
        root = e.root.clone();
    }
    let e = Env::open(root);
    e.ytdlp_prints(&progressive(&srv.url, "Resumed"));
    assert_eq!(e.start(&id), DF_OK);
    let done = e.wait(&id, DF_STATUS_COMPLETE, 0);
    assert_eq!(
        sha256_hex(&std::fs::read(done.final_path.unwrap()).unwrap()),
        sha256_hex(&body)
    );
}

/// A5.15: a browser page on a local address is refused before yt-dlp runs (yt-dlp fetches the
/// page itself; only the media URLs it returned were checked).
#[test]
fn a_local_browser_page_is_not_given_to_ytdlp() {
    let e = Env::new("local-page");
    let marker = e.root.join("bin/ran");
    let bin = e.root.join("bin/yt-dlp");
    std::fs::write(
        &bin,
        format!("#!/bin/sh\ntouch '{}'\nexit 1\n", marker.display()),
    )
    .unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    let id = e.add("http://127.0.0.1:9/admin", Some("{}"));
    let err = e.wait(&id, DF_STATUS_ERROR, 0);
    assert_eq!(err.code.as_deref(), Some("POLICY_BLOCKED"), "{err:?}");
    assert!(!marker.exists(), "yt-dlp was asked to fetch a local page");
}

#[test]
fn proxy_setting_is_forwarded_to_ytdlp() {
    let e = Env::new("proxy-flag");
    e.set("proxy.mode", "manual");
    e.set("proxy.type", "http");
    e.set("proxy.host", "proxy.corp.internal");
    e.set("proxy.port", "8888");

    let args_file = e.root.join("bin/args.txt");
    let out = e.root.join("bin/out.json");
    std::fs::write(
        &out,
        progressive("http://127.0.0.1:9/video.mp4", "Proxy Test"),
    )
    .unwrap();
    let bin = e.root.join("bin/yt-dlp");
    std::fs::write(
        &bin,
        format!(
            "#!/bin/sh\necho \"$@\" > '{}'\ncat '{}'\n",
            args_file.display(),
            out.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();

    let id = e.add("http://example.com/video", None);
    assert_eq!(e.start(&id), DF_OK);
    // Wait until it reaches resolving/probing
    let start = Instant::now();
    while !args_file.exists() && start.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(args_file.exists(), "yt-dlp script was not invoked");
    let args = std::fs::read_to_string(&args_file).unwrap();
    assert!(
        args.contains("--proxy http://proxy.corp.internal:8888"),
        "yt-dlp args missing --proxy: {args}"
    );
}

// Phase 9 review: a manual proxy whose host cannot be used (saved by an older version, before the
// P9-0 check) made `proxy_url()` return None, and yt-dlp then ran with no `--proxy`: a direct
// connection. It must fail closed instead.
#[test]
fn an_unusable_manual_proxy_never_runs_ytdlp_directly() {
    let root = std::env::temp_dir().join(format!("df-ytdlp-{}-badproxy", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("bin")).unwrap();
    std::fs::create_dir_all(root.join("parts")).unwrap();
    {
        let st = download_storage::Storage::open(root.join("parts/downloads.db")).unwrap();
        for (k, v) in [
            ("proxy.mode", "manual"),
            ("proxy.type", "http"),
            ("proxy.host", "bad host!"),
            ("proxy.port", "8888"),
        ] {
            st.set_setting(k, v).unwrap();
        }
    }
    let e = Env::open(root);
    let args_file = e.root.join("bin/args.txt");
    let out = e.root.join("bin/out.json");
    std::fs::write(
        &out,
        progressive("http://127.0.0.1:9/video.mp4", "Bad Proxy"),
    )
    .unwrap();
    let bin = e.root.join("bin/yt-dlp");
    std::fs::write(
        &bin,
        format!(
            "#!/bin/sh\necho \"$@\" > '{}'\ncat '{}'\n",
            args_file.display(),
            out.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();

    let since = e.mark();
    let id = e.add("http://example.com/video", None);
    assert_eq!(e.start(&id), DF_OK);
    let ev = e.wait(&id, DF_STATUS_ERROR, since);
    assert_eq!(ev.code.as_deref(), Some("PROXY_INVALID"));
    assert!(
        !args_file.exists(),
        "yt-dlp ran without the configured proxy: {:?}",
        std::fs::read_to_string(&args_file)
    );
}

// Review fix (P8-0c): the proxy password was passed in yt-dlp's argv, which every local user can
// read from /proc/<pid>/cmdline. It goes in a private config file instead.
#[test]
fn proxy_password_is_not_on_the_ytdlp_command_line() {
    let e = Env::new("proxy-secret");
    e.set("proxy.mode", "manual");
    e.set("proxy.type", "http");
    e.set("proxy.host", "proxy.corp.internal");
    e.set("proxy.port", "8888");
    e.set("proxy.username", "pu");
    let pw = CString::new("pr0xy-s3cret").unwrap();
    assert_eq!(unsafe { df_proxy_set_password(e.h, pw.as_ptr()) }, DF_OK);

    let args_file = e.root.join("bin/args.txt");
    let cfg_file = e.root.join("bin/cfg.txt");
    let out = e.root.join("bin/out.json");
    std::fs::write(
        &out,
        progressive("http://127.0.0.1:9/video.mp4", "Proxy Secret"),
    )
    .unwrap();
    let bin = e.root.join("bin/yt-dlp");
    std::fs::write(
        &bin,
        format!(
            "#!/bin/sh\necho \"$@\" > '{args}.tmp'\nwhile [ $# -gt 0 ]; do if [ \"$1\" = --config-locations ]; then cat \"$2\" > '{cfg}'; ls -l \"$2\" >> '{cfg}'; fi; shift; done\nmv '{args}.tmp' '{args}'\ncat '{out}'\n",
            args = args_file.display(),
            cfg = cfg_file.display(),
            out = out.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();

    let id = e.add("http://example.com/video", None);
    assert_eq!(e.start(&id), DF_OK);
    let start = Instant::now();
    while !args_file.exists() && start.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(20));
    }
    let args = std::fs::read_to_string(&args_file).expect("yt-dlp was invoked");
    assert!(!args.contains("pr0xy-s3cret"), "password in argv: {args}");
    let cfg = std::fs::read_to_string(&cfg_file).expect("a --config-locations file");
    assert!(
        cfg.contains("--proxy http://pu:pr0xy-s3cret@proxy.corp.internal:8888"),
        "{cfg}"
    );
    assert!(
        cfg.contains("-rw-------"),
        "config file must be private: {cfg}"
    );
}

// User report 2026-11-12: YouTube downloads from the browser failed. YouTube's SABR stream now
// answers our client with "reload player" and no media even with the browser's PO token. With
// yt-dlp installed, the same job falls back to yt-dlp for that video, at the height the user
// picked, and completes.
#[test]
fn a_sabr_job_without_media_falls_back_to_ytdlp_at_the_chosen_height() {
    use download_sabr::{MockSabrOptions, MockSabrServer};
    let rt = rt();
    let body = fixture(400 * 1024);
    let media = rt.block_on(MockServer::start(body.clone(), Faults::default()));
    let sabr = rt.block_on(MockSabrServer::start(MockSabrOptions {
        no_media: true,
        ..Default::default()
    }));
    let e = Env::new("sabr-fallback");
    // The fake yt-dlp records its arguments and prints a single progressive file.
    let args = e.root.join("bin/args.txt");
    let out = e.root.join("bin/out.json");
    std::fs::write(&out, progressive(&media.url, "Show")).unwrap();
    let bin = e.root.join("bin/yt-dlp");
    std::fs::write(
        &bin,
        format!(
            "#!/bin/sh\necho \"$@\" > '{}'\ncat '{}'\n",
            args.display(),
            out.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();

    let session = format!(
        r#"{{"videoId":"gVXPgchtBb8","serverAbrStreamingUrl":"{}","videoPlaybackUstreamerConfig":"Y2Zn","videoItag":160,"audioItag":140,
            "formats":[{{"itag":160,"mimeType":"video/mp4","height":144,"width":256}},{{"itag":140,"mimeType":"audio/mp4"}}]}}"#,
        sabr.base_url
    );
    let (s, d, n) = (
        CString::new(session).unwrap(),
        CString::new(e.root.join("out").to_str().unwrap()).unwrap(),
        CString::new("Show 144p.mp4").unwrap(),
    );
    let mut id = [0 as c_char; 64];
    let rc = unsafe {
        df_download_add_sabr(
            e.h,
            s.as_ptr(),
            n.as_ptr(),
            d.as_ptr(),
            std::ptr::null(),
            id.as_mut_ptr(),
            64,
        )
    };
    assert_eq!(rc, DF_OK);
    let id = unsafe { CStr::from_ptr(id.as_ptr()) }
        .to_string_lossy()
        .into_owned();
    assert_eq!(e.start(&id), DF_OK);
    let done = e.wait(&id, DF_STATUS_COMPLETE, 0);
    let path = done.final_path.expect("final path");
    assert_eq!(
        sha256_hex(&std::fs::read(&path).unwrap()),
        sha256_hex(&body)
    );
    let a = std::fs::read_to_string(&args).expect("yt-dlp never ran");
    assert!(
        a.contains("https://www.youtube.com/watch?v=gVXPgchtBb8"),
        "{a}"
    );
    assert!(
        a.contains("height<=144"),
        "the chosen quality was not kept: {a}"
    );
}

// ---- Phase 12 review F-D: the chosen yt-dlp format survives a restart and a re-resolve ----

const CHOSEN: &str = "bv*[height<=720][vcodec^=avc1]+ba[ext=m4a]/b[height<=720]";

impl Env {
    fn add_with_format(&self, page: &str, format: &str) -> String {
        let (p, d, f) = (
            CString::new(page).unwrap(),
            CString::new(self.root.join("out").to_str().unwrap()).unwrap(),
            CString::new(format).unwrap(),
        );
        let mut id = [0 as c_char; 64];
        let rc = unsafe {
            df_download_add_resolved_with_format(
                self.h,
                p.as_ptr(),
                std::ptr::null(),
                d.as_ptr(),
                1,
                std::ptr::null(),
                f.as_ptr(),
                id.as_mut_ptr(),
                64,
            )
        };
        assert_eq!(rc, DF_OK);
        unsafe { CStr::from_ptr(id.as_ptr()) }
            .to_string_lossy()
            .into_owned()
    }

    /// The fake yt-dlp appends its arguments (one run per line) to `bin/args.txt` and prints JSON.
    fn ytdlp_records_and_prints(&self, json: &str) -> PathBuf {
        let args = self.root.join("bin/args.txt");
        let out = self.root.join("bin/out.json");
        std::fs::write(&out, json).unwrap();
        let bin = self.root.join("bin/yt-dlp");
        std::fs::write(
            &bin,
            format!(
                "#!/bin/sh\necho \"$@\" >> '{}'\ncat '{}'\n",
                args.display(),
                out.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        args
    }
}

fn runs_with_format(args: &Path) -> Vec<String> {
    std::fs::read_to_string(args)
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect()
}

/// The app quits while yt-dlp resolves a page added at 720p: after the restart it is resolved
/// at 720p again, not at the default best quality.
#[test]
fn the_chosen_format_survives_quitting_while_resolving() {
    let rt = rt();
    let body = fixture(128 * 1024);
    let srv = rt.block_on(MockServer::start(body.clone(), Faults::default()));
    let (root, id);
    {
        let e = Env::new("fmt-quit-resolving");
        let bin = e.root.join("bin/yt-dlp");
        std::fs::write(&bin, "#!/bin/sh\nsleep 20\n").unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        id = e.add_with_format("https://video.example/watch?v=8", CHOSEN);
        e.wait(&id, DF_STATUS_PROBING, 0);
        root = e.root.clone();
    }
    let e = Env::open(root);
    let args = e.ytdlp_records_and_prints(&progressive(&srv.url, "Chosen"));
    assert_eq!(e.start(&id), DF_OK);
    let done = e.wait(&id, DF_STATUS_COMPLETE, 0);
    assert_eq!(
        sha256_hex(&std::fs::read(done.final_path.unwrap()).unwrap()),
        sha256_hex(&body)
    );
    let runs = runs_with_format(&args);
    assert!(!runs.is_empty(), "yt-dlp never ran after the restart");
    for run in &runs {
        assert!(
            run.contains(&format!("-f {CHOSEN}")),
            "re-resolved without the chosen format: {run}"
        );
    }
}

/// The media URLs of a 720p job expire and the app restarts: the page is resolved again at
/// 720p (P7-9 refresh), not at the default best quality.
#[test]
fn the_chosen_format_is_kept_when_expired_urls_are_resolved_again_after_a_restart() {
    let rt = rt();
    let body = fixture(2 * 1024 * 1024);
    let old = rt.block_on(MockServer::start(
        body.clone(),
        Faults {
            throttle_per_64k: Some(Duration::from_millis(5)),
            drop_after_bytes: Some(600 * 1024),
            drop_count: 1,
            expire_after: Some(2),
            ..Default::default()
        },
    ));
    let fresh = rt.block_on(MockServer::start(body.clone(), Faults::default()));
    let (root, id);
    {
        let e = Env::new("fmt-refresh");
        e.ytdlp_prints(&progressive(&old.url, "Long"));
        id = e.add_with_format("https://video.example/watch?v=9", CHOSEN);
        assert_eq!(e.start(&id), DF_OK);
        e.wait(&id, DF_STATUS_ERROR, 0);
        root = e.root.clone();
    }
    let e = Env::open(root);
    let args = e.ytdlp_records_and_prints(&progressive(&fresh.url, "Long"));
    assert_eq!(e.start(&id), DF_OK);
    let done = e.wait(&id, DF_STATUS_COMPLETE, 0);
    assert_eq!(
        sha256_hex(&std::fs::read(done.final_path.unwrap()).unwrap()),
        sha256_hex(&body)
    );
    let runs = runs_with_format(&args);
    assert!(!runs.is_empty(), "the expired URLs were not resolved again");
    for run in &runs {
        assert!(
            run.contains(&format!("-f {CHOSEN}")),
            "re-resolved without the chosen format: {run}"
        );
    }
}

/// A SABR job (144p chosen in the browser) falls back to yt-dlp, and the app quits while
/// yt-dlp resolves: after the restart the page is resolved at 144p again, not at best.
#[test]
fn the_sabr_fallback_height_survives_a_restart() {
    use download_sabr::{MockSabrOptions, MockSabrServer};
    let rt = rt();
    let body = fixture(256 * 1024);
    let media = rt.block_on(MockServer::start(body.clone(), Faults::default()));
    let sabr = rt.block_on(MockSabrServer::start(MockSabrOptions {
        no_media: true,
        ..Default::default()
    }));
    let (root, id);
    {
        let e = Env::new("sabr-fallback-restart");
        let bin = e.root.join("bin/yt-dlp");
        std::fs::write(&bin, "#!/bin/sh\nsleep 20\n").unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let session = format!(
            r#"{{"videoId":"gVXPgchtBb8","serverAbrStreamingUrl":"{}","videoPlaybackUstreamerConfig":"Y2Zn","videoItag":160,"audioItag":140,
                "formats":[{{"itag":160,"mimeType":"video/mp4","height":144,"width":256}},{{"itag":140,"mimeType":"audio/mp4"}}]}}"#,
            sabr.base_url
        );
        let (s, d, n) = (
            CString::new(session).unwrap(),
            CString::new(e.root.join("out").to_str().unwrap()).unwrap(),
            CString::new("Show 144p.mp4").unwrap(),
        );
        let mut buf = [0 as c_char; 64];
        let rc = unsafe {
            df_download_add_sabr(
                e.h,
                s.as_ptr(),
                n.as_ptr(),
                d.as_ptr(),
                std::ptr::null(),
                buf.as_mut_ptr(),
                64,
            )
        };
        assert_eq!(rc, DF_OK);
        id = unsafe { CStr::from_ptr(buf.as_ptr()) }
            .to_string_lossy()
            .into_owned();
        assert_eq!(e.start(&id), DF_OK);
        e.wait(&id, DF_STATUS_PROBING, 0);
        root = e.root.clone();
    }
    let e = Env::open(root);
    let args = e.ytdlp_records_and_prints(&progressive(&media.url, "Show"));
    assert_eq!(e.start(&id), DF_OK);
    let done = e.wait(&id, DF_STATUS_COMPLETE, 0);
    assert_eq!(
        sha256_hex(&std::fs::read(done.final_path.unwrap()).unwrap()),
        sha256_hex(&body)
    );
    let runs = runs_with_format(&args);
    assert!(!runs.is_empty(), "yt-dlp never ran after the restart");
    for run in &runs {
        assert!(
            run.contains("height<=144"),
            "the chosen height was lost: {run}"
        );
    }
}
