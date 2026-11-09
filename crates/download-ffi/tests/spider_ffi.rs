//! Site Grabber through the FFI (P8-5): the call returns at once (A5.4), the result arrives via
//! the callback, and `public_only` is enforced by the engine.

use download_ffi::*;
use std::ffi::{CStr, CString};
use std::io::{Read, Write};
use std::os::raw::{c_char, c_int, c_void};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// A two-page local fixture site on 127.0.0.1.
fn fixture_site() -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut buf = [0u8; 2048];
            let n = stream.read(&mut buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]).to_string();
            let path = req.split_whitespace().nth(1).unwrap_or("/").to_string();
            let (status, body) = match path.as_str() {
                "/" => ("200 OK", "<a href=\"/two.html\">2</a><img src=\"/a.png\">"),
                "/two.html" => ("200 OK", "<a href=\"/b.zip\">b</a>"),
                _ => ("404 Not Found", ""),
            };
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    base
}

type Done = mpsc::Sender<(c_int, String)>;

unsafe extern "C" fn on_done(user: *mut c_void, rc: c_int, json: *const c_char) {
    let tx = Box::from_raw(user as *mut Done);
    let _ = tx.send((rc, CStr::from_ptr(json).to_string_lossy().into_owned()));
}

fn engine(name: &str) -> (DfEngineHandle, std::path::PathBuf) {
    let dir = std::env::temp_dir()
        .join("df_ffi_spider_test")
        .join(format!("{name}-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let parts = CString::new(dir.to_str().unwrap()).unwrap();
    let h = unsafe { df_engine_create(parts.as_ptr()) };
    assert!(!h.is_null());
    (h, dir)
}

fn crawl(h: DfEngineHandle, cfg: serde_json::Value) -> (Duration, mpsc::Receiver<(c_int, String)>) {
    let (tx, rx) = mpsc::channel::<(c_int, String)>();
    let user = Box::into_raw(Box::new(tx)) as *mut c_void;
    let cfg = CString::new(cfg.to_string()).unwrap();
    let t = Instant::now();
    let rc = unsafe { df_spider_crawl(h, cfg.as_ptr(), Some(on_done), user) };
    let took = t.elapsed();
    assert_eq!(rc, DF_OK);
    (took, rx)
}

#[test]
fn crawl_returns_immediately_and_reports_through_the_callback() {
    let base = fixture_site();
    let (h, dir) = engine("async");
    // Two pages with a 600 ms delay between requests: a blocking call would take > 600 ms.
    let (took, rx) = crawl(
        h,
        serde_json::json!({"start_url": base, "max_depth": 1, "crawl_delay": 600,
                           "respect_robots_txt": false, "public_only": false}),
    );
    assert!(
        took < Duration::from_millis(100),
        "df_spider_crawl blocked for {took:?}"
    );
    let (rc, json) = rx.recv_timeout(Duration::from_secs(10)).expect("callback");
    assert_eq!(rc, DF_OK, "{json}");
    let files: Vec<serde_json::Value> = serde_json::from_str(&json).unwrap();
    let mut urls: Vec<String> = files
        .iter()
        .map(|f| f["url"].as_str().unwrap().to_string())
        .collect();
    urls.sort();
    assert_eq!(urls, vec![format!("{base}/a.png"), format!("{base}/b.zip")]);
    unsafe { df_engine_destroy(h) };
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn public_only_crawl_of_a_loopback_site_is_refused() {
    let base = fixture_site();
    let (h, dir) = engine("policy");
    let (_, rx) = crawl(
        h,
        serde_json::json!({"start_url": base, "public_only": true}),
    );
    let (rc, json) = rx.recv_timeout(Duration::from_secs(10)).expect("callback");
    assert_eq!(rc, DF_ERR_ENGINE);
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(v["error_code"], "POLICY_BLOCKED", "{json}");
    unsafe { df_engine_destroy(h) };
    let _ = std::fs::remove_dir_all(dir);
}
