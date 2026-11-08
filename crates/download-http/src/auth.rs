//! HTTP authentication schemes (P7-5): Basic, Digest (RFC 7616, MD5 / SHA-256, `-sess`) and
//! NTLMv2 (MS-NLMP). Credentials are only ever sent in answer to a server's 401 challenge.

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use digest::Digest;
use hmac::{Hmac, KeyInit, Mac};

/// A parsed `WWW-Authenticate` challenge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Challenge {
    Basic,
    Digest(DigestChallenge),
    /// `NTLM` alone starts a handshake; `NTLM <base64>` carries the server's Type 2 message.
    Ntlm(Option<String>),
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DigestChallenge {
    pub realm: String,
    pub nonce: String,
    pub opaque: Option<String>,
    /// `MD5`, `MD5-sess`, `SHA-256`, `SHA-256-sess` (case-insensitive).
    pub algorithm: String,
    /// The server offered `qop=auth` (we never use `auth-int`).
    pub qop_auth: bool,
    pub stale: bool,
}

/// Parses every challenge in the given `WWW-Authenticate` header values. Unknown schemes are
/// skipped.
pub fn parse_challenges<'a>(headers: impl IntoIterator<Item = &'a str>) -> Vec<Challenge> {
    let mut out = Vec::new();
    for h in headers {
        // Split into "<scheme> <params>" chunks: a new chunk starts at a token that is not a
        // key=value pair and follows a comma (or the start).
        for (scheme, params) in split_schemes(h) {
            match scheme.to_ascii_lowercase().as_str() {
                "basic" => out.push(Challenge::Basic),
                "ntlm" => {
                    let t = params.trim();
                    out.push(Challenge::Ntlm((!t.is_empty()).then(|| t.to_string())));
                }
                "digest" => {
                    let mut d = DigestChallenge {
                        algorithm: "MD5".into(),
                        ..Default::default()
                    };
                    for (k, v) in parse_params(&params) {
                        match k.to_ascii_lowercase().as_str() {
                            "realm" => d.realm = v,
                            "nonce" => d.nonce = v,
                            "opaque" => d.opaque = Some(v),
                            "algorithm" => d.algorithm = v,
                            "qop" => {
                                d.qop_auth =
                                    v.split(',').any(|q| q.trim().eq_ignore_ascii_case("auth"))
                            }
                            "stale" => d.stale = v.eq_ignore_ascii_case("true"),
                            _ => {}
                        }
                    }
                    if !d.nonce.is_empty() && digest_supported(&d.algorithm) {
                        out.push(Challenge::Digest(d));
                    }
                }
                _ => {}
            }
        }
    }
    out
}

fn split_schemes(h: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut rest = h.trim();
    while !rest.is_empty() {
        let (scheme, after) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        let scheme = scheme.trim_end_matches(',');
        // Params run until a comma followed by a bare token (the next scheme).
        let mut end = after.len();
        let mut in_quotes = false;
        let bytes = after.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            match bytes[i] {
                b'"' => in_quotes = !in_quotes,
                b'\\' if in_quotes => i += 1,
                b',' if !in_quotes => {
                    let tail = after[i + 1..].trim_start();
                    let token: String = tail
                        .chars()
                        .take_while(|c| !c.is_whitespace() && *c != ',' && *c != '=')
                        .collect();
                    let next = tail[token.len()..].chars().next();
                    if !token.is_empty() && next != Some('=') {
                        end = i;
                        break;
                    }
                }
                _ => {}
            }
            i += 1;
        }
        out.push((scheme.to_string(), after[..end].trim().to_string()));
        rest = after[end..].trim_start_matches(',').trim();
    }
    out
}

fn parse_params(s: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut chars = s.chars().peekable();
    loop {
        while matches!(chars.peek(), Some(c) if c.is_whitespace() || *c == ',') {
            chars.next();
        }
        let key: String =
            std::iter::from_fn(|| chars.next_if(|c| *c != '=' && *c != ',')).collect();
        if key.trim().is_empty() {
            break;
        }
        if chars.next() != Some('=') {
            continue;
        }
        let mut val = String::new();
        if chars.peek() == Some(&'"') {
            chars.next();
            while let Some(c) = chars.next() {
                match c {
                    '\\' => {
                        if let Some(n) = chars.next() {
                            val.push(n)
                        }
                    }
                    '"' => break,
                    c => val.push(c),
                }
            }
        } else {
            val = std::iter::from_fn(|| chars.next_if(|c| *c != ','))
                .collect::<String>()
                .trim()
                .to_string();
        }
        out.push((key.trim().to_string(), val));
    }
    out
}

