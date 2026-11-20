use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub const BRIDGE_PROTOCOL_VERSION: u32 = 2;

// One request is parsed per browser message and handled immediately; boxing buys nothing.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "lowercase")]
pub enum NativeRequest {
    Ping {
        #[serde(rename = "protocolVersion", default)]
        protocol_version: Option<u32>,
    },
    Rules {
        #[serde(rename = "protocolVersion", default)]
        protocol_version: Option<u32>,
    },
    Download {
        #[serde(rename = "protocolVersion", default)]
        protocol_version: Option<u32>,
        url: String,
        #[serde(default)]
        filename: Option<String>,
        #[serde(default)]
        referer: Option<String>,
        #[serde(rename = "requestHeaders", default)]
        request_headers: Option<HashMap<String, String>>,
        #[serde(rename = "startNow", default)]
        start_now: Option<bool>,
        #[serde(rename = "outputFormat", default)]
        output_format: Option<String>,
        #[serde(rename = "audioUrl", default)]
        audio_url: Option<String>,
        #[serde(rename = "youtubeFormat", default)]
        youtube_format: Option<String>,
        #[serde(default)]
        sabr: Option<serde_json::Value>,
        #[serde(rename = "dashManifest", default)]
        dash_manifest: Option<String>,
        /// Short side of the video row the user chose (Facebook height rows); the desktop keeps
        /// only those Representations.
        #[serde(rename = "dashHeight", default)]
        dash_height: Option<u32>,
        #[serde(rename = "baseUrl", default)]
        base_url: Option<String>,
    },
    Formats {
        #[serde(rename = "protocolVersion", default)]
        protocol_version: Option<u32>,
        url: String,
    },
    #[serde(rename = "batch_links")]
    BatchLinks {
        #[serde(rename = "protocolVersion", default)]
        protocol_version: Option<u32>,
        links: Vec<BatchLinkItem>,
    },
    /// P12F-1: "Download playlist" on a playlist page; the desktop opens its playlist dialog.
    Playlist {
        #[serde(rename = "protocolVersion", default)]
        protocol_version: Option<u32>,
        url: String,
        #[serde(default)]
        headers: Option<HashMap<String, String>>,
    },
}

impl NativeRequest {
    pub fn protocol_version(&self) -> Option<u32> {
        match self {
            Self::Ping { protocol_version }
            | Self::Rules { protocol_version }
            | Self::Download {
                protocol_version, ..
            }
            | Self::Formats {
                protocol_version, ..
            }
            | Self::BatchLinks {
                protocol_version, ..
            }
            | Self::Playlist {
                protocol_version, ..
            } => *protocol_version,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BatchLinkItem {
    pub url: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub filename: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RulesPayload {
    pub browser_integration: bool,
    pub monitored_extensions: String,
    pub min_size_bytes: u64,
    pub excluded_sites: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NativeResponse {
    pub ok: bool,
    #[serde(rename = "protocolVersion")]
    pub protocol_version: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filename: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub engine: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rules: Option<RulesPayload>,
}

impl NativeResponse {
    pub fn success_ping() -> Self {
        Self {
            ok: true,
            protocol_version: BRIDGE_PROTOCOL_VERSION,
            id: None,
            filename: None,
            error: None,
            version: Some(env!("CARGO_PKG_VERSION").to_string()),
            engine: Some("DownloadForge Native".to_string()),
            rules: None,
        }
    }

    pub fn success_rules(rules: RulesPayload) -> Self {
        Self {
            ok: true,
            protocol_version: BRIDGE_PROTOCOL_VERSION,
            id: None,
            filename: None,
            error: None,
            version: Some(env!("CARGO_PKG_VERSION").to_string()),
            engine: Some("DownloadForge Native".to_string()),
            rules: Some(rules),
        }
    }

    pub fn success_download(id: String, filename: String) -> Self {
        Self {
            ok: true,
            protocol_version: BRIDGE_PROTOCOL_VERSION,
            id: Some(id),
            filename: Some(filename),
            error: None,
            version: None,
            engine: None,
            rules: None,
        }
    }

    pub fn error(msg: impl Into<String>) -> Self {
        Self {
            ok: false,
            protocol_version: BRIDGE_PROTOCOL_VERSION,
            id: None,
            filename: None,
            error: Some(msg.into()),
            version: None,
            engine: None,
            rules: None,
        }
    }
}

/// Validates that a URL from a web page is an HTTP(S) download target: no embedded credentials,
/// and no literal local/private destination (the engine re-checks DNS answers and redirects).
pub fn validate_url(url: &str) -> Result<(), &'static str> {
    if url.len() > 16384 {
        return Err("URL exceeds maximum length");
    }
    let parsed = url::Url::parse(url).map_err(|_| "Invalid URL")?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return Err("Only HTTP and HTTPS URLs are supported");
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("URLs with embedded user credentials are not permitted");
    }
    if download_http::policy::check_url(&parsed).is_err() {
        return Err(
            "Downloads from local or private network addresses are not allowed from web pages",
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validate_url() {
        assert!(validate_url("https://example.com/file.zip").is_ok());
        assert!(validate_url("http://example.com/path/video.mp4").is_ok());
        assert!(validate_url("ftp://example.com/file").is_err());
        assert!(validate_url("file:///etc/passwd").is_err());
        assert!(validate_url("https://admin:secret@example.com/file").is_err());
        assert!(validate_url("http://127.0.0.1/x").is_err());
        assert!(validate_url("http://localhost:3000/x").is_err());
        assert!(validate_url("http://169.254.169.254/latest/meta-data").is_err());
        assert!(validate_url("http://[::1]/x").is_err());
    }

    #[test]
    fn test_serialize_responses() {
        let ping_resp = NativeResponse::success_ping();
        let json = serde_json::to_string(&ping_resp).unwrap();
        assert!(json.contains("\"ok\":true"));
        assert!(json.contains("\"engine\":\"DownloadForge Native\""));

        let err_resp = NativeResponse::error("Invalid download URL");
        let json = serde_json::to_string(&err_resp).unwrap();
        assert!(json.contains("\"ok\":false"));
        assert!(json.contains("\"error\":\"Invalid download URL\""));
    }
}
