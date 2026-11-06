//! Phase 5 review: queue behaviour driven through the C ABI with real downloads from
//! download-testkit (A5.16). Each test covers a defect found at review.

use download_ffi::*;
use download_testkit::{fixture, sha256_hex, Faults, MockServer};
use std::ffi::{c_void, CStr, CString};
use std::os::raw::c_char;
use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

struct Server {
    url: String,
    srv: MockServer,
    _rt: tokio::runtime::Runtime,
}

fn server(body: Vec<u8>, faults: Faults) -> Server {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let srv = rt.block_on(MockServer::start(body, faults));
    Server {
        url: srv.url.clone(),
        srv,
        _rt: rt,
    }
}

#[derive(Default)]
struct Log {
    events: Mutex<Vec<(String, i32)>>,
    finished: AtomicU32,
    last_action: AtomicI32,
}

unsafe extern "C" fn on_progress(d: *const DfProgressData, user: *mut c_void) {
    let log = &*(user as *const Log);
    let id = CStr::from_ptr((*d).job_id).to_string_lossy().into_owned();
    log.events.lock().unwrap().push((id, (*d).status));
}

unsafe extern "C" fn on_queue_finished(_q: *const c_char, action: c_int, user: *mut c_void) {
    let log = &*(user as *const Log);
    log.last_action.store(action, Ordering::SeqCst);
    log.finished.fetch_add(1, Ordering::SeqCst);
}

use std::os::raw::c_int;

struct Engine {
    h: DfEngineHandle,
    log: &'static Log,
    root: std::path::PathBuf,
}

