use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use thiserror::Error;
use url::Url;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum UrlPolicyError {
    #[error("only HTTP and HTTPS URLs are supported")]
    UnsupportedScheme,
    #[error("URL must include a host")]
    MissingHost,
    #[error("embedded username or password is not allowed")]
    EmbeddedCredentials,
    #[error("URL resolves to a non-public address: {0}")]
    BlockedAddress(String),
    #[error("invalid URL: {0}")]
    InvalidUrl(String),
}

/// True only for addresses on the public internet. Everything else — loopback,
/// private (RFC 1918), link-local, CGNAT/shared, documentation, benchmarking,
/// multicast, reserved and other special-use ranges — is blocked, because a
/// download manager must never be usable as a probe into the user's own
/// network (SSRF), including the cloud metadata address 169.254.169.254.
///
/// The checks are explicit range tests (not `is_global()`), so the policy is
/// identical on every Rust version and is fully covered by unit tests below.
pub fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_public_ipv4(v4.octets()),
        IpAddr::V6(v6) => is_public_ipv6(v6),
    }
}

fn is_public_ipv4(o: [u8; 4]) -> bool {
    match o {
        [0, ..] => false,                       // 0.0.0.0/8 "this network"
        [10, ..] => false,                      // 10.0.0.0/8 private
        [100, 64..=127, ..] => false,           // 100.64.0.0/10 CGNAT / shared address space
        [127, ..] => false,                     // 127.0.0.0/8 loopback
        [169, 254, ..] => false, // 169.254.0.0/16 link-local (incl. cloud metadata 169.254.169.254)
        [172, 16..=31, ..] => false, // 172.16.0.0/12 private
        [192, 0, 0, ..] => false, // 192.0.0.0/24 IETF protocol assignments
        [192, 0, 2, ..] => false, // 192.0.2.0/24 TEST-NET-1 (documentation)
        [192, 31, 196, ..] => false, // 192.31.196.0/24 AS112
        [192, 52, 193, ..] => false, // 192.52.193.0/24 AMT
        [192, 88, 99, ..] => false, // 192.88.99.0/24 6to4 relay (deprecated)
        [192, 168, ..] => false, // 192.168.0.0/16 private
        [192, 175, 48, ..] => false, // 192.175.48.0/24 direct delegation AS112
        [198, 18, ..] | [198, 19, ..] => false, // 198.18.0.0/15 benchmarking
        [198, 51, 100, ..] => false, // 198.51.100.0/24 TEST-NET-2 (documentation)
        [203, 0, 113, ..] => false, // 203.0.113.0/24 TEST-NET-3 (documentation)
        [224..=239, ..] => false, // 224.0.0.0/4 multicast
        [240..=255, ..] => false, // 240.0.0.0/4 reserved
        _ => true,
    }
}

fn is_public_ipv6(v6: Ipv6Addr) -> bool {
    // IPv4-mapped IPv6 (::ffff:a.b.c.d): the IPv4 policy decides.
    if let Some(v4) = v6.to_ipv4_mapped() {
        return is_public_ipv4(v4.octets());
    }
    let s = v6.segments();
    // NAT64 well-known prefix 64:ff9b::/96: the policy applies to the
    // embedded IPv4 address in the low 32 bits.
    if s[0] == 0x0064 && s[1] == 0xff9b && s[2] == 0 && s[3] == 0 && s[4] == 0 {
        let v4 = Ipv4Addr::new(
            (s[6] >> 8) as u8,
            (s[6] & 0xff) as u8,
            (s[7] >> 8) as u8,
            (s[7] & 0xff) as u8,
        );
        return is_public_ipv4(v4.octets());
    }
    if v6.is_unspecified() || v6.is_loopback() {
        return false; // :: and ::1
    }
    if s[0] == 0x0100 {
        return false; // 100::/64 discard-only
    }
    if s[0] == 0x2001 && s[1] == 0 {
        return false; // 2001::/32 Teredo
    }
    if s[0] == 0x2001 && s[1] == 0x0002 {
        return false; // 2001:2::/48 benchmarking
    }
    if s[0] == 0x2001 && (0x0010..=0x001f).contains(&s[1]) {
        return false; // 2001:10::/28 ORCHID (deprecated)
    }
    if s[0] == 0x2001 && s[1] == 0x0db8 {
        return false; // 2001:db8::/32 documentation
    }
    if (0xfc00..=0xfdff).contains(&s[0]) {
        return false; // fc00::/7 unique-local
    }
    if (0xfe80..=0xfebf).contains(&s[0]) {
        return false; // fe80::/10 link-local
    }
    if (0xfec0..=0xfeff).contains(&s[0]) {
        return false; // fec0::/10 site-local (deprecated)
    }
    if (0xff00..=0xffff).contains(&s[0]) {
        return false; // ff00::/8 multicast
    }
    true
}

/// Parse and validate a user-supplied download URL. Literal IP hosts are
/// checked against the public-address policy here. Hostnames are checked at
/// connect time by the policy DNS resolver (see net.rs), because a hostname
/// can resolve to different addresses later — including across redirects —
/// and a preflight lookup alone cannot stop DNS rebinding. Redirect targets
/// must be passed through this policy again by the HTTP layer.
pub fn validate_download_url(input: &str) -> Result<Url, UrlPolicyError> {
    validate_download_url_with_policy(input, false)
}

