//! Transport security for the worker side of the worker plane.
//!
//! The mirror of the server's `tls` module, and the same deliberate limit applies: this is
//! encryption plus proof of fleet membership, not authorization. Every worker in a pool
//! presents the same client certificate, so the certificate cannot identify an individual
//! worker and nothing reads its subject.
//!
//! One environment variable, `IMMORTAL_TLS_DIR`:
//!
//! * unset -> plaintext gRPC, the local-development and test path.
//! * set   -> the directory must contain `ca.crt`, `client.crt` and `client.key`. A missing or
//!            unreadable file fails worker startup rather than downgrading to plaintext.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use tonic::transport::{Certificate, ClientTlsConfig, Identity};

/// Directory holding the CA certificate and this worker's keypair.
pub const TLS_DIR_ENV: &str = "IMMORTAL_TLS_DIR";
/// Name the worker verifies the server's certificate against. Must appear in the server
/// certificate's SAN list.
pub const TLS_DOMAIN_ENV: &str = "IMMORTAL_TLS_DOMAIN";

const DEFAULT_DOMAIN: &str = "immortal";

/// The configured certificate directory, or `None` when TLS is off.
pub fn tls_dir() -> Option<PathBuf> {
    match std::env::var(TLS_DIR_ENV) {
        Ok(dir) if !dir.trim().is_empty() => Some(PathBuf::from(dir.trim())),
        _ => None,
    }
}

/// True when the worker is configured for TLS.
pub fn enabled() -> bool {
    tls_dir().is_some()
}

/// Domain name the worker checks the server certificate against.
pub fn domain() -> String {
    match std::env::var(TLS_DOMAIN_ENV) {
        Ok(domain) if !domain.trim().is_empty() => domain.trim().to_string(),
        _ => DEFAULT_DOMAIN.to_string(),
    }
}

fn read_pem(dir: &Path, name: &str) -> Result<Vec<u8>> {
    let path = dir.join(name);
    std::fs::read(&path).with_context(|| {
        format!(
            "{TLS_DIR_ENV} is set to {}, so {} must exist and be readable",
            dir.display(),
            path.display()
        )
    })
}

/// Pins the rustls crypto provider for this process, if nothing has pinned one yet.
///
/// tonic builds its client config through `ClientConfig::builder()`, which resolves the
/// provider via `CryptoProvider::get_default_or_install_from_crate_features()`. That call
/// panics when the rustls crate has zero or more than one backend feature enabled, so a worker
/// binary that happens to pull in `aws-lc-rs` alongside `ring` would turn its first handshake
/// into a panic. Installing explicitly turns that into a decision made here instead. An
/// `Err` means some other component already installed a provider, which is its choice to make,
/// so it is deliberately ignored.
fn install_crypto_provider() {
    let _ = rustls::crypto::ring::default_provider().install_default();
}

/// Client-side mTLS configuration, or `None` when TLS is off.
pub fn client_tls_config() -> Result<Option<ClientTlsConfig>> {
    let Some(dir) = tls_dir() else {
        return Ok(None);
    };
    install_crypto_provider();
    let ca = read_pem(&dir, "ca.crt")?;
    let cert = read_pem(&dir, "client.crt")?;
    let key = read_pem(&dir, "client.key")?;
    Ok(Some(
        ClientTlsConfig::new()
            .ca_certificate(Certificate::from_pem(ca))
            .identity(Identity::from_pem(cert, key))
            .domain_name(domain()),
    ))
}

/// Rejects a URL whose scheme disagrees with the TLS configuration.
///
/// tonic's connector decides TLS from the URI scheme, not from whether a `ClientTlsConfig` was
/// attached. An `http://` URL with certificates present connects in plaintext -- silently
/// bypassing mTLS -- and an `https://` URL without them fails deep in the connector with
/// `HttpsUriWithoutTlsSupport`. Both are caught here by name instead.
pub fn check_url_scheme(url: &str) -> Result<()> {
    check_scheme(enabled(), url)
}

/// The scheme rule, split from the environment lookup so it can be tested without mutating
/// process-wide state.
fn check_scheme(tls_enabled: bool, url: &str) -> Result<()> {
    let is_https = url.trim_start().to_ascii_lowercase().starts_with("https://");
    match (tls_enabled, is_https) {
        (true, false) => anyhow::bail!(
            "{TLS_DIR_ENV} is set, so the worker's Immortal URL must use https:// -- got \
             {url}. An http:// URL would connect in plaintext and silently bypass mTLS."
        ),
        (false, true) => anyhow::bail!(
            "the worker's Immortal URL {url} uses https:// but {TLS_DIR_ENV} is unset, so no \
             client certificate or CA is available to complete the handshake."
        ),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::check_scheme;

    #[test]
    fn plaintext_url_is_rejected_when_tls_is_on() {
        // The failure this guards is silent: tonic reads TLS off the scheme, so this URL would
        // have connected in cleartext with certificates sitting unused on disk.
        let error = check_scheme(true, "http://immortal:10000")
            .expect_err("an http:// URL must not be accepted while TLS is configured");
        assert!(
            error.to_string().contains("must use https://"),
            "error should name the fix, got: {error}"
        );
    }

    #[test]
    fn https_url_is_rejected_when_tls_is_off() {
        check_scheme(false, "https://immortal:10000")
            .expect_err("an https:// URL must not be accepted without certificates");
    }

    #[test]
    fn matching_pairs_are_accepted() {
        check_scheme(true, "https://immortal:10000").expect("https with TLS on");
        check_scheme(false, "http://localhost:10000").expect("http with TLS off");
    }

    #[test]
    fn scheme_match_ignores_case_and_leading_space() {
        check_scheme(true, "  HTTPS://immortal:10000").expect("scheme compare is normalized");
    }
}
