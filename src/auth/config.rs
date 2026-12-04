//! Choosing a [`Verifier`] from the environment.
//!
//! `main` calls [`AuthConfig::from_env`] and [`AuthConfig::build`] before contacting any
//! dependency, so a misconfigured deployment fails to start rather than booting and refusing
//! every request.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use jsonwebtoken::Algorithm;

use super::dev::{DisabledVerifier, StaticTokenVerifier};
use super::oidc::{ClaimMapping, KeySet, OidcConfig, OidcVerifier};
use super::{Identity, PrincipalKind, RoleMap, Verifier};

pub const VAR_MODE: &str = "IMMORTAL_AUTH_MODE";
pub const VAR_ROLE_MAP: &str = "IMMORTAL_AUTH_ROLE_MAP";
pub const VAR_TENANT_CLAIM: &str = "IMMORTAL_AUTH_TENANT_CLAIM";
pub const VAR_ROLES_CLAIM: &str = "IMMORTAL_AUTH_ROLES_CLAIM";
pub const VAR_KIND_CLAIM: &str = "IMMORTAL_AUTH_KIND_CLAIM";
pub const VAR_OIDC_ISSUER: &str = "IMMORTAL_OIDC_ISSUER";
pub const VAR_OIDC_AUDIENCE: &str = "IMMORTAL_OIDC_AUDIENCE";
pub const VAR_OIDC_JWKS_URL: &str = "IMMORTAL_OIDC_JWKS_URL";
pub const VAR_OIDC_LEEWAY: &str = "IMMORTAL_OIDC_LEEWAY_SECS";
pub const VAR_OIDC_MAX_LIFETIME: &str = "IMMORTAL_OIDC_MAX_TOKEN_LIFETIME_SECS";
pub const VAR_OIDC_REFRESH: &str = "IMMORTAL_OIDC_JWKS_REFRESH_SECS";
/// Comma-separated Immortal roles granted by `disabled` mode. Default: none.
pub const VAR_DISABLED_ROLES: &str = "IMMORTAL_AUTH_DISABLED_ROLES";
/// `token=subject[:role,role];...` for `static-token` mode.
pub const VAR_STATIC_TOKENS: &str = "IMMORTAL_AUTH_STATIC_TOKENS";

const DEFAULT_LEEWAY_SECS: u64 = 30;
const DEFAULT_MAX_LIFETIME_SECS: u64 = 3600;
const DEFAULT_REFRESH_SECS: u64 = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthMode {
    Oidc,
    Disabled,
    StaticToken,
}

impl AuthMode {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value.trim().to_ascii_lowercase().as_str() {
            "oidc" => Ok(Self::Oidc),
            "disabled" => Ok(Self::Disabled),
            "static-token" | "static_token" | "statictoken" => Ok(Self::StaticToken),
            other => Err(format!(
                "{VAR_MODE} has unrecognised value {other:?}; expected oidc, disabled or static-token"
            )),
        }
    }
}

/// Fully parsed authentication configuration.
pub struct AuthConfig {
    pub mode: AuthMode,
    settings: Settings,
}

enum Settings {
    Oidc(OidcConfig),
    Disabled { roles: BTreeSet<String> },
    StaticToken { tokens: Vec<(String, String, BTreeSet<String>)> },
}

