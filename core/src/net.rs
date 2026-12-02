//! Network policy enforcement for downloads: the address actually connected
//! to must be a public internet address, for the initial URL and for every
//! redirect target.
//!
//! Why a custom DNS resolver instead of a preflight lookup: reqwest resolves
//! hostnames itself when it connects. Checking an address obtained from a
//! separate lookup and then letting the client resolve again leaves a
//! DNS-rebinding gap (the name can resolve differently the second time).
//! `PolicyResolver` is the client's *only* source of addresses, so the
//! address the socket connects to is always one the policy approved.

use std::error::Error;
use std::future::Future;
use std::net::{IpAddr, SocketAddr};
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use reqwest::dns::{Name, Resolve};

use crate::limits::DEFAULT_FREE_SPACE_RESERVE_BYTES;
use crate::url_policy::{is_public_ip, validate_download_url_with_policy, UrlPolicyError};

/// Options shared by every transfer entry point.
///
/// `allow_loopback` exists for exactly one purpose: integration tests run
/// against a local HTTP server on 127.0.0.1. It is `false` by default and
/// production call sites must never enable it — the whole point of the SSRF
/// policy is that loopback is not reachable from a download URL.
#[derive(Debug, Clone, Copy)]
pub struct TransferOptions {
    pub allow_loopback: bool,
    /// Maximum total transfer size in bytes. `None` means no cap (the
    /// default: a download manager must stay usable for large legitimate
    /// files; a cap is an explicit user choice, not a silent default).
    pub max_transfer_bytes: Option<u64>,
    /// Bytes to keep free on the destination filesystem beyond the transfer
    /// itself. Default 16 MiB: a download must never fill the disk to the
    /// last byte.
    pub free_space_reserve_bytes: u64,
    /// Maximum time with no data received before a transfer is treated as
    /// stalled. Default 60 seconds.
    pub idle_timeout: Duration,
    /// TCP connect timeout. Default 20 seconds.
    pub connect_timeout: Duration,
}

impl Default for TransferOptions {
    fn default() -> Self {
        Self {
            allow_loopback: false,
            max_transfer_bytes: None,
            free_space_reserve_bytes: DEFAULT_FREE_SPACE_RESERVE_BYTES,
            idle_timeout: Duration::from_secs(60),
            connect_timeout: Duration::from_secs(20),
        }
    }
}

impl TransferOptions {
    /// Options for integration tests: loopback is allowed so the test HTTP
    /// server is reachable, everything else stays at the production defaults.
    /// Private/link-local/special-use addresses other than loopback remain
    /// blocked, so redirect-to-private-IP tests stay meaningful.
    pub fn for_tests() -> Self {
        Self {
            allow_loopback: true,
            ..Self::default()
        }
    }
}

/// A DNS resolver that only returns addresses the SSRF policy allows.
/// Literal IPs are checked directly; hostnames are resolved and every
/// returned address is filtered. If nothing survives, resolution fails and
/// the request never connects.
#[derive(Debug, Clone, Copy)]
pub struct PolicyResolver {
    allow_loopback: bool,
}

impl PolicyResolver {
    pub fn new(allow_loopback: bool) -> Self {
        Self { allow_loopback }
    }

    fn address_allowed(&self, ip: IpAddr) -> bool {
        if self.allow_loopback && ip.is_loopback() {
            return true;
        }
        is_public_ip(ip)
    }
}

