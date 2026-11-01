use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "lowercase")]
pub enum NativeRequest {
    Ping,
    Download {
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
    },
    Formats {
        url: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NativeResponse {
    pub ok: bool,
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
}

impl NativeResponse {
    pub fn success_ping() -> Self {
        Self {
            ok: true,
            id: None,
            filename: None,
            error: None,
            version: Some(env!("CARGO_PKG_VERSION").to_string()),
            engine: Some("DownloadForge Native".to_string()),
        }
    }

    pub fn success_download(id: String, filename: String) -> Self {
        Self {
            ok: true,
            id: Some(id),
            filename: Some(filename),
            error: None,
            version: None,
            engine: None,
        }
    }

    pub fn error(msg: impl Into<String>) -> Self {
        Self {
            ok: false,
            id: None,
            filename: None,
            error: Some(msg.into()),
            version: None,
            engine: None,
        }
    }
}

/// Validates that a URL is a legitimate HTTP(S) download target without embedded credentials.
pub fn validate_url(url: &str) -> Result<(), &'static str> {
    if url.len() > 16384 {
        return Err("URL exceeds maximum length");
    }
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return Err("Only HTTP and HTTPS URLs are supported");
    }
    // Check for credentials embedded in URL: https://user:pass@example.com
    if let Some(host_part) = url.split("://").nth(1) {
        let domain_part = host_part.split('/').next().unwrap_or("");
        if domain_part.contains('@') {
            return Err("URLs with embedded user credentials are not permitted");
        }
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