fn digest_supported(alg: &str) -> bool {
    matches!(
        alg.to_ascii_uppercase().as_str(),
        "MD5" | "MD5-SESS" | "SHA-256" | "SHA-256-SESS"
    )
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn h(alg: &str, data: &str) -> String {
    if alg.to_ascii_uppercase().starts_with("SHA-256") {
        hex(&sha2::Sha256::digest(data.as_bytes()))
    } else {
        hex(&md5::Md5::digest(data.as_bytes()))
    }
}

/// The `Authorization: Digest ...` value for one request. `uri` is the request-target
/// (path and query), `nc` the nonce count for this nonce.
pub fn digest_authorization(
    c: &DigestChallenge,
    user: &str,
    pass: &str,
    method: &str,
    uri: &str,
    nc: u32,
    cnonce: &str,
) -> String {
    let alg = &c.algorithm;
    let mut ha1 = h(alg, &format!("{user}:{}:{pass}", c.realm));
    if alg.to_ascii_uppercase().ends_with("-SESS") {
        ha1 = h(alg, &format!("{ha1}:{}:{cnonce}", c.nonce));
    }
    let ha2 = h(alg, &format!("{method}:{uri}"));
    let nc_s = format!("{nc:08x}");
    let response = if c.qop_auth {
        h(
            alg,
            &format!("{ha1}:{}:{nc_s}:{cnonce}:auth:{ha2}", c.nonce),
        )
    } else {
        h(alg, &format!("{ha1}:{}:{ha2}", c.nonce))
    };
    let q = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    let mut v = format!(
        "Digest username=\"{}\", realm=\"{}\", nonce=\"{}\", uri=\"{}\", algorithm={}, response=\"{}\"",
        q(user),
        q(&c.realm),
        q(&c.nonce),
        q(uri),
        alg,
        response
    );
    if c.qop_auth {
        v.push_str(&format!(", qop=auth, nc={nc_s}, cnonce=\"{}\"", q(cnonce)));
    }
    if let Some(o) = &c.opaque {
        v.push_str(&format!(", opaque=\"{}\"", q(o)));
    }
    v
}

pub fn basic_authorization(user: &str, pass: &str) -> String {
    format!("Basic {}", BASE64.encode(format!("{user}:{pass}")))
}

// --- NTLMv2 (MS-NLMP) ---

const NTLMSSP: &[u8; 8] = b"NTLMSSP\0";
const FLAGS: u32 = 0x0000_0001 // NEGOTIATE_UNICODE
    | 0x0000_0004 // REQUEST_TARGET
    | 0x0000_0200 // NEGOTIATE_NTLM
    | 0x0000_8000 // NEGOTIATE_ALWAYS_SIGN
    | 0x0008_0000 // NEGOTIATE_EXTENDED_SESSIONSECURITY
    | 0x0080_0000 // NEGOTIATE_TARGET_INFO
    | 0x2000_0000 // NEGOTIATE_128
    | 0x8000_0000; // NEGOTIATE_56

/// `NTLM <base64 Type 1>`.
pub fn ntlm_negotiate() -> String {
    let mut m = Vec::with_capacity(32);
    m.extend_from_slice(NTLMSSP);
    m.extend_from_slice(&1u32.to_le_bytes());
    m.extend_from_slice(&FLAGS.to_le_bytes());
    m.extend_from_slice(&[0u8; 16]); // empty domain and workstation buffers
    format!("NTLM {}", BASE64.encode(m))
}

/// The parts of a server Type 2 message that NTLMv2 needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NtlmChallenge {
    pub server_challenge: [u8; 8],
    pub target_info: Vec<u8>,
    pub flags: u32,
}

pub fn ntlm_parse_challenge(b64: &str) -> Option<NtlmChallenge> {
    let m = BASE64.decode(b64.trim()).ok()?;
    if m.len() < 32 || &m[..8] != NTLMSSP || u32::from_le_bytes(m[8..12].try_into().ok()?) != 2 {
        return None;
    }
    let flags = u32::from_le_bytes(m[20..24].try_into().ok()?);
    let server_challenge: [u8; 8] = m[24..32].try_into().ok()?;
    let target_info = if m.len() >= 48 {
        let len = u16::from_le_bytes(m[40..42].try_into().ok()?) as usize;
        let off = u32::from_le_bytes(m[44..48].try_into().ok()?) as usize;
        m.get(off..off + len)?.to_vec()
    } else {
        Vec::new()
    };
    Some(NtlmChallenge {
        server_challenge,
        target_info,
        flags,
    })
}

fn utf16le(s: &str) -> Vec<u8> {
    s.encode_utf16().flat_map(|u| u.to_le_bytes()).collect()
}

fn hmac_md5(key: &[u8], parts: &[&[u8]]) -> [u8; 16] {
    let mut mac =
        <Hmac<md5::Md5> as KeyInit>::new_from_slice(key).expect("HMAC takes any key length");
    for p in parts {
        mac.update(p);
    }
    mac.finalize().into_bytes().into()
}

