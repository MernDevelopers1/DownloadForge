//! P7-6: the yt-dlp resolver against recorded, redacted output and a fake `yt-dlp` script (no
//! internet, no real yt-dlp needed).

#![cfg(unix)]

use download_ytdlp::{find, find_in, parse, resolve, version, YtdlpError};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

const PROGRESSIVE: &str = include_str!("fixtures/progressive.json");
const ADAPTIVE: &str = include_str!("fixtures/adaptive.json");

/// A fake yt-dlp: records its arguments, then prints `stdout` (or sleeps, or fails).
fn fake(dir: &Path, body: &str) -> PathBuf {
    let p = dir.join("yt-dlp");
    std::fs::write(
        &p,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"{}/args\"\n{body}\n",
            dir.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p
}

#[test]
fn recorded_outputs_are_redacted() {
    for raw in [PROGRESSIVE, ADAPTIVE] {
        assert!(!raw.to_lowercase().contains("cookie"));
        assert!(raw.contains("sig=REDACTED"));
    }
}

#[test]
fn progressive_and_adaptive_outputs_parse() {
    let r = parse(PROGRESSIVE).unwrap();
    assert_eq!(
        (r.title.as_str(), r.ext.as_str()),
        ("Sample Clip: Part 1/2", "mp4")
    );
    assert!(r.audio.is_none());
    assert_eq!(
        r.video.headers.get("Referer").map(String::as_str),
        Some("https://video.example/")
    );
    assert_eq!(r.video.filesize, Some(1048576));

    let r = parse(ADAPTIVE).unwrap();
    let audio = r.audio.expect("separate audio");
    assert!(r.video.url.contains("1080.mp4"));
    assert!(audio.url.contains("audio.m4a"));
    assert_eq!(audio.ext, "m4a");

    assert!(matches!(
        parse(r#"{"_type":"playlist","entries":[]}"#),
        Err(YtdlpError::Failed(_))
    ));
    assert!(matches!(
        parse(r#"{"title":"x","url":"file:///etc/passwd"}"#),
        Err(YtdlpError::BadOutput(_))
    ));
    assert!(matches!(parse("not json"), Err(YtdlpError::BadOutput(_))));
}

#[tokio::test]
async fn runs_extraction_only_with_the_url_after_double_dash() {
    let dir = tempfile::tempdir().unwrap();
    let fixture = dir.path().join("out.json");
    std::fs::write(&fixture, ADAPTIVE).unwrap();
    let bin = fake(dir.path(), &format!("cat '{}'", fixture.display()));
    let r = resolve(
        &bin,
        "https://video.example/watch?v=-x&list=1",
        None,
        Duration::from_secs(10),
    )
    .await
    .unwrap();
    assert!(r.audio.is_some());
    let args: Vec<String> = std::fs::read_to_string(dir.path().join("args"))
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect();
    assert!(args.contains(&"--dump-single-json".to_string()));
    assert!(args.contains(&"--no-playlist".to_string()));
    // A yt-dlp.conf next to the binary or in the working directory must not change what runs
    // (e.g. --exec, --netrc-cmd, --cookies-from-browser).
    assert!(args.contains(&"--ignore-config".to_string()));
    let dd = args
        .iter()
        .position(|a| a == "--")
        .expect("-- before the URL");
    assert_eq!(args[dd + 1], "https://video.example/watch?v=-x&list=1");
    assert_eq!(args.len(), dd + 2, "nothing after the URL");
}

#[tokio::test]
async fn failure_timeout_and_non_http_pages_are_reported() {
    let dir = tempfile::tempdir().unwrap();
    let bin = fake(
        dir.path(),
        "echo 'ERROR: [generic] Unsupported URL: https://x' >&2; exit 1",
    );
    match resolve(&bin, "https://x", None, Duration::from_secs(10)).await {
        Err(YtdlpError::Failed(m)) => assert!(m.contains("Unsupported URL"), "{m}"),
        other => panic!("{other:?}"),
    }
    let slow = tempfile::tempdir().unwrap();
    let bin = fake(slow.path(), "sleep 30");
    let started = std::time::Instant::now();
    assert!(matches!(
        resolve(&bin, "https://x", None, Duration::from_millis(300)).await,
        Err(YtdlpError::Timeout(_))
    ));
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "timeout did not stop the process"
    );
    assert!(matches!(
        resolve(&bin, "file:///etc/passwd", None, Duration::from_secs(1)).await,
        Err(YtdlpError::Failed(_))
    ));
}

#[tokio::test]
async fn finds_a_configured_binary_and_reports_its_version() {
    let dir = tempfile::tempdir().unwrap();
    let bin = fake(dir.path(), "echo 2026.10.01");
    assert_eq!(find(Some(&bin)), Some(bin.clone()));
    assert_eq!(find(Some(&dir.path().join("missing"))), None);
    let plain = dir.path().join("not-executable");
    std::fs::write(&plain, "#!/bin/sh\n").unwrap();
    assert_eq!(
        find(Some(&plain)),
        None,
        "a file that cannot run is not yt-dlp"
    );
    assert_eq!(version(&bin).await.unwrap(), "2026.10.01");
}

#[test]
fn a_bundled_copy_next_to_the_program_comes_before_path() {
    let app = tempfile::tempdir().unwrap();
    let on_path = tempfile::tempdir().unwrap();
    let path_bin = fake(on_path.path(), "echo path");
    let path_var = std::env::join_paths([on_path.path()]).unwrap();

    // Nothing bundled: the PATH copy.
    assert_eq!(
        find_in(None, Some(app.path()), Some(&path_var)),
        Some(path_bin.clone())
    );
    // Bundled next to the program: that one.
    let bundled = fake(app.path(), "echo bundled");
    assert_eq!(
        find_in(None, Some(app.path()), Some(&path_var)),
        Some(bundled.clone())
    );
    // An empty configured path means "not set"; a set one always wins.
    assert_eq!(
        find_in(Some(Path::new("")), Some(app.path()), Some(&path_var)),
        Some(bundled)
    );
    assert_eq!(
        find_in(Some(&path_bin), Some(app.path()), Some(&path_var)),
        Some(path_bin)
    );
    // Neither: none.
    let empty = tempfile::tempdir().unwrap();
    assert_eq!(find_in(None, Some(empty.path()), None), None);
}
