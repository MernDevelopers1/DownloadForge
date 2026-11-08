//! Network destination policy (SSRF protection) for downloads that originate from a web page.
//!
//! A page must not be able to make the desktop app fetch `http://127.0.0.1:…`, a router admin page,
//! or cloud metadata (`169.254.169.254`). Enforcement happens at three points so it cannot be
//! bypassed by redirects or DNS tricks:
//! 1. the initial URL host ([`check_url`]),
//! 2. every redirect hop (custom redirect policy),
//! 3. every DNS answer ([`PublicOnlyResolver`]), which also defeats DNS rebinding.

use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use std::error::Error;
use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

#[derive(Debug, Clone)]
pub struct BlockedDestination(pub String);

impl fmt::Display for BlockedDestination {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "destination {} is a local or private network address",
            self.0
        )
    }
}

impl Error for BlockedDestination {}

fn is_public_v4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    !(ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_multicast()
        || ip.is_documentation()
        || o[0] == 0
        || (o[0] == 100 && (o[1] & 0xC0) == 64) // 100.64.0.0/10 carrier-grade NAT
        || (o[0] == 198 && (o[1] & 0xFE) == 18) // 198.18.0.0/15 benchmarking
        || o[0] >= 240)
}

fn is_public_v6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_public_v4(v4);
    }
    let seg0 = ip.segments()[0];
    !(ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || (seg0 & 0xFE00) == 0xFC00 // fc00::/7 unique local
        || (seg0 & 0xFFC0) == 0xFE80) // fe80::/10 link local
}

/// Whether an address is routable on the public internet.
pub fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_public_v4(v4),
        IpAddr::V6(v6) => is_public_v6(v6),
    }
}

fn host_is_blocked(host: &str) -> bool {
    let h = host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if h == "localhost" || h.ends_with(".localhost") {
        return true;
    }
    match h.parse::<IpAddr>() {
        Ok(ip) => !is_public_ip(ip),
        Err(_) => false, // a name: checked again when it is resolved
    }
}

/// Rejects URLs whose host is a literal local/private address or `localhost`.
pub fn check_url(url: &reqwest::Url) -> Result<(), BlockedDestination> {
    match url.host_str() {
        Some(host) if host_is_blocked(host) => Err(BlockedDestination(host.to_string())),
        Some(_) => Ok(()),
        None => Err(BlockedDestination(url.to_string())),
    }
}

/// Redirect policy: at most 10 hops, none of them to a literal local/private address.
pub fn public_redirect_policy() -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 10 {
            attempt.error("too many redirects")
        } else if let Err(e) = check_url(attempt.url()) {
            attempt.error(e)
        } else {
            attempt.follow()
        }
    })
}

/// DNS resolver that drops every non-public address; fails if none remain.
/// `proxy_host`, the configured proxy's own name, is resolved unfiltered: reqwest resolves
/// the proxy through this resolver too, so a proxy on localhost or the LAN broke every
/// browser download. Destinations behind a proxy are checked by `HttpClient::check_public`.
#[derive(Debug, Default)]
pub struct PublicOnlyResolver {
    pub proxy_host: Option<String>,
}

impl Resolve for PublicOnlyResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let is_proxy = self
            .proxy_host
            .as_deref()
            .is_some_and(|p| p.eq_ignore_ascii_case(name.as_str()));
        Box::pin(async move {
            let host = name.as_str().to_string();
            let addrs: Vec<SocketAddr> =
                tokio::net::lookup_host((host.as_str(), 0)).await?.collect();
            if is_proxy {
                return Ok(Box::new(addrs.into_iter()) as Addrs);
            }
            let public: Vec<SocketAddr> =
                addrs.into_iter().filter(|a| is_public_ip(a.ip())).collect();
            if public.is_empty() {
                return Err(Box::new(BlockedDestination(host)) as Box<dyn Error + Send + Sync>);
            }
            Ok(Box::new(public.into_iter()) as Addrs)
        })
    }
}

/// True if `err` (or anything in its source chain) is a policy block.
pub fn is_blocked(err: &(dyn Error + 'static)) -> bool {
    let mut cur: Option<&(dyn Error + 'static)> = Some(err);
    while let Some(e) = cur {
        if e.is::<BlockedDestination>()
            || e.to_string()
                .contains("is a local or private network address")
        {
            return true;
        }
        cur = e.source();
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_addresses() {
        for blocked in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "0.0.0.0",
            "100.64.0.1",
            "::1",
            "fe80::1",
            "fd00::1",
            "::ffff:127.0.0.1",
        ] {
            assert!(!is_public_ip(blocked.parse().unwrap()), "{blocked}");
        }
        for public in ["8.8.8.8", "1.1.1.1", "142.250.0.1", "2606:4700:4700::1111"] {
            assert!(is_public_ip(public.parse().unwrap()), "{public}");
        }
    }

    #[test]
    fn checks_url_hosts() {
        let u = |s: &str| reqwest::Url::parse(s).unwrap();
        assert!(check_url(&u("http://127.0.0.1:8080/x")).is_err());
        assert!(check_url(&u("http://localhost/x")).is_err());
        assert!(check_url(&u("http://LOCALHOST./x")).is_err());
        assert!(check_url(&u("http://[::1]/x")).is_err());
        assert!(check_url(&u("http://169.254.169.254/latest/meta-data")).is_err());
        assert!(check_url(&u("http://192.168.0.1/admin")).is_err());
        assert!(check_url(&u("https://example.com/file.zip")).is_ok());
        assert!(check_url(&u("https://8.8.8.8/x")).is_ok());
    }

    /// The configured proxy's own name resolves even when it is local (a proxy on localhost
    /// broke every browser download); any other local name is still refused.
    #[tokio::test]
    async fn the_proxy_host_itself_resolves_through_the_public_only_resolver() {
        use reqwest::dns::{Name, Resolve};
        use std::str::FromStr;
        let r = PublicOnlyResolver {
            proxy_host: Some("LocalHost".into()),
        };
        let ok = r.resolve(Name::from_str("localhost").unwrap()).await;
        assert!(ok.is_ok_and(|mut a| a.next().is_some()));
        let plain = PublicOnlyResolver::default();
        assert!(plain
            .resolve(Name::from_str("localhost").unwrap())
            .await
            .is_err());
    }
}
