use reqwest::header::{ACCEPT_RANGES, CONTENT_LENGTH, ETAG, IF_RANGE, LAST_MODIFIED, RANGE};
use reqwest::Client;
use std::time::Duration;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum HttpError {
    #[error("Network error: {0}")]
    Network(#[from] reqwest::Error),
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

#[derive(Clone)]
pub struct HttpClient {
    client: Client,
}

impl HttpClient {
    pub fn new() -> Result<Self, HttpError> {
        let client = Client::builder()
            .timeout(Duration::from_secs(30))
            .pool_max_idle_per_host(32)
            .build()?;
        Ok(Self { client })
    }

    pub async fn probe(&self, url: &str) -> Result<ProbeInfo, HttpError> {
        let response = self.client.head(url).send().await?;
        let headers = response.headers();

        let total_bytes = headers
            .get(CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.parse::<u64>().ok());

        let ranges = headers
            .get(ACCEPT_RANGES)
            .and_then(|v| v.to_str().ok())
            .map(|v| v.eq_ignore_ascii_case("bytes"))
            .unwrap_or(false);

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

    /// Fetches an HTTP byte range stream for dynamic segment workers.
    pub async fn fetch_range(
        &self,
        url: &str,
        start: u64,
        end: Option<u64>,
        validator: Option<&str>,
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
        let res = req.send().await?;
        let status = res.status();
        if status.is_success() || status == reqwest::StatusCode::PARTIAL_CONTENT {
            Ok(res)
        } else {
            Err(HttpError::HttpStatus(status.as_u16()))
        }
    }
}
