//! P7-5: Site Manager and proxy passwords live in the OS keyring, never in SQLite. These tests
//! run with DOWNLOADFORGE_SECRET_STORE=memory (.cargo/config.toml), the same process-wide store a
//! real keyring would be across engine restarts, and inspect the raw database files.

use download_ffi::*;
use download_storage::secrets::{site_key, MemoryStore, SecretStore, PROXY_KEY};
use download_testkit::proxy::MockProxy;
use download_testkit::{fixture, sha256_hex, Faults, MockServer};
use std::ffi::{c_void, CStr, CString};
use std::os::raw::c_char;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

fn root(name: &str) -> PathBuf {
    let r = std::env::temp_dir().join(format!("df-secrets-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&r);
    std::fs::create_dir_all(r.join("parts")).unwrap();
    r
}

fn engine(root: &Path) -> DfEngineHandle {
    assert_eq!(
        std::env::var("DOWNLOADFORGE_SECRET_STORE").as_deref(),
        Ok("memory"),
        "tests must not use the real keyring"
    );
    let parts = CString::new(root.join("parts").to_str().unwrap()).unwrap();
    let h = unsafe { df_engine_create(parts.as_ptr()) };
    assert!(!h.is_null());
    h
}

/// Every byte of the database and its WAL, to prove a secret is not there in any form.
fn db_bytes(root: &Path) -> Vec<u8> {
    let mut all = Vec::new();
    for f in ["downloads.db", "downloads.db-wal", "downloads.db-shm"] {
        if let Ok(b) = std::fs::read(root.join("parts").join(f)) {
            all.extend(b);
        }
    }
    all
}

fn contains(hay: &[u8], needle: &str) -> bool {
    hay.windows(needle.len()).any(|w| w == needle.as_bytes())
}

fn get(h: DfEngineHandle, host: &str) -> Option<(String, String)> {
    let host = CString::new(host).unwrap();
    let mut c = DfSiteCredential {
        pattern: std::ptr::null_mut(),
        username: std::ptr::null_mut(),
        password: std::ptr::null_mut(),
        custom_headers_json: std::ptr::null_mut(),
        allow_unencrypted_http: 0,
    };
    if unsafe { df_site_credential_get(h, host.as_ptr(), &mut c) } != DF_OK {
        return None;
    }
    let s = |p: *mut c_char| unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned();
    let r = (s(c.username), s(c.password));
    unsafe { df_site_credential_free(&mut c) };
    Some(r)
}

#[test]
fn site_manager_password_goes_to_the_keyring_not_the_database() {
    let r = root("save");
    let h = engine(&r);
    let (pat, user, pass) = (
        CString::new("files.save-test.example").unwrap(),
        CString::new("alice").unwrap(),
        CString::new("Sav3d-Pa55word!").unwrap(),
    );
    assert_eq!(
        unsafe {
            df_site_credential_save(
                h,
                pat.as_ptr(),
                user.as_ptr(),
                pass.as_ptr(),
                std::ptr::null(),
                0,
            )
        },
        DF_OK
    );
    assert_eq!(
        get(h, "files.save-test.example"),
        Some(("alice".into(), "Sav3d-Pa55word!".into()))
    );
    assert_eq!(
        MemoryStore::shared()
            .get(&site_key("files.save-test.example"))
            .unwrap()
            .as_deref(),
        Some("Sav3d-Pa55word!")
    );
    unsafe { df_engine_destroy(h) };
    assert!(
        !contains(&db_bytes(&r), "Sav3d-Pa55word!"),
        "password written to SQLite"
    );

    // After a restart the login still works (the keyring outlives the engine).
    let h = engine(&r);
    assert_eq!(
        get(h, "files.save-test.example").unwrap().1,
        "Sav3d-Pa55word!"
    );
    let pat = CString::new("files.save-test.example").unwrap();
    assert_eq!(unsafe { df_site_credential_delete(h, pat.as_ptr()) }, DF_OK);
    assert_eq!(
        MemoryStore::shared()
            .get(&site_key("files.save-test.example"))
            .unwrap(),
        None
    );
    unsafe { df_engine_destroy(h) };
    let _ = std::fs::remove_dir_all(&r);
}

#[test]
fn plain_text_passwords_from_older_versions_are_moved_and_erased() {
    let r = root("migrate");
    {
        // A database written before P7-5: the password in plain text.
        let st = download_storage::Storage::open(r.join("parts/downloads.db")).unwrap();
        st.save_site_credential(&download_storage::SiteCredential {
            pattern: "old.migrate-test.example".into(),
            username: "bob".into(),
            password: "Pl41n-Old-Secret".into(),
            custom_headers_json: None,
            allow_unencrypted_http: false,
        })
        .unwrap();
    }
    assert!(
        contains(&db_bytes(&r), "Pl41n-Old-Secret"),
        "fixture did not store the password"
    );
    let h = engine(&r);
    assert_eq!(
        get(h, "old.migrate-test.example").unwrap().1,
        "Pl41n-Old-Secret"
    );
    unsafe { df_engine_destroy(h) };
    assert!(
        !contains(&db_bytes(&r), "Pl41n-Old-Secret"),
        "the migrated password is still somewhere in the database files"
    );
    let _ = std::fs::remove_dir_all(&r);
}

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

#[test]
fn proxy_password_from_the_keyring_logs_in_to_the_proxy() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let body = fixture(128 * 1024);
    let srv = rt.block_on(MockServer::start(body.clone(), Faults::default()));
    let proxy = rt.block_on(MockProxy::socks5(Some(("pu", "Pr0xy-Secret"))));
    let r = root("proxy");
    let h = engine(&r);
    let log: &'static Log = Box::leak(Box::new(Mutex::new(Vec::new())));
    unsafe { df_set_progress_callback(h, Some(on_progress), log as *const Log as *mut c_void) };
    for (k, v) in [
        ("proxy.mode", "manual".to_string()),
        ("proxy.type", "socks5".into()),
        ("proxy.host", "127.0.0.1".into()),
        ("proxy.port", proxy.port.to_string()),
        ("proxy.username", "pu".into()),
    ] {
        let (k, v) = (CString::new(k).unwrap(), CString::new(v).unwrap());
        assert_eq!(unsafe { df_setting_set(h, k.as_ptr(), v.as_ptr()) }, DF_OK);
    }
    assert_eq!(unsafe { df_proxy_has_password(h) }, 0);
    let pw = CString::new("Pr0xy-Secret").unwrap();
    assert_eq!(unsafe { df_proxy_set_password(h, pw.as_ptr()) }, DF_OK);
    assert_eq!(unsafe { df_proxy_has_password(h) }, 1);
    let deadline = Instant::now() + Duration::from_secs(2);
    while MemoryStore::shared().get(PROXY_KEY).unwrap().as_deref() != Some("Pr0xy-Secret") {
        assert!(
            Instant::now() < deadline,
            "proxy password not written to keyring in time"
        );
        std::thread::sleep(Duration::from_millis(10));
    }

    let (u, d, n) = (
        CString::new(srv.url.as_str()).unwrap(),
        CString::new(r.join("out").to_str().unwrap()).unwrap(),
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
                1,
                id.as_mut_ptr(),
                64,
            )
        },
        DF_OK
    );
    let id_s = unsafe { CStr::from_ptr(id.as_ptr()) }
        .to_string_lossy()
        .into_owned();
    assert_eq!(unsafe { df_download_start(h, id.as_ptr()) }, DF_OK);
    let deadline = Instant::now() + Duration::from_secs(30);
    let path = loop {
        if let Some(p) = log
            .lock()
            .unwrap()
            .iter()
            .find(|e| e.0 == id_s && e.1 == DF_STATUS_COMPLETE)
            .and_then(|e| e.2.clone())
        {
            break p;
        }
        assert!(
            log.lock()
                .unwrap()
                .iter()
                .all(|e| !(e.0 == id_s && e.1 == DF_STATUS_ERROR)),
            "download failed"
        );
        assert!(Instant::now() < deadline, "download did not finish");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(sha256_hex(&std::fs::read(path).unwrap()), sha256_hex(&body));
    assert_eq!(
        proxy
            .stats
            .auth_failures
            .load(std::sync::atomic::Ordering::SeqCst),
        0
    );
    assert!(
        !proxy.stats.targets.lock().unwrap().is_empty(),
        "did not go through the proxy"
    );

    // Clearing the password removes it from the keyring.
    assert_eq!(unsafe { df_proxy_set_password(h, std::ptr::null()) }, DF_OK);
    assert_eq!(unsafe { df_proxy_has_password(h) }, 0);
    unsafe { df_engine_destroy(h) };
    assert!(
        !contains(&db_bytes(&r), "Pr0xy-Secret"),
        "proxy password in SQLite"
    );
    let _ = std::fs::remove_dir_all(&r);
}

