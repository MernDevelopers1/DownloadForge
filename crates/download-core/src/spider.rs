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
    /// File extensions to keep (`["zip", "png"]`); empty keeps every file.
    #[serde(default)]
    pub file_types: Vec<String>,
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
            file_types: Vec::new(),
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

/// Largest HTML page the grabber reads (robots.txt uses the same cap).
const MAX_PAGE_BYTES: usize = 4 << 20;

impl Spider {
    pub fn new(config: SpiderConfig, client: Arc<HttpClient>) -> Self {
        Self { config, client }
    }

    /// Executes the crawling process and returns the discovered downloadable files.
    pub async fn crawl(&self) -> Result<Vec<DiscoveredFile>, SpiderError> {
        let start = Url::parse(&self.config.start_url)?;
        if !matches!(start.scheme(), "http" | "https") {
            return Err(SpiderError::PolicyBlocked(format!(
                "unsupported scheme: {}",
                start.scheme()
            )));
        }
        let start_host = start.host_str().unwrap_or("").to_ascii_lowercase();
        let mut fetched_any = false;

        // 1. robots.txt rules of the start host (other hosts are only reached with
        //    same-domain off and are not crawled further than their own links).
        let robots = if self.config.respect_robots_txt {
            fetched_any = true;
            self.fetch_robots(&start).await
        } else {
            Vec::new()
        };
        let blocked_by_robots = |u: &Url| {
            u.host_str().unwrap_or("").eq_ignore_ascii_case(&start_host) && {
                let mut pq = u.path().to_string();
                if let Some(q) = u.query() {
                    pq.push('?');
                    pq.push_str(q);
                }
                is_disallowed(&pq, &robots)
            }
        };

        let mut queue: VecDeque<(Url, usize)> = VecDeque::new();
        let mut queued: HashSet<String> = HashSet::new();
        let mut pages_fetched = 0usize;
        let mut discovered_files: Vec<DiscoveredFile> = Vec::new();
        let mut seen_file_urls: HashSet<String> = HashSet::new();

        queued.insert(start.to_string());
        queue.push_back((start, 0));

        while let Some((page_url, depth)) = queue.pop_front() {
            if pages_fetched >= self.config.max_pages {
                break;
            }
            if blocked_by_robots(&page_url) {
                continue;
            }

            // Polite crawl delay between requests (not before the first one).
            if fetched_any && !self.config.crawl_delay.is_zero() {
                tokio::time::sleep(self.config.crawl_delay).await;
            }
            fetched_any = true;

            let page_url_str = page_url.to_string();
            let fetched = match self
                .client
                .get_page_with_policy(&page_url_str, self.config.public_only, MAX_PAGE_BYTES)
                .await
            {
                Ok(f) => f,
                Err(download_http::HttpError::Blocked(why)) if depth == 0 => {
                    return Err(SpiderError::PolicyBlocked(why));
                }
                Err(_) => continue, // Skip unreadable or blocked pages
            };

            let html = match fetched.body {
                Some(body)
                    if fetched.content_type.is_empty() || fetched.content_type.contains("html") =>
                {
                    body
                }
                _ => {
                    // A link without a known extension that turned out to be a file.
                    if depth > 0 {
                        let file_type = file_type_for(&page_url, &fetched.content_type);
                        self.push_file(
                            &mut discovered_files,
                            &mut seen_file_urls,
                            page_url,
                            file_type,
                            depth,
                            String::new(),
                        );
                        if discovered_files.len() >= self.config.max_files {
                            return Ok(discovered_files);
                        }
                    }
                    continue;
                }
            };
            pages_fetched += 1;
            // Relative links resolve against the page's final URL (after redirects).
            let base = Url::parse(&fetched.final_url).unwrap_or_else(|_| page_url.clone());

            for (link_url, is_page) in extract_html_links(&html, &base) {
                let link_str = link_url.to_string();

                if self
                    .config
                    .exclude_patterns
                    .iter()
                    .any(|p| !p.is_empty() && link_str.contains(p.as_str()))
                {
                    continue;
                }
                if blocked_by_robots(&link_url) {
                    continue;
                }
                let link_host = link_url.host_str().unwrap_or("").to_ascii_lowercase();
                if self.config.same_domain_only && link_host != start_host {
                    continue;
                }

                if is_page {
                    if depth < self.config.max_depth && queued.insert(link_str) {
                        queue.push_back((link_url, depth + 1));
                    }
                } else {
                    let file_type = file_type_for(&link_url, "");
                    self.push_file(
                        &mut discovered_files,
                        &mut seen_file_urls,
                        link_url,
                        file_type,
                        depth,
                        page_url_str.clone(),
                    );
                    if discovered_files.len() >= self.config.max_files {
                        return Ok(discovered_files);
                    }
                }
            }
        }

        Ok(discovered_files)
    }

