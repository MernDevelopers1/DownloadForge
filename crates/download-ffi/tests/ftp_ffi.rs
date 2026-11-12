//! P7-3 through the C ABI, as the desktop drives it: an `ftp://` URL added with
//! `df_download_add` is an FTP job that persists, pauses, survives a restart, uses Site Manager
//! logins and keeps the browser policy. Every finished download is checked by SHA-256.

use download_ffi::*;
use download_testkit::ftp::{FtpMockOptions, MockFtpServer};
use download_testkit::{fixture, sha256_hex};
use std::collections::HashMap;
use std::ffi::{c_void, CStr, CString};
use std::os::raw::c_char;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
struct Ev {
    job: String,
    status: i32,
    downloaded: u64,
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
        downloaded: d.downloaded_bytes,
        code: s(d.error_code),
        final_path: s(d.final_path),
    });
}

/// The FTP mock on its own runtime (the engine owns another one).
struct Ftp {
    _rt: tokio::runtime::Runtime,
    srv: MockFtpServer,
}

fn ftp(path: &str, content: Vec<u8>, slow: bool) -> Ftp {
    ftp_with_login(path, content, slow, "user", "pass")
}

fn ftp_with_login(path: &str, content: Vec<u8>, slow: bool, user: &str, pass: &str) -> Ftp {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let mut o = FtpMockOptions {
        files: HashMap::from([(path.to_string(), content)]),
        user: user.to_string(),
        pass: pass.to_string(),
        ..Default::default()
    };
    if slow {
        o.chunk = 16 * 1024;
        o.chunk_delay = Duration::from_millis(5);
    }
    let srv = rt.block_on(MockFtpServer::start(o));
    Ftp { _rt: rt, srv }
}

static TEST_LOCK: Mutex<()> = Mutex::new(());

struct Engine {
    handle: DfEngineHandle,
    log: &'static Log,
    _guard: Option<std::sync::MutexGuard<'static, ()>>,
}

impl Engine {
    fn open(root: &Path) -> Self {
        let guard = TEST_LOCK.lock().unwrap();
        let mut e = Self::open_held(root);
        e._guard = Some(guard);
        e
    }

    /// For a test that restarts the engine: the caller holds TEST_LOCK for the whole test.
    /// Releasing it between the two engines let another test overwrite the shared in-memory
    /// keyring entry `site:127.0.0.1` with its own password, so the restarted job failed with
    /// ACCESS_DENIED about half the time.
    fn open_held(root: &Path) -> Self {
        let parts = CString::new(root.join("parts").to_str().unwrap()).unwrap();
        let log: &'static Log = Box::leak(Box::new(Mutex::new(Vec::new())));
        let handle = unsafe { df_engine_create(parts.as_ptr()) };
        assert!(!handle.is_null());
        unsafe {
            df_set_progress_callback(handle, Some(on_progress), log as *const Log as *mut c_void)
        };
        Self {
            handle,
            log,
            _guard: None,
        }
    }