impl AuthConfig {
    pub fn from_env() -> Result<Self, String> {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    /// Parse from any variable source, so tests need not touch the process environment.
    ///
    /// `IMMORTAL_AUTH_MODE` has no default, on purpose. The plan originally defaulted it to
    /// `disabled` so that existing deployments kept booting, and its review flagged that as a
    /// blocker: a deployment that forgets to configure authentication would then run with none,
    /// silently. An unset variable is an error the caller must surface, so that forgetting is a
    /// failed start and not an open server. Auth-off must be asked for by name.
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let get = |name: &str| get(name).map(|v| v.trim().to_string()).filter(|v| !v.is_empty());

        let mode = AuthMode::parse(&get(VAR_MODE).ok_or_else(|| {
            format!(
                "{VAR_MODE} is not set; it has no default. Set it to oidc, disabled or static-token"
            )
        })?)?;

        let role_map = match get(VAR_ROLE_MAP) {
            Some(spec) => RoleMap::parse(&spec).map_err(|e| format!("{VAR_ROLE_MAP}: {e}"))?,
            None => RoleMap::default(),
        };

        let settings = match mode {
            AuthMode::Oidc => Settings::Oidc(oidc_config(&get, role_map)?),
            AuthMode::Disabled => Settings::Disabled {
                roles: split_roles(get(VAR_DISABLED_ROLES).as_deref().unwrap_or("")),
            },
            AuthMode::StaticToken => Settings::StaticToken {
                tokens: parse_static_tokens(
                    &get(VAR_STATIC_TOKENS)
                        .ok_or_else(|| format!("{VAR_STATIC_TOKENS} is required in static-token mode"))?,
                )?,
            },
        };
        Ok(Self { mode, settings })
    }

    /// Build the verifier.
    ///
    /// Async because OIDC mode resolves the JWKS URL and fetches the first key set, failing the
    /// build if the provider cannot be reached: better a refused start than a server that
    /// answers 503 to everyone. In that mode it also spawns the background key refresh, so it
    /// must run inside a Tokio runtime.
    pub async fn build(self) -> Result<Box<dyn Verifier>, String> {
        match self.settings {
            Settings::Disabled { roles } => {
                let verifier = DisabledVerifier::new("default", roles)
                    .map_err(|e| format!("cannot build disabled verifier: {e}"))?;
                Ok(Box::new(verifier))
            }
            Settings::StaticToken { tokens } => {
                let mut verifier = StaticTokenVerifier::new();
                for (token, subject, roles) in tokens {
                    let identity = Identity::new(
                        "immortal:auth-static",
                        subject,
                        "default",
                        PrincipalKind::Service,
                        roles,
                    )
                    .map_err(|e| format!("{VAR_STATIC_TOKENS}: {e}"))?;
                    verifier = verifier.with_token(&token, identity);
                }
                Ok(Box::new(verifier))
            }
            Settings::Oidc(config) => {
                let jwks_uri = match config.jwks_uri.clone() {
                    Some(uri) => uri,
                    None => OidcVerifier::discover_jwks_uri(&reqwest::Client::new(), &config.issuer)
                        .await
                        .map_err(|e| format!("OIDC discovery for {:?} failed: {e}", config.issuer))?,
                };
                let verifier = Arc::new(OidcVerifier::with_keys(config, jwks_uri, KeySet::default())?);
                verifier
                    .refresh()
                    .await
                    .map_err(|e| format!("initial JWKS fetch failed: {e}"))?;
                verifier.clone().spawn_refresh_task();
                Ok(Box::new(SharedVerifier(verifier)))
            }
        }
    }
}

/// `spawn_refresh_task` consumes an `Arc`, so the verifier is shared with its refresher.
struct SharedVerifier(Arc<OidcVerifier>);

#[async_trait::async_trait]
impl Verifier for SharedVerifier {
    async fn verify(&self, parts: &axum::http::request::Parts) -> Result<Identity, super::AuthError> {
        self.0.verify(parts).await
    }
    fn describe(&self) -> &'static str {
        self.0.describe()
    }
    fn is_development_only(&self) -> bool {
        self.0.is_development_only()
    }
}

