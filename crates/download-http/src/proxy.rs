//! Proxy configuration (P7-4): direct, system (environment variables), or a manual HTTP,
//! HTTPS or SOCKS5 proxy with optional login and a list of hosts that bypass it.
//!
//! The engine keeps these as settings (`proxy.*`) and rebuilds the HTTP clients when they change.

use std::fmt;

/// How downloads reach the network.
#[derive(Clone, PartialEq, Eq, Default)]
pub enum ProxyConfig {
    /// No proxy, even if the environment names one.
    Direct,
    /// `http_proxy` / `https_proxy` / `all_proxy` / `no_proxy` from the environment.
    #[default]
    System,
    Manual(ManualProxy),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProxyKind {
    Http,
    Https,
    /// SOCKS5 with DNS resolved by the proxy (`socks5h`).
    Socks5,
}

impl ProxyKind {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "http" => Some(Self::Http),
            "https" => Some(Self::Https),
            "socks5" | "socks" => Some(Self::Socks5),
            _ => None,
        }
    }

    fn scheme(self) -> &'static str {
        match self {
            Self::Http => "http",
            Self::Https => "https",
            Self::Socks5 => "socks5h",
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct ManualProxy {
    pub kind: ProxyKind,
    pub host: String,
    pub port: u16,
    pub username: Option<String>,
    pub password: Option<String>,
    /// Hosts that connect directly: comma/space separated, `*.example.com` or `.example.com`
    /// for subdomains, IPs and CIDR ranges (reqwest `NoProxy` syntax).
    pub bypass: String,
}

// Never print a proxy password (settings dumps, logs, test failures).
impl fmt::Debug for ProxyConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Direct => write!(f, "Direct"),
            Self::System => write!(f, "System"),
            Self::Manual(m) => f
                .debug_struct("Manual")
                .field("kind", &m.kind)
                .field("host", &m.host)
                .field("port", &m.port)
                .field("username", &m.username)
                .field("password", &m.password.as_ref().map(|_| "<set>"))
                .field("bypass", &m.bypass)
                .finish(),
        }
    }
}

impl ProxyConfig {
    /// Builds the configuration from settings values (`proxy.mode`, `proxy.type`, ...). An
    /// incomplete manual proxy (no host or port) means direct, never a half-configured client.
    pub fn from_settings(
        mode: &str,
        kind: &str,
        host: &str,
        port: u64,
        username: &str,
        password: Option<String>,
        bypass: &str,
    ) -> Self {
        match mode.trim().to_ascii_lowercase().as_str() {
            "direct" => Self::Direct,
            "manual" => {
                let raw_host = host.trim();
                let (clean_host, port_override) = sanitize_proxy_host_and_port(raw_host);
                let final_port = port_override.or_else(|| u16::try_from(port).ok());
                match (ProxyKind::parse(kind), final_port) {
                    (Some(kind), Some(port)) if !clean_host.is_empty() && port > 0 => {
                        Self::Manual(ManualProxy {
                            kind,
                            host: clean_host,
                            port,
                            username: (!username.trim().is_empty())
                                .then(|| username.trim().to_string()),
                            password: password.filter(|p| !p.is_empty()),
                            bypass: bypass.trim().to_string(),
                        })
                    }
                    _ => Self::Direct,
                }
            }
            _ => Self::System,
        }
    }

    /// Formats the proxy as a URL string for external tools like yt-dlp (`--proxy`).
    pub fn proxy_url(&self) -> Option<String> {
        match self {
            Self::Direct => None,
            Self::System => None,
            Self::Manual(m) => {
                if m.host.trim().is_empty() || m.host == "placeholder" {
                    return None;
                }
                let mut url =
                    url::Url::parse(&format!("{}://placeholder", m.kind.scheme())).ok()?;
                let host = if m.host.contains(':') && !m.host.starts_with('[') {
                    format!("[{}]", m.host)
                } else {
                    m.host.clone()
                };
                if url.set_host(Some(&host)).is_err() || url.host_str() == Some("placeholder") {
                    return None;
                }
                let _ = url.set_port(Some(m.port));
                if let Some(u) = &m.username {
                    let _ = url.set_username(u);
                    let _ = url.set_password(m.password.as_deref());
                }
                Some(url.to_string())
            }
        }
    }

