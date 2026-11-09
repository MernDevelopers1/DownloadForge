//! Wildcard expansion for batch downloads (P8-1).
//!
//! IDM pattern syntax:
//! - Numeric ranges: `[001-250]`, `[1-10]`, `[0-100:5]` (with step size)
//!   Preserves zero-padding if the lower or upper bound specifies padding.
//! - Alphabetic ranges: `[a-z]`, `[A-Z]`, `[a-z:2]`
//! - Supports multiple wildcards in one URL template:
//!   `http://example.com/ch[1-2]/page[01-02].jpg` -> 4 URLs
//! - Capped expansion (e.g. max 10,000 URLs) to prevent unbounded memory allocation.

use thiserror::Error;

const MAX_EXPANSION_LIMIT: usize = 10_000;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum WildcardError {
    #[error("Invalid range syntax: {0}")]
    InvalidSyntax(String),
    #[error("Expansion exceeds maximum limit of {0}")]
    LimitExceeded(usize),
    #[error("Step must be positive non-zero")]
    InvalidStep,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Segment {
    Literal(String),
    Numeric {
        start: i64,
        end: i64,
        step: i64,
        width: usize,
    },
    Alpha {
        start: char,
        end: char,
        step: usize,
    },
}

impl Segment {
    fn expand(&self) -> Result<Vec<String>, WildcardError> {
        match self {
            Segment::Literal(s) => Ok(vec![s.clone()]),
            Segment::Numeric {
                start,
                end,
                step,
                width,
            } => {
                if *step <= 0 {
                    return Err(WildcardError::InvalidStep);
                }
                let mut res = Vec::new();
                if start <= end {
                    let mut curr = *start;
                    while curr <= *end {
                        if *width > 0 {
                            res.push(format!("{:0width$}", curr, width = *width));
                        } else {
                            res.push(curr.to_string());
                        }
                        match curr.checked_add(*step) {
                            Some(next) => curr = next,
                            None => break,
                        }
                    }
                } else {
                    let mut curr = *start;
                    while curr >= *end {
                        if *width > 0 {
                            res.push(format!("{:0width$}", curr, width = *width));
                        } else {
                            res.push(curr.to_string());
                        }
                        match curr.checked_sub(*step) {
                            Some(next) => curr = next,
                            None => break,
                        }
                    }
                }
                Ok(res)
            }
            Segment::Alpha { start, end, step } => {
                if *step == 0 {
                    return Err(WildcardError::InvalidStep);
                }
                let mut res = Vec::new();
                if (*start as u32) <= (*end as u32) {
                    let mut curr = *start as u32;
                    let end_u = *end as u32;
                    while curr <= end_u {
                        if let Some(c) = char::from_u32(curr) {
                            res.push(c.to_string());
                        }
                        curr += *step as u32;
                    }
                } else {
                    let mut curr = *start as u32;
                    let end_u = *end as u32;
                    while curr >= end_u {
                        if let Some(c) = char::from_u32(curr) {
                            res.push(c.to_string());
                        }
                        if curr < *step as u32 {
                            break;
                        }
                        curr -= *step as u32;
                    }
                }
                Ok(res)
            }
        }
    }
}

/// Parses and expands a wildcard URL pattern into a list of URLs.
pub fn expand_wildcard(pattern: &str) -> Result<Vec<String>, WildcardError> {
    expand_wildcard_with_limit(pattern, MAX_EXPANSION_LIMIT)
}

/// Parses and expands a wildcard URL pattern with a custom limit.
pub fn expand_wildcard_with_limit(
    pattern: &str,
    limit: usize,
) -> Result<Vec<String>, WildcardError> {
    let segments = parse_segments(pattern)?;
    let mut combinations = vec![String::new()];

    for seg in segments {
        let values = seg.expand()?;
        let new_len = combinations.len().saturating_mul(values.len());
        if new_len > limit {
            return Err(WildcardError::LimitExceeded(limit));
        }

        let mut next_comb = Vec::with_capacity(new_len);
        for prefix in &combinations {
            for v in &values {
                let mut s = prefix.clone();
                s.push_str(v);
                next_comb.push(s);
            }
        }
        combinations = next_comb;
    }

    Ok(combinations)
}

fn parse_segments(pattern: &str) -> Result<Vec<Segment>, WildcardError> {
    let mut segments = Vec::new();
    let mut chars = pattern.char_indices().peekable();
    let mut literal_start = 0;

    while let Some((idx, ch)) = chars.next() {
        if ch == '[' {
            if idx > literal_start {
                segments.push(Segment::Literal(pattern[literal_start..idx].to_string()));
            }

            // Find matching ']'
            let mut close_idx = None;
            for (c_idx, c_ch) in chars.by_ref() {
                if c_ch == ']' {
                    close_idx = Some(c_idx);
                    break;
                }
            }

            let close = match close_idx {
                Some(c) => c,
                None => {
                    return Err(WildcardError::InvalidSyntax(
                        "Unclosed '[' wildcard delimiter".into(),
                    ));
                }
            };

            let inner = &pattern[idx + 1..close];
            let seg = parse_wildcard_spec(inner)?;
            segments.push(seg);
            literal_start = close + 1;
        }
    }

    if literal_start < pattern.len() {
        segments.push(Segment::Literal(pattern[literal_start..].to_string()));
    }

    Ok(segments)
}

fn parse_wildcard_spec(inner: &str) -> Result<Segment, WildcardError> {
    let parts: Vec<&str> = inner.split(':').collect();
    if parts.is_empty() || parts.len() > 2 {
        return Err(WildcardError::InvalidSyntax(inner.to_string()));
    }

    let range_str = parts[0];
    let step_str = parts.get(1);

    let range_parts: Vec<&str> = range_str.split('-').collect();
    if range_parts.len() != 2 {
        return Err(WildcardError::InvalidSyntax(inner.to_string()));
    }

    let s1 = range_parts[0].trim();
    let s2 = range_parts[1].trim();

    // Check if alphabetic single chars
    if s1.len() == 1 && s2.len() == 1 {
        let c1 = s1.chars().next().unwrap();
        let c2 = s2.chars().next().unwrap();
        if c1.is_ascii_alphabetic() && c2.is_ascii_alphabetic() {
            // Must have matching case
            if c1.is_ascii_lowercase() == c2.is_ascii_lowercase() {
                let step: usize = match step_str {
                    Some(st) => st.trim().parse().map_err(|_| {
                        WildcardError::InvalidSyntax(format!("Invalid step: {}", st))
                    })?,
                    None => 1,
                };
                return Ok(Segment::Alpha {
                    start: c1,
                    end: c2,
                    step,
                });
            }
        }
    }

    // Try numeric
    let start_num: i64 = s1
        .parse()
        .map_err(|_| WildcardError::InvalidSyntax(inner.to_string()))?;
    let end_num: i64 = s2
        .parse()
        .map_err(|_| WildcardError::InvalidSyntax(inner.to_string()))?;

    let step: i64 = match step_str {
        Some(st) => st
            .trim()
            .parse()
            .map_err(|_| WildcardError::InvalidSyntax(format!("Invalid step: {}", st)))?,
        None => 1,
    };

    // Calculate zero padding width if present in either boundary
    let width = if (s1.starts_with('0') && s1.len() > 1) || (s2.starts_with('0') && s2.len() > 1) {
        s1.len().max(s2.len())
    } else {
        0
    };

    Ok(Segment::Numeric {
        start: start_num,
        end: end_num,
        step,
        width,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_numeric_padding_and_step() {
        let res = expand_wildcard("http://example.com/file_[001-005].jpg").unwrap();
        assert_eq!(
            res,
            vec![
                "http://example.com/file_001.jpg",
                "http://example.com/file_002.jpg",
                "http://example.com/file_003.jpg",
                "http://example.com/file_004.jpg",
                "http://example.com/file_005.jpg"
            ]
        );

        let res2 = expand_wildcard("http://example.com/file_[0-10:5].dat").unwrap();
        assert_eq!(
            res2,
            vec![
                "http://example.com/file_0.dat",
                "http://example.com/file_5.dat",
                "http://example.com/file_10.dat"
            ]
        );
    }

    #[test]
    fn test_alphabetic_range() {
        let res = expand_wildcard("http://example.com/[a-c].png").unwrap();
        assert_eq!(
            res,
            vec![
                "http://example.com/a.png",
                "http://example.com/b.png",
                "http://example.com/c.png"
            ]
        );

        let res_step = expand_wildcard("http://example.com/[A-E:2].png").unwrap();
        assert_eq!(
            res_step,
            vec![
                "http://example.com/A.png",
                "http://example.com/C.png",
                "http://example.com/E.png"
            ]
        );
    }

    #[test]
    fn test_multiple_wildcards() {
        let res = expand_wildcard("http://example.com/v[1-2]/[a-b].bin").unwrap();
        assert_eq!(
            res,
            vec![
                "http://example.com/v1/a.bin",
                "http://example.com/v1/b.bin",
                "http://example.com/v2/a.bin",
                "http://example.com/v2/b.bin"
            ]
        );
    }

    #[test]
    fn test_limit_exceeded() {
        let res = expand_wildcard_with_limit("http://example.com/[1-100]", 50);
        assert_eq!(res, Err(WildcardError::LimitExceeded(50)));
    }
}
