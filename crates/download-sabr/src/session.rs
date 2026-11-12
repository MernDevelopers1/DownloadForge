//! YouTube SABR session validation, configuration decoding, and track format selection.

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use prost::Message;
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
    /// The browser's own first SABR request body (base64), captured by the extension. Its
    /// streamer context carries the PO token and the client it was minted for.
    #[serde(default)]
    pub request_body: Option<String>,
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

        let ustreamer_bytes = decode_b64_any(&raw.video_playback_ustreamer_config)
            .ok_or(SessionError::InvalidUstreamerConfig)?;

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

        let browser_ctx = raw
            .request_body
            .as_deref()
            .and_then(decode_b64_any)
            .and_then(|b| crate::protos::VideoPlaybackAbrRequest::decode(&b[..]).ok())
            .and_then(|r| r.streamer_context);
        let po_token_bytes = raw
            .po_token
            .as_deref()
            .and_then(decode_b64_any)
            .or_else(|| browser_ctx.as_ref().and_then(|c| c.po_token.clone()))
            .filter(|t| !t.is_empty());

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

        // The PO token is bound to the client that minted it: use the browser's client exactly.
        let browser_client = browser_ctx
            .and_then(|c| c.client_info)
            .filter(|c| c.client_name.is_some() && c.client_version.is_some())
            .map(|c| ClientInfoDescriptor {
                client_name: c.client_name,
                client_version: c.client_version,
                hl: c.hl,
                device_make: c.device_make,
                device_model: c.device_model,
                os_name: c.os_name,
                os_version: c.os_version,
            });
        let client_info = browser_client
            .or(raw.client_info)
            .unwrap_or(ClientInfoDescriptor {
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

/// YouTube sends these blobs in standard or URL-safe base64, padded or not.
fn decode_b64_any(value: &str) -> Option<Vec<u8>> {
    use base64::engine::general_purpose::{STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
    let v = value.trim();
    BASE64
        .decode(v)
        .or_else(|_| STANDARD_NO_PAD.decode(v))
        .or_else(|_| URL_SAFE.decode(v))
        .or_else(|_| URL_SAFE_NO_PAD.decode(v))
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protos::*;
    use prost::Message;

    // User report 2026-11-12: every YouTube download from the browser failed with "engine error
    // code -3"; the log said InvalidUstreamerConfig. YouTube now sends the config in URL-safe
    // base64 ('-', '_', no padding); only the standard alphabet was accepted.
    #[test]
    fn ustreamer_config_in_url_safe_base64_without_padding_is_accepted() {
        let payload: Vec<u8> = (0u8..=255).cycle().take(1357).collect();
        let url_safe = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&payload);
        assert!(url_safe.contains('-') || url_safe.contains('_'));
        let json = format!(
            r#"{{"videoId":"dQw4w9WgXcQ","serverAbrStreamingUrl":"https://rr1---sn-x.googlevideo.com/videoplayback?sabr=1","videoPlaybackUstreamerConfig":"{url_safe}","poToken":"{tok}","audioItag":140,"formats":[{{"itag":140,"mimeType":"audio/mp4"}}]}}"#,
            tok = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode([0xfbu8, 0xff, 0x01])
        );
        let s = NormalizedSabrSession::parse_from_json(&json).expect("url-safe config rejected");
        assert_eq!(s.ustreamer_config_bytes, payload);
        assert_eq!(s.po_token_bytes.as_deref(), Some(&[0xfbu8, 0xff, 0x01][..]));
        // The standard alphabet (padded) still works.
        let std_json = json.replace(&url_safe, &BASE64.encode(&payload));
        assert_eq!(
            NormalizedSabrSession::parse_from_json(&std_json)
                .unwrap()
                .ustreamer_config_bytes,
            payload
        );
        assert!(
            NormalizedSabrSession::parse_from_json(&json.replace(&url_safe, "not base64 !"))
                .is_err()
        );
    }

    // YouTube's web player now needs a PO token (attestation) on SABR requests; without it the
    // server sends no media. The extension captures the browser's own first request
    // (`requestBody`, standard base64): its streamer context holds the token and the exact
    // client the token was minted for. It was ignored (unknown JSON field).
    #[test]
    fn po_token_and_client_come_from_the_captured_browser_request() {
        let browser = VideoPlaybackAbrRequest {
            streamer_context: Some(StreamerContext {
                client_info: Some(ClientInfo {
                    client_name: Some(1),
                    client_version: Some("2.20261110.00.00".into()),
                    os_name: Some("X11".into()),
                    hl: Some("en".into()),
                    ..Default::default()
                }),
                po_token: Some(vec![9, 8, 7, 6]),
                ..Default::default()
            }),
            ..Default::default()
        };
        let mut body = Vec::new();
        browser.encode(&mut body).unwrap();
        let cfg = BASE64.encode(b"cfg");
        let json = format!(
            r#"{{"videoId":"dQw4w9WgXcQ","serverAbrStreamingUrl":"https://rr1---sn-x.googlevideo.com/videoplayback?sabr=1","videoPlaybackUstreamerConfig":"{cfg}","requestBody":"{}","clientInfo":{{"clientName":1,"clientVersion":"2.0"}},"audioItag":140,"formats":[{{"itag":140,"mimeType":"audio/mp4"}}]}}"#,
            BASE64.encode(&body)
        );
        let s = NormalizedSabrSession::parse_from_json(&json).unwrap();
        assert_eq!(s.po_token_bytes, Some(vec![9, 8, 7, 6]));
        assert_eq!(
            s.client_info.client_version.as_deref(),
            Some("2.20261110.00.00")
        );
        assert_eq!(s.client_info.os_name.as_deref(), Some("X11"));
        // A garbage capture is ignored, not fatal.
        let bad = json.replace(&BASE64.encode(&body), "%%%");
        assert_eq!(
            NormalizedSabrSession::parse_from_json(&bad)
                .unwrap()
                .po_token_bytes,
            None
        );
    }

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
