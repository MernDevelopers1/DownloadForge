//! Post-download conversion (P7-7): MP3 / M4A with a bitrate and a title tag, MKV / MP4 remux
//! (streams copied, never re-encoded), and WebVTT subtitles to SRT (pure Rust).
//!
//! ffmpeg runs with `-nostdin`, no shell, and writes to a temporary name that replaces the
//! result only on success, so a failed conversion never leaves a half-written file under the
//! final name.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::muxer::{find_ffmpeg, MuxerError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConvertTarget {
    Mp3 { kbps: u32 },
    M4a { kbps: u32 },
    Mkv,
    Mp4,
    Srt,
}

impl ConvertTarget {
    /// `mp3` / `m4a` (bitrate 32..=320 kbps, 0 = 192), `mkv`, `mp4`, `srt`.
    pub fn parse(format: &str, kbps: u32) -> Option<Self> {
        let k = if kbps == 0 { 192 } else { kbps };
        let audio_ok = (32..=320).contains(&k);
        match format.trim().to_ascii_lowercase().as_str() {
            "mp3" if audio_ok => Some(Self::Mp3 { kbps: k }),
            "m4a" | "aac" if audio_ok => Some(Self::M4a { kbps: k }),
            "mkv" => Some(Self::Mkv),
            "mp4" => Some(Self::Mp4),
            "srt" => Some(Self::Srt),
            _ => None,
        }
    }

    pub fn extension(&self) -> &'static str {
        match self {
            Self::Mp3 { .. } => "mp3",
            Self::M4a { .. } => "m4a",
            Self::Mkv => "mkv",
            Self::Mp4 => "mp4",
            Self::Srt => "srt",
        }
    }

    pub fn as_setting(&self) -> (String, u32) {
        match self {
            Self::Mp3 { kbps } | Self::M4a { kbps } => (self.extension().into(), *kbps),
            _ => (self.extension().into(), 0),
        }
    }
}

/// `dir/name.ext` with the target's extension (a `.mp3` that holds AAC stays `.mp3` after a real
/// conversion).
pub fn output_path(input: &Path, target: &ConvertTarget) -> PathBuf {
    input.with_extension(target.extension())
}

/// Converts `input` to `target`; returns the final path. The input is removed on success when
/// the output has another name.
pub fn convert(
    input: &Path,
    target: &ConvertTarget,
    title: Option<&str>,
) -> Result<PathBuf, MuxerError> {
    let output = output_path(input, target);
    let tmp = output.with_extension(format!("converting.{}", target.extension()));
    let _ = std::fs::remove_file(&tmp);
    if *target == ConvertTarget::Srt {
        let raw = std::fs::read(input)?;
        std::fs::write(&tmp, vtt_to_srt(&String::from_utf8_lossy(&raw)))?;
    } else {
        let ffmpeg = find_ffmpeg().ok_or(MuxerError::FFmpegNotFound)?;
        let mut cmd = Command::new(ffmpeg);
        cmd.args(["-nostdin", "-v", "error", "-y", "-i"]).arg(input);
        match target {
            ConvertTarget::Mp3 { kbps } => {
                cmd.args(["-map", "0:a:0", "-vn", "-c:a", "libmp3lame", "-b:a"])
                    .arg(format!("{kbps}k"))
                    .args(["-id3v2_version", "3"]);
            }
            ConvertTarget::M4a { kbps } => {
                cmd.args(["-map", "0:a:0", "-vn", "-c:a", "aac", "-b:a"])
                    .arg(format!("{kbps}k"));
            }
            ConvertTarget::Mkv => {
                cmd.args(["-map", "0", "-c", "copy"]);
            }
            ConvertTarget::Mp4 => {
                cmd.args(["-map", "0", "-c", "copy", "-movflags", "+faststart"]);
            }
            ConvertTarget::Srt => unreachable!(),
        }
        if let Some(t) = title.filter(|t| !t.trim().is_empty()) {
            cmd.arg("-metadata").arg(format!("title={}", t.trim()));
        }
        // The temporary name has the real extension last, so ffmpeg picks the right muxer.
        let out = cmd.arg(&tmp).stdin(Stdio::null()).output()?;
        if !out.status.success() {
            let _ = std::fs::remove_file(&tmp);
            return Err(MuxerError::ProcessFailed(
                out.status.code().unwrap_or(-1),
                String::from_utf8_lossy(&out.stderr)
                    .chars()
                    .take(500)
                    .collect(),
            ));
        }
    }
    std::fs::rename(&tmp, &output)?;
    if output != input {
        let _ = std::fs::remove_file(input);
    }
    Ok(output)
}

/// WebVTT to SubRip: numbered cues, `,` as the millisecond separator, hours always present,
/// cue settings and NOTE/STYLE/REGION blocks dropped, voice/class tags removed.
pub fn vtt_to_srt(vtt: &str) -> String {
    let text = vtt.replace("\r\n", "\n").replace('\r', "\n");
    let mut out = String::new();
    let mut n = 0;
    for block in text.split("\n\n") {
        let lines: Vec<&str> = block.lines().filter(|l| !l.trim().is_empty()).collect();
        let Some(pos) = lines.iter().position(|l| l.contains("-->")) else {
            continue; // header, NOTE, STYLE, REGION
        };
        let Some((start, end)) = parse_timing(lines[pos]) else {
            continue;
        };
        let body: Vec<String> = lines[pos + 1..].iter().map(|l| strip_tags(l)).collect();
        if body.iter().all(|l| l.trim().is_empty()) {
            continue;
        }
        n += 1;
        out.push_str(&format!("{n}\n{start} --> {end}\n{}\n\n", body.join("\n")));
    }
    out
}