    /// The SOCKS5 proxy, if that is what is configured (FTP can use it).
    pub fn socks5(&self) -> Option<&ManualProxy> {
        match self {
            Self::Manual(m) if m.kind == ProxyKind::Socks5 => Some(m),
            _ => None,
        }
    }

    /// Whether requests may go through a proxy that resolves names itself, so the public-only
    /// resolver never sees the target (the client then checks the target first).
    pub fn may_proxy(&self) -> bool {
        match self {
            Self::Direct => false,
            Self::Manual(_) => true,
            Self::System => ["http_proxy", "https_proxy", "all_proxy"].iter().any(|k| {
                std::env::var(k)
                    .or_else(|_| std::env::var(k.to_ascii_uppercase()))
                    .is_ok_and(|v| !v.trim().is_empty())
            }),
        }
    }

    /// Applies the configuration to a reqwest client builder.
    pub(crate) fn apply(
        &self,
        builder: reqwest::ClientBuilder,
    ) -> Result<reqwest::ClientBuilder, reqwest::Error> {
        match self {
            // reqwest reads the environment by default.
            Self::System => Ok(builder),
            Self::Direct => Ok(builder.no_proxy()),
            Self::Manual(m) => {
                let mut url = url::Url::parse(&format!("{}://placeholder", m.kind.scheme()))
                    .expect("static scheme");
                // set_host accepts names, IPv4 and bracketed IPv6.
                let host = if m.host.contains(':') && !m.host.starts_with('[') {
                    format!("[{}]", m.host)
                } else {
                    m.host.clone()
                };
                if url.set_host(Some(&host)).is_err()
                    || url.host_str() == Some("placeholder")
                    || m.host.trim().is_empty()
                {
                    // Fail closed: route to an unroutable address so traffic never leaks directly
                    let blackhole = format!("{}://192.0.2.1:1", m.kind.scheme());
                    let proxy = reqwest::Proxy::all(&blackhole)?;
                    return Ok(builder.proxy(proxy));
                }
                let _ = url.set_port(Some(m.port));
                if m.kind == ProxyKind::Socks5 {
                    // SOCKS credentials travel in the URL (percent-encoded by `url`).
                    if let Some(u) = &m.username {
                        let _ = url.set_username(u);
                        let _ = url.set_password(m.password.as_deref());
                    }
                }
                let mut proxy = reqwest::Proxy::all(url.as_str())?;
                if m.kind != ProxyKind::Socks5 {
                    if let Some(u) = &m.username {
                        proxy = proxy.basic_auth(u, m.password.as_deref().unwrap_or(""));
                    }
                }
                proxy = proxy.no_proxy(reqwest::NoProxy::from_string(&normalize_bypass(&m.bypass)));
                Ok(builder.proxy(proxy))
            }
        }
    }
}

/// Strips schemes, trailing slashes, and paths from proxy host inputs (e.g. `http://proxy:8080/`),
/// extracting the cleaned host and an optional port override.
fn sanitize_proxy_host_and_port(input: &str) -> (String, Option<u16>) {
    let s = input.trim();
    if s.is_empty() {
        return (String::new(), None);
    }
    // If user provided a URL scheme or path like http://proxy:8080 or proxy:8080/path
    let candidate = if s.contains("://") {
        s.to_string()
    } else {
        format!("http://{}", s)
    };
    if let Ok(parsed) = url::Url::parse(&candidate) {
        if let Some(h) = parsed.host_str() {
            let h = h.trim_start_matches('[').trim_end_matches(']');
            return (h.to_string(), parsed.port());
        }
    }
    // Fallback: strip leading scheme and trailing path manually
    let stripped = s
        .split("://")
        .last()
        .unwrap_or(s)
        .split('/')
        .next()
        .unwrap_or("");
    let (h, p) = if let Some((h_str, p_str)) = stripped.rsplit_once(':') {
        if !h_str.contains(':') || (h_str.starts_with('[') && h_str.ends_with(']')) {
            (h_str, p_str.parse::<u16>().ok())
        } else {
            (stripped, None)
        }
    } else {
        (stripped, None)
    };
    (
        h.trim_start_matches('[').trim_end_matches(']').to_string(),
        p,
    )
}

