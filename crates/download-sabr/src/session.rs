//! YouTube SABR session validation, configuration decoding, and track format selection.

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Error, Debug)]
pub enum SessionError {
    #[error("Invalid YouTube video ID")]
    InvalidVideoId,
    #[error("Invalid Google Video SABR streaming URL: {0}")]
    InvalidStreamingUrl(String),
    #[error("Missing or invalid ustreamer configuration")]
    InvalidUstreamerConfig,
    #[error("Selected audio track (itag {0}) was not found in format catalog")]
    AudioTrackNotFound(i32),
    #[error("Selected video track (itag {0}) was not found in format catalog")]
    VideoTrackNotFound(i32),
    #[error("Base64 decoding failed: {0}")]
    Base64Decode(#[from] base64::DecodeError),
    #[error("JSON deserialization error: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FormatDescriptor {
    pub itag: i32,
    pub mime_type: Option<String>,
    pub content_length: Option<String>,
    pub approx_duration_ms: Option<String>,
    pub audio_track_id: Option<String>,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub fps: Option<i32>,
    pub bitrate: Option<i64>,
    pub last_modified: Option<String>,
    pub xtags: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientInfoDescriptor {
    pub client_name: Option<i32>,
    pub client_version: Option<String>,
    pub hl: Option<String>,
    pub device_make: Option<String>,
    pub device_model: Option<String>,
    pub os_name: Option<String>,
    pub os_version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawSabrSession {
    pub video_id: String,
    pub server_abr_streaming_url: String,
    #[serde(alias = "ustreamerConfig")]
    pub video_playback_ustreamer_config: String,
    pub client_info: Option<ClientInfoDescriptor>,
    #[serde(default)]
    pub formats: Vec<FormatDescriptor>,
    pub video_itag: Option<i32>,
    pub audio_itag: Option<i32>,
    pub po_token: Option<String>,
}

#[derive(Debug, Clone)]
pub struct NormalizedSabrSession {
    pub video_id: String,
    pub server_abr_streaming_url: String,
    pub ustreamer_config_bytes: Vec<u8>,
    pub client_info: ClientInfoDescriptor,
    pub video_format: Option<FormatDescriptor>,
    pub audio_format: FormatDescriptor,
    pub po_token_bytes: Option<Vec<u8>>,
    pub total_expected_bytes: Option<u64>,
}

impl NormalizedSabrSession {
    pub fn parse_from_json(json_str: &str) -> Result<Self, SessionError> {
        let raw: RawSabrSession = serde_json::from_str(json_str)?;
        Self::from_raw(raw)
    }

    pub fn from_raw(raw: RawSabrSession) -> Result<Self, SessionError> {
        if raw.video_id.len() != 11 {
            return Err(SessionError::InvalidVideoId);
        }

        let is_google = raw.server_abr_streaming_url.contains("googlevideo.com");
        let is_local = raw.server_abr_streaming_url.contains("127.0.0.1")
            || raw.server_abr_streaming_url.contains("localhost");
        if (!is_google && !is_local) || !raw.server_abr_streaming_url.contains("/videoplayback") {
            return Err(SessionError::InvalidStreamingUrl(
                raw.server_abr_streaming_url,
            ));
        }

        let ustreamer_bytes = BASE64
            .decode(&raw.video_playback_ustreamer_config)
            .map_err(|_| SessionError::InvalidUstreamerConfig)?;

        let audio_format = if let Some(aud_itag) = raw.audio_itag {
            raw.formats.iter().find(|f| f.itag == aud_itag).cloned()
        } else {
            raw.formats
                .iter()
                .find(|f| {
                    f.audio_track_id.is_some()
                        || f.mime_type.as_deref().is_some_and(|m| m.contains("audio"))
                })
                .cloned()
        }
        .unwrap_or_else(|| FormatDescriptor {
            itag: raw.audio_itag.unwrap_or(140),
            mime_type: Some("audio/mp4".into()),
            content_length: None,
            approx_duration_ms: None,
            audio_track_id: None,
            width: None,
            height: None,
            fps: None,
            bitrate: None,
            last_modified: None,
            xtags: None,
        });

        let video_format = if let Some(v_itag) = raw.video_itag {
            raw.formats.iter().find(|f| f.itag == v_itag).cloned()
        } else {
            raw.formats
                .iter()
                .find(|f| f.mime_type.as_deref().is_some_and(|m| m.contains("video")))
                .cloned()
        };

        let po_token_bytes = if let Some(ref token_str) = raw.po_token {
            BASE64.decode(token_str).ok()
        } else {
            None
        };

        let mut total_bytes = 0u64;
        let mut has_total = true;

        if let Some(ref v) = video_format {
            if let Some(len) = v
                .content_length
                .as_ref()
                .and_then(|s| s.parse::<u64>().ok())
            {
                total_bytes += len;
            } else {
                has_total = false;
            }
        }
        if let Some(len) = audio_format
            .content_length
            .as_ref()
            .and_then(|s| s.parse::<u64>().ok())
        {
            total_bytes += len;
        } else {
            has_total = false;
        }

        let client_info = raw.client_info.unwrap_or(ClientInfoDescriptor {
            client_name: Some(1), // WEB
            client_version: Some("2.20241031.01.00".to_string()),
            hl: None,
            device_make: None,
            device_model: None,
            os_name: None,
            os_version: None,
        });

        Ok(Self {
            video_id: raw.video_id,
            server_abr_streaming_url: raw.server_abr_streaming_url,
            ustreamer_config_bytes: ustreamer_bytes,
            client_info,
            video_format,
            audio_format,
            po_token_bytes,
            total_expected_bytes: if has_total && total_bytes > 0 {
                Some(total_bytes)
            } else {
                None
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protos::*;
    use prost::Message;

    #[test]
    fn test_parse_valid_sabr_session() {
        let dummy_ustreamer = BASE64.encode(b"dummy_ustreamer_configuration_payload");
        let json = format!(
            r#"{{
            "videoId": "dQw4w9WgXcQ",
            "serverAbrStreamingUrl": "https://rr1---sn-dummy.googlevideo.com/videoplayback?sabr=1",
            "videoPlaybackUstreamerConfig": "{}",
            "audioItag": 140,
            "videoItag": 137,
            "formats": [
                {{
                    "itag": 140,
                    "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"",
                    "contentLength": "3456789",
                    "approxDurationMs": "212000"
                }},
                {{
                    "itag": 137,
                    "mimeType": "video/mp4; codecs=\"avc1.640028\"",
                    "contentLength": "12345678",
                    "approxDurationMs": "212000",
                    "width": 1920,
                    "height": 1080,
                    "fps": 30
                }}
            ]
        }}"#,
            dummy_ustreamer
        );

        let session =
            NormalizedSabrSession::parse_from_json(&json).expect("failed to parse valid session");
        assert_eq!(session.video_id, "dQw4w9WgXcQ");
        assert_eq!(session.audio_format.itag, 140);
        assert_eq!(session.video_format.as_ref().map(|v| v.itag), Some(137));
        assert_eq!(session.total_expected_bytes, Some(3456789 + 12345678));

        // Verify protobuf encoding
        let req = VideoPlaybackAbrRequest {
            client_abr_state: Some(ClientAbrState {
                player_time_ms: Some(0),
                visibility: Some(2),
                ..Default::default()
            }),
            initialization_format_ids: vec![FormatId {
                itag: Some(137),
                last_modified: None,
                xtags: None,
            }],
            buffered_ranges: Vec::new(),
            video_playback_ustreamer_config: Some(session.ustreamer_config_bytes),
            selected_audio_format_ids: vec![FormatId {
                itag: Some(140),
                last_modified: None,
                xtags: None,
            }],
            selected_video_format_ids: vec![FormatId {
                itag: Some(137),
                last_modified: None,
                xtags: None,
            }],
            streamer_context: None,
        };

        let mut buf = Vec::new();
        req.encode(&mut buf)
            .expect("failed to encode VideoPlaybackAbrRequest");
        assert!(!buf.is_empty());

        let decoded = VideoPlaybackAbrRequest::decode(&buf[..])
            .expect("failed to decode VideoPlaybackAbrRequest");
        assert_eq!(decoded.selected_audio_format_ids.len(), 1);
        assert_eq!(decoded.selected_audio_format_ids[0].itag, Some(140));
        assert_eq!(decoded.selected_video_format_ids[0].itag, Some(137));
    }
}
