//! Instagram media parsing for photo, carousel, and photo+music posts (P12F-2).

use serde::Deserialize;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstagramItemKind {
    Photo,
    Video,
    Audio,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstagramItem {
    pub url: String,
    pub filename: String,
    pub kind: InstagramItemKind,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstagramPost {
    pub user: String,
    pub shortcode: String,
    pub title: String,
    pub items: Vec<InstagramItem>,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum InstagramError {
    #[error("Invalid Instagram shortcode")]
    InvalidShortcode,
    #[error("JSON parse error: {0}")]
    JsonError(String),
    #[error("No media items found in post")]
    NoMediaItems,
    #[error("Login required (HTTP {0})")]
    LoginRequired(u16),
}

/// Extracts shortcode from Instagram URL (/p/X, /reel/X, /reels/X, /tv/X).
pub fn shortcode(url: &str) -> Option<&str> {
    let url = url.trim();
    let lower = url.to_lowercase();
    if !lower.contains("instagram.com") {
        return None;
    }
    let without_proto = url.split("://").nth(1).unwrap_or(url);
    let parts: Vec<&str> = without_proto.split('/').filter(|s| !s.is_empty()).collect();
    for i in 1..parts.len() {
        let seg = parts[i].split('?').next().unwrap_or("");
        if seg == "p" || seg == "reel" || seg == "reels" || seg == "tv" {
            if let Some(code_seg) = parts.get(i + 1) {
                let code = code_seg.split('?').next().unwrap_or("").trim();
                if !code.is_empty()
                    && code
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                {
                    return Some(code);
                }
            }
        }
    }
    None
}

/// Converts base64 shortcode to numeric media id used by Instagram API.
pub fn media_id(shortcode: &str) -> Option<String> {
    const ALPHABET: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut n: u128 = 0;
    for c in shortcode.chars() {
        let idx = ALPHABET.find(c)? as u128;
        n = n.checked_mul(64)?.checked_add(idx)?;
    }
    Some(n.to_string())
}

/// Extracts the file extension, inspecting query parameter stp=dst-<fmt> first.
pub fn extension_of(url: &str, fallback: &str) -> String {
    if let Some(pos) = url.find("dst-") {
        let sub = &url[pos + 4..];
        let ext = sub
            .split(|c: char| !c.is_ascii_alphabetic())
            .next()
            .unwrap_or("");
        if matches!(ext, "jpg" | "jpeg" | "png" | "webp") {
            return ext.to_string();
        }
    }
    if let Some(path) = url.split('?').next() {
        if let Some(ext) = Path::new(path).extension().and_then(|s| s.to_str()) {
            let lower = ext.to_lowercase();
            if matches!(
                lower.as_str(),
                "jpg" | "jpeg" | "png" | "webp" | "mp4" | "m4a" | "mp3"
            ) {
                return lower;
            }
        }
    }
    fallback.to_string()
}

#[derive(Deserialize)]
struct RawMediaResponse {
    items: Option<Vec<RawItem>>,
}

#[derive(Deserialize)]
struct RawItem {
    code: Option<String>,
    user: Option<RawUser>,
    carousel_media: Option<Vec<RawCarouselItem>>,
    video_versions: Option<Vec<RawCandidate>>,
    image_versions2: Option<RawImageVersions>,
    music_metadata: Option<RawMusicMetadata>,
    clips_metadata: Option<RawClipsMetadata>,
}

#[derive(Deserialize)]
struct RawUser {
    username: Option<String>,
}

#[derive(Deserialize)]
struct RawCarouselItem {
    video_versions: Option<Vec<RawCandidate>>,
    image_versions2: Option<RawImageVersions>,
}

#[derive(Deserialize)]
struct RawImageVersions {
    candidates: Option<Vec<RawCandidate>>,
}

#[derive(Deserialize)]
struct RawCandidate {
    url: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
}

#[derive(Deserialize)]
struct RawMusicMetadata {
    music_info: Option<RawMusicInfo>,
}

#[derive(Deserialize)]
struct RawClipsMetadata {
    music_info: Option<RawMusicInfo>,
}

#[derive(Deserialize)]
struct RawMusicInfo {
    music_asset_info: Option<RawMusicAssetInfo>,
}

#[derive(Deserialize)]
struct RawMusicAssetInfo {
    progressive_download_url: Option<String>,
}

fn best_candidate(candidates: &[RawCandidate]) -> Option<&RawCandidate> {
    candidates
        .iter()
        .filter(|c| c.url.as_deref().is_some_and(|u| !u.trim().is_empty()))
        .max_by_key(|c| c.width.unwrap_or(0) as u64 * c.height.unwrap_or(0) as u64)
}

/// Parses Instagram API media-info JSON into an InstagramPost with full-size items.
pub fn parse_media_info(json: &str, fallback_code: &str) -> Result<InstagramPost, InstagramError> {
    let root: RawMediaResponse =
        serde_json::from_str(json).map_err(|e| InstagramError::JsonError(e.to_string()))?;
    let post = root
        .items
        .and_then(|items| items.into_iter().next())
        .ok_or(InstagramError::NoMediaItems)?;

    let user = post
        .user
        .and_then(|u| u.username)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "instagram".to_string());
    let code = post
        .code
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| fallback_code.to_string());

    let mut raw_items = Vec::new();

    if let Some(carousel) = post.carousel_media {
        for slide in carousel {
            if let Some(ref v_cand) = slide.video_versions {
                if let Some(best) = best_candidate(v_cand) {
                    if let Some(ref u) = best.url {
                        raw_items.push((
                            u.clone(),
                            InstagramItemKind::Video,
                            best.width,
                            best.height,
                        ));
                        continue;
                    }
                }
            }
            if let Some(ref i_cand) = slide.image_versions2.and_then(|iv| iv.candidates) {
                if let Some(best) = best_candidate(i_cand) {
                    if let Some(ref u) = best.url {
                        raw_items.push((
                            u.clone(),
                            InstagramItemKind::Photo,
                            best.width,
                            best.height,
                        ));
                    }
                }
            }
        }
    } else {
        if let Some(ref v_cand) = post.video_versions {
            if let Some(best) = best_candidate(v_cand) {
                if let Some(ref u) = best.url {
                    raw_items.push((u.clone(), InstagramItemKind::Video, best.width, best.height));
                }
            }
        }
        if raw_items.is_empty() {
            if let Some(ref i_cand) = post.image_versions2.and_then(|iv| iv.candidates) {
                if let Some(best) = best_candidate(i_cand) {
                    if let Some(ref u) = best.url {
                        raw_items.push((
                            u.clone(),
                            InstagramItemKind::Photo,
                            best.width,
                            best.height,
                        ));
                    }
                }
            }
        }
        // Check for attached music track ("photo + music")
        let music_url = post
            .music_metadata
            .and_then(|m| m.music_info)
            .and_then(|mi| mi.music_asset_info)
            .and_then(|mai| mai.progressive_download_url)
            .or_else(|| {
                post.clips_metadata
                    .and_then(|c| c.music_info)
                    .and_then(|mi| mi.music_asset_info)
                    .and_then(|mai| mai.progressive_download_url)
            });

        if let Some(m_url) = music_url {
            if !m_url.trim().is_empty() {
                raw_items.push((m_url, InstagramItemKind::Audio, None, None));
            }
        }
    }

    if raw_items.is_empty() {
        return Err(InstagramError::NoMediaItems);
    }

    let total = raw_items.len();
    let mut items = Vec::with_capacity(total);

    for (i, (url, kind, width, height)) in raw_items.into_iter().enumerate() {
        let fallback_ext = match kind {
            InstagramItemKind::Video => "mp4",
            InstagramItemKind::Photo => "jpg",
            InstagramItemKind::Audio => "m4a",
        };
        let ext = extension_of(&url, fallback_ext);
        let filename = if total == 1 {
            format!("{user}_{code}.{ext}")
        } else if kind == InstagramItemKind::Audio {
            format!("{:03} - {user}_{code} - Audio.{ext}", i + 1)
        } else {
            format!("{:03} - {user}_{code}.{ext}", i + 1)
        };

        items.push(InstagramItem {
            url,
            filename,
            kind,
            width,
            height,
        });
    }

    Ok(InstagramPost {
        user: user.clone(),
        shortcode: code.clone(),
        title: format!("{user}_{code}"),
        items,
    })
}
