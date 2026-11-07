//! Server-side HTTP authentication for the mock server (P7-5). Written independently of the
//! client in `download-http::auth`: it recomputes the RFC 7616 Digest response and the NTLMv2
//! NTProofStr (MS-NLMP) itself, and NTLM authenticates the *connection*, as IIS does.

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use digest::Digest;
use hmac::{Hmac, KeyInit, Mac};

#[derive(Debug, Clone)]
pub enum RequireAuth {
    Basic {
        user: String,
        pass: String,
    },
    /// `sha256`: offer only SHA-256 (else MD5); `stale_first`: refuse the first answer once with
    /// `stale=true` (expired nonce).
    Digest {
        user: String,
        pass: String,
        sha256: bool,
    },
    /// `user` may be `DOMAIN\name`.
    Ntlm {
        user: String,
        pass: String,
    },
}

pub const DIGEST_REALM: &str = "df-test";
pub const SERVER_CHALLENGE: [u8; 8] = [1, 2, 3, 4, 5, 6, 7, 8];

/// Per-connection state (NTLM).
#[derive(Default)]
pub struct ConnAuth {
    pub ntlm_authenticated: bool,
    pub ntlm_challenged: bool,
}

pub enum Verdict {
    Allow,
    /// 401 with these `WWW-Authenticate` values.
    Challenge(Vec<String>),
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn params(s: &str) -> std::collections::HashMap<String, String> {
    let mut out = std::collections::HashMap::new();
    let mut rest = s;
    while let Some((k, after)) = rest.split_once('=') {
        let k = k.trim().trim_start_matches(',').trim().to_ascii_lowercase();
        let after = after.trim_start();
        let (v, tail) = if let Some(q) = after.strip_prefix('"') {
            // quoted-string: `\x` stands for `x` (RFC 7230 / 7616).
            let mut v = String::new();
            let mut end = q.len();
            let mut it = q.char_indices();
            while let Some((i, c)) = it.next() {
                match c {
                    '\\' => {
                        if let Some((_, n)) = it.next() {
                            v.push(n);
                        }
                    }
                    '"' => {
                        end = i;
                        break;
                    }
                    c => v.push(c),
                }
            }
            (v, &q[(end + 1).min(q.len())..])
        } else {
            let end = after.find(',').unwrap_or(after.len());
            (after[..end].trim().to_string(), &after[end..])
        };
        out.insert(k, v);
        rest = tail;
    }
    out
}

fn utf16(s: &str) -> Vec<u8> {
    s.encode_utf16().flat_map(|u| u.to_le_bytes()).collect()
}

fn from_utf16(b: &[u8]) -> String {
    let u: Vec<u16> = b
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect();
    String::from_utf16_lossy(&u)
}

fn hmac_md5(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut m = <Hmac<md5::Md5> as KeyInit>::new_from_slice(key).unwrap();
    m.update(data);
    m.finalize().into_bytes().to_vec()
}

fn sec_buf(m: &[u8], at: usize) -> Option<&[u8]> {
    let len = u16::from_le_bytes(m.get(at..at + 2)?.try_into().ok()?) as usize;
    let off = u32::from_le_bytes(m.get(at + 4..at + 8)?.try_into().ok()?) as usize;
    m.get(off..off + len)
}

fn ntlm_type2() -> String {
    let ti = b"\x02\x00\x08\x00T\x00E\x00S\x00T\x00\x00\x00\x00\x00".to_vec();
    let mut m = b"NTLMSSP\0".to_vec();
    m.extend_from_slice(&2u32.to_le_bytes());
    m.extend_from_slice(&[0, 0, 0, 0, 48, 0, 0, 0]); // empty target name at 48
    m.extend_from_slice(&0xa288_8205u32.to_le_bytes());
    m.extend_from_slice(&SERVER_CHALLENGE);
    m.extend_from_slice(&[0u8; 8]);
    m.extend_from_slice(&(ti.len() as u16).to_le_bytes());
    m.extend_from_slice(&(ti.len() as u16).to_le_bytes());
    m.extend_from_slice(&48u32.to_le_bytes());
    m.extend_from_slice(&ti);
    B64.encode(m)
}

fn ntlm_type3_ok(b64: &str, user: &str, pass: &str) -> bool {
    let Ok(m) = B64.decode(b64) else { return false };
    if m.len() < 64 || &m[..8] != b"NTLMSSP\0" || m[8] != 3 {
        return false;
    }
    let (Some(nt), Some(dom), Some(usr)) = (sec_buf(&m, 20), sec_buf(&m, 28), sec_buf(&m, 36))
    else {
        return false;
    };
    let (want_user, want_dom) = match user.split_once('\\') {
        Some((d, u)) => (u, d),
        None => (user, ""),
    };
    if !from_utf16(usr).eq_ignore_ascii_case(want_user)
        || !from_utf16(dom).eq_ignore_ascii_case(want_dom)
    {
        return false;
    }
    if nt.len() < 32 {
        return false;
    }
    let nt_hash = md4::Md4::digest(utf16(pass));
    let key = hmac_md5(
        &nt_hash,
        &utf16(&format!(
            "{}{}",
            from_utf16(usr).to_uppercase(),
            from_utf16(dom)
        )),
    );
    let mut data = SERVER_CHALLENGE.to_vec();
    data.extend_from_slice(&nt[16..]);
    hmac_md5(&key, &data) == nt[..16]
}

/// Decides whether a request may be served.
pub fn check(
    req_auth: &RequireAuth,
    method: &str,
    path: &str,
    header: Option<&str>,
    conn: &mut ConnAuth,
) -> Verdict {
    match req_auth {
        RequireAuth::Basic { user, pass } => {
            let want = format!("Basic {}", B64.encode(format!("{user}:{pass}")));
            if header == Some(want.as_str()) {
                Verdict::Allow
            } else {
                Verdict::Challenge(vec![format!("Basic realm=\"{DIGEST_REALM}\"")])
            }
        }
        RequireAuth::Digest { user, pass, sha256 } => {
            let alg = if *sha256 { "SHA-256" } else { "MD5" };
            let nonce = "dGVzdC1ub25jZQ";
            let challenge = vec![format!(
                "Digest realm=\"{DIGEST_REALM}\", qop=\"auth\", algorithm={alg}, nonce=\"{nonce}\", opaque=\"op1\""
            )];
            let Some(h) = header.and_then(|h| h.strip_prefix("Digest ")) else {
                return Verdict::Challenge(challenge);
            };
            let p = params(h);
            let get = |k: &str| p.get(k).cloned().unwrap_or_default();
            let hash = |s: String| -> String {
                if *sha256 {
                    hex(&sha2::Sha256::digest(s.as_bytes()))
                } else {
                    hex(&md5::Md5::digest(s.as_bytes()))
                }
            };
            if get("username") != *user
                || get("nonce") != nonce
                || get("uri") != path
                || get("opaque") != "op1"
            {
                return Verdict::Challenge(challenge);
            }
            let ha1 = hash(format!("{user}:{DIGEST_REALM}:{pass}"));
            let ha2 = hash(format!("{method}:{path}"));
            let want = hash(format!(
                "{ha1}:{nonce}:{}:{}:auth:{ha2}",
                get("nc"),
                get("cnonce")
            ));
            if get("response") == want {
                Verdict::Allow
            } else {
                Verdict::Challenge(challenge)
            }
        }
        RequireAuth::Ntlm { user, pass } => {
            if conn.ntlm_authenticated {
                return Verdict::Allow;
            }
            match header.and_then(|h| h.strip_prefix("NTLM ")) {
                Some(t3) if conn.ntlm_challenged && ntlm_type3_ok(t3, user, pass) => {
                    conn.ntlm_authenticated = true;
                    Verdict::Allow
                }
                Some(t) if B64.decode(t).ok().is_some_and(|m| m.get(8) == Some(&1)) => {
                    conn.ntlm_challenged = true;
                    Verdict::Challenge(vec![format!("NTLM {}", ntlm_type2())])
                }
                _ => Verdict::Challenge(vec!["NTLM".to_string()]),
            }
        }
    }
}