fn oidc_config(get: &impl Fn(&str) -> Option<String>, role_map: RoleMap) -> Result<OidcConfig, String> {
    let issuer = get(VAR_OIDC_ISSUER).ok_or_else(|| format!("{VAR_OIDC_ISSUER} is required in oidc mode"))?;
    let audiences: BTreeSet<String> = split_roles(&get(VAR_OIDC_AUDIENCE).ok_or_else(|| {
        format!("{VAR_OIDC_AUDIENCE} is required in oidc mode (comma-separated for several)")
    })?);
    if audiences.is_empty() {
        return Err(format!("{VAR_OIDC_AUDIENCE} names no audience"));
    }
    let mut claims = ClaimMapping { role_map, ..ClaimMapping::default() };
    // All three claim names are configurable because every provider names them differently:
    // GitLab emits `groups`, Entra `roles`, Auth0 a namespaced URI, Keycloak the nested
    // `realm_access.roles`. A deployment that cannot point Immortal at its provider's claim
    // cannot bring its own issuer at all.
    if let Some(claim) = get(VAR_TENANT_CLAIM) {
        claims.tenant_claim = claim;
    }
    if let Some(claim) = get(VAR_ROLES_CLAIM) {
        claims.roles_claim = claim;
    }
    if let Some(claim) = get(VAR_KIND_CLAIM) {
        claims.kind_claim = claim;
    }
    Ok(OidcConfig {
        issuer,
        jwks_uri: get(VAR_OIDC_JWKS_URL),
        audiences,
        // All asymmetric. EdDSA is included because Better Auth's JWT plugin signs with
        // EdDSA/Ed25519 by default, and without it every token from a Better Auth issuer would
        // be refused before the key was even looked up. Ed25519 JWKs arrive as `kty: "OKP"`,
        // which `KeySet` keeps — only symmetric `oct` keys are dropped.
        algorithms: vec![Algorithm::RS256, Algorithm::ES256, Algorithm::EdDSA],
        leeway_seconds: parse_secs(get, VAR_OIDC_LEEWAY, DEFAULT_LEEWAY_SECS)?,
        max_token_lifetime_seconds: parse_secs(get, VAR_OIDC_MAX_LIFETIME, DEFAULT_MAX_LIFETIME_SECS)?,
        refresh_interval: Duration::from_secs(parse_secs(get, VAR_OIDC_REFRESH, DEFAULT_REFRESH_SECS)?),
        claims,
    })
}

fn parse_secs(get: &impl Fn(&str) -> Option<String>, name: &str, default: u64) -> Result<u64, String> {
    match get(name) {
        None => Ok(default),
        Some(raw) => raw
            .parse::<u64>()
            .map_err(|_| format!("{name} must be a non-negative integer number of seconds, got {raw:?}")),
    }
}

fn split_roles(raw: &str) -> BTreeSet<String> {
    raw.split(',').map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).collect()
}