/// Same as [`validate_download_url`], but a loopback literal IP is allowed
/// when `allow_loopback` is set. Only the HTTP client uses this, with the
/// transfer option of the same name (integration tests against a local
/// server). User-supplied URLs are always checked with the strict form.
pub(crate) fn validate_download_url_with_policy(
    input: &str,
    allow_loopback: bool,
) -> Result<Url, UrlPolicyError> {
    let parsed =
        Url::parse(input).map_err(|error| UrlPolicyError::InvalidUrl(error.to_string()))?;
    match parsed.scheme() {
        "http" | "https" => {}
        _ => return Err(UrlPolicyError::UnsupportedScheme),
    }
    if parsed.host().is_none() {
        return Err(UrlPolicyError::MissingHost);
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(UrlPolicyError::EmbeddedCredentials);
    }
    // Use the parsed Host enum, not host_str(): for IPv6, host_str() keeps
    // the brackets ("[::1]"), which does NOT parse as an IpAddr and would
    // silently skip the policy check.
    if let Some(host) = parsed.host() {
        let ip = match host {
            url::Host::Ipv4(ip) => IpAddr::V4(ip),
            url::Host::Ipv6(ip) => IpAddr::V6(ip),
            url::Host::Domain(_) => return Ok(parsed),
        };
        if ip.is_loopback() && allow_loopback {
            // Allowed: the loopback test allowance (see net.rs).
        } else if !is_public_ip(ip) {
            return Err(UrlPolicyError::BlockedAddress(ip.to_string()));
        }
    }
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_http_and_https() {
        assert!(validate_download_url("https://example.com/file.zip").is_ok());
        assert!(validate_download_url("http://example.com/file.zip").is_ok());
    }

    #[test]
    fn rejects_non_http_schemes() {
        assert_eq!(
            validate_download_url("file:///etc/passwd"),
            Err(UrlPolicyError::UnsupportedScheme)
        );
        assert_eq!(
            validate_download_url("ftp://example.com/file"),
            Err(UrlPolicyError::UnsupportedScheme)
        );
    }

    #[test]
    fn rejects_embedded_credentials() {
        assert_eq!(
            validate_download_url("https://user:secret@example.com/file"),
            Err(UrlPolicyError::EmbeddedCredentials)
        );
    }

    #[test]
    fn rejects_malformed_input() {
        assert!(matches!(
            validate_download_url("not a URL"),
            Err(UrlPolicyError::InvalidUrl(_))
        ));
    }

    #[test]
    fn rejects_loopback_and_private_ipv4() {
        for host in [
            "127.0.0.1",
            "127.0.0.2",
            "10.0.0.1",
            "10.255.255.255",
            "172.16.0.1",
            "172.31.255.255",
            "192.168.0.1",
            "192.168.255.255",
        ] {
            assert_eq!(
                validate_download_url(&format!("http://{host}/file")),
                Err(UrlPolicyError::BlockedAddress(host.to_string())),
                "{host} must be blocked"
            );
        }
    }

    #[test]
    fn rejects_link_local_and_metadata_ipv4() {
        for host in ["169.254.0.1", "169.254.169.254", "0.0.0.0"] {
            assert_eq!(
                validate_download_url(&format!("http://{host}/latest/meta-data/")),
                Err(UrlPolicyError::BlockedAddress(host.to_string())),
                "{host} must be blocked"
            );
        }
    }

    #[test]
    fn rejects_special_use_ipv4() {
        for host in [
            "100.64.0.1",   // CGNAT / shared
            "192.0.0.1",    // IETF protocol assignments
            "192.0.2.1",    // TEST-NET-1 documentation
            "198.18.0.1",   // benchmarking
            "198.51.100.1", // TEST-NET-2 documentation
            "203.0.113.1",  // TEST-NET-3 documentation
            "224.0.0.1",    // multicast
            "240.0.0.1",    // reserved
        ] {
            assert_eq!(
                validate_download_url(&format!("http://{host}/file")),
                Err(UrlPolicyError::BlockedAddress(host.to_string())),
                "{host} must be blocked"
            );
        }
    }

    #[test]
    fn rejects_non_public_ipv6() {
        // Regression test for the host_str() bracket gotcha: for IPv6,
        // host_str() returns "[::1]" (with brackets), which does not parse
        // as an IpAddr — the policy must use the parsed Host enum instead.
        assert_eq!(
            validate_download_url("http://[::1]/file"),
            Err(UrlPolicyError::BlockedAddress("::1".to_string()))
        );
        // Note: the url crate canonicalizes IPv6 literals (e.g.
        // "::ffff:127.0.0.1" becomes "::ffff:7f00:1"), so these tests assert
        // on the error variant, not on the exact address string.
        for host in [
            "::1",
            "fe80::1",
            "fc00::1",
            "fd12:3456::1",
            "2001:db8::1",
            "ff02::1",
            "::ffff:127.0.0.1",   // IPv4-mapped loopback
            "::ffff:10.0.0.1",    // IPv4-mapped private
            "64:ff9b::127.0.0.1", // NAT64 to loopback
            "64:ff9b::10.0.0.1",  // NAT64 to private
        ] {
            assert!(
                matches!(
                    validate_download_url(&format!("http://[{host}]/file")),
                    Err(UrlPolicyError::BlockedAddress(_))
                ),
                "{host} must be blocked"
            );
        }
    }

    #[test]
    fn accepts_public_ips() {
        assert!(validate_download_url("http://8.8.8.8/file").is_ok());
        assert!(validate_download_url("http://1.1.1.1/file").is_ok());
        assert!(validate_download_url("http://93.184.216.34/file").is_ok());
        assert!(validate_download_url("http://[2606:4700:4700::1111]/file").is_ok());
        assert!(validate_download_url("http://[64:ff9b::8.8.8.8]/file").is_ok());
    }
}
