//! P7-10 (`--features torrent`): magnet links and .torrent files download through the engine.
//! Fully offline: a local seeder session, a mock HTTP tracker that points at it, DHT off.
#![cfg(feature = "torrent")]

use download_ffi::*;
use download_testkit::{fixture, sha256_hex};
use std::ffi::{c_void, CStr, CString};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener};
use std::os::raw::c_char;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

type Log = Mutex<Vec<(String, i32, Option<String>, Option<String>)>>;

unsafe extern "C" fn on_progress(d: *const DfProgressData, user: *mut c_void) {
    let d = &*d;
    let s =
        |p: *const c_char| (!p.is_null()).then(|| CStr::from_ptr(p).to_string_lossy().into_owned());
    (*(user as *const Log)).lock().unwrap().push((
        s(d.job_id).unwrap_or_default(),
        d.status,
        s(d.final_path),
        s(d.error_message),
    ));
}

/// A tracker that answers every announce with one peer: the seeder.
fn mock_tracker(peer: SocketAddr) -> String {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!(
        "http://127.0.0.1:{}/announce",
        l.local_addr().unwrap().port()
    );
    std::thread::spawn(move || {
        for mut s in l.incoming().flatten() {
            let mut buf = [0u8; 4096];
            let _ = s.read(&mut buf);
            let SocketAddr::V4(v4) = peer else { continue };
            let mut peers = v4.ip().octets().to_vec();
            peers.extend_from_slice(&v4.port().to_be_bytes());
            let mut body = b"d8:intervali60e5:peers6:".to_vec();
            body.extend_from_slice(&peers);
            body.push(b'e');
            let _ = s.write_all(
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                )
                .as_bytes(),
            );
            let _ = s.write_all(&body);
        }
    });
    url
}

struct Seed {
    _rt: tokio::runtime::Runtime,
    _session: std::sync::Arc<librqbit::Session>,
    torrent: Vec<u8>,
    magnet: String,
    content: Vec<u8>,
}