fn parse_static_tokens(spec: &str) -> Result<Vec<(String, String, BTreeSet<String>)>, String> {
    let mut out = Vec::new();
    for clause in spec.split(';').map(str::trim).filter(|c| !c.is_empty()) {
        let (token, rest) = clause
            .split_once('=')
            .ok_or_else(|| format!("{VAR_STATIC_TOKENS}: clause is not token=subject"))?;
        let (subject, roles) = rest.split_once(':').unwrap_or((rest, ""));
        let (token, subject) = (token.trim(), subject.trim());
        if token.is_empty() || subject.is_empty() {
            return Err(format!("{VAR_STATIC_TOKENS}: token and subject must both be non-empty"));
        }
        out.push((token.to_string(), subject.to_string(), split_roles(roles)));
    }
    if out.is_empty() {
        return Err(format!("{VAR_STATIC_TOKENS} defines no tokens"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn load(vars: &[(&str, &str)]) -> Result<AuthConfig, String> {
        let map: HashMap<String, String> =
            vars.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        AuthConfig::from_lookup(|name| map.get(name).cloned())
    }

    #[test]
    fn an_unset_mode_is_an_error_naming_the_variable() {
        let error = load(&[]).err().expect("must fail");
        assert!(error.contains(VAR_MODE) && error.contains("no default"), "{error}");
        // Blank counts as unset.
        assert!(load(&[(VAR_MODE, "  ")]).is_err());
    }

    #[test]
    fn an_unknown_mode_is_refused() {
        let error = load(&[(VAR_MODE, "none")]).err().expect("must fail");
        assert!(error.contains(VAR_MODE));
    }

    #[test]
    fn each_mode_parses() {
        assert_eq!(load(&[(VAR_MODE, "disabled")]).unwrap().mode, AuthMode::Disabled);
        assert_eq!(
            load(&[(VAR_MODE, "static-token"), (VAR_STATIC_TOKENS, "t=svc:viewer")]).unwrap().mode,
            AuthMode::StaticToken
        );
        let oidc = load(&[
            (VAR_MODE, "OIDC"),
            (VAR_OIDC_ISSUER, "https://issuer.example"),
            (VAR_OIDC_AUDIENCE, "a, b"),
            (VAR_ROLE_MAP, "ops=operator"),
        ])
        .unwrap();
        assert_eq!(oidc.mode, AuthMode::Oidc);
        match oidc.settings {
            Settings::Oidc(c) => {
                assert_eq!(c.audiences.len(), 2);
                assert_eq!(c.leeway_seconds, DEFAULT_LEEWAY_SECS);
            }
            _ => panic!("expected oidc settings"),
        }
    }

    #[test]
    fn oidc_requires_issuer_and_audience() {
        let e = load(&[(VAR_MODE, "oidc"), (VAR_OIDC_AUDIENCE, "a")]).err().expect("fail");
        assert!(e.contains(VAR_OIDC_ISSUER));
        let e = load(&[(VAR_MODE, "oidc"), (VAR_OIDC_ISSUER, "i")]).err().expect("fail");
        assert!(e.contains(VAR_OIDC_AUDIENCE));
    }

    #[test]
    fn a_malformed_role_map_or_number_names_its_variable() {
        let e = load(&[(VAR_MODE, "disabled"), (VAR_ROLE_MAP, "no-equals")]).err().expect("fail");
        assert!(e.contains(VAR_ROLE_MAP));
        let e = load(&[
            (VAR_MODE, "oidc"),
            (VAR_OIDC_ISSUER, "i"),
            (VAR_OIDC_AUDIENCE, "a"),
            (VAR_OIDC_LEEWAY, "soon"),
        ])
        .err()
        .expect("fail");
        assert!(e.contains(VAR_OIDC_LEEWAY));
    }

    #[test]
    fn static_token_mode_requires_tokens() {
        assert!(load(&[(VAR_MODE, "static-token")]).is_err());
        assert!(load(&[(VAR_MODE, "static-token"), (VAR_STATIC_TOKENS, "=x")]).is_err());
    }

    /// The tier-1 pair of variables from `docs/decisions/0002-deployment-tiers.md`, and the
    /// identity they must produce. "Admin mode" is exactly this configuration.
    #[tokio::test]
    async fn admin_mode_grants_admin_to_every_caller() {
        let verifier = load(&[(VAR_MODE, "disabled"), (VAR_DISABLED_ROLES, "admin")])
            .unwrap()
            .build()
            .await
            .unwrap();
        let parts = axum::http::Request::builder().body(()).unwrap().into_parts().0;
        let identity = verifier.verify(&parts).await.unwrap();
        assert!(identity.has_role("admin"));
        assert_eq!(identity.issuer, DisabledVerifier::ISSUER);
    }

    #[tokio::test]
    async fn disabled_and_static_modes_build_a_verifier() {
        let v = load(&[(VAR_MODE, "disabled"), (VAR_DISABLED_ROLES, "operator")])
            .unwrap()
            .build()
            .await
            .unwrap();
        assert!(v.is_development_only());
        let v = load(&[(VAR_MODE, "static-token"), (VAR_STATIC_TOKENS, "t=svc:viewer")])
            .unwrap()
            .build()
            .await
            .unwrap();
        let request = axum::http::Request::builder()
            .header("authorization", "Bearer t")
            .body(())
            .unwrap();
        let identity = v.verify(&request.into_parts().0).await.unwrap();
        assert!(identity.has_role("viewer"));
    }
}