impl Engine {
    fn open(root: &std::path::Path) -> Self {
        std::fs::create_dir_all(root.join("out")).unwrap();
        let parts = CString::new(root.join("parts").to_str().unwrap()).unwrap();
        let h = unsafe { df_engine_create(parts.as_ptr()) };
        assert!(!h.is_null());
        let log: &'static Log = Box::leak(Box::default());
        unsafe {
            df_set_progress_callback(h, Some(on_progress), log as *const Log as *mut c_void);
            df_set_queue_finished_callback(
                h,
                Some(on_queue_finished),
                log as *const Log as *mut c_void,
            );
        }
        Engine {
            h,
            log,
            root: root.to_path_buf(),
        }
    }
    fn fresh(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("df-qreview-{}-{}", std::process::id(), name));
        let _ = std::fs::remove_dir_all(&root);
        Self::open(&root)
    }
    fn add(&self, url: &str, name: &str) -> String {
        let (u, n) = (CString::new(url).unwrap(), CString::new(name).unwrap());
        let d = CString::new(self.root.join("out").to_str().unwrap()).unwrap();
        let mut id = [0 as c_char; 64];
        let rc = unsafe {
            df_download_add(
                self.h,
                u.as_ptr(),
                n.as_ptr(),
                d.as_ptr(),
                1,
                id.as_mut_ptr(),
                64,
            )
        };
        assert_eq!(rc, DF_OK);
        unsafe { CStr::from_ptr(id.as_ptr()) }
            .to_string_lossy()
            .into_owned()
    }
    fn q(&self, f: unsafe extern "C" fn(DfEngineHandle, *const c_char) -> c_int, q: &str) -> c_int {
        let q = CString::new(q).unwrap();
        unsafe { f(self.h, q.as_ptr()) }
    }
    fn create(&self, q: &str, max: u32) -> c_int {
        let q = CString::new(q).unwrap();
        unsafe { df_queue_create(self.h, q.as_ptr(), max) }
    }
    fn assign(&self, q: &str, id: &str) -> c_int {
        let (q, id) = (CString::new(q).unwrap(), CString::new(id).unwrap());
        unsafe { df_queue_add_job(self.h, q.as_ptr(), id.as_ptr()) }
    }
    fn has(&self, id: &str, status: i32) -> bool {
        self.log
            .events
            .lock()
            .unwrap()
            .iter()
            .any(|(j, s)| j == id && *s == status)
    }
    fn wait(&self, what: &str, timeout: Duration, cond: impl Fn() -> bool) {
        let deadline = Instant::now() + timeout;
        while !cond() {
            assert!(Instant::now() < deadline, "timed out: {what}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    fn first_index(&self, id: &str, status: i32) -> usize {
        self.log
            .events
            .lock()
            .unwrap()
            .iter()
            .position(|(j, s)| j == id && *s == status)
            .unwrap()
    }
    fn queue(&self, name: &str) -> (u32, u32, u32, i32) {
        let mut list: *mut DfQueueInfo = std::ptr::null_mut();
        let mut n = 0u32;
        assert_eq!(unsafe { df_queue_list(self.h, &mut list, &mut n) }, DF_OK);
        let all = unsafe { std::slice::from_raw_parts(list, n as usize) };
        let q = all
            .iter()
            .find(|q| unsafe { CStr::from_ptr(q.name) }.to_str().unwrap() == name)
            .map(|q| {
                (
                    q.queued_count,
                    q.active_count,
                    q.completed_count,
                    q.is_running,
                )
            })
            .expect("queue listed");
        unsafe { df_queue_list_free(list, n) };
        q
    }
    fn close(self) {
        unsafe { df_engine_destroy(self.h) };
    }
}

/// Order and concurrency are respected on real completions, and draining is reported exactly
/// once even without a power action (it used to be reported only with one).
#[test]
fn queue_runs_in_order_within_its_concurrency_and_reports_draining_once() {
    let srv = server(
        fixture(256 * 1024),
        Faults {
            throttle_per_64k: Some(Duration::from_millis(60)),
            ..Default::default()
        },
    );
    let e = Engine::fresh("order");
    assert_eq!(e.create("Pair", 2), DF_OK);
    let ids: Vec<String> = (0..4)
        .map(|i| e.add(&format!("{}/f{i}.bin", srv.url), &format!("f{i}.bin")))
        .collect();
    for id in &ids {
        e.wait("probe", Duration::from_secs(5), || {
            e.has(id, DF_STATUS_QUEUED)
        });
        assert_eq!(e.assign("Pair", id), DF_OK);
    }
    srv.srv.stats.peak_connections.store(0, Ordering::SeqCst);
    assert_eq!(e.q(df_queue_start, "Pair"), DF_OK);
    e.wait("all complete", Duration::from_secs(20), || {
        ids.iter().all(|i| e.has(i, DF_STATUS_COMPLETE))
    });
    e.wait("finished callback", Duration::from_secs(2), || {
        e.log.finished.load(Ordering::SeqCst) >= 1
    });
    std::thread::sleep(Duration::from_millis(200));

    assert_eq!(
        srv.srv.stats.peak_connections.load(Ordering::SeqCst),
        2,
        "concurrency 2 not respected"
    );
    // f2 and f3 start only after one of f0/f1 has completed.
    let first_done = e
        .first_index(&ids[0], DF_STATUS_COMPLETE)
        .min(e.first_index(&ids[1], DF_STATUS_COMPLETE));
    assert!(e.first_index(&ids[2], DF_STATUS_DOWNLOADING) > first_done);
    assert!(e.first_index(&ids[3], DF_STATUS_DOWNLOADING) > first_done);
    assert_eq!(
        e.log.finished.load(Ordering::SeqCst),
        1,
        "draining reported once"
    );
    assert_eq!(e.log.last_action.load(Ordering::SeqCst), 0);
    assert_eq!(e.queue("Pair"), (0, 0, 4, 0));
    e.close();
}

/// Deleting a waiting job must not leave it holding a slot: the queue used to pull the deleted id,
/// fail to start it, and keep it "active" forever, so the queue never drained.
#[test]
fn deleted_job_does_not_block_its_queue() {
    let srv = server(fixture(64 * 1024), Faults::default());
    let e = Engine::fresh("removed");
    e.create("Solo", 1);
    let a = e.add(&format!("{}/a.bin", srv.url), "a.bin");
    let b = e.add(&format!("{}/b.bin", srv.url), "b.bin");
    for id in [&a, &b] {
        e.wait("probe", Duration::from_secs(5), || {
            e.has(id, DF_STATUS_QUEUED)
        });
        e.assign("Solo", id);
    }
    let ca = CString::new(a.as_str()).unwrap();
    assert_eq!(unsafe { df_download_remove(e.h, ca.as_ptr()) }, DF_OK);
    e.q(df_queue_start, "Solo");
    e.wait("b completes", Duration::from_secs(10), || {
        e.has(&b, DF_STATUS_COMPLETE)
    });
    e.wait("queue drains", Duration::from_secs(2), || {
        e.log.finished.load(Ordering::SeqCst) == 1
    });
    assert_eq!(e.queue("Solo"), (0, 0, 1, 0));
    e.close();
}

/// Stopping a queue pauses its running download (it used to keep downloading) and the job resumes,
/// with intact bytes, when the queue starts again.
#[test]
fn stopping_a_queue_pauses_its_running_download() {
    let body = fixture(512 * 1024);
    let srv = server(
        body.clone(),
        Faults {
            throttle_per_64k: Some(Duration::from_millis(100)),
            ..Default::default()
        },
    );
    let e = Engine::fresh("stop");
    let id = e.add(&format!("{}/s.bin", srv.url), "s.bin");
    e.wait("probe", Duration::from_secs(5), || {
        e.has(&id, DF_STATUS_QUEUED)
    });
    e.assign("Main download queue", &id);
    e.q(df_queue_start, "Main download queue");
    e.wait("downloading", Duration::from_secs(5), || {
        e.has(&id, DF_STATUS_DOWNLOADING)
    });
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(e.q(df_queue_stop, "Main download queue"), DF_OK);
    e.wait("paused", Duration::from_secs(5), || {
        e.has(&id, DF_STATUS_PAUSED)
    });
    assert!(!e.has(&id, DF_STATUS_COMPLETE));
    assert_eq!(
        e.queue("Main download queue"),
        (1, 0, 0, 0),
        "paused job waits at the front"
    );

    e.q(df_queue_start, "Main download queue");
    e.wait("complete", Duration::from_secs(20), || {
        e.has(&id, DF_STATUS_COMPLETE)
    });
    assert_eq!(
        sha256_hex(&std::fs::read(e.root.join("out/s.bin")).unwrap()),
        sha256_hex(&body)
    );
    e.close();
}

/// Restart: membership of a built-in queue survives (its queue row was missing, so the foreign
/// key rejected every item); a finished job is not run again; overrides set while the job was
/// still probing are kept; the queue name survives the engine's progress upserts.
#[test]
fn queues_and_overrides_survive_restart_without_rerunning_finished_jobs() {
    let srv = server(fixture(128 * 1024), Faults::default());
    let root = std::env::temp_dir().join(format!("df-qreview-{}-restart", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (done, waiting);
    {
        let e = Engine::open(&root);
        done = e.add(&format!("{}/done.bin", srv.url), "done.bin");
        waiting = e.add(&format!("{}/wait.bin", srv.url), "wait.bin");
        // Set while still probing: the record does not exist yet.
        let cw = CString::new(waiting.as_str()).unwrap();
        assert_eq!(
            unsafe { df_set_job_speed_limit(e.h, cw.as_ptr(), 256) },
            DF_OK
        );
        assert_eq!(e.assign("Main download queue", &done), DF_OK);
        assert_eq!(e.assign("Main download queue", &waiting), DF_OK);
        for id in [&done, &waiting] {
            e.wait("probe", Duration::from_secs(5), || {
                e.has(id, DF_STATUS_QUEUED)
            });
        }
        // Run only the first job: start it by hand.
        let cd = CString::new(done.as_str()).unwrap();
        unsafe { df_download_start(e.h, cd.as_ptr()) };
        e.wait("done completes", Duration::from_secs(10), || {
            e.has(&done, DF_STATUS_COMPLETE)
        });
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(
            e.queue("Main download queue"),
            (1, 0, 1, 0),
            "a job run by hand left the line"
        );
        e.close();
    }
    let e = Engine::open(&root);
    assert_eq!(e.queue("Main download queue"), (1, 0, 1, 0));
    let cw = CString::new(waiting.as_str()).unwrap();
    let mut kbps = 0u64;
    assert_eq!(
        unsafe { df_download_get_speed_limit(e.h, cw.as_ptr(), &mut kbps) },
        DF_OK
    );
    assert_eq!(kbps, 256);
    let cd = CString::new(done.as_str()).unwrap();
    let mut buf = [0 as c_char; 64];
    assert_eq!(
        unsafe { df_download_get_queue_name(e.h, cd.as_ptr(), buf.as_mut_ptr(), 64) },
        DF_OK
    );
    assert_eq!(
        unsafe { CStr::from_ptr(buf.as_ptr()) }.to_str().unwrap(),
        "Main download queue"
    );

    e.q(df_queue_start, "Main download queue");
    e.wait("waiting completes", Duration::from_secs(10), || {
        e.has(&waiting, DF_STATUS_COMPLETE)
    });
    std::thread::sleep(Duration::from_millis(200));
    assert!(
        !e.has(&done, DF_STATUS_DOWNLOADING),
        "a finished job was downloaded again"
    );
    assert!(!e.has(&done, DF_STATUS_ERROR));
    e.close();
    let _ = std::fs::remove_dir_all(&root);
}

/// "Move to queue" moves: the job leaves its old queue, and a finished job goes to the new queue's
/// completed list instead of being queued to download again.
#[test]
fn move_to_queue_moves_and_never_requeues_a_finished_job() {
    let srv = server(fixture(64 * 1024), Faults::default());
    let e = Engine::fresh("move");
    e.create("Other", 1);
    let a = e.add(&format!("{}/m.bin", srv.url), "m.bin");
    e.wait("probe", Duration::from_secs(5), || {
        e.has(&a, DF_STATUS_QUEUED)
    });
    e.assign("Main download queue", &a);
    e.assign("Other", &a);
    assert_eq!(
        e.queue("Main download queue").0,
        0,
        "still in the old queue"
    );
    assert_eq!(e.queue("Other").0, 1);

    let ca = CString::new(a.as_str()).unwrap();
    unsafe { df_download_start(e.h, ca.as_ptr()) };
    e.wait("complete", Duration::from_secs(10), || {
        e.has(&a, DF_STATUS_COMPLETE)
    });
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(e.assign("Synchronization queue", &a), DF_OK);
    assert_eq!(e.queue("Synchronization queue"), (0, 0, 1, 0));
    assert_eq!(e.queue("Other"), (0, 0, 0, 0));
    assert_eq!(e.assign("No such queue", &a), DF_ERR_NOT_FOUND);
    e.close();
}

/// Schedule times: 0 is midnight (it meant "not set"), out-of-range times are rejected, and the
/// UTC offset is validated.
#[test]
fn schedule_times_accept_midnight_and_reject_garbage() {
    let e = Engine::fresh("times");
    let q = CString::new("Main download queue").unwrap();
    let rc = unsafe { df_queue_configure_full(e.h, q.as_ptr(), 2, 0, 3600, 127, 1, 0, 0) };
    assert_eq!(rc, DF_OK);
    let mut list: *mut DfQueueInfo = std::ptr::null_mut();
    let mut n = 0u32;
    unsafe { df_queue_list(e.h, &mut list, &mut n) };
    let all = unsafe { std::slice::from_raw_parts(list, n as usize) };
    let main = all
        .iter()
        .find(|i| unsafe { CStr::from_ptr(i.name) }.to_str().unwrap() == "Main download queue")
        .unwrap();
    assert_eq!(
        (
            main.schedule_type,
            main.start_time_secs,
            main.stop_time_secs
        ),
        (2, 0, 3600)
    );
    unsafe { df_queue_list_free(list, n) };
    let unset =
        unsafe { df_queue_configure_full(e.h, q.as_ptr(), 0, u64::MAX, u32::MAX, 127, 1, 0, 0) };
    assert_eq!(unset, DF_OK);
    assert_eq!(
        unsafe { df_queue_configure_full(e.h, q.as_ptr(), 2, 90_000, u32::MAX, 127, 1, 0, 0) },
        DF_ERR_ENGINE
    );
    assert_eq!(unsafe { df_scheduler_set_utc_offset(e.h, 5 * 3600) }, DF_OK);
    assert_eq!(
        unsafe { df_scheduler_set_utc_offset(e.h, 20 * 3600) },
        DF_ERR_ENGINE
    );
    e.close();
}
