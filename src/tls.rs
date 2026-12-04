//! Transport security for the worker plane.
//!
//! This is mutual TLS and nothing more: it encrypts the hop and proves the peer holds a
//! certificate signed by our own CA. It deliberately carries **no authorization semantics**.
//! Nothing downstream reads the certificate's subject, there is no SAN grammar to parse, and
//! the certificate is not a principal. The only question it answers is "is this peer a member
//! of our fleet", which is also the only question a shared-identity certificate *can* answer:
//! every worker in a pool presents the same certificate, so a certificate cannot distinguish
//! two workers from one another. Per-run authorization, if it is ever wanted, needs a
//! per-run credential, not a longer certificate subject.
//!
//! Configuration is one environment variable, `IMMORTAL_TLS_DIR`:
//!
//! * unset  -> plaintext gRPC. This is the local-development and test path.
//! * set    -> TLS is required. The directory must contain `ca.crt` plus the role's keypair
//!             (`server.crt`/`server.key` for the server, `client.crt`/`client.key` for a
//!             client). A missing or unreadable file is a hard startup error, never a silent
//!             downgrade to plaintext.
//!
//! There is no per-connection "permissive" mode. The listener either requires client
//! certificates or it does not, decided once at startup, so there is no state in which a
//! connection is evaluated and then allowed through anyway.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use tonic::transport::{Certificate, ClientTlsConfig, Identity, ServerTlsConfig};

/// Directory holding the CA certificate and this process's keypair.
pub const TLS_DIR_ENV: &str = "IMMORTAL_TLS_DIR";
/// Name the client verifies the server's certificate against. Must appear in the server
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

/// True when the worker plane is configured for TLS.
pub fn enabled() -> bool {
    tls_dir().is_some()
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

/// Domain name the client checks the server certificate against.
pub fn domain() -> String {
    match std::env::var(TLS_DOMAIN_ENV) {
        Ok(domain) if !domain.trim().is_empty() => domain.trim().to_string(),
        _ => DEFAULT_DOMAIN.to_string(),
    }
}

/// Server-side mTLS configuration, or `None` when TLS is off.
///
/// `client_ca_root` without `client_auth_optional` is what makes this *mutual*: tonic's
/// `ServerTlsConfig::client_auth_optional` defaults to `false`, so a client that presents no
/// certificate, or one signed by another CA, is rejected during the handshake and never
/// reaches a service method.
pub fn server_tls_config() -> Result<Option<ServerTlsConfig>> {
    let Some(dir) = tls_dir() else {
        return Ok(None);
    };
    let ca = read_pem(&dir, "ca.crt")?;
    let cert = read_pem(&dir, "server.crt")?;
    let key = read_pem(&dir, "server.key")?;
    Ok(Some(
        ServerTlsConfig::new()
            .identity(Identity::from_pem(cert, key))
            .client_ca_root(Certificate::from_pem(ca)),
    ))
}

/// Client-side mTLS configuration, or `None` when TLS is off.
pub fn client_tls_config() -> Result<Option<ClientTlsConfig>> {
    let Some(dir) = tls_dir() else {
        return Ok(None);
    };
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
/// attached: an `http://` URL with TLS configured connects in plaintext, and an `https://` URL
/// without it fails with `HttpsUriWithoutTlsSupport`. Both are configuration mistakes that are
/// easy to make and quiet to debug, so they are caught here by name.
pub fn check_url_scheme(url: &str) -> Result<()> {
    check_scheme(enabled(), url)
}

/// The scheme rule, split from the environment lookup so it can be tested without mutating
/// process-wide state.
fn check_scheme(tls_enabled: bool, url: &str) -> Result<()> {
    let is_https = url.trim_start().to_ascii_lowercase().starts_with("https://");
    match (tls_enabled, is_https) {
        (true, false) => anyhow::bail!(
            "{TLS_DIR_ENV} is set, so the Immortal URL must use https:// -- got {url}. \
             An http:// URL would connect in plaintext and silently bypass mTLS."
        ),
        (false, true) => anyhow::bail!(
            "the Immortal URL {url} uses https:// but {TLS_DIR_ENV} is unset, so no client \
             certificate or CA is available to complete the handshake."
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
