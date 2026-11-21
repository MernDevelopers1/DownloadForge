//! DownloadForge Media Pipeline: Lossless FFmpeg audio/video muxing,
//! HLS chunk assembly, and audio extraction.
//!
//! # MERN Stack Mental Model:
//! - Think of this like calling `child_process.spawn("ffmpeg", args)` in Node.js
//!   inside an `async` function.
//! - When downloading 1080p/4K YouTube or HLS videos, video and audio streams
//!   are served as separate HTTP files.
//! - This module invokes FFmpeg with `-c copy` (lossless re-multiplexing)
//!   which stitches video + audio together in 1-2 seconds without re-encoding!

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Media muxing and conversion errors.
/// In TypeScript terms: `type MuxerError = "FFmpegNotFound" | "ProcessFailed(code, stderr)" | "IoError"`.
#[derive(Debug, thiserror::Error)]
pub enum MuxerError {
    #[error("FFmpeg executable was not found on system")]
    FFmpegNotFound,
    #[error("FFmpeg execution failed (code {0}): {1}")]
    ProcessFailed(i32, String),
    #[error("I/O error during media processing: {0}")]
    Io(#[from] std::io::Error),
}

/// The `ffmpeg` shipped next to the program in `app_dir` (the Windows installer bundles one).
pub fn bundled_ffmpeg(app_dir: &Path) -> Option<PathBuf> {
    let exe = if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };
    Some(app_dir.join(exe)).filter(|p| p.is_file())
}

/// Discovers the `ffmpeg` binary: the bundled copy next to the running program first, then
/// `/usr/bin/ffmpeg` and `/usr/local/bin/ffmpeg`, then `ffmpeg` on `PATH`.
pub fn find_ffmpeg() -> Option<PathBuf> {
    if let Some(p) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().and_then(bundled_ffmpeg))
    {
        return Some(p);
    }
    let standard_paths = [
        PathBuf::from("/usr/bin/ffmpeg"),
        PathBuf::from("/usr/local/bin/ffmpeg"),
    ];

    for p in &standard_paths {
        if p.exists() {
            return Some(p.clone());
        }
    }

    // Fallback: check if "ffmpeg" is in PATH by running a quick version query
    if Command::new("ffmpeg")
        .arg("-version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
    {
        return Some(PathBuf::from("ffmpeg"));
    }

    None
}

/// Losslessly muxes separate video and audio files into a unified MP4 container.
///
/// Implements `ffmpeg-pipeline/SKILL.md`:
/// `ffmpeg -nostdin -v error -y -i video.mp4 -i audio.m4a -map 0:v:0 -map 1:a:0 -c copy -movflags +faststart output.mp4`
///
/// In MERN/Node.js terms:
/// ```js
/// async function muxVideoAndAudio(videoPath, audioPath, outputPath) {
///   const proc = spawn("ffmpeg", [
///     "-nostdin", "-v", "error", "-y",
///     "-i", videoPath, "-i", audioPath,
///     "-map", "0:v:0", "-map", "1:a:0",
///     "-c", "copy", "-movflags", "+faststart",
///     outputPath
///   ]);
///   ...
/// }
/// ```
pub fn mux_video_and_audio(
    video_path: &Path,
    audio_path: &Path,
    output_path: &Path,
) -> Result<(), MuxerError> {
    let ffmpeg_bin = find_ffmpeg().ok_or(MuxerError::FFmpegNotFound)?;

    let output = Command::new(ffmpeg_bin)
        .arg("-nostdin")
        .arg("-v")
        .arg("error")
        .arg("-y")
        .arg("-i")
        .arg(video_path)
        .arg("-i")
        .arg(audio_path)
        .arg("-map")
        .arg("0:v:0")
        .arg("-map")
        .arg("1:a:0")
        .arg("-c")
        .arg("copy")
        .arg("-movflags")
        .arg("+faststart")
        .arg(output_path)
        .stdin(Stdio::null())
        .output()?;

    if !output.status.success() {
        let code = output.status.code().unwrap_or(-1);
        let err_msg = String::from_utf8_lossy(&output.stderr).to_string();
        return Err(MuxerError::ProcessFailed(code, err_msg));
    }

    Ok(())
}

/// Extracts the audio track from a video file and converts it to high-quality MP3.
///
/// Implements `ffmpeg-pipeline/SKILL.md`:
/// `ffmpeg -nostdin -v error -y -i source.mp4 -map 0:a:0 -vn -c:a libmp3lame -q:a 2 output.mp3`
pub fn extract_audio_to_mp3(input_path: &Path, output_path: &Path) -> Result<(), MuxerError> {
    let ffmpeg_bin = find_ffmpeg().ok_or(MuxerError::FFmpegNotFound)?;

    let output = Command::new(ffmpeg_bin)
        .arg("-nostdin")
        .arg("-v")
        .arg("error")
        .arg("-y")
        .arg("-i")
        .arg(input_path)
        .arg("-map")
        .arg("0:a:0")
        .arg("-vn")
        .arg("-c:a")
        .arg("libmp3lame")
        .arg("-q:a")
        .arg("2")
        .arg(output_path)
        .stdin(Stdio::null())
        .output()?;

    if !output.status.success() {
        let code = output.status.code().unwrap_or(-1);
        let err_msg = String::from_utf8_lossy(&output.stderr).to_string();
        return Err(MuxerError::ProcessFailed(code, err_msg));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_find_ffmpeg_available() {
        // System has /usr/bin/ffmpeg installed
        let bin = find_ffmpeg();
        assert!(bin.is_some(), "ffmpeg should be found on system");
    }

    #[test]
    fn bundled_ffmpeg_is_found_next_to_the_program() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(bundled_ffmpeg(dir.path()), None);
        let name = if cfg!(windows) {
            "ffmpeg.exe"
        } else {
            "ffmpeg"
        };
        std::fs::write(dir.path().join(name), b"").unwrap();
        assert_eq!(bundled_ffmpeg(dir.path()), Some(dir.path().join(name)));
    }
}