fn parse_timing(line: &str) -> Option<(String, String)> {
    let (a, rest) = line.split_once("-->")?;
    let b = rest.split_whitespace().next()?;
    Some((srt_time(a.trim())?, srt_time(b.trim())?))
}

fn srt_time(t: &str) -> Option<String> {
    let (hms, ms) = t.split_once('.')?;
    let parts: Vec<&str> = hms.split(':').collect();
    let (h, m, s) = match parts.as_slice() {
        [m, s] => ("0", *m, *s),
        [h, m, s] => (*h, *m, *s),
        _ => return None,
    };
    let num = |v: &str| v.parse::<u32>().ok();
    Some(format!(
        "{:02}:{:02}:{:02},{:03}",
        num(h)?,
        num(m)?,
        num(s)?,
        num(ms.get(..3)?)?
    ))
}

fn strip_tags(line: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in line.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn webvtt_becomes_numbered_srt() {
        let vtt = "WEBVTT\nKind: captions\nLanguage: en\n\nNOTE a comment\n\n00:01.000 --> 00:04.250 align:start position:0%\n<v Roger>Hello &amp; <c.yellow>welcome</c></v>\n\n1:02:03.004 --> 1:02:05.000\nLine one\nLine two\n\n00:09.000 --> 00:10.000\n<c></c>\n";
        assert_eq!(
            vtt_to_srt(vtt),
            "1\n00:00:01,000 --> 00:00:04,250\nHello & welcome\n\n2\n01:02:03,004 --> 01:02:05,000\nLine one\nLine two\n\n"
        );
    }

    #[test]
    fn targets_parse_with_bitrate_bounds() {
        assert_eq!(
            ConvertTarget::parse("MP3", 0),
            Some(ConvertTarget::Mp3 { kbps: 192 })
        );
        assert_eq!(
            ConvertTarget::parse("m4a", 128),
            Some(ConvertTarget::M4a { kbps: 128 })
        );
        assert_eq!(ConvertTarget::parse("mp3", 1000), None);
        assert_eq!(ConvertTarget::parse("exe", 0), None);
        assert_eq!(
            output_path(Path::new("/d/a.webm"), &ConvertTarget::Mkv),
            Path::new("/d/a.mkv")
        );
    }

    /// Real media made by ffmpeg itself (skipped where ffmpeg is missing).
    fn ffmpeg_or_skip() -> Option<PathBuf> {
        let f = find_ffmpeg();
        if f.is_none() {
            eprintln!("ffmpeg not installed; skipping");
        }
        f
    }

    fn probe(path: &Path, what: &str) -> String {
        let ffprobe = find_ffmpeg().unwrap().with_file_name("ffprobe");
        let out = Command::new(ffprobe)
            .args([
                "-v",
                "error",
                "-show_entries",
                what,
                "-of",
                "default=nw=1:nk=1",
            ])
            .arg(path)
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    #[test]
    fn audio_converts_to_mp3_with_bitrate_and_title_and_video_remuxes() {
        let Some(ffmpeg) = ffmpeg_or_skip() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        // "song.mp3" that really holds AAC in MP4: what a mislabeled audio-only download looks like.
        let src = dir.path().join("src.m4a");
        assert!(Command::new(&ffmpeg)
            .args([
                "-nostdin",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=2",
                "-c:a",
                "aac"
            ])
            .arg(&src)
            .status()
            .unwrap()
            .success());
        let mislabeled = dir.path().join("song.mp3");
        std::fs::rename(&src, &mislabeled).unwrap();
        let out = convert(
            &mislabeled,
            &ConvertTarget::Mp3 { kbps: 128 },
            Some("My Song"),
        )
        .unwrap();
        assert_eq!(out, mislabeled);
        assert_eq!(probe(&out, "stream=codec_name"), "mp3");
        assert_eq!(probe(&out, "format_tags=title"), "My Song");
        let br: u64 = probe(&out, "format=bit_rate").parse().unwrap();
        assert!((100_000..=160_000).contains(&br), "bitrate {br}");
        assert!(!dir.path().join("song.converting.mp3").exists());

        let video = dir.path().join("clip.mp4");
        assert!(Command::new(&ffmpeg)
            .args([
                "-nostdin",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc=size=64x48:duration=1",
                "-c:v",
                "mpeg4"
            ])
            .arg(&video)
            .status()
            .unwrap()
            .success());
        let mkv = convert(&video, &ConvertTarget::Mkv, None).unwrap();
        assert_eq!(mkv, dir.path().join("clip.mkv"));
        assert!(!video.exists());
        assert_eq!(
            probe(&mkv, "stream=codec_name"),
            "mpeg4",
            "remux must copy, not re-encode"
        );
    }

    #[test]
    fn a_failed_conversion_keeps_the_input_and_leaves_no_partial_file() {
        if ffmpeg_or_skip().is_none() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let bad = dir.path().join("broken.webm");
        std::fs::write(&bad, b"not media").unwrap();
        assert!(convert(&bad, &ConvertTarget::Mp3 { kbps: 192 }, None).is_err());
        assert!(bad.exists());
        assert!(!dir.path().join("broken.mp3").exists());
        assert!(!dir.path().join("broken.converting.mp3").exists());
    }
}
