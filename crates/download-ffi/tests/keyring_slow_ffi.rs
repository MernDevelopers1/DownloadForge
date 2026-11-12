//! P9-0: keyring calls never block the caller. These tests use a secret store that sleeps on
//! every call (`DOWNLOADFORGE_SECRET_STORE=slow:<ms>`). They live in their own test binary
//! because the store is chosen by a process-wide variable: in `secrets_ffi.rs` it leaked into the
//! tests running in parallel (Phase 9 review).

use download_ffi::*;
use download_storage::secrets::{MemoryStore, SecretStore, PROXY_KEY};
use std::ffi::{c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// One test at a time: each sets the store's delay before creating its engine.
static LOCK: Mutex<()> = Mutex::new(());

fn root(name: &str) -> PathBuf {
    let r = std::env::temp_dir().join(format!("df-slowkeyring-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&r);
    std::fs::create_dir_all(r.join("parts")).unwrap();
    r
}

fn engine(root: &Path, delay_ms: u64) -> DfEngineHandle {
    // The memory store behind `slow:` is shared by the process: start each test without a
    // proxy password left by another one.
    MemoryStore::shared().delete(PROXY_KEY).unwrap();
    std::env::set_var("DOWNLOADFORGE_SECRET_STORE", format!("slow:{delay_ms}"));
    let parts = CString::new(root.join("parts").to_str().unwrap()).unwrap();
    let h = unsafe { df_engine_create(parts.as_ptr()) };
    assert!(!h.is_null());
    h
}

#[test]
fn keyring_delays_never_block_ui_thread() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let r = root("slow-ui");
    let h = engine(&r, 2000);

    // 1. df_proxy_has_password returns immediately (< 100ms)
    let t0 = Instant::now();
    let has_pw = unsafe { df_proxy_has_password(h) };
    assert!(
        t0.elapsed() < Duration::from_millis(100),
        "df_proxy_has_password took {:?}",
        t0.elapsed()
    );
    assert_eq!(has_pw, 0);

    // 2. df_proxy_set_password returns immediately (< 100ms)
    let pw = CString::new("secret-proxy-pass").unwrap();
    let t0 = Instant::now();
    assert_eq!(unsafe { df_proxy_set_password(h, pw.as_ptr()) }, DF_OK);
    assert!(
        t0.elapsed() < Duration::from_millis(100),
        "df_proxy_set_password took {:?}",
        t0.elapsed()
    );
    assert_eq!(unsafe { df_proxy_has_password(h) }, 1);

    // 3. df_setting_set returns immediately (< 100ms)
    let k = CString::new("connection.timeout_seconds").unwrap();
    let v = CString::new("45").unwrap();
    let t0 = Instant::now();
    assert_eq!(unsafe { df_setting_set(h, k.as_ptr(), v.as_ptr()) }, DF_OK);
    assert!(
        t0.elapsed() < Duration::from_millis(100),
        "df_setting_set took {:?}",
        t0.elapsed()
    );

    // 4. df_site_credential_save_async returns immediately (< 100ms)
    let (pat, user, pass) = (
        CString::new("slow.example.com").unwrap(),
        CString::new("alice").unwrap(),
        CString::new("hunter2").unwrap(),
    );
    struct AsyncState {
        done: std::sync::atomic::AtomicBool,
        rc: std::sync::atomic::AtomicI32,
    }
    unsafe extern "C" fn op_cb(user_data: *mut c_void, rc: i32) {
        let state = &*(user_data as *const AsyncState);
        state.rc.store(rc, std::sync::atomic::Ordering::SeqCst);
        state.done.store(true, std::sync::atomic::Ordering::SeqCst);
    }
    let save_state = AsyncState {
        done: std::sync::atomic::AtomicBool::new(false),
        rc: std::sync::atomic::AtomicI32::new(-99),
    };
    let t0 = Instant::now();
    assert_eq!(
        unsafe {
            df_site_credential_save_async(
                h,
                pat.as_ptr(),
                user.as_ptr(),
                pass.as_ptr(),
                std::ptr::null(),
                1,
                Some(op_cb),
                &save_state as *const AsyncState as *mut c_void,
            )
        },
        DF_OK
    );
    assert!(
        t0.elapsed() < Duration::from_millis(100),
        "save_async took {:?}",
        t0.elapsed()
    );

    // Wait for save callback
    let deadline = Instant::now() + Duration::from_secs(5);
    while !save_state.done.load(std::sync::atomic::Ordering::SeqCst) {
        assert!(Instant::now() < deadline, "save_async timed out");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(
        save_state.rc.load(std::sync::atomic::Ordering::SeqCst),
        DF_OK
    );

    // 5. df_site_credential_get_async returns immediately (< 100ms)
    struct GetState {
        done: std::sync::atomic::AtomicBool,
        rc: std::sync::atomic::AtomicI32,
        user: Mutex<String>,
        allow_insecure: std::sync::atomic::AtomicI32,
    }
    unsafe extern "C" fn get_cb(user_data: *mut c_void, rc: i32, cred: *const DfSiteCredential) {
        let state = &*(user_data as *const GetState);
        state.rc.store(rc, std::sync::atomic::Ordering::SeqCst);
        if !cred.is_null() {
            let u = if (*cred).username.is_null() {
                String::new()
            } else {
                CStr::from_ptr((*cred).username)
                    .to_string_lossy()
                    .into_owned()
            };
            *state.user.lock().unwrap() = u;
            state.allow_insecure.store(
                (*cred).allow_unencrypted_http,
                std::sync::atomic::Ordering::SeqCst,
            );
        }
        state.done.store(true, std::sync::atomic::Ordering::SeqCst);
    }
    let get_state = GetState {
        done: std::sync::atomic::AtomicBool::new(false),
        rc: std::sync::atomic::AtomicI32::new(-99),
        user: Mutex::new(String::new()),
        allow_insecure: std::sync::atomic::AtomicI32::new(0),
    };
    let t0 = Instant::now();
    assert_eq!(
        unsafe {
            df_site_credential_get_async(
                h,
                pat.as_ptr(),
                Some(get_cb),
                &get_state as *const GetState as *mut c_void,
            )
        },
        DF_OK
    );
    assert!(
        t0.elapsed() < Duration::from_millis(100),
        "get_async took {:?}",
        t0.elapsed()
    );

    let deadline = Instant::now() + Duration::from_secs(5);
    while !get_state.done.load(std::sync::atomic::Ordering::SeqCst) {
        assert!(Instant::now() < deadline, "get_async timed out");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(
        get_state.rc.load(std::sync::atomic::Ordering::SeqCst),
        DF_OK
    );
    assert_eq!(*get_state.user.lock().unwrap(), "alice");
    assert_eq!(
        get_state
            .allow_insecure
            .load(std::sync::atomic::Ordering::SeqCst),
        1
    );

    // 6. df_site_credential_delete_async returns immediately (< 100ms)
    let del_state = AsyncState {
        done: std::sync::atomic::AtomicBool::new(false),
        rc: std::sync::atomic::AtomicI32::new(-99),
    };
    let t0 = Instant::now();
    assert_eq!(
        unsafe {
            df_site_credential_delete_async(
                h,
                pat.as_ptr(),
                Some(op_cb),
                &del_state as *const AsyncState as *mut c_void,
            )
        },
        DF_OK
    );
    assert!(
        t0.elapsed() < Duration::from_millis(100),
        "del_async took {:?}",
        t0.elapsed()
    );

    let deadline = Instant::now() + Duration::from_secs(5);
    while !del_state.done.load(std::sync::atomic::Ordering::SeqCst) {
        assert!(Instant::now() < deadline, "del_async timed out");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(
        del_state.rc.load(std::sync::atomic::Ordering::SeqCst),
        DF_OK
    );

    unsafe { df_engine_destroy(h) };
    let _ = std::fs::remove_dir_all(&r);
}

/// Phase 9 review: each `df_proxy_set_password` wrote the keyring from its own task, so two
/// quick saves could finish in either order and the older password could win after a restart.
#[test]
fn quick_proxy_password_changes_keep_the_last_one() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let r = root("proxy-order");
    let h = engine(&r, 150);
    for i in 0..6 {
        for pw in [format!("first-{i}"), format!("second-{i}")] {
            let c = CString::new(pw).unwrap();
            assert_eq!(unsafe { df_proxy_set_password(h, c.as_ptr()) }, DF_OK);
        }
        // Both writes have run by now (2 x 150 ms); a late older write would show here.
        std::thread::sleep(Duration::from_millis(700));
        assert_eq!(
            MemoryStore::shared().get(PROXY_KEY).unwrap().as_deref(),
            Some(format!("second-{i}").as_str()),
            "round {i}: the older password was written last"
        );
    }
    unsafe { df_engine_destroy(h) };
    let _ = std::fs::remove_dir_all(&r);
}

/// Phase 9 review: the async Site Manager calls ran blocking keyring work on the engine's async
/// worker threads, so a slow keyring stalled downloads and queued behind itself. They belong on
/// the blocking pool: many slow saves finish together.
#[test]
fn many_slow_site_manager_saves_run_side_by_side() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let r = root("parallel");
    let delay = 400u64;
    let h = engine(&r, delay);
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get());
    let n = workers * 4;
    static DONE: AtomicUsize = AtomicUsize::new(0);
    unsafe extern "C" fn cb(_user: *mut c_void, rc: i32) {
        assert_eq!(rc, DF_OK);
        DONE.fetch_add(1, Ordering::SeqCst);
    }
    DONE.store(0, Ordering::SeqCst);
    let t0 = Instant::now();
    for i in 0..n {
        let (p, u, pw) = (
            CString::new(format!("site{i}.example.com")).unwrap(),
            CString::new("user").unwrap(),
            CString::new("pw").unwrap(),
        );
        let rc = unsafe {
            df_site_credential_save_async(
                h,
                p.as_ptr(),
                u.as_ptr(),
                pw.as_ptr(),
                std::ptr::null(),
                0,
                Some(cb),
                std::ptr::null_mut(),
            )
        };
        assert_eq!(rc, DF_OK);
    }
    while DONE.load(Ordering::SeqCst) < n {
        assert!(
            t0.elapsed() < Duration::from_secs(20),
            "saves never finished"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    let took = t0.elapsed();
    // On the {workers} async workers they queue: at least 4 x delay. Side by side: ~1 x delay.
    assert!(
        took < Duration::from_millis(delay * 3),
        "{n} saves took {took:?}: they ran on the async workers, one batch after another"
    );

    unsafe { df_engine_destroy(h) };
    let _ = std::fs::remove_dir_all(&r);
}

#[test]
fn engine_create_returns_immediately_with_slow_keyring() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let r = root("slow-create");
    MemoryStore::shared().delete(PROXY_KEY).unwrap();
    // Preset a proxy password in the memory store
    MemoryStore::shared()
        .set(PROXY_KEY, "stored-proxy-secret")
        .unwrap();
    std::env::set_var("DOWNLOADFORGE_SECRET_STORE", "slow:1000");

    let parts = CString::new(r.join("parts").to_str().unwrap()).unwrap();
    let t0 = Instant::now();
    let h = unsafe { df_engine_create(parts.as_ptr()) };
    assert!(!h.is_null());
    let elapsed = t0.elapsed();
    assert!(
        elapsed < Duration::from_millis(150),
        "df_engine_create took {:?} (expected < 150ms)",
        elapsed
    );

    // Wait for background load to complete and populate cached_has_proxy_password = 1
    let deadline = Instant::now() + Duration::from_millis(3000);
    while Instant::now() < deadline {
        if unsafe { df_proxy_has_password(h) } == 1 {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(unsafe { df_proxy_has_password(h) }, 1);
    unsafe { df_engine_destroy(h) };
    let _ = std::fs::remove_dir_all(&r);
}
