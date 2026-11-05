use download_api::*;
use std::collections::HashMap;

#[test]
fn test_api_version_constant() {
    assert_eq!(API_VERSION, 1);
}

#[test]
fn test_error_code_all_variants_roundtrip() {
    let codes = [
        ErrorCode::UrlInvalid,
        ErrorCode::PathInvalid,
        ErrorCode::Network,
        ErrorCode::HttpNotOk,
        ErrorCode::RangeNotSupported,
        ErrorCode::Integrity,
        ErrorCode::Io,
        ErrorCode::Database,
        ErrorCode::NotFound,
        ErrorCode::AlreadyRunning,
        ErrorCode::Cancelled,
        ErrorCode::MuxFailed,
        ErrorCode::SessionExpired,
        ErrorCode::ProbeFailed,
        ErrorCode::Internal,
    ];

    for code in codes {
        let serialized = serde_json::to_string(&code).expect("serialize code");
        let deserialized: ErrorCode = serde_json::from_str(&serialized).expect("deserialize code");
        assert_eq!(code, deserialized);
        assert_eq!(code.as_str(), code.to_string());
        assert_eq!(ErrorCode::from_code_str(code.as_str()), Some(code));
        assert!(!code.user_facing_message().is_empty());
    }
}

#[test]
fn test_models_roundtrip() {
    let seg = VisualizerSegment {
        index: 3,
        start: 1024,
        end: 2048,
        downloaded: 512,
        done: false,
    };
    let seg_json = serde_json::to_string(&seg).unwrap();
    let seg_back: VisualizerSegment = serde_json::from_str(&seg_json).unwrap();
    assert_eq!(seg, seg_back);

    let snap = ProgressSnapshot {
        total_bytes: 4096,
        downloaded_bytes: 2048,
        speed_bytes_per_sec: 102400,
        percent: 50.0,
        segments: vec![seg],
    };
    let snap_json = serde_json::to_string(&snap).unwrap();
    let snap_back: ProgressSnapshot = serde_json::from_str(&snap_json).unwrap();
    assert_eq!(snap, snap_back);

    let job_info = JobInfo {
        id: "test-uuid-42".to_string(),
        url: "https://example.com/file.iso".to_string(),
        filename: "file.iso".to_string(),
        directory: "/tmp/downloads".to_string(),
        final_path: Some("/tmp/downloads/file.iso".to_string()),
        total_bytes: 1048576,
        downloaded_bytes: 1048576,
        status: "complete".to_string(),
        error_code: None,
        error_message: None,
        category: "Programs".to_string(),
    };
    let info_json = serde_json::to_string(&job_info).unwrap();
    let info_back: JobInfo = serde_json::from_str(&info_json).unwrap();
    assert_eq!(job_info, info_back);
}

#[test]
fn test_commands_roundtrip() {
    let mut headers = HashMap::new();
    headers.insert("User-Agent".to_string(), "DownloadForge/0.1".to_string());

    let commands = vec![
        Command::Add {
            url: "https://example.com/test.zip".to_string(),
            filename: Some("test.zip".to_string()),
            directory: "/home/user/Downloads".to_string(),
            connections: Some(8),
            headers: Some(headers.clone()),
        },
        Command::AddAdaptive {
            video_url: "https://example.com/v.mp4".to_string(),
            audio_url: "https://example.com/a.m4a".to_string(),
            filename: Some("muxed.mp4".to_string()),
            directory: "/home/user/Downloads".to_string(),
            connections: Some(4),
            headers: Some(headers.clone()),
        },
        Command::AddSabr {
            sabr_json: r#"{"videoId":"dQw4w9WgXcQ"}"#.to_string(),
            filename: Some("sabr.mp4".to_string()),
            directory: "/home/user/Downloads".to_string(),
            headers: Some(headers),
        },
        Command::Start {
            job_id: "job-1".to_string(),
        },
        Command::Pause {
            job_id: "job-2".to_string(),
        },
        Command::Stop {
            job_id: "job-3".to_string(),
        },
        Command::StopAll,
        Command::Remove {
            job_id: "job-4".to_string(),
        },
        Command::GetStatus {
            job_id: "job-5".to_string(),
        },
        Command::ListJobs,
        Command::SetSpeedLimit {
            bytes_per_sec: 1048576,
        },
        Command::SetCategory {
            job_id: "job-6".to_string(),
            category: "Video".to_string(),
        },
        Command::AddSiteCredential {
            pattern: "https://*.example.com/*".to_string(),
            username: "admin".to_string(),
            password: Some("secret123".to_string()),
            token: None,
        },
        Command::RemoveSiteCredential { id: 42 },
    ];

    for cmd in commands {
        let json = serde_json::to_string(&cmd).expect("serialize command");
        let back: Command = serde_json::from_str(&json).expect("deserialize command");
        assert_eq!(cmd, back);
    }
}

#[test]
fn test_events_roundtrip() {
    let seg = VisualizerSegment {
        index: 0,
        start: 0,
        end: 1000,
        downloaded: 1000,
        done: true,
    };

    let events = vec![
        Event::JobQueued {
            job_id: "job-1".to_string(),
        },
        Event::JobProbing {
            job_id: "job-2".to_string(),
        },
        Event::JobDownloading {
            job_id: "job-3".to_string(),
            total_bytes: 1000,
            downloaded_bytes: 500,
            speed_bytes_per_sec: 250000,
            percent: 50.0,
            segments: vec![seg],
        },
        Event::JobPaused {
            job_id: "job-4".to_string(),
            downloaded_bytes: 500,
            total_bytes: 1000,
        },
        Event::JobStopped {
            job_id: "job-5".to_string(),
            downloaded_bytes: 500,
            total_bytes: 1000,
        },
        Event::JobAssembling {
            job_id: "job-6".to_string(),
            percent: 99.0,
        },
        Event::JobVerifying {
            job_id: "job-7".to_string(),
        },
        Event::JobComplete {
            job_id: "job-8".to_string(),
            final_path: "/tmp/done.bin".to_string(),
            total_bytes: 1000,
        },
        Event::JobError {
            job_id: "job-9".to_string(),
            code: ErrorCode::Network,
            message: "Connection timed out".to_string(),
        },
        Event::SpeedReport {
            total_speed_bytes_per_sec: 500000,
            active_count: 2,
        },
    ];

    for ev in events {
        let json = serde_json::to_string(&ev).expect("serialize event");
        let back: Event = serde_json::from_str(&json).expect("deserialize event");
        assert_eq!(ev, back);
    }
}
