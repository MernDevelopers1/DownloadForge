//! P7-7 through the C ABI: a download with a conversion completes as the converted file (MP3
//! with bitrate and title, SRT from WebVTT); the conversion survives a restart; a failed
//! conversion keeps the download. Media is generated locally by ffmpeg (tests skip without it).

use download_ffi::*;
use download_testkit::{Faults, MockServer};
use std::ffi::{c_void, CStr, CString};
use std::os::raw::c_char;
use std::path::{Path, PathBuf};
use std::process::Command;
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

fn ffmpeg() -> Option<PathBuf> {
    ["/usr/bin/ffmpeg", "/usr/local/bin/ffmpeg"]
        .iter()
        .map(PathBuf::from)
        .find(|p| p.exists())
}

fn probe(path: &str, what: &str) -> String {
    let out = Command::new(ffmpeg().unwrap().with_file_name("ffprobe"))
        .args([
            "-v",
            "error",
            "-show_entries",
            what,
            "-of",
            "default=nw=1:nk=1",
            path,
        ])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn aac_bytes() -> Vec<u8> {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let dir = tempfile_dir(&format!(
        "aac-src-{}",
        N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
    ));
    let f = dir.join("a.m4a");
    assert!(Command::new(ffmpeg().unwrap())
        .args([
            "-nostdin",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=330:duration=2",
            "-c:a",
            "aac"
        ])
        .arg(&f)
        .status()
        .unwrap()
        .success());
    std::fs::read(f).unwrap()
}

fn tempfile_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("df-convert-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

struct Eng {
    h: DfEngineHandle,
    log: &'static Log,
    root: PathBuf,
}

impl Eng {
    fn open(root: &Path) -> Self {
        let parts = CString::new(root.join("parts").to_str().unwrap()).unwrap();
        let h = unsafe { df_engine_create(parts.as_ptr()) };
        assert!(!h.is_null());
        let log: &'static Log = Box::leak(Box::new(Mutex::new(Vec::new())));
        unsafe { df_set_progress_callback(h, Some(on_progress), log as *const Log as *mut c_void) };
        Self {
            h,
            log,
            root: root.to_path_buf(),
        }
    }

    fn add(&self, url: &str, name: &str) -> String {
        let (u, n, d) = (
            CString::new(url).unwrap(),
            CString::new(name).unwrap(),
            CString::new(self.root.join("out").to_str().unwrap()).unwrap(),
        );
        let mut id = [0 as c_char; 64];
        assert_eq!(
            unsafe {
                df_download_add(
                    self.h,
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
        unsafe { CStr::from_ptr(id.as_ptr()) }
            .to_string_lossy()
            .into_owned()
    }

    fn convert(&self, id: &str, fmt: &str, kbps: u32, title: Option<&str>) -> i32 {
        let (i, f) = (CString::new(id).unwrap(), CString::new(fmt).unwrap());
        let t = title.map(|t| CString::new(t).unwrap());
        unsafe {
            df_download_set_conversion(
                self.h,
                i.as_ptr(),
                f.as_ptr(),
                kbps,
                t.as_ref().map_or(std::ptr::null(), |t| t.as_ptr()),
            )
        }
    }

    fn start(&self, id: &str) {
        let i = CString::new(id).unwrap();
        assert_eq!(unsafe { df_download_start(self.h, i.as_ptr()) }, DF_OK);
    }

    fn wait(&self, id: &str, status: i32) -> Ev {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if let Some(e) = self
                .log
                .lock()
                .unwrap()
                .iter()
                .find(|e| e.job == id && e.status == status)
            {
                return e.clone();
            }
            assert!(
                Instant::now() < deadline,
                "no status {status}: {:?}",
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
}

impl Drop for Eng {
    fn drop(&mut self) {
        unsafe { df_engine_destroy(self.h) };
    }
}

fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap()
}

#[test]
fn audio_download_completes_as_a_real_mp3_with_title() {
    if ffmpeg().is_none() {
        return;
    }
    let rt = rt();
    let srv = rt.block_on(MockServer::start(aac_bytes(), Faults::default()));
    let root = tempfile_dir("mp3");
    let e = Eng::open(&root);
    let id = e.add(&srv.url, "Song.m4a");
    assert_eq!(e.convert(&id, "mp3", 128, Some("Song Title")), DF_OK);
    e.start(&id);
    let done = e.wait(&id, DF_STATUS_COMPLETE);
    let path = done.final_path.expect("final path");
    assert!(path.ends_with("Song.mp3"), "{path}");
    // The only Complete event is the converted one.
    assert_eq!(
        e.log
            .lock()
            .unwrap()
            .iter()
            .filter(|x| x.job == id && x.status == DF_STATUS_COMPLETE)
            .count(),
        1
    );
    assert_eq!(probe(&path, "stream=codec_name"), "mp3");
    assert_eq!(probe(&path, "format_tags=title"), "Song Title");
    assert!(
        !root.join("out/Song.m4a").exists(),
        "the unconverted file was left behind"
    );
}

#[test]
fn webvtt_subtitles_complete_as_srt() {
    let rt = rt();
    let vtt = b"WEBVTT\n\n00:00:01.000 --> 00:00:02.500\nHello <b>there</b>\n".to_vec();
    let srv = rt.block_on(MockServer::start(vtt, Faults::default()));
    let root = tempfile_dir("srt");
    let e = Eng::open(&root);
    let id = e.add(&srv.url, "Clip.en.vtt");
    assert_eq!(e.convert(&id, "srt", 0, None), DF_OK);
    e.start(&id);
    let path = e.wait(&id, DF_STATUS_COMPLETE).final_path.unwrap();
    assert!(path.ends_with("Clip.en.srt"), "{path}");
    assert_eq!(
        std::fs::read_to_string(path).unwrap(),
        "1\n00:00:01,000 --> 00:00:02,500\nHello there\n\n"
    );
}

#[test]
fn a_conversion_survives_a_restart() {
    if ffmpeg().is_none() {
        return;
    }
    let rt = rt();
    let srv = rt.block_on(MockServer::start(aac_bytes(), Faults::default()));
    let root = tempfile_dir("restart");
    let id = {
        let e = Eng::open(&root);
        let id = e.add(&srv.url, "Later.m4a");
        e.wait(&id, DF_STATUS_QUEUED);
        assert_eq!(e.convert(&id, "mp3", 0, None), DF_OK);
        id
    };
    let e = Eng::open(&root);
    e.start(&id);
    let path = e.wait(&id, DF_STATUS_COMPLETE).final_path.unwrap();
    assert!(path.ends_with("Later.mp3"), "{path}");
    assert_eq!(probe(&path, "stream=codec_name"), "mp3");
}

#[test]
fn a_failed_conversion_keeps_the_download() {
    if ffmpeg().is_none() {
        return;
    }
    let rt = rt();
    let srv = rt.block_on(MockServer::start(
        b"definitely not audio".to_vec(),
        Faults::default(),
    ));
    let root = tempfile_dir("fail");
    let e = Eng::open(&root);
    let id = e.add(&srv.url, "Broken.m4a");
    assert_eq!(
        e.convert(&id, "exe", 0, None),
        DF_ERR_ENGINE,
        "unknown formats are refused"
    );
    assert_eq!(e.convert(&id, "mp3", 0, None), DF_OK);
    e.start(&id);
    let err = e.wait(&id, DF_STATUS_ERROR);
    assert_eq!(err.code.as_deref(), Some("CONVERT_FAILED"));
    assert!(
        root.join("out/Broken.m4a").exists(),
        "the downloaded file was lost"
    );
}