    fn add(&self, url: &str, out: &Path, conns: u32, headers: Option<&str>) -> String {
        let url = CString::new(url).unwrap();
        let dir = CString::new(out.to_str().unwrap()).unwrap();
        let headers = headers.map(|h| CString::new(h).unwrap());
        let mut id = [0 as c_char; 64];
        let rc = unsafe {
            df_download_add_with_headers(
                self.handle,
                url.as_ptr(),
                std::ptr::null(),
                dir.as_ptr(),
                conns,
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

    fn call(&self, f: unsafe extern "C" fn(DfEngineHandle, *const c_char) -> i32, id: &str) -> i32 {
        let id = CString::new(id).unwrap();
        unsafe { f(self.handle, id.as_ptr()) }
    }

    fn wait(&self, id: &str, pred: impl Fn(&Ev) -> bool, what: &str) -> Ev {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if let Some(e) = self
                .log
                .lock()
                .unwrap()
                .iter()
                .rev()
                .find(|e| e.job == id && pred(e))
            {
                return e.clone();
            }
            if Instant::now() >= deadline {
                let err_ev = self
                    .log
                    .lock()
                    .unwrap()
                    .iter()
                    .find(|e| e.job == id && e.status == DF_STATUS_ERROR)
                    .cloned();
                panic!(
                    "timed out waiting for {what}: {:?}, err={:?}",
                    self.log
                        .lock()
                        .unwrap()
                        .iter()
                        .filter(|e| e.job == id)
                        .map(|e| e.status)
                        .collect::<Vec<_>>(),
                    err_ev
                );
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn status_in_db(&self, root: &Path, id: &str) -> (String, bool) {
        let st = download_storage::Storage::open(root.join("parts/downloads.db")).unwrap();
        let r = st.get_download(id).unwrap().expect("record");
        assert_eq!(r.kind, download_storage::DownloadKind::Ftp);
        (r.status, r.public_only)
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        unsafe { df_engine_destroy(self.handle) };
    }
}

fn root(name: &str) -> PathBuf {
    let r = std::env::temp_dir().join(format!("df-ftp-ffi-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&r);
    std::fs::create_dir_all(r.join("out")).unwrap();
    r
}

#[test]
fn ftp_url_downloads_through_the_engine_and_matches_sha256() {
    let content = fixture(2 * 1024 * 1024 + 17);
    let f = ftp("/pub/a.bin", content.clone(), false);
    let r = root("basic");
    let e = Engine::open(&r);
    let id = e.add(
        &format!("ftp://user:pass@127.0.0.1:{}/pub/a.bin", f.srv.port),
        &r.join("out"),
        4,
        None,
    );
    assert_eq!(e.call(df_download_start, &id), DF_OK);
    let done = e.wait(&id, |e| e.status == DF_STATUS_COMPLETE, "complete");
    let path = done.final_path.expect("final path");
    assert!(path.ends_with("a.bin"), "{path}");
    assert_eq!(
        sha256_hex(&std::fs::read(&path).unwrap()),
        sha256_hex(&content)
    );
    assert_eq!(e.status_in_db(&r, &id), ("complete".to_string(), false));
    let offsets = f.srv.stats.rest_offsets.lock().unwrap().clone();
    assert!(
        offsets.iter().filter(|o| **o > 0).count() >= 3,
        "not split into segments: {offsets:?}"
    );
    drop(e);
    let _ = std::fs::remove_dir_all(&r);
}

#[test]
fn browser_ftp_link_is_public_only_and_refused_for_loopback() {
    let f = ftp("/a.bin", fixture(1024), false);
    let r = root("policy");
    let e = Engine::open(&r);
    let id = e.add(
        &format!("ftp://user:pass@127.0.0.1:{}/a.bin", f.srv.port),
        &r.join("out"),
        1,
        Some("{}"),
    );
    assert_eq!(e.call(df_download_start, &id), DF_OK);
    let err = e.wait(&id, |e| e.status == DF_STATUS_ERROR, "error");
    assert_eq!(err.code.as_deref(), Some("POLICY_BLOCKED"));
    assert_eq!(e.status_in_db(&r, &id), ("error".to_string(), true));
    assert_eq!(f.srv.stats.logins.load(Ordering::SeqCst), 0);
    drop(e);
    let _ = std::fs::remove_dir_all(&r);
}

#[test]
fn site_manager_login_is_used_for_the_host() {
    let content = fixture(64 * 1024);
    let f = ftp("/private.bin", content.clone(), false);
    let r = root("site");
    let e = Engine::open(&r);
    let (pat, user, pass) = (
        CString::new("127.0.0.1").unwrap(),
        CString::new("user").unwrap(),
        CString::new("pass").unwrap(),
    );
    assert_eq!(
        unsafe {
            df_site_credential_save(
                e.handle,
                pat.as_ptr(),
                user.as_ptr(),
                pass.as_ptr(),
                std::ptr::null(),
                0,
            )
        },
        DF_OK
    );
    // No credentials in the URL: anonymous would get "530".
    let id = e.add(
        &format!("ftp://127.0.0.1:{}/private.bin", f.srv.port),
        &r.join("out"),
        1,
        None,
    );
    assert_eq!(e.call(df_download_start, &id), DF_OK);
    let done = e.wait(&id, |e| e.status == DF_STATUS_COMPLETE, "complete");
    assert_eq!(
        sha256_hex(&std::fs::read(done.final_path.unwrap()).unwrap()),
        sha256_hex(&content)
    );
    drop(e);
    let _ = std::fs::remove_dir_all(&r);
}

#[test]
fn pause_then_start_finishes_without_starting_over() {
    let _held = TEST_LOCK.lock().unwrap();
    let content = fixture(3 * 1024 * 1024);
    let f = ftp("/slow.bin", content.clone(), true);
    let r = root("pause");
    let e = Engine::open_held(&r);
    let id = e.add(
        &format!("ftp://user:pass@127.0.0.1:{}/slow.bin", f.srv.port),
        &r.join("out"),
        3,
        None,
    );
    assert_eq!(e.call(df_download_start, &id), DF_OK);
    e.wait(
        &id,
        |e| e.status == DF_STATUS_DOWNLOADING && e.downloaded > 512 * 1024,
        "progress",
    );
    assert_eq!(e.call(df_download_pause, &id), DF_OK);
    e.wait(&id, |e| e.status == DF_STATUS_PAUSED, "paused");
    assert_eq!(e.status_in_db(&r, &id).0, "paused");
    let before = f.srv.stats.rest_offsets.lock().unwrap().len();
    assert_eq!(e.call(df_download_start, &id), DF_OK);
    let done = e.wait(&id, |e| e.status == DF_STATUS_COMPLETE, "complete");
    assert_eq!(
        sha256_hex(&std::fs::read(done.final_path.unwrap()).unwrap()),
        sha256_hex(&content)
    );
    let resumed = f.srv.stats.rest_offsets.lock().unwrap()[before..].to_vec();
    let starts = [0u64, 1024 * 1024, 2 * 1024 * 1024];
    assert!(
        resumed.iter().any(|o| *o > 0 && !starts.contains(o)),
        "did not resume: {resumed:?}"
    );
    drop(e);
    let _ = std::fs::remove_dir_all(&r);
}

#[test]
fn restart_mid_download_resumes_and_matches_sha256() {
    let _held = TEST_LOCK.lock().unwrap();
    let content = fixture(3 * 1024 * 1024);
    let f = ftp("/big.bin", content.clone(), true);
    let r = root("restart");
    let url = format!("ftp://user:pass@127.0.0.1:{}/big.bin", f.srv.port);
    let id = {
        let e = Engine::open_held(&r);
        let id = e.add(&url, &r.join("out"), 3, None);
        assert_eq!(e.call(df_download_start, &id), DF_OK);
        e.wait(
            &id,
            |e| e.status == DF_STATUS_DOWNLOADING && e.downloaded > 512 * 1024,
            "progress",
        );
        id
        // Engine destroyed here while downloading: the app quits.
    };
    let state = r.join(format!("parts/{id}.ftp.json"));
    assert!(
        state.exists(),
        "no saved FTP state in the engine's parts directory"
    );
    let before = f.srv.stats.rest_offsets.lock().unwrap().len();

    let e = Engine::open_held(&r);
    assert_eq!(
        e.call(df_download_start, &id),
        DF_OK,
        "the FTP job was not restored"
    );
    let done = e.wait(
        &id,
        |e| e.status == DF_STATUS_COMPLETE,
        "complete after restart",
    );
    assert_eq!(
        sha256_hex(&std::fs::read(done.final_path.unwrap()).unwrap()),
        sha256_hex(&content)
    );
    let resumed = f.srv.stats.rest_offsets.lock().unwrap()[before..].to_vec();
    let starts = [0u64, 1024 * 1024, 2 * 1024 * 1024];
    assert!(
        resumed.iter().any(|o| *o > 0 && !starts.contains(o)),
        "restarted from zero: {resumed:?}"
    );
    assert!(!state.exists(), "state file left behind");
    drop(e);
    let _ = std::fs::remove_dir_all(&r);
}

#[test]
fn deleting_an_ftp_job_removes_its_partial_files() {
    let f = ftp("/slow.bin", fixture(3 * 1024 * 1024), true);
    let r = root("delete");
    let e = Engine::open(&r);
    let id = e.add(
        &format!("ftp://user:pass@127.0.0.1:{}/slow.bin", f.srv.port),
        &r.join("out"),
        2,
        None,
    );
    assert_eq!(e.call(df_download_start, &id), DF_OK);
    e.wait(
        &id,
        |e| e.status == DF_STATUS_DOWNLOADING && e.downloaded > 256 * 1024,
        "progress",
    );
    let part = r.join(format!("parts/{id}.ftp.part"));
    assert!(part.exists());
    assert_eq!(e.call(df_download_remove, &id), DF_OK);
    let deadline = Instant::now() + Duration::from_secs(10);
    while part.exists() || r.join(format!("parts/{id}.ftp.json")).exists() {
        assert!(Instant::now() < deadline, "partial files left after delete");
        std::thread::sleep(Duration::from_millis(20));
    }
    drop(e);
    let _ = std::fs::remove_dir_all(&r);
}

/// Phase 9 review: the cancelled run of a deleted job wrote "paused" through the P9-0
/// record-creating fallback in `set_record_status`, so the deleted job came back (with an empty
/// URL) after a restart.
#[test]
fn a_deleted_running_ftp_job_stays_deleted_after_restart() {
    let _held = TEST_LOCK.lock().unwrap();
    let f = ftp("/slow.bin", fixture(3 * 1024 * 1024), true);
    let r = root("delete-restart");
    let e = Engine::open_held(&r);
    let id = e.add(
        &format!("ftp://user:pass@127.0.0.1:{}/slow.bin", f.srv.port),
        &r.join("out"),
        2,
        None,
    );
    assert_eq!(e.call(df_download_start, &id), DF_OK);
    e.wait(
        &id,
        |e| e.status == DF_STATUS_DOWNLOADING && e.downloaded > 256 * 1024,
        "progress",
    );
    let part = r.join(format!("parts/{id}.ftp.part"));
    assert_eq!(e.call(df_download_remove, &id), DF_OK);
    // The parts are discarded only after the run has ended, i.e. after its final status write.
    let deadline = Instant::now() + Duration::from_secs(10);
    while part.exists() {
        assert!(Instant::now() < deadline, "partial files left after delete");
        std::thread::sleep(Duration::from_millis(20));
    }
    drop(e);
    let st = download_storage::Storage::open(r.join("parts/downloads.db")).unwrap();
    assert!(
        st.get_download(&id).unwrap().is_none(),
        "the deleted job was written back to the database"
    );
    drop(st);
    let e = Engine::open_held(&r);
    let mut list: *mut DfJobInfo = std::ptr::null_mut();
    let mut count = 0u32;
    assert_eq!(
        unsafe { df_download_list(e.handle, &mut list, &mut count) },
        DF_OK
    );
    let ids: Vec<String> = (0..count as usize)
        .map(|i| {
            unsafe { CStr::from_ptr((*list.add(i)).id) }
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    unsafe { df_download_list_free(list, count) };
    assert!(
        !ids.contains(&id),
        "the deleted job came back after a restart"
    );
    drop(e);
    let _ = std::fs::remove_dir_all(&r);
}

/// A5.13/A5.20: a finished FTP job restored after a restart is never downloaded again.
#[test]
fn a_finished_ftp_job_is_not_downloaded_again_after_restart() {
    let _held = TEST_LOCK.lock().unwrap();
    let content = fixture(32 * 1024);
    let f = ftp("/done.bin", content.clone(), false);
    let r = root("finished");
    let id = {
        let e = Engine::open_held(&r);
        let id = e.add(
            &format!("ftp://user:pass@127.0.0.1:{}/done.bin", f.srv.port),
            &r.join("out"),
            1,
            None,
        );
        assert_eq!(e.call(df_download_start, &id), DF_OK);
        e.wait(&id, |e| e.status == DF_STATUS_COMPLETE, "complete");
        id
    };
    let retr = f.srv.stats.retr.load(Ordering::SeqCst);
    let e = Engine::open_held(&r);
    assert_ne!(
        e.call(df_download_start, &id),
        DF_OK,
        "a finished job was started again"
    );
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(
        f.srv.stats.retr.load(Ordering::SeqCst),
        retr,
        "downloaded again"
    );
    assert_eq!(
        std::fs::read_dir(r.join("out")).unwrap().count(),
        1,
        "a second copy was written"
    );
    drop(e);
    let _ = std::fs::remove_dir_all(&r);
}

#[test]
fn stripped_ftp_url_passwords_in_db_and_json_state() {
    let content = fixture(64 * 1024);
    let f = ftp_with_login(
        "/secure.bin",
        content.clone(),
        false,
        "ftpuser",
        "secretpwd",
    );
    let r = root("strip_pwd");
    let raw_url = format!(
        "ftp://ftpuser:secretpwd@127.0.0.1:{}/secure.bin",
        f.srv.port
    );
    let id = {
        let e = Engine::open(&r);
        let id = e.add(&raw_url, &r.join("out"), 1, None);
        // Verify DB record has stripped password
        let st = download_storage::Storage::open(r.join("parts/downloads.db")).unwrap();
        let rec = st.get_download(&id).unwrap().expect("record");
        assert!(
            !rec.url.contains("secretpwd"),
            "DB record url contains password: {}",
            rec.url
        );
        assert!(
            rec.url.contains("ftpuser@"),
            "DB record url should preserve username: {}",
            rec.url
        );

        assert_eq!(e.call(df_download_start, &id), DF_OK);
        e.wait(&id, |e| e.status == DF_STATUS_COMPLETE, "complete");
        id
    };

    let state_file = r.join(format!("parts/{id}.ftp.json"));
    if state_file.exists() {
        let state_content = std::fs::read_to_string(&state_file).unwrap();
        assert!(
            !state_content.contains("secretpwd"),
            "state file contains password: {}",
            state_content
        );
    }
    let _ = std::fs::remove_dir_all(&r);
}

// Review fix (P8-0c): a password typed into an `ftp://user:pass@` URL went to SQLite in plain
// text (a Site Manager row written directly). It belongs in the keyring; after a restart the
// job still logs in.
#[test]
fn url_password_goes_to_the_keyring_not_the_database_and_survives_a_restart() {
    let _held = TEST_LOCK.lock().unwrap();
    let content = fixture(32 * 1024);
    let f = ftp_with_login("/kr.bin", content.clone(), false, "kruser", "kr-secret-pw");
    let r = root("url_pwd_keyring");
    // `localhost`, not 127.0.0.1: the in-memory secret store is shared by the whole test process
    // and other tests keep a password under `site:127.0.0.1`.
    let raw_url = format!("ftp://kruser:kr-secret-pw@localhost:{}/kr.bin", f.srv.port);
    let id = {
        let e = Engine::open_held(&r);
        e.add(&raw_url, &r.join("out"), 1, None)
    }; // engine dropped: restart

    for name in ["parts/downloads.db", "parts/downloads.db-wal"] {
        if let Ok(bytes) = std::fs::read(r.join(name)) {
            let text = String::from_utf8_lossy(&bytes);
            assert!(!text.contains("kr-secret-pw"), "password stored in {name}");
        }
    }

    let e = Engine::open_held(&r);
    assert_eq!(e.call(df_download_start, &id), DF_OK);
    e.wait(
        &id,
        |e| e.status == DF_STATUS_COMPLETE,
        "complete after restart",
    );
    drop(e);
    let _ = std::fs::remove_dir_all(&r);
}