/// NTOWFv2: HMAC-MD5(MD4(UTF-16LE(password)), UTF-16LE(UPPER(user) + domain)).
pub fn ntowf_v2(user: &str, pass: &str, domain: &str) -> [u8; 16] {
    let nt_hash = md4::Md4::digest(utf16le(pass));
    hmac_md5(
        &nt_hash,
        &[&utf16le(&format!("{}{}", user.to_uppercase(), domain))],
    )
}

/// NTLMv2 response: NTProofStr followed by the client blob.
pub fn ntlm_v2_response(
    key: &[u8; 16],
    server_challenge: &[u8; 8],
    client_challenge: &[u8; 8],
    timestamp: u64,
    target_info: &[u8],
) -> Vec<u8> {
    let mut blob = vec![0x01, 0x01, 0, 0, 0, 0, 0, 0];
    blob.extend_from_slice(&timestamp.to_le_bytes());
    blob.extend_from_slice(client_challenge);
    blob.extend_from_slice(&[0u8; 4]);
    blob.extend_from_slice(target_info);
    blob.extend_from_slice(&[0u8; 4]);
    let proof = hmac_md5(key, &[server_challenge, &blob]);
    let mut out = proof.to_vec();
    out.extend_from_slice(&blob);
    out
}

/// Splits `DOMAIN\user` (or `user@domain`) into (user, domain).
pub fn ntlm_split_user(user: &str) -> (String, String) {
    if let Some((d, u)) = user.split_once('\\') {
        (u.to_string(), d.to_string())
    } else if let Some((u, d)) = user.split_once('@') {
        (u.to_string(), d.to_string())
    } else {
        (user.to_string(), String::new())
    }
}

/// `NTLM <base64 Type 3>` answering `challenge`.
pub fn ntlm_authenticate(
    challenge: &NtlmChallenge,
    user: &str,
    pass: &str,
    client_challenge: [u8; 8],
    timestamp: u64,
) -> String {
    let (user, domain) = ntlm_split_user(user);
    let key = ntowf_v2(&user, pass, &domain);
    let nt = ntlm_v2_response(
        &key,
        &challenge.server_challenge,
        &client_challenge,
        timestamp,
        &challenge.target_info,
    );
    let mut lm = hmac_md5(&key, &[&challenge.server_challenge, &client_challenge]).to_vec();
    lm.extend_from_slice(&client_challenge);
    let (domain_b, user_b, ws_b) = (utf16le(&domain), utf16le(&user), utf16le(""));

    let header_len = 64u32;
    let mut payload = Vec::new();
    let mut field = |data: &[u8], out: &mut Vec<u8>| {
        let off = header_len + payload.len() as u32;
        out.extend_from_slice(&(data.len() as u16).to_le_bytes());
        out.extend_from_slice(&(data.len() as u16).to_le_bytes());
        out.extend_from_slice(&off.to_le_bytes());
        payload.extend_from_slice(data);
    };
    let mut m = Vec::with_capacity(64);
    m.extend_from_slice(NTLMSSP);
    m.extend_from_slice(&3u32.to_le_bytes());
    let mut fields = Vec::new();
    field(&lm, &mut fields);
    field(&nt, &mut fields);
    field(&domain_b, &mut fields);
    field(&user_b, &mut fields);
    field(&ws_b, &mut fields);
    field(&[], &mut fields); // encrypted random session key
    m.extend_from_slice(&fields);
    m.extend_from_slice(&(FLAGS & challenge.flags | 0x0000_0001).to_le_bytes());
    m.extend_from_slice(&payload);
    format!("NTLM {}", BASE64.encode(m))
}

/// Windows FILETIME (100 ns since 1601) for "now".
pub fn filetime_now() -> u64 {
    let unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    (unix.as_secs() + 11_644_473_600) * 10_000_000 + u64::from(unix.subsec_nanos() / 100)
}

