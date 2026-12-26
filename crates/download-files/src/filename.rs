//! DownloadForge Filename Resolution
//!
//! Implements RFC 5987 / RFC 6266 Content-Disposition decoding (`filename*` before `filename`),
//! fallback to final redirected URL, MIME type extension inference, and 180-character limits.

use crate::sanitize_filename;

/// Decodes percent-encoded bytes.
fn percent_decode(s: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(s.len());
    let mut iter = s.as_bytes().iter();
    while let Some(&b) = iter.next() {
        if b == b'%' {
            let h1 = *iter.next()?;
            let h2 = *iter.next()?;
            let hex_bytes = [h1, h2];
            let hex_str = std::str::from_utf8(&hex_bytes).ok()?;
            let val = u8::from_str_radix(hex_str, 16).ok()?;
            bytes.push(val);
        } else {
            bytes.push(b);
        }
    }
    Some(bytes)
}

/// Parses an RFC 5987 encoded parameter value: `charset'lang'encoded-value`.
fn parse_rfc5987_value(val: &str) -> Option<String> {
    let mut parts = val.splitn(3, '\'');
    let charset = parts.next()?.trim();
    let _lang = parts.next()?;
    let encoded = parts.next()?;

    let bytes = percent_decode(encoded)?;
    if charset.eq_ignore_ascii_case("UTF-8") {
        String::from_utf8(bytes).ok()
    } else if charset.eq_ignore_ascii_case("ISO-8859-1") || charset.eq_ignore_ascii_case("latin1") {
        Some(bytes.into_iter().map(char::from).collect())
    } else {
        // Fallback to UTF-8 lossy for unrecognized charsets
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }
}