impl Resolve for PolicyResolver {
    fn resolve(
        &self,
        host: Name,
    ) -> Pin<
        Box<
            dyn Future<
                    Output = Result<
                        Box<dyn Iterator<Item = SocketAddr> + Send>,
                        Box<dyn Error + Send + Sync>,
                    >,
                > + Send,
        >,
    > {
        let allow_loopback = self.allow_loopback;
        let host_str = host.as_str().to_owned();
        Box::pin(async move {
            let resolver = PolicyResolver { allow_loopback };
            // Literal IP: no DNS involved, check the policy directly.
            if let Ok(ip) = host_str.parse::<IpAddr>() {
                if resolver.address_allowed(ip) {
                    let addrs: Vec<SocketAddr> = vec![SocketAddr::new(ip, 0)];
                    return Ok(
                        Box::new(addrs.into_iter()) as Box<dyn Iterator<Item = SocketAddr> + Send>
                    );
                }
                return Err(Box::new(UrlPolicyError::BlockedAddress(host_str))
                    as Box<dyn Error + Send + Sync>);
            }
            let resolved = tokio::net::lookup_host((host_str.as_str(), 0))
                .await
                .map_err(|error| Box::new(error) as Box<dyn Error + Send + Sync>)?;
            let addrs: Vec<SocketAddr> = resolved
                .filter(|addr| resolver.address_allowed(addr.ip()))
                .collect();
            if addrs.is_empty() {
                return Err(Box::new(UrlPolicyError::BlockedAddress(host_str))
                    as Box<dyn Error + Send + Sync>);
            }
            Ok(Box::new(addrs.into_iter()) as Box<dyn Iterator<Item = SocketAddr> + Send>)
        })
    }
}

/// Redirect policy shared by every transfer: at most 10 redirects, and every
/// redirect target must pass the URL policy (scheme, host, credentials,
/// literal-IP block) before it is followed. The resolver additionally checks
/// the addresses the redirect target resolves to.
pub fn redirect_policy(allow_loopback: bool) -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(move |attempt| {
        if attempt.previous().len() >= 10 {
            return attempt.error("too many redirects");
        }
        match validate_download_url_with_policy(attempt.url().as_str(), allow_loopback) {
            Ok(_) => attempt.follow(),
            Err(_) => attempt.stop(),
        }
    })
}

/// Build the HTTP client every transfer uses: policy DNS resolver, redirect
/// policy, connect timeout. No authorization or cookie headers are ever
/// attached by this client, so there is nothing sensitive to leak across
/// origins on redirect (reqwest additionally strips sensitive headers when
/// the redirect target is a different host).
pub fn build_client(options: &TransferOptions) -> Result<reqwest::Client, reqwest::Error> {
    reqwest::Client::builder()
        .connect_timeout(options.connect_timeout)
        .dns_resolver(Arc::new(PolicyResolver::new(options.allow_loopback)))
        .redirect(redirect_policy(options.allow_loopback))
        .build()
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use super::*;

    #[test]
    fn resolver_blocks_loopback_by_default() {
        // `resolve` is async; drive it on a current-thread runtime.
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let resolver = PolicyResolver::new(false);
        let result = rt.block_on(resolver.resolve(Name::from_str("localhost").unwrap()));
        assert!(
            result.is_err(),
            "localhost must not resolve under the default policy"
        );
        let result = rt.block_on(resolver.resolve(Name::from_str("127.0.0.1").unwrap()));
        assert!(
            result.is_err(),
            "127.0.0.1 must not resolve under the default policy"
        );
    }

    #[test]
    fn resolver_allows_loopback_only_with_the_test_option() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let resolver = PolicyResolver::new(true);
        let result = rt.block_on(resolver.resolve(Name::from_str("localhost").unwrap()));
        assert!(
            result.is_ok(),
            "localhost must resolve when loopback is allowed"
        );
        let addrs: Vec<SocketAddr> = result.unwrap().collect();
        assert!(
            addrs.iter().all(|addr| addr.ip().is_loopback()),
            "loopback allowance must only admit loopback addresses, got {addrs:?}"
        );
    }

    #[test]
    fn resolver_rejects_unresolvable_names() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        // .invalid is reserved (RFC 2606) and never resolves.
        let resolver = PolicyResolver::new(false);
        let result = rt.block_on(resolver.resolve(Name::from_str("nonexistent.invalid").unwrap()));
        assert!(result.is_err(), "an unresolvable name must fail resolution");
    }

    #[test]
    fn resolver_accepts_public_literal_ip() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let resolver = PolicyResolver::new(false);
        let result = rt.block_on(resolver.resolve(Name::from_str("8.8.8.8").unwrap()));
        assert!(result.is_ok(), "a public literal IP must resolve");
        let addrs: Vec<SocketAddr> = result.unwrap().collect();
        assert_eq!(addrs.len(), 1);
        assert_eq!(addrs[0].ip(), IpAddr::from([8, 8, 8, 8]));
    }
}
