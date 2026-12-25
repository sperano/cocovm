//! Optional bearer-token authentication for the MCP endpoint, and the
//! listen address it unlocks. Without a token the server stays on loopback
//! and admits every local client (the `Origin` check in `control::http` only
//! stops browsers). With one, every request must carry
//! `Authorization: Bearer <token>`, and the listener may bind every
//! interface.

use std::fmt;
use std::net::Ipv4Addr;

use sha2::{Digest, Sha256};

/// `Authorization` scheme the endpoint accepts (RFC 6750 section 2.1;
/// matched case-insensitively, as RFC 9110 section 11.1 requires).
const BEARER_SCHEME: &str = "Bearer";
/// SHA-256 output length.
const DIGEST_LEN: usize = 32;

/// The configured token, kept only as its SHA-256 digest: comparing two
/// fixed-length digests in constant time leaks neither the token's bytes
/// nor its length through timing.
#[derive(Clone, PartialEq, Eq)]
pub struct BearerToken {
    digest: [u8; DIGEST_LEN],
}

impl BearerToken {
    /// `None` for a blank token, which means "no authentication" rather than
    /// "accept an empty credential". Surrounding whitespace is dropped, as
    /// `control::http` trims header values.
    pub fn new(token: &str) -> Option<Self> {
        let token = token.trim();
        (!token.is_empty()).then(|| Self {
            digest: digest(token.as_bytes()),
        })
    }

    /// Whether an `Authorization` header value carries this token.
    pub fn authorizes(&self, authorization: Option<&str>) -> bool {
        let Some(credentials) = authorization.and_then(bearer_credentials) else {
            return false;
        };
        constant_time_eq(&self.digest, &digest(credentials.as_bytes()))
    }
}

/// Never prints the digest, so a logged config can't be brute-forced offline.
impl fmt::Debug for BearerToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("BearerToken(..)")
    }
}

/// The credentials of a `Bearer` `Authorization` value, `None` for any other
/// scheme or an empty credential.
fn bearer_credentials(value: &str) -> Option<&str> {
    let (scheme, credentials) = value.trim().split_once(' ')?;
    let credentials = credentials.trim();
    (scheme.eq_ignore_ascii_case(BEARER_SCHEME) && !credentials.is_empty()).then_some(credentials)
}

fn digest(bytes: &[u8]) -> [u8; DIGEST_LEN] {
    Sha256::digest(bytes).into()
}

/// Compares every byte whatever the first mismatch, so the time taken says
/// nothing about how much of the digest matched.
fn constant_time_eq(a: &[u8; DIGEST_LEN], b: &[u8; DIGEST_LEN]) -> bool {
    let diff = a.iter().zip(b).fold(0_u8, |acc, (x, y)| acc | (x ^ y));
    std::hint::black_box(diff) == 0
}

/// Who may reach the listener: the optional token, and whether to bind every
/// interface instead of loopback.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ControlAccess {
    pub token: Option<BearerToken>,
    /// Asked for `0.0.0.0`; honoured only with a token (see [`Self::listen_ip`]).
    pub bind_all: bool,
}

impl ControlAccess {
    /// The address to bind: every interface when [`Self::bind_all`] is set
    /// and a token guards the endpoint, loopback otherwise.
    pub fn listen_ip(&self) -> Ipv4Addr {
        if self.binds_all() {
            Ipv4Addr::UNSPECIFIED
        } else {
            Ipv4Addr::LOCALHOST
        }
    }

    /// True when `bind_all` was asked for but no token is set, so the
    /// listener stays on loopback instead (the caller warns about it).
    pub fn bind_all_refused(&self) -> bool {
        self.bind_all && self.token.is_none()
    }

    fn binds_all(&self) -> bool {
        self.bind_all && self.token.is_some()
    }
}

#[cfg(test)]
#[path = "auth_test.rs"]
mod tests;
