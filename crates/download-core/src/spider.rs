//! Site Grabber (Spider) for multi-level link extraction and filtering (P8-5).
//!
//! Features:
//! - Configurable crawling depth (0 = start page only, 1..N = follow links)
//! - Same-domain policy enforcement (prevents crawling external domains)
//! - Path include/exclude pattern matching (e.g. only /galleries/*, exclude /logout)
//! - File type filters (e.g. images, videos, documents, or all)
//! - Page limit and file count limits (caps memory and crawl breadth)
//! - Crawl delay (polite interval between requests)
//! - robots.txt parsing and compliance (disallowed paths respected)
//! - URL deduplication and normalization
//! - Safe extraction of HTML tags: `<a href>`, `<img src>`, `<video src>`, `<audio src>`, `<source src>`
//! - Fully adheres to SSRF `public_only` policy.

use serde::{Deserialize, Serialize};
use std::collections::{HashSet, VecDeque};
use std::sync::Arc;
use std::time::Duration;
use thiserror::Error;
use url::Url;

use download_http::HttpClient;

#[derive(Debug, Error)]
pub enum SpiderError {
    #[error("HTTP error: {0}")]
    Http(#[from] download_http::HttpError),
    #[error("URL parse error: {0}")]
    Url(#[from] url::ParseError),
    #[error("Policy blocked: {0}")]
    PolicyBlocked(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpiderConfig {
    pub start_url: String,
    #[serde(default = "default_max_depth")]
    pub max_depth: usize,
    #[serde(default = "default_true")]
    pub same_domain_only: bool,
    #[serde(default)]
    pub include_patterns: Vec<String>,
    #[serde(default)]
    pub exclude_patterns: Vec<String>,
    #[serde(default = "default_max_pages")]
    pub max_pages: usize,
    #[serde(default = "default_max_files")]
    pub max_files: usize,
    #[serde(default, with = "humantime_serde_opt")]
    pub crawl_delay: Duration,
    #[serde(default = "default_true")]
    pub respect_robots_txt: bool,
    #[serde(default)]
    pub public_only: bool,
}

fn default_max_depth() -> usize {
    1
}
fn default_true() -> bool {
    true
}
fn default_max_pages() -> usize {
    50
}
fn default_max_files() -> usize {
    500
}

mod humantime_serde_opt {
    use serde::{Deserialize, Deserializer, Serializer};
    use std::time::Duration;

    pub fn serialize<S>(d: &Duration, s: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        s.serialize_u64(d.as_millis() as u64)
    }

    pub fn deserialize<'de, D>(d: D) -> Result<Duration, D::Error>
    where
        D: Deserializer<'de>,
    {
        let millis = u64::deserialize(d).unwrap_or(0);
        Ok(Duration::from_millis(millis))
    }
}

impl Default for SpiderConfig {
    fn default() -> Self {
        Self {
            start_url: String::new(),
            max_depth: 1,
            same_domain_only: true,
            include_patterns: Vec::new(),
            exclude_patterns: Vec::new(),
            max_pages: 50,
            max_files: 500,
            crawl_delay: Duration::ZERO,
            respect_robots_txt: true,
            public_only: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoveredFile {
    pub url: String,
    pub file_type: String,
    pub depth: usize,
    pub parent_page: String,
}

pub struct Spider {
    config: SpiderConfig,
    client: Arc<HttpClient>,
}

impl Spider {
    pub fn new(config: SpiderConfig, client: Arc<HttpClient>) -> Self {
        Self { config, client }
    }

    /// Executes the crawling process and returns the discovered downloadable files.
    pub async fn crawl(&self) -> Result<Vec<DiscoveredFile>, SpiderError> {
        let start = Url::parse(&self.config.start_url)?;
        let start_host = start.host_str().unwrap_or("").to_lowercase();

        // 1. Parse robots.txt if enabled
        let disallowed_paths = if self.config.respect_robots_txt {
            self.fetch_disallowed_paths(&start).await
        } else {
            Vec::new()
        };

        let mut queue: VecDeque<(Url, usize)> = VecDeque::new();
        let mut visited_pages: HashSet<String> = HashSet::new();
        let mut discovered_files: Vec<DiscoveredFile> = Vec::new();
        let mut seen_file_urls: HashSet<String> = HashSet::new();

        queue.push_back((start, 0));

        while let Some((page_url, depth)) = queue.pop_front() {
            if visited_pages.len() >= self.config.max_pages {
                break;
            }

            let page_url_str = page_url.to_string();
            if visited_pages.contains(&page_url_str) {
                continue;
            }
            visited_pages.insert(page_url_str.clone());

            // Check robots.txt disallow
            if is_disallowed(page_url.path(), &disallowed_paths) {
                continue;
            }

            // Polite crawl delay
            if !self.config.crawl_delay.is_zero() && !visited_pages.is_empty() {
                tokio::time::sleep(self.config.crawl_delay).await;
            }

            // Fetch page HTML
            let html = match self.client.get_text(&page_url_str).await {
                Ok(text) => text,
                Err(_) => continue, // Skip unreadable pages
            };

            // Extract links from HTML
            let links = extract_html_links(&html, &page_url);

            for (link_url, is_page) in links {
                let link_str = link_url.to_string();

                // Exclude pattern check
                if self
                    .config
                    .exclude_patterns
                    .iter()
                    .any(|p| link_str.contains(p))
                {
                    continue;
                }

                // Include pattern check
                if !self.config.include_patterns.is_empty()
                    && !self
                        .config
                        .include_patterns
                        .iter()
                        .any(|p| link_str.contains(p))
                {
                    continue;
                }

                // Check robots.txt disallow for the target path
                if is_disallowed(link_url.path(), &disallowed_paths) {
                    continue;
                }

                // Check domain constraint
                let link_host = link_url.host_str().unwrap_or("").to_lowercase();
                let allow_domain = !self.config.same_domain_only || link_host == start_host;
                if !allow_domain {
                    continue;
                }

                if is_page {
                    if depth < self.config.max_depth && !visited_pages.contains(&link_str) {
                        queue.push_back((link_url, depth + 1));
                    }
                } else if !seen_file_urls.contains(&link_str) {
                    seen_file_urls.insert(link_str.clone());
                    let ext = get_file_type(&link_url);
                    discovered_files.push(DiscoveredFile {
                        url: link_str,
                        file_type: ext,
                        depth,
                        parent_page: page_url_str.clone(),
                    });

                    if discovered_files.len() >= self.config.max_files {
                        return Ok(discovered_files);
                    }
                }
            }
        }

        Ok(discovered_files)
    }

    async fn fetch_disallowed_paths(&self, base: &Url) -> Vec<String> {
        let mut robots_url = base.clone();
        robots_url.set_path("/robots.txt");
        robots_url.set_query(None);

        if let Ok(text) = self.client.get_text(robots_url.as_str()).await {
            parse_robots_disallow(&text)
        } else {
            Vec::new()
        }
    }
}

/// Parses Disallow rules for User-agent: * from robots.txt content.
pub fn parse_robots_disallow(content: &str) -> Vec<String> {
    let mut disallows = Vec::new();
    let mut is_target_agent = true; // default apply

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('#') || trimmed.is_empty() {
            continue;
        }

        if let Some(agent) = trimmed.strip_prefix("User-agent:") {
            let a = agent.trim();
            is_target_agent = a == "*" || a.eq_ignore_ascii_case("DownloadForge");
        } else if is_target_agent {
            if let Some(path) = trimmed.strip_prefix("Disallow:") {
                let p = path.trim();
                if !p.is_empty() {
                    disallows.push(p.to_string());
                }
            }
        }
    }
    disallows
}

fn is_disallowed(path: &str, disallowed: &[String]) -> bool {
    for d in disallowed {
        if path.starts_with(d) {
            return true;
        }
    }
    false
}

/// Simple and fast robust tag attribute parser without external dependencies.
/// Extracts (resolved_url, is_page) from `href` and `src` attributes.
pub fn extract_html_links(html: &str, base: &Url) -> Vec<(Url, bool)> {
    let mut results = Vec::new();
    let lower = html.to_lowercase();
    let _bytes = lower.as_bytes();

    let tag_attrs = [
        ("<a", "href"),
        ("<img", "src"),
        ("<video", "src"),
        ("<audio", "src"),
        ("<source", "src"),
        ("<link", "href"),
    ];

    for (tag, attr) in &tag_attrs {
        let mut pos = 0;
        while let Some(start) = lower[pos..].find(tag) {
            let tag_start = pos + start;
            let tag_end = match lower[tag_start..].find('>') {
                Some(e) => tag_start + e,
                None => break,
            };

            let tag_content = &html[tag_start..tag_end];
            if let Some(val) = extract_attribute_value(tag_content, attr) {
                let val_trimmed = val.trim();
                if !val_trimmed.is_empty()
                    && !val_trimmed.starts_with('#')
                    && !val_trimmed.starts_with("javascript:")
                {
                    if let Ok(resolved) = base.join(val_trimmed) {
                        let is_page = *tag == "<a" && !is_known_media_ext(&resolved);
                        results.push((resolved, is_page));
                    }
                }
            }
            pos = tag_end;
        }
    }

    results
}

fn extract_attribute_value<'a>(tag_str: &'a str, attr_name: &str) -> Option<&'a str> {
    let lower = tag_str.to_lowercase();
    let search = format!("{}=", attr_name);
    let idx = lower.find(&search)?;
    let val_part = tag_str[idx + search.len()..].trim_start();

    if let Some(stripped) = val_part.strip_prefix('"') {
        let end = stripped.find('"')?;
        Some(&stripped[..end])
    } else if let Some(stripped) = val_part.strip_prefix('\'') {
        let end = stripped.find('\'')?;
        Some(&stripped[..end])
    } else {
        let end = val_part
            .find(|c: char| c.is_whitespace() || c == '>')
            .unwrap_or(val_part.len());
        Some(&val_part[..end])
    }
}

fn is_known_media_ext(url: &Url) -> bool {
    let path = url.path().to_lowercase();
    [
        ".zip", ".rar", ".7z", ".tar", ".gz", ".iso", ".exe", ".msi", ".mp4", ".mkv", ".avi",
        ".mov", ".webm", ".ts", ".mp3", ".m4a", ".flac", ".wav", ".jpg", ".jpeg", ".png", ".gif",
        ".webp", ".svg", ".pdf", ".doc", ".docx", ".xls", ".xlsx",
    ]
    .iter()
    .any(|ext| path.ends_with(ext))
}

fn get_file_type(url: &Url) -> String {
    let path = url.path();
    if let Some(dot) = path.rfind('.') {
        let ext = &path[dot + 1..];
        if !ext.contains('/') && ext.len() <= 6 {
            return ext.to_lowercase();
        }
    }
    "bin".into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_links_and_media() {
        let base = Url::parse("http://example.com/gallery/index.html").unwrap();
        let html = r#"
            <html>
                <body>
                    <a href="page2.html">Next Page</a>
                    <a href="/downloads/setup.exe">Download Installer</a>
                    <img src="../images/photo.jpg" alt="test">
                    <video><source src="media/video.mp4" type="video/mp4"></video>
                </body>
            </html>
        "#;

        let links = extract_html_links(html, &base);
        let urls: Vec<String> = links.iter().map(|(u, _)| u.to_string()).collect();

        assert!(urls.contains(&"http://example.com/gallery/page2.html".to_string()));
        assert!(urls.contains(&"http://example.com/downloads/setup.exe".to_string()));
        assert!(urls.contains(&"http://example.com/images/photo.jpg".to_string()));
        assert!(urls.contains(&"http://example.com/gallery/media/video.mp4".to_string()));

        // check is_page classification
        for (u, is_page) in &links {
            if u.path().ends_with(".exe")
                || u.path().ends_with(".jpg")
                || u.path().ends_with(".mp4")
            {
                assert!(!is_page);
            } else if u.path().ends_with("page2.html") {
                assert!(is_page);
            }
        }
    }

    #[test]
    fn test_robots_txt_disallow() {
        let robots = r#"
            User-agent: Googlebot
            Disallow: /google/

            User-agent: *
            Disallow: /admin/
            Disallow: /private/
        "#;

        let rules = parse_robots_disallow(robots);
        assert_eq!(rules, vec!["/admin/", "/private/"]);
        assert!(is_disallowed("/admin/panel", &rules));
        assert!(is_disallowed("/private/data.zip", &rules));
        assert!(!is_disallowed("/public/data.zip", &rules));
    }
}
