//! URL List import and export (.txt, .lst, .csv) and full job state JSON (P8-2).
//!
//! Formats:
//! - Plain text / .lst: One URL per line. Blank lines and lines starting with `#` are ignored.
//! - CSV: Supports columns: URL, [Filename], [Directory], [Queue]
//!   Detects header row if first row has "url".
//! - Export JSON: Exports list of full job state objects.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ImportedUrl {
    pub url: String,
    pub filename: Option<String>,
    pub directory: Option<String>,
    pub queue: Option<String>,
}

/// An imported list is untrusted input: only URLs the engine can download are accepted
/// (no `file:`, `javascript:`, `data:` or bare text).
fn is_downloadable_url(u: &str) -> bool {
    url::Url::parse(u)
        .map(|p| matches!(p.scheme(), "http" | "https" | "ftp" | "ftps") && p.has_host())
        .unwrap_or(false)
}

fn strip_bom(content: &str) -> &str {
    content.strip_prefix('\u{feff}').unwrap_or(content)
}

/// Parses plain text or .lst format (one URL per line, ignoring comments and whitespace).
pub fn parse_plain_or_lst(content: &str) -> Vec<ImportedUrl> {
    strip_bom(content)
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && !l.starts_with('#') && is_downloadable_url(l))
        .map(|u| ImportedUrl {
            url: u.to_string(),
            filename: None,
            directory: None,
            queue: None,
        })
        .collect()
}

/// Parses CSV formatted URL list.
pub fn parse_csv(content: &str) -> Vec<ImportedUrl> {
    let mut res = Vec::new();
    let mut lines = strip_bom(content)
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty());
    let first = match lines.next() {
        Some(f) => f,
        None => return res,
    };

    let first_cols: Vec<String> = parse_csv_line(first);
    let is_header = first_cols
        .first()
        .map(|c| c.eq_ignore_ascii_case("url"))
        .unwrap_or(false);

    if !is_header {
        if let Some(item) = record_from_cols(&first_cols) {
            res.push(item);
        }
    }

    for line in lines {
        if line.starts_with('#') {
            continue;
        }
        let cols = parse_csv_line(line);
        if let Some(item) = record_from_cols(&cols) {
            res.push(item);
        }
    }

    res
}

fn record_from_cols(cols: &[String]) -> Option<ImportedUrl> {
    let url = cols.first()?.trim().to_string();
    if !is_downloadable_url(&url) {
        return None;
    }
    let filename = cols
        .get(1)
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    let directory = cols
        .get(2)
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    let queue = cols
        .get(3)
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    Some(ImportedUrl {
        url,
        filename,
        directory,
        queue,
    })
}

fn parse_csv_line(line: &str) -> Vec<String> {
    let mut cols = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();

    while let Some(c) = chars.next() {
        match c {
            '"' => {
                if in_quotes && chars.peek() == Some(&'"') {
                    cur.push('"');
                    chars.next();
                } else {
                    in_quotes = !in_quotes;
                }
            }
            ',' if !in_quotes => {
                cols.push(cur.trim().to_string());
                cur.clear();
            }
            _ => cur.push(c),
        }
    }
    cols.push(cur.trim().to_string());
    cols
}

/// Generates plain text URL list export (.txt/.lst).
pub fn export_plain(urls: &[String]) -> String {
    urls.join("\n") + if urls.is_empty() { "" } else { "\n" }
}

/// Generates CSV URL list export.
pub fn export_csv(items: &[ImportedUrl]) -> String {
    let mut out = String::from("url,filename,directory,queue\n");
    for it in items {
        out.push_str(&escape_csv(&it.url));
        out.push(',');
        if let Some(f) = &it.filename {
            out.push_str(&escape_csv(f));
        }
        out.push(',');
        if let Some(d) = &it.directory {
            out.push_str(&escape_csv(d));
        }
        out.push(',');
        if let Some(q) = &it.queue {
            out.push_str(&escape_csv(q));
        }
        out.push('\n');
    }
    out
}

fn escape_csv(val: &str) -> String {
    if val.contains(',') || val.contains('"') || val.contains('\n') || val.contains('\r') {
        format!("\"{}\"", val.replace('"', "\"\""))
    } else {
        val.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_plain_and_lst_parsing() {
        let text = "\nhttp://example.com/a.zip\n# a comment\nhttp://example.com/b.zip\n\n";
        let res = parse_plain_or_lst(text);
        assert_eq!(res.len(), 2);
        assert_eq!(res[0].url, "http://example.com/a.zip");
        assert_eq!(res[1].url, "http://example.com/b.zip");
    }

    #[test]
    fn test_csv_parsing_and_export() {
        let csv_data = "url,filename,directory,queue\nhttp://example.com/x.iso,x.iso,/tmp,Main\n\"http://example.com/y.tar.gz\",y.tar.gz,\"\",Night";
        let imported = parse_csv(csv_data);
        assert_eq!(imported.len(), 2);
        assert_eq!(imported[0].url, "http://example.com/x.iso");
        assert_eq!(imported[0].filename.as_deref(), Some("x.iso"));
        assert_eq!(imported[0].queue.as_deref(), Some("Main"));

        assert_eq!(imported[1].url, "http://example.com/y.tar.gz");
        assert_eq!(imported[1].directory, None);
        assert_eq!(imported[1].queue.as_deref(), Some("Night"));

        let exported = export_csv(&imported);
        let roundtrip = parse_csv(&exported);
        assert_eq!(imported, roundtrip);
    }

    // Review fix: an imported list is untrusted; only downloadable schemes are returned.
    #[test]
    fn import_keeps_only_downloadable_schemes() {
        let text = "file:///etc/passwd\nJavaScript:alert(1)\ndata:text/plain,x\nhttps://ok.example/a.zip\nFTP://ok.example/b.iso\nnot a url";
        let urls: Vec<String> = parse_plain_or_lst(text)
            .into_iter()
            .map(|i| i.url)
            .collect();
        assert_eq!(
            urls,
            vec!["https://ok.example/a.zip", "FTP://ok.example/b.iso"]
        );
        let csv = "url,filename\nfile:///etc/shadow,x\nhttp://ok.example/c.zip,c.zip";
        let urls: Vec<String> = parse_csv(csv).into_iter().map(|i| i.url).collect();
        assert_eq!(urls, vec!["http://ok.example/c.zip"]);
    }

    // Review fix: a UTF-8 BOM (Excel's CSV export) hid the header row and prefixed the first URL.
    #[test]
    fn utf8_bom_is_ignored() {
        let csv = "\u{feff}url,filename\r\nhttp://ok.example/a.zip,a.zip\r\n";
        let items = parse_csv(csv);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].url, "http://ok.example/a.zip");
        let plain = parse_plain_or_lst("\u{feff}http://ok.example/b.zip\n");
        assert_eq!(plain[0].url, "http://ok.example/b.zip");
    }
}
