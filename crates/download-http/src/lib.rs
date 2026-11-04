//! DownloadForge HTTP: Range requests, TLS connection pool, and Site Credential authentication.
//!
//! Mental Model for MERN developers:
//! This is like Axios or fetch with an interceptor:
//! `axios.interceptors.request.use((config) => { ... add Basic Auth or Cookie ... })`
//! When connecting to a URL, if site credentials exist (or auth headers are given),
//! it attaches `Authorization: Basic base64(user:pass)` and custom headers seamlessly.

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use reqwest::header::{
    HeaderName, HeaderValue, ACCEPT_RANGES, AUTHORIZATION, CONTENT_LENGTH, CONTENT_RANGE, ETAG,
    IF_RANGE, LAST_MODIFIED, RANGE,
};
use reqwest::Client;
use std::collections::HashMap;
use std::str::FromStr;
use std::time::Duration;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum HttpError {
    #[error("Network error: {0}")]
    Network(#[from] reqwest::Error),
    #[error("Invalid URL: {0}")]
    InvalidUrl(#[from] url::ParseError),
    #[error("Server returned HTTP status {0}")]
    HttpStatus(u16),
    #[error("Server does not support Range requests")]
    NoRangeSupport,
}

#[derive(Debug, Clone)]
pub struct ProbeInfo {
    pub url: String,
    pub total_bytes: Option<u64>,
    pub ranges: bool,
    pub validator: Option<String>,
}

/// Optional site authentication credentials passed into HTTP client methods.
#[derive(Debug, Clone, Default)]
pub struct RequestAuth {
    pub username: Option<String>,
    pub password: Option<String>,
    pub custom_headers: HashMap<String, String>,
}

impl RequestAuth {
    pub fn new(username: Option<&str>, password: Option<&str>) -> Self {
        Self {
            username: username.map(|s| s.to_string()),
            password: password.map(|s| s.to_string()),
            custom_headers: HashMap::new(),
        }
    }

    pub fn with_header(mut self, name: &str, value: &str) -> Self {
        self.custom_headers.insert(name.to_string(), value.to_string());
        self
    }
}

#[derive(Clone)]
pub struct HttpClient {
    client: Client,
}

impl HttpClient {
    pub fn new() -> Result<Self, HttpError> {
        let client = Client::builder()
            .user_agent("Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
            .timeout(Duration::from_secs(30))
            .pool_max_idle_per_host(32)
            .build()?;
        Ok(Self { client })
    }

    /// Attaches Basic Auth and custom headers to an outgoing request builder.
    fn apply_auth(&self, mut req: reqwest::RequestBuilder, auth: Option<&RequestAuth>) -> reqwest::RequestBuilder {
        if let Some(a) = auth {
            // Apply HTTP Basic Auth if credentials are provided
            if let (Some(user), Some(pass)) = (&a.username, &a.password) {
                let token = format!("{}:{}", user, pass);
                let encoded = BASE64.encode(token.as_bytes());
                req = req.header(AUTHORIZATION, format!("Basic {}", encoded));
            }

            // Apply custom headers (like Cookie, Referer, User-Agent)
            // Filter out transport/range headers so they never override segment range requests
            for (key, val) in &a.custom_headers {
                let k_lower = key.to_lowercase();
                if k_lower == "range" || k_lower == "if-range" || k_lower == "content-length" || k_lower == "host" || k_lower == "connection" {
                    continue;
                }
                if let (Ok(hname), Ok(hval)) = (HeaderName::from_str(key), HeaderValue::from_str(val)) {
                    req = req.header(hname, hval);
                }
            }
        }
        req
    }

    pub async fn probe(&self, url: &str) -> Result<ProbeInfo, HttpError> {
        self.probe_with_auth(url, None).await
    }

    /// Probes remote URL with optional authentication credentials.
    /// Uses HEAD first, and falls back to GET Range 0-0, then GET Range 0-, then plain GET.
    pub async fn probe_with_auth(&self, url: &str, auth: Option<&RequestAuth>) -> Result<ProbeInfo, HttpError> {
        let req = self.client.head(url);
        let req = self.apply_auth(req, auth);
        let head_res = req.send().await;

        let response = match head_res {
            Ok(res) if res.status().is_success() && res.headers().contains_key(CONTENT_LENGTH) => res,
            _ => {
                // Fallback 1: GET range 0-0 for media streams (YouTube, CDNs that block HEAD)
                let get_req = self.client.get(url).header(RANGE, "bytes=0-0");
                let get_req = self.apply_auth(get_req, auth);
                match get_req.send().await {
                    Ok(res) if res.status().is_success() || res.status() == reqwest::StatusCode::PARTIAL_CONTENT => res,
                    _ => {
                        // Fallback 2: GET range 0- (open range for TikTok, Instagram, and streaming CDNs)
                        let open_req = self.client.get(url).header(RANGE, "bytes=0-");
                        let open_req = self.apply_auth(open_req, auth);
                        match open_req.send().await {
                            Ok(res) if res.status().is_success() || res.status() == reqwest::StatusCode::PARTIAL_CONTENT => res,
                            _ => {
                                // Fallback 3: Plain GET without Range header
                                let plain_req = self.client.get(url);
                                let plain_req = self.apply_auth(plain_req, auth);
                                plain_req.send().await?
                            }
                        }
                    }
                }
            }
        };

        let status = response.status();
        if !status.is_success() && status != reqwest::StatusCode::PARTIAL_CONTENT {
            return Err(HttpError::HttpStatus(status.as_u16()));
        }

        let headers = response.headers();

        let total_bytes = headers
            .get(CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse::<u64>().ok())
            .or_else(|| {
                headers.get(CONTENT_RANGE)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.rsplit('/').next())
                    .and_then(|v| v.parse::<u64>().ok())
            });

        let ranges = headers
            .get(ACCEPT_RANGES)
            .and_then(|v| v.to_str().ok())
            .map(|v| v.eq_ignore_ascii_case("bytes"))
            .unwrap_or(false)
            || headers.contains_key(CONTENT_RANGE)
            || response.status() == reqwest::StatusCode::PARTIAL_CONTENT;

        let validator = headers
            .get(ETAG)
            .or_else(|| headers.get(LAST_MODIFIED))
            .and_then(|v| v.to_str().ok())
            .map(|v| v.to_string());

        Ok(ProbeInfo {
            url: url.to_string(),
            total_bytes,
            ranges,
            validator,
        })
    }

    /// Fetches an HTTP byte range stream for dynamic segment workers with optional authentication.
    pub async fn fetch_range_with_auth(
        &self,
        url: &str,
        start: u64,
        end: Option<u64>,
        validator: Option<&str>,
        auth: Option<&RequestAuth>,
    ) -> Result<reqwest::Response, HttpError> {
        let mut req = self.client.get(url);
        let range_val = match end {
            Some(e) => format!("bytes={}-{}", start, e),
            None => format!("bytes={}-", start),
        };
        req = req.header(RANGE, range_val);
        if let Some(val) = validator {
            req = req.header(IF_RANGE, val);
        }
        req = self.apply_auth(req, auth);

        let res = req.send().await?;
        let status = res.status();
        if status.is_success() || status == reqwest::StatusCode::PARTIAL_CONTENT {
            Ok(res)
        } else if status == reqwest::StatusCode::RANGE_NOT_SATISFIABLE && start == 0 {
            // Server returned 416 on start=0, retry once with a plain GET request
            let mut plain_req = self.client.get(url);
            plain_req = self.apply_auth(plain_req, auth);
            let plain_res = plain_req.send().await?;
            if plain_res.status().is_success() {
                Ok(plain_res)
            } else {
                Err(HttpError::HttpStatus(plain_res.status().as_u16()))
            }
        } else {
            Err(HttpError::HttpStatus(status.as_u16()))
        }
    }

    /// Standard fetch_range without explicit auth (backwards-compatible).
    pub async fn fetch_range(
        &self,
        url: &str,
        start: u64,
        end: Option<u64>,
        validator: Option<&str>,
    ) -> Result<reqwest::Response, HttpError> {
        self.fetch_range_with_auth(url, start, end, validator, None).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_request_auth_basic_auth_encoding() {
        let auth = RequestAuth::new(Some("admin"), Some("secret123"))
            .with_header("User-Agent", "DownloadForge/0.1.0");

        assert_eq!(auth.username.as_deref(), Some("admin"));
        assert_eq!(auth.password.as_deref(), Some("secret123"));
        assert_eq!(auth.custom_headers.get("User-Agent").unwrap(), "DownloadForge/0.1.0");

        // Verify base64 string
        let token = format!("{}:{}", auth.username.unwrap(), auth.password.unwrap());
        let encoded = BASE64.encode(token.as_bytes());
        assert_eq!(encoded, "YWRtaW46c2VjcmV0MTIz");
    }
}