    /// Records a file if it passes the include patterns and type filter. Include patterns and
    /// types apply to files only: pages are always followed (within depth and exclusions).
    fn push_file(
        &self,
        out: &mut Vec<DiscoveredFile>,
        seen: &mut HashSet<String>,
        url: Url,
        file_type: String,
        depth: usize,
        parent_page: String,
    ) {
        let url_str = url.to_string();
        let included = self.config.include_patterns.iter().all(|p| p.is_empty())
            || self
                .config
                .include_patterns
                .iter()
                .any(|p| !p.is_empty() && url_str.contains(p.as_str()));
        let typed = self.config.file_types.is_empty()
            || self.config.file_types.iter().any(|t| {
                t.trim()
                    .trim_start_matches('.')
                    .eq_ignore_ascii_case(&file_type)
            });
        if included && typed && seen.insert(url_str.clone()) {
            out.push(DiscoveredFile {
                url: url_str,
                file_type,
                depth,
                parent_page,
            });
        }
    }

    async fn fetch_robots(&self, base: &Url) -> Vec<RobotsRule> {
        let mut robots_url = base.clone();
        robots_url.set_path("/robots.txt");
        robots_url.set_query(None);
        robots_url.set_fragment(None);

        match self
            .client
            .get_page_with_policy(robots_url.as_str(), self.config.public_only, MAX_PAGE_BYTES)
            .await
        {
            Ok(page) => page
                .body
                .map(|t| parse_robots_disallow(&t))
                .unwrap_or_default(),
            Err(_) => Vec::new(),
        }
    }
}

/// One `Allow`/`Disallow` line of the group that applies to us.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RobotsRule {
    pub allow: bool,
    pub pattern: String,
}

/// Parses robots.txt (RFC 9309): consecutive `User-agent` lines form one group; the groups
/// naming `DownloadForge` apply if there are any, otherwise the `*` groups. Keys are
/// case-insensitive.
pub fn parse_robots_disallow(content: &str) -> Vec<RobotsRule> {
    let mut ours = Vec::new();
    let mut star = Vec::new();
    let (mut agents, mut in_agents) = (Vec::<String>::new(), false);
    let mut group: Vec<RobotsRule> = Vec::new();

    let mut flush = |agents: &Vec<String>, group: &mut Vec<RobotsRule>| {
        if agents
            .iter()
            .any(|a| a.eq_ignore_ascii_case("downloadforge"))
        {
            ours.append(&mut group.clone());
        }
        if agents.iter().any(|a| a == "*") {
            star.append(&mut group.clone());
        }
        group.clear();
    };

    for line in content.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let (key, value) = (key.trim().to_ascii_lowercase(), value.trim());
        match key.as_str() {
            "user-agent" => {
                if !in_agents {
                    flush(&agents, &mut group);
                    agents.clear();
                    in_agents = true;
                }
                agents.push(value.to_string());
            }
            "allow" | "disallow" => {
                in_agents = false;
                if !value.is_empty() {
                    group.push(RobotsRule {
                        allow: key == "allow",
                        pattern: value.to_string(),
                    });
                }
            }
            _ => {}
        }
    }
    flush(&agents, &mut group);
    if ours.is_empty() {
        star
    } else {
        ours
    }
}

/// Longest matching rule wins; `Allow` wins a tie. Supports `*` and a trailing `$`.
fn is_disallowed(path: &str, rules: &[RobotsRule]) -> bool {
    let mut best: Option<(usize, bool)> = None;
    for r in rules {
        if robots_match(&r.pattern, path) {
            let len = r.pattern.len();
            best = match best {
                Some((l, a)) if l > len || (l == len && a) => Some((l, a)),
                _ => Some((len, r.allow)),
            };
        }
    }
    matches!(best, Some((_, false)))
}