/// P7-5 (A5.16): a Site Manager login answers Digest and NTLM challenges on real engine
/// downloads (probe and every segment), with the password from the keyring.
#[test]
fn site_manager_login_answers_digest_and_ntlm_downloads() {
    use download_testkit::auth::RequireAuth;
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let r = root("http-auth");
    let h = engine(&r);
    let log: &'static Log = Box::leak(Box::new(Mutex::new(Vec::new())));
    unsafe { df_set_progress_callback(h, Some(on_progress), log as *const Log as *mut c_void) };
    let (pat, user, pass) = (
        CString::new("127.0.0.1").unwrap(),
        CString::new(r"CORP\carol").unwrap(),
        CString::new("Ht7p-Auth-Pw").unwrap(),
    );
    assert_eq!(
        unsafe {
            df_site_credential_save(
                h,
                pat.as_ptr(),
                user.as_ptr(),
                pass.as_ptr(),
                std::ptr::null(),
                0,
            )
        },
        DF_OK
    );
    for (i, require) in [
        RequireAuth::Digest {
            user: r"CORP\carol".into(),
            pass: "Ht7p-Auth-Pw".into(),
            sha256: true,
        },
        RequireAuth::Ntlm {
            user: r"CORP\carol".into(),
            pass: "Ht7p-Auth-Pw".into(),
        },
    ]
    .into_iter()
    .enumerate()
    {
        let body = fixture(1024 * 1024 + 99);
        let srv = rt.block_on(MockServer::start(
            body.clone(),
            Faults {
                require_auth: Some(require.clone()),
                keep_alive: true,
                ..Default::default()
            },
        ));
        let (u, d, n) = (
            CString::new(srv.url.as_str()).unwrap(),
            CString::new(r.join(format!("out{i}")).to_str().unwrap()).unwrap(),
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
                    4,
                    id.as_mut_ptr(),
                    64,
                )
            },
            DF_OK
        );
        let id_s = unsafe { CStr::from_ptr(id.as_ptr()) }
            .to_string_lossy()
            .into_owned();
        assert_eq!(unsafe { df_download_start(h, id.as_ptr()) }, DF_OK);
        let deadline = Instant::now() + Duration::from_secs(30);
        let path = loop {
            if let Some(p) = log
                .lock()
                .unwrap()
                .iter()
                .find(|e| e.0 == id_s && e.1 == DF_STATUS_COMPLETE)
                .and_then(|e| e.2.clone())
            {
                break p;
            }
            assert!(
                log.lock()
                    .unwrap()
                    .iter()
                    .all(|e| !(e.0 == id_s && e.1 == DF_STATUS_ERROR)),
                "{require:?}: download failed"
            );
            assert!(Instant::now() < deadline, "{require:?}: did not finish");
            std::thread::sleep(Duration::from_millis(20));
        };
        assert_eq!(
            sha256_hex(&std::fs::read(path).unwrap()),
            sha256_hex(&body),
            "{require:?}"
        );
        assert!(
            srv.stats.ranges.lock().unwrap().len() >= 2,
            "{require:?}: not segmented"
        );
    }
    unsafe { df_engine_destroy(h) };
    let _ = std::fs::remove_dir_all(&r);
}