/// The bypass list as the UI documents it (comma or space separated, `*.example.com`) in
/// reqwest's `NoProxy` syntax (comma separated; a bare domain also covers its subdomains, and
/// `*.x` would match nothing).
pub fn normalize_bypass(list: &str) -> String {
    list.split(|c: char| c == ',' || c.is_whitespace())
        .map(str::trim)
        .filter(|e| !e.is_empty())
        .map(|e| e.strip_prefix("*.").unwrap_or(e))
        .collect::<Vec<_>>()
        .join(",")
}

impl ProxyConfig {
    /// The manual proxy's own host name, which the public-only resolver must still resolve
    /// (a proxy on localhost or the LAN is the user's choice, not a download destination).
    pub fn proxy_host(&self) -> Option<&str> {
        match self {
            Self::Manual(m) => Some(m.host.trim_start_matches('[').trim_end_matches(']')),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_map_to_a_complete_configuration_or_direct() {
        assert_eq!(
            ProxyConfig::from_settings("direct", "", "", 0, "", None, ""),
            ProxyConfig::Direct
        );
        assert_eq!(
            ProxyConfig::from_settings("system", "http", "h", 1, "", None, ""),
            ProxyConfig::System
        );
        // Manual without a host or with a bad port never builds a half-configured proxy.
        assert_eq!(
            ProxyConfig::from_settings("manual", "http", " ", 8080, "", None, ""),
            ProxyConfig::Direct
        );
        assert_eq!(
            ProxyConfig::from_settings("manual", "http", "p", 70000, "", None, ""),
            ProxyConfig::Direct
        );
        assert_eq!(
            ProxyConfig::from_settings("manual", "gopher", "p", 80, "", None, ""),
            ProxyConfig::Direct
        );
        let c = ProxyConfig::from_settings(
            "manual",
            "socks5",
            "proxy.lan",
            1080,
            "u",
            Some("p@ss".into()),
            "*.corp",
        );
        assert_eq!(c.socks5().unwrap().port, 1080);
        assert!(c.may_proxy());
        assert!(
            !format!("{c:?}").contains("p@ss"),
            "password printed: {c:?}"
        );
    }

    #[test]
    fn every_kind_builds_a_client() {
        for kind in ["http", "https", "socks5"] {
            let c = ProxyConfig::from_settings(
                "manual",
                kind,
                "::1",
                3128,
                "user",
                Some("p:w@x".into()),
                "localhost, *.lan",
            );
            c.apply(reqwest::Client::builder())
                .unwrap()
                .build()
                .unwrap();
        }
    }

    /// The bypass list as documented in the UI: spaces or commas, `*.example.com`.
    #[test]
    fn bypass_lists_accept_wildcards_and_spaces() {
        assert_eq!(
            normalize_bypass("*.corp, files.lan  10.0.0.0/8,,"),
            "corp,files.lan,10.0.0.0/8"
        );
        let np = reqwest::NoProxy::from_string(&normalize_bypass("*.corp files.lan")).unwrap();
        let _ = np; // matching itself is reqwest's; the format is what was wrong
        assert_eq!(ProxyConfig::Direct.proxy_host(), None);
    }

    #[test]
    fn validates_and_sanitizes_proxy_host_field() {
        // http://proxy:8080 typed into host field parses cleanly without placeholder fallback
        let c = ProxyConfig::from_settings(
            "manual",
            "http",
            "http://proxy.corp.internal:8080",
            0,
            "",
            None,
            "",
        );
        match c {
            ProxyConfig::Manual(m) => {
                assert_eq!(m.host, "proxy.corp.internal");
                assert_eq!(m.port, 8080);
            }
            _ => panic!("expected Manual proxy"),
        }
    }
}