fn seed(dir: &Path, name: &str, size: usize) -> Seed {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let content = fixture(size);
    std::fs::create_dir_all(dir).unwrap();
    let file = dir.join(name);
    std::fs::write(&file, &content).unwrap();
    let (session, torrent, magnet) = rt.block_on(async {
        let session = librqbit::Session::new_with_opts(
            dir.to_path_buf(),
            librqbit::SessionOptions {
                dht: None,
                listen: Some(librqbit::ListenerOptions {
                    listen_addr: "127.0.0.1:0".parse().unwrap(),
                    ..Default::default()
                }),
                disable_local_service_discovery: true,
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let peer = session.listen_addr().expect("seeder listens");
        let tracker = mock_tracker(peer);
        let created = librqbit::create_torrent(
            &file,
            librqbit::CreateTorrentOptions {
                trackers: vec![tracker.clone()],
                piece_length: Some(16 * 1024),
                ..Default::default()
            },
            &librqbit::spawn_utils::BlockingSpawner::new(2),
        )
        .await
        .unwrap();
        let bytes = created.as_bytes().unwrap().to_vec();
        let magnet = format!(
            "magnet:?xt=urn:btih:{}&dn={name}&tr={}",
            created.info_hash().as_string(),
            tracker.replace(':', "%3A").replace('/', "%2F")
        );
        let h = match session
            .add_torrent(
                librqbit::AddTorrent::TorrentFileBytes(bytes.clone().into()),
                Some(librqbit::AddTorrentOptions {
                    output_folder: Some(dir.to_string_lossy().into_owned()),
                    overwrite: true,
                    ..Default::default()
                }),
            )
            .await
            .unwrap()
        {
            librqbit::AddTorrentResponse::Added(_, h)
            | librqbit::AddTorrentResponse::AlreadyManaged(_, h) => h,
            _ => panic!("seeder"),
        };
        h.wait_until_completed().await.unwrap();
        (session, bytes, magnet)
    });
    Seed {
        _rt: rt,
        _session: session,
        torrent,
        magnet,
        content,
    }
}

fn engine(root: &Path) -> (DfEngineHandle, &'static Log) {
    let parts = CString::new(root.join("parts").to_str().unwrap()).unwrap();
    let h = unsafe { df_engine_create(parts.as_ptr()) };
    assert!(!h.is_null());
    let (k, v) = (
        CString::new("torrent.dht").unwrap(),
        CString::new("false").unwrap(),
    );
    assert_eq!(
        unsafe { df_setting_set(h, k.as_ptr(), v.as_ptr()) },
        DF_OK,
        "no DHT: tests stay offline"
    );
    let log: &'static Log = Box::leak(Box::new(Mutex::new(Vec::new())));
    unsafe { df_set_progress_callback(h, Some(on_progress), log as *const Log as *mut c_void) };
    (h, log)
}

fn download(h: DfEngineHandle, log: &Log, source: &str, out: &Path) -> String {
    let (s, d) = (
        CString::new(source).unwrap(),
        CString::new(out.to_str().unwrap()).unwrap(),
    );
    let mut id = [0 as c_char; 64];
    assert_eq!(
        unsafe { df_download_add_torrent(h, s.as_ptr(), d.as_ptr(), id.as_mut_ptr(), 64) },
        DF_OK
    );
    let id_s = unsafe { CStr::from_ptr(id.as_ptr()) }
        .to_string_lossy()
        .into_owned();
    assert_eq!(unsafe { df_download_start(h, id.as_ptr()) }, DF_OK);
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        if let Some(p) = log
            .lock()
            .unwrap()
            .iter()
            .find(|e| e.0 == id_s && e.1 == DF_STATUS_COMPLETE)
            .and_then(|e| e.2.clone())
        {
            return p;
        }
        if let Some(e) = log
            .lock()
            .unwrap()
            .iter()
            .find(|e| e.0 == id_s && e.1 == DF_STATUS_ERROR)
        {
            panic!("torrent failed: {e:?}");
        }
        assert!(Instant::now() < deadline, "torrent did not finish");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn root(name: &str) -> PathBuf {
    let r = std::env::temp_dir().join(format!("df-torrent-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&r);
    r
}

#[test]
fn magnet_and_torrent_file_download_and_match_sha256() {
    assert_eq!(df_torrent_supported(), 1);
    let r = root("both");
    let s = seed(&r.join("seed"), "movie.bin", 3 * 1024 * 1024 + 11);
    let (h, log) = engine(&r);

    let p = download(h, log, &s.magnet, &r.join("out-magnet"));
    assert!(p.ends_with("movie.bin"), "{p}");
    assert_eq!(
        sha256_hex(&std::fs::read(&p).unwrap()),
        sha256_hex(&s.content)
    );

    let tf = r.join("movie.torrent");
    std::fs::write(&tf, &s.torrent).unwrap();
    let p = download(h, log, tf.to_str().unwrap(), &r.join("out-file"));
    assert_eq!(
        sha256_hex(&std::fs::read(&p).unwrap()),
        sha256_hex(&s.content)
    );

    // magnet links never come from the browser path.
    let (u, d, hdr) = (
        CString::new(s.magnet.as_str()).unwrap(),
        CString::new("/tmp").unwrap(),
        CString::new("{}").unwrap(),
    );
    let mut id = [0 as c_char; 64];
    assert_eq!(
        unsafe {
            df_download_add_with_headers(
                h,
                u.as_ptr(),
                std::ptr::null(),
                d.as_ptr(),
                1,
                hdr.as_ptr(),
                id.as_mut_ptr(),
                64,
            )
        },
        DF_ERR_ENGINE
    );
    unsafe { df_engine_destroy(h) };
    let _ = std::fs::remove_dir_all(&r);
}