fn robots_match(pattern: &str, path: &str) -> bool {
    let (pat, anchored) = match pattern.strip_suffix('$') {
        Some(p) => (p, true),
        None => (pattern, false),
    };
    fn go(p: &[u8], s: &[u8], anchored: bool) -> bool {
        match p.split_first() {
            None => !anchored || s.is_empty(),
            Some((b'*', rest)) => (0..=s.len()).any(|i| go(rest, &s[i..], anchored)),
            Some((c, rest)) => s.first() == Some(c) && go(rest, &s[1..], anchored),
        }
    }
    go(pat.as_bytes(), path.as_bytes(), anchored)
}

/// Dependency-free extraction of (resolved_url, is_page) from `href`/`src` attributes.
/// Works on an ASCII-lower-cased copy, which keeps byte offsets identical to the original.
pub fn extract_html_links(html: &str, base: &Url) -> Vec<(Url, bool)> {
    let lower = html.to_ascii_lowercase();
    let mut base = base.clone();
    if let Some((s, e)) = find_tag(&lower, "base", 0) {
        if let Some(b) = attribute_value(&html[s..e], &lower[s..e], "href")
            .and_then(|v| base.join(&decode_entities(v.trim())).ok())
        {
            base = b;
        }
    }

    let tag_attrs = [
        ("a", "href"),
        ("img", "src"),
        ("video", "src"),
        ("audio", "src"),
        ("source", "src"),
        ("link", "href"),
    ];
    let mut found: Vec<(usize, Url, bool)> = Vec::new();
    for (tag, attr) in tag_attrs {
        let mut pos = 0;
        while let Some((s, e)) = find_tag(&lower, tag, pos) {
            pos = e;
            let Some(val) = attribute_value(&html[s..e], &lower[s..e], attr) else {
                continue;
            };
            let val = decode_entities(val.trim());
            if val.is_empty() || val.starts_with('#') {
                continue;
            }
            let Ok(mut resolved) = base.join(&val) else {
                continue;
            };
            if !matches!(resolved.scheme(), "http" | "https") {
                continue;
            }
            resolved.set_fragment(None);
            let is_page = tag == "a" && !is_known_media_ext(&resolved);
            found.push((s, resolved, is_page));
        }
    }
    found.sort_by_key(|(s, _, _)| *s);
    found.into_iter().map(|(_, u, p)| (u, p)).collect()
}

/// Finds the next `<tag ...>` at or after `from`; the name must end at whitespace, `/` or `>`
/// (so `<a` does not match `<abbr>`). Returns the byte range of the tag's inside.
fn find_tag(lower: &str, tag: &str, from: usize) -> Option<(usize, usize)> {
    let needle = format!("<{tag}");
    let mut pos = from;
    while let Some(i) = lower.get(pos..)?.find(&needle) {
        let start = pos + i;
        let after = start + needle.len();
        let end = after + lower[after..].find('>')?;
        match lower.as_bytes().get(after) {
            Some(b) if b.is_ascii_whitespace() || *b == b'/' || *b == b'>' => {
                return Some((after, end));
            }
            _ => pos = after,
        }
    }
    None
}

/// Value of `name` inside one tag. The name must start the attribute (not `data-href`), and
/// spaces around `=` are allowed.
fn attribute_value<'a>(orig: &'a str, lower: &str, name: &str) -> Option<&'a str> {
    let bytes = lower.as_bytes();
    let mut pos = 0;
    while let Some(i) = lower[pos..].find(name) {
        let at = pos + i;
        pos = at + name.len();
        let before_ok = at == 0 || bytes[at - 1].is_ascii_whitespace() || bytes[at - 1] == b'/';
        let rest = lower[pos..].trim_start();
        if !before_ok || !rest.starts_with('=') {
            continue;
        }
        let val_at = lower.len() - rest.len() + 1;
        let val = orig[val_at..].trim_start();
        return if let Some(v) = val.strip_prefix('"') {
            v.find('"').map(|e| &v[..e])
        } else if let Some(v) = val.strip_prefix('\'') {
            v.find('\'').map(|e| &v[..e])
        } else {
            let e = val
                .find(|c: char| c.is_ascii_whitespace() || c == '>')
                .unwrap_or(val.len());
            Some(&val[..e])
        };
    }
    None
}

