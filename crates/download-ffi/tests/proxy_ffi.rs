//! P7-4 end to end: the proxy settings written through `df_setting_set` (as the Options dialog
//! does) route real HTTP and FTP downloads through the proxy, and "direct" stops it.

use download_ffi::*;
use download_testkit::ftp::{FtpMockOptions, MockFtpServer};
use download_testkit::proxy::MockProxy;
use download_testkit::{fixture, sha256_hex, Faults, MockServer};
use std::collections::HashMap;
use std::ffi::{c_void, CStr, CString};
use std::os::raw::c_char;
use std::sync::atomic::Ordering;
use std::sync::Mutex;
use std::time::{Duration, Instant};

type Log = Mutex<Vec<(String, i32, Option<String>)>>;

unsafe extern "C" fn on_progress(d: *const DfProgressData, user: *mut c_void) {
    let d = &*d;
    let s =
        |p: *const c_char| (!p.is_null()).then(|| CStr::from_ptr(p).to_string_lossy().into_owned());
    (*(user as *const Log)).lock().unwrap().push((
        s(d.job_id).unwrap_or_default(),
        d.status,
        s(d.final_path),
    ));
}

fn set(h: DfEngineHandle, k: &str, v: &str) {
    let (k, v) = (CString::new(k).unwrap(), CString::new(v).unwrap());
    assert_eq!(
        unsafe { df_setting_set(h, k.as_ptr(), v.as_ptr()) },
        DF_OK,
        "setting {k:?}"
    );
}

fn download(h: DfEngineHandle, log: &Log, url: &str, out: &std::path::Path) -> String {
    let (u, d, n) = (
        CString::new(url).unwrap(),
        CString::new(out.to_str().unwrap()).unwrap(),
        CString::new("").unwrap(),
    );
    let mut id = [0 as c_char; 64];
    assert_eq!(
        unsafe {
            df_download_add(
                h,
                u.as_ptr(),
                n.as_ptr(),
                d.as_ptr(),
                2,
                id.as_mut_ptr(),
                64,
            )
        },
        DF_OK
    );
    let id = unsafe { CStr::from_ptr(id.as_ptr()) }
        .to_string_lossy()
        .into_owned();
    let cid = CString::new(id.clone()).unwrap();
    // A start during the probe is remembered and runs when the probe ends.
    assert_eq!(unsafe { df_download_start(h, cid.as_ptr()) }, DF_OK);
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if let Some(p) = log
            .lock()
            .unwrap()
            .iter()
            .find(|e| e.0 == id && e.1 == DF_STATUS_COMPLETE)
            .and_then(|e| e.2.clone())
        {
            return p;
        }
        if let Some(e) = log
            .lock()
            .unwrap()
            .iter()
            .find(|e| e.0 == id && e.1 == DF_STATUS_ERROR)
        {
            panic!("download failed: {e:?}");
        }
        assert!(Instant::now() < deadline, "download did not finish");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn proxy_settings_route_http_and_ftp_downloads() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let body = fixture(300 * 1024);
    let http = rt.block_on(MockServer::start(body.clone(), Faults::default()));
    let ftp = rt.block_on(MockFtpServer::start(FtpMockOptions {
        files: HashMap::from([("/f.bin".to_string(), body.clone())]),
        ..Default::default()
    }));
    let proxy = rt.block_on(MockProxy::socks5(None));

    let root = std::env::temp_dir().join(format!("df-proxy-ffi-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let out = root.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let parts = CString::new(root.join("parts").to_str().unwrap()).unwrap();
    let h = unsafe { df_engine_create(parts.as_ptr()) };
    assert!(!h.is_null());
    let log: &'static Log = Box::leak(Box::new(Mutex::new(Vec::new())));
    unsafe { df_set_progress_callback(h, Some(on_progress), log as *const Log as *mut c_void) };

    set(h, "proxy.mode", "manual");
    set(h, "proxy.type", "socks5");
    set(h, "proxy.host", "127.0.0.1");
    set(h, "proxy.port", &proxy.port.to_string());
    // (A proxy login with password is covered once the password lives in the keyring, P7-5.)

    let p = download(h, log, &http.url, &out.join("http"));
    assert_eq!(sha256_hex(&std::fs::read(p).unwrap()), sha256_hex(&body));
    let p = download(
        h,
        log,
        &format!("ftp://user:pass@127.0.0.1:{}/f.bin", ftp.port),
        &out.join("ftp"),
    );
    assert_eq!(sha256_hex(&std::fs::read(p).unwrap()), sha256_hex(&body));
    let targets = proxy.stats.targets.lock().unwrap().clone();
    let http_port = http
        .url
        .split(':')
        .nth(2)
        .unwrap()
        .split('/')
        .next()
        .unwrap()
        .to_string();
    assert!(
        targets
            .iter()
            .any(|t| t.ends_with(&format!(":{http_port}"))),
        "HTTP not proxied: {targets:?}"
    );
    assert!(
        targets
            .iter()
            .any(|t| t.ends_with(&format!(":{}", ftp.port))),
        "FTP not proxied: {targets:?}"
    );

    set(h, "proxy.mode", "direct");
    let before = proxy.stats.connections.load(Ordering::SeqCst);
    let p = download(h, log, &http.url, &out.join("direct"));
    assert_eq!(sha256_hex(&std::fs::read(p).unwrap()), sha256_hex(&body));
    assert_eq!(
        proxy.stats.connections.load(Ordering::SeqCst),
        before,
        "direct mode still used the proxy"
    );

    unsafe { df_engine_destroy(h) };
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn setting_invalid_proxy_host_is_rejected_with_df_err_engine() {
    let root = std::env::temp_dir().join(format!("df-proxy-invalid-{}", uuid::Uuid::new_v4()));
    let parts_c = CString::new(root.join("parts").to_str().unwrap()).unwrap();
    let h = unsafe { df_engine_create(parts_c.as_ptr()) };
    assert!(!h.is_null());

    let k = CString::new("proxy.host").unwrap();
    let invalid_host = CString::new("http://invalid:host:name/bad?path").unwrap();
    let rc = unsafe { df_setting_set(h, k.as_ptr(), invalid_host.as_ptr()) };
    assert_eq!(
        rc, DF_ERR_ENGINE,
        "invalid proxy host must be rejected when setting"
    );

    unsafe { df_engine_destroy(h) };
    let _ = std::fs::remove_dir_all(&root);
}