/// Random bytes for client nonces (not keys: uniqueness is what matters).
pub fn random_bytes<const N: usize>() -> [u8; N] {
    use std::hash::{BuildHasher, Hasher};
    let mut out = [0u8; N];
    for chunk in out.chunks_mut(8) {
        let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
        hasher.write_u128(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos(),
        );
        let v = hasher.finish().to_le_bytes();
        chunk.copy_from_slice(&v[..chunk.len()]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    /// RFC 7616 §3.9.1 test vectors (MD5 and SHA-256).
    #[test]
    fn digest_matches_rfc7616_vectors() {
        let mut c = DigestChallenge {
            realm: "http-auth@example.org".into(),
            nonce: "7ypf/xlj9XXwfDPEoM4URrv/xwf94BcCAzFZH4GiTo0v".into(),
            opaque: Some("FQhe/qaU925kfnzjCev0ciny7QMkPqMAFRtzCUYo5tdS".into()),
            algorithm: "MD5".into(),
            qop_auth: true,
            stale: false,
        };
        let cnonce = "f2/wE4q74E6zIJEtWaHKaf5wv/H5QzzpXusqGemxURZJ";
        let v = digest_authorization(
            &c,
            "Mufasa",
            "Circle of Life",
            "GET",
            "/dir/index.html",
            1,
            cnonce,
        );
        assert!(
            v.contains("response=\"8ca523f5e9506fed4657c9700eebdbec\""),
            "{v}"
        );
        c.algorithm = "SHA-256".into();
        let v = digest_authorization(
            &c,
            "Mufasa",
            "Circle of Life",
            "GET",
            "/dir/index.html",
            1,
            cnonce,
        );
        assert!(
            v.contains(
                "response=\"753927fa0e85d155564e2e272a28d1802ca10daf4496794697cf8db5856cb6c1\""
            ),
            "{v}"
        );
    }

    #[test]
    fn challenges_parse_with_quotes_commas_and_several_schemes() {
        let ch = parse_challenges([
            r#"Digest realm="a, b", qop="auth,auth-int", nonce="n1", algorithm=SHA-256, stale=TRUE, Basic realm="x""#,
            "NTLM",
            "Negotiate",
            "NTLM TlRMTVNTUAACAAAA",
        ]);
        assert_eq!(ch.len(), 4, "{ch:?}");
        match &ch[0] {
            Challenge::Digest(d) => {
                assert_eq!(
                    (d.realm.as_str(), d.nonce.as_str(), d.algorithm.as_str()),
                    ("a, b", "n1", "SHA-256")
                );
                assert!(d.qop_auth && d.stale);
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(ch[1], Challenge::Basic);
        assert_eq!(ch[2], Challenge::Ntlm(None));
        assert_eq!(ch[3], Challenge::Ntlm(Some("TlRMTVNTUAACAAAA".into())));
        // An unsupported Digest algorithm is not offered to the client.
        assert!(
            parse_challenges([r#"Digest realm="r", nonce="n", algorithm=SHA-512-256"#]).is_empty()
        );
    }

    /// MS-NLMP §4.2.4: NTLMv2 with User/Domain/Password and the documented challenges.
    #[test]
    fn ntlm_v2_matches_ms_nlmp_vectors() {
        let key = ntowf_v2("User", "Password", "Domain");
        assert_eq!(hex(&key), "0c868a403bfd7a93a3001ef22ef02e3f");
        let server: [u8; 8] = unhex("0123456789abcdef").try_into().unwrap();
        let client: [u8; 8] = [0xaa; 8];
        let target_info =
            unhex("02000c0044006f006d00610069006e0001000c0053006500720076006500720000000000");
        let resp = ntlm_v2_response(&key, &server, &client, 0, &target_info);
        assert_eq!(hex(&resp[..16]), "68cd0ab851e51c96aabc927bebef6a1c");
    }

    #[test]
    fn ntlm_messages_round_trip() {
        let t1 = BASE64
            .decode(ntlm_negotiate().trim_start_matches("NTLM "))
            .unwrap();
        assert_eq!(&t1[..8], NTLMSSP);
        assert_eq!(u32::from_le_bytes(t1[8..12].try_into().unwrap()), 1);
        // A minimal Type 2 with target info.
        let ti = b"\x02\x00\x02\x00D\x00\x00\x00\x00\x00".to_vec();
        let mut t2 = NTLMSSP.to_vec();
        t2.extend_from_slice(&2u32.to_le_bytes());
        t2.extend_from_slice(&[0u8; 8]);
        t2.extend_from_slice(&FLAGS.to_le_bytes());
        t2.extend_from_slice(&[7u8; 8]);
        t2.extend_from_slice(&[0u8; 8]);
        t2.extend_from_slice(&(ti.len() as u16).to_le_bytes());
        t2.extend_from_slice(&(ti.len() as u16).to_le_bytes());
        t2.extend_from_slice(&48u32.to_le_bytes());
        t2.extend_from_slice(&ti);
        let c = ntlm_parse_challenge(&BASE64.encode(&t2)).unwrap();
        assert_eq!((c.server_challenge, c.target_info.clone()), ([7u8; 8], ti));
        assert_eq!(
            ntlm_split_user(r"CORP\alice"),
            ("alice".into(), "CORP".into())
        );
        let t3 = ntlm_authenticate(&c, r"CORP\alice", "pw", [1; 8], 5);
        assert!(t3.starts_with("NTLM "));
    }
}