fn decode_entities(v: &str) -> String {
    v.replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

fn is_known_media_ext(url: &Url) -> bool {
    let path = url.path().to_ascii_lowercase();
    [
        ".zip", ".rar", ".7z", ".tar", ".gz", ".iso", ".exe", ".msi", ".mp4", ".mkv", ".avi",
        ".mov", ".webm", ".ts", ".mp3", ".m4a", ".flac", ".wav", ".jpg", ".jpeg", ".png", ".gif",
        ".webp", ".svg", ".pdf", ".doc", ".docx", ".xls", ".xlsx",
    ]
    .iter()
    .any(|ext| path.ends_with(ext))
}

/// The extension of the URL path, else the MIME subtype (`application/x-zip` → `zip`), else
/// `bin`.
fn file_type_for(url: &Url, content_type: &str) -> String {
    let path = url.path();
    if let Some(dot) = path.rfind('.') {
        let ext = &path[dot + 1..];
        if !ext.is_empty() && !ext.contains('/') && ext.len() <= 6 {
            return ext.to_ascii_lowercase();
        }
    }
    let sub = content_type
        .split(';')
        .next()
        .unwrap_or("")
        .split('/')
        .nth(1)
        .unwrap_or("")
        .trim()
        .trim_start_matches("x-");
    match sub {
        "" | "octet-stream" => "bin".into(),
        s => s.split('+').next().unwrap_or(s).to_string(),
    }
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
        assert!(is_disallowed("/admin/panel", &rules));
        assert!(is_disallowed("/private/data.zip", &rules));
        assert!(!is_disallowed("/public/data.zip", &rules));
        assert!(!is_disallowed("/google/x", &rules));
    }

    // Review fix: keys are case-insensitive, consecutive User-agent lines form one group, and
    // the longest matching rule wins with Allow winning a tie (RFC 9309).
    #[test]
    fn robots_txt_follows_rfc_9309_groups_and_allow() {
        let robots = "user-agent: Googlebot\nUser-Agent: *\nDISALLOW: /a\nallow: /a/open\n\nUser-agent: OtherBot\nDisallow: /\n";
        let rules = parse_robots_disallow(robots);
        assert!(is_disallowed("/a/closed", &rules));
        assert!(!is_disallowed("/a/open/file.zip", &rules));
        assert!(
            !is_disallowed("/b", &rules),
            "OtherBot's rules must not apply"
        );
    }

    // Review fix: offsets found in a lower-cased copy were used on the original; Unicode
    // lower-casing changes byte lengths, so this HTML panicked (and aborted through the FFI).
    #[test]
    fn non_ascii_html_does_not_panic() {
        let base = Url::parse("http://example.com/").unwrap();
        let html = "İİİİ<a href=\"x.zip\">K</a>KKK<A HREF='y.zip'>";
        let urls: Vec<String> = extract_html_links(html, &base)
            .into_iter()
            .map(|(u, _)| u.to_string())
            .collect();
        assert_eq!(
            urls,
            vec!["http://example.com/x.zip", "http://example.com/y.zip"]
        );
    }

    // Review fix: fragments, entities, other schemes and look-alike tags.
    #[test]
    fn link_extraction_normalises_urls() {
        let base = Url::parse("http://example.com/dir/").unwrap();
        let html = r#"<abbr href="/no1.zip"><article data-href="/no2.zip">
            <a href="p.html#top">a</a><a href="p.html#bottom">b</a>
            <a href="get.zip?a=1&amp;b=2">c</a>
            <a href="JavaScript:alert(1)">d</a><a href="mailto:x@y">e</a>"#;
        let urls: Vec<String> = extract_html_links(html, &base)
            .into_iter()
            .map(|(u, _)| u.to_string())
            .collect();
        assert_eq!(
            urls,
            vec![
                "http://example.com/dir/p.html",
                "http://example.com/dir/p.html",
                "http://example.com/dir/get.zip?a=1&b=2"
            ]
        );
    }
}