/// Parses a `Content-Disposition` header value according to RFC 6266 and RFC 5987.
/// Prioritizes `filename*` over `filename`.
pub fn parse_content_disposition(header: &str) -> Option<String> {
    // 1. Look for filename* parameter (RFC 5987)
    // Parameter could be preceded by ';' or whitespace
    let lower = header.to_ascii_lowercase();
    if let Some(pos) = lower.find("filename*=") {
        let after = &header[pos + "filename*=".len()..];
        let raw_val = after.split(';').next()?.trim().trim_matches('"');
        if let Some(decoded) = parse_rfc5987_value(raw_val) {
            let trimmed = decoded.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }

    // 2. Fallback to standard filename= parameter
    // Must match `filename=` but not `filename*=`
    let mut search_from = 0;
    while let Some(rel_pos) = header[search_from..].to_ascii_lowercase().find("filename=") {
        let pos = search_from + rel_pos;
        if pos > 0 && header.as_bytes()[pos - 1] == b'*' {
            search_from = pos + "filename=".len();
            continue;
        }
        let after = &header[pos + "filename=".len()..].trim_start();
        if let Some(stripped) = after.strip_prefix('"') {
            // Quoted string: read until unescaped quote
            let mut val = String::new();
            let mut escaped = false;
            for c in stripped.chars() {
                if escaped {
                    val.push(c);
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == '"' {
                    break;
                } else {
                    val.push(c);
                }
            }
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        } else {
            // Unquoted token: read until ';' or end
            let raw_val = after.split(';').next().unwrap_or("").trim();
            if !raw_val.is_empty() {
                return Some(raw_val.to_string());
            }
        }
        break;
    }

    None
}

/// Returns a standard file extension for a MIME content type.
pub fn extension_from_mime(mime: &str) -> Option<&'static str> {
    let clean = mime
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    match clean.as_str() {
        "image/jpeg" => Some("jpg"),
        "image/png" => Some("png"),
        "image/gif" => Some("gif"),
        "image/webp" => Some("webp"),
        "image/svg+xml" => Some("svg"),
        "video/mp4" => Some("mp4"),
        "video/webm" => Some("webm"),
        "video/quicktime" => Some("mov"),
        "video/x-matroska" => Some("mkv"),
        "audio/mpeg" | "audio/mp3" => Some("mp3"),
        "audio/mp4" | "audio/x-m4a" => Some("m4a"),
        "audio/ogg" => Some("ogg"),
        "audio/wav" | "audio/x-wav" => Some("wav"),
        "audio/flac" => Some("flac"),
        "application/pdf" => Some("pdf"),
        "application/vnd.microsoft.portable-executable"
        | "application/x-msdownload"
        | "application/x-msdos-program" => Some("exe"),
        "application/x-msi" => Some("msi"),
        "application/zip" | "application/x-zip-compressed" => Some("zip"),
        "application/gzip" | "application/x-gzip" => Some("gz"),
        "application/x-tar" => Some("tar"),
        "application/json" => Some("json"),
        "application/xml" | "text/xml" => Some("xml"),
        "text/html" => Some("html"),
        "text/plain" => Some("txt"),
        "text/css" => Some("css"),
        "text/csv" => Some("csv"),
        _ => None,
    }
}

/// Enforces maximum filename length (e.g. 180 characters) while preserving the file extension.
pub fn limit_filename_len(name: &str, max_len: usize) -> String {
    if name.chars().count() <= max_len && name.len() <= max_len {
        return name.to_string();
    }

    if let Some(dot_idx) = name.rfind('.') {
        if dot_idx > 0 && dot_idx + 1 < name.len() {
            let ext = &name[dot_idx..];
            let ext_len = ext.len();
            if ext_len < max_len {
                let avail = max_len - ext_len;
                let mut stem = String::new();
                for c in name[..dot_idx].chars() {
                    if stem.len() + c.len_utf8() > avail {
                        break;
                    }
                    stem.push(c);
                }
                return format!("{}{}", stem, ext);
            }
        }
    }

    let mut truncated = String::new();
    for c in name.chars() {
        if truncated.len() + c.len_utf8() > max_len {
            break;
        }
        truncated.push(c);
    }
    truncated
}

/// Resolves the canonical download filename in priority order:
/// 1. Explicit user or browser filename
/// 2. `Content-Disposition` header (`filename*` before `filename`)
/// 3. Final URL path after redirects
/// 4. Fallback extension from MIME type if candidate lacks an extension
/// 5. Enforce 180-character maximum length
/// 6. Sanitize illegal characters and Windows reserved names
pub fn resolve_download_filename(
    suggested: &str,
    content_disposition: Option<&str>,
    final_url: &str,
    mime_type: Option<&str>,
) -> String {
    // 1. Content-Disposition
    // A name the user (or the browser) chose explicitly always wins; only an empty name is
    // resolved from the server: Content-Disposition, then the final URL, then the MIME type.
    let explicit = suggested.trim();
    let mut candidate = if !explicit.is_empty() && explicit != "download" {
        explicit.to_string()
    } else if let Some(cd) = content_disposition.and_then(parse_content_disposition) {
        cd
    } else {
        // 3. Final URL path after redirects
        let path = final_url.split(['?', '#']).next().unwrap_or(final_url);
        let raw_seg = path.rsplit('/').next().unwrap_or("download");
        let decoded = percent_decode(raw_seg)
            .and_then(|b| String::from_utf8(b).ok())
            .unwrap_or_else(|| raw_seg.to_string());
        if decoded.trim().is_empty() || decoded == "/" {
            "download".to_string()
        } else {
            decoded
        }
    };

    // 4. Extension from MIME type if candidate lacks a dot extension
    if !candidate.contains('.') || candidate.ends_with('.') {
        if let Some(mime) = mime_type {
            if let Some(ext) = extension_from_mime(mime) {
                if candidate.ends_with('.') {
                    candidate.push_str(ext);
                } else {
                    candidate = format!("{}.{}", candidate, ext);
                }
            }
        }
    }

    // 5. 180-character limit
    let limited = limit_filename_len(&candidate, 180);

    // 6. Sanitize
    sanitize_filename(&limited)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installer_mime_only_supplies_a_missing_extension() {
        let url = "https://cdn.example/download";
        let mime = Some("application/vnd.microsoft.portable-executable");
        assert_eq!(
            resolve_download_filename("", None, url, mime),
            "download.exe"
        );
        assert_eq!(
            resolve_download_filename("setup.zip", None, url, mime),
            "setup.zip"
        );
        assert_eq!(
            resolve_download_filename("", None, url, Some("application/octet-stream")),
            "download"
        );
    }

    #[test]
    fn test_rfc5987_parsing() {
        let header =
            "attachment; filename*=UTF-8''%e2%82%ac%20rates.pdf; filename=\"fallback.txt\"";
        assert_eq!(
            parse_content_disposition(header),
            Some("€ rates.pdf".to_string())
        );
    }

    #[test]
    fn test_standard_quoted_and_unquoted() {
        assert_eq!(
            parse_content_disposition("attachment; filename=\"report 2026.docx\""),
            Some("report 2026.docx".to_string())
        );
        assert_eq!(
            parse_content_disposition("inline; filename=data.csv"),
            Some("data.csv".to_string())
        );
    }

    #[test]
    fn test_180_limit_preserves_ext() {
        let long = format!("{}.tar.gz", "x".repeat(250));
        let limited = limit_filename_len(&long, 180);
        assert!(limited.len() <= 180);
        assert!(limited.ends_with(".gz"));
    }
}
