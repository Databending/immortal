//! Pluggable authentication.
//!
//! Immortal issues and stores no credential. A caller presents something an external provider
//! signed, a [`Verifier`] turns it into an [`Identity`], and nothing downstream may construct an
//! `Identity` any other way. See `docs/auth-plan.md` §7 and §8.
//!
//! [`layer::AuthLayer`] is installed on the `/api` router, so every REST request is
//! authenticated. Two planes are not behind it: engine.io at `/socket.io`, which is registered
//! outside that nest, and the gRPC worker plane, which has only mTLS.
//!
//! There is no authorization. Nothing calls an `authorize()`, so an authenticated caller reaches
//! every route regardless of roles — correct in `disabled` mode, where the single identity holds
//! `admin` by configuration, and not yet safe in `oidc` mode. See
//! `docs/decisions/0002-deployment-tiers.md`.

pub mod config;
pub mod dev;
pub mod layer;
pub mod oidc;

use chrono::{DateTime, Utc};
use std::collections::{BTreeSet, HashMap};

/// Whether the principal is a person or a machine.
///
/// Read from a configurable claim. It is advisory for policy authoring, not a trust boundary:
/// both kinds are self-asserted by the provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrincipalKind {
    User,
    Service,
}

impl PrincipalKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            PrincipalKind::User => "User",
            PrincipalKind::Service => "Service",
        }
    }
}

/// A verified caller.
///
/// Constructed only by [`Identity::new`], and only from inside a verifier. Every field except
/// `roles` is token-sourced and therefore self-asserted by the provider: such values may appear
/// in a `permit` condition but never as the guard of a `forbid` (`auth-plan.md` §9.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    /// The provider's `sub`.
    pub subject: String,
    /// The issuer that verified it.
    pub issuer: String,
    /// Scope axis, from a configurable claim. Called `tenant` per decision 0001 D3.
    pub tenant: String,
    pub kind: PrincipalKind,
    /// Immortal role names. The one field that is *not* token-sourced: a verifier maps provider
    /// claims through a [`RoleMap`], and unmapped provider roles are dropped.
    pub roles: BTreeSet<String>,
    /// Audit and UI only. Deliberately not declared in the Cedar schema, so policy cannot key
    /// access on an address the provider lets the end user edit.
    pub email: Option<String>,
    pub display_name: Option<String>,
    /// Token `exp`. `None` only for verifiers that issue no expiry, which no production mode does.
    pub expires_at: Option<DateTime<Utc>>,
}

/// The separator between issuer and subject in a Cedar entity id.
const CEDAR_ID_SEPARATOR: char = '|';

impl Identity {
    /// Build an identity, rejecting components that would make its Cedar id ambiguous.
    ///
    /// `sub` is unique per issuer, not globally, so the Cedar entity id is the pair. That makes
    /// the separator load-bearing: if either component could contain it, `("a|b", "c")` and
    /// `("a", "b|c")` would collide into one principal. Exact `iss` validation already stops an
    /// attacker choosing the issuer, but `sub` is provider-controlled and a deployment may trust
    /// more than one issuer, so the pair is rejected outright rather than relied on to be safe.
    pub fn new(
        issuer: impl Into<String>,
        subject: impl Into<String>,
        tenant: impl Into<String>,
        kind: PrincipalKind,
        roles: BTreeSet<String>,
    ) -> Result<Self, AuthError> {
        let issuer = issuer.into();
        let subject = subject.into();
        if issuer.contains(CEDAR_ID_SEPARATOR) || subject.contains(CEDAR_ID_SEPARATOR) {
            return Err(AuthError::IdentityUnrepresentable(
                "issuer and subject must not contain the Cedar id separator",
            ));
        }
        if issuer.is_empty() || subject.is_empty() {
            return Err(AuthError::IdentityUnrepresentable(
                "issuer and subject must both be present",
            ));
        }
        Ok(Self {
            subject,
            issuer,
            tenant: tenant.into(),
            kind,
            roles,
            email: None,
            display_name: None,
            expires_at: None,
        })
    }

    /// The Cedar entity id: `"{issuer}|{subject}"`.
    ///
    /// Derived rather than stored, so it cannot drift from the pair it identifies.
    pub fn cedar_id(&self) -> String {
        format!("{}{}{}", self.issuer, CEDAR_ID_SEPARATOR, self.subject)
    }

    pub fn has_role(&self, role: &str) -> bool {
        self.roles.contains(role)
    }
}

/// Provider claim value to Immortal role names.
///
/// Strict by design: a provider role with no entry is dropped, never passed through. Providers
/// routinely let end users influence group claims, so pass-through would make any token carrying
/// a group named `admin` an administrator.
#[derive(Debug, Clone, Default)]
pub struct RoleMap {
    entries: HashMap<String, BTreeSet<String>>,
}

impl RoleMap {
    /// Parse `provider_role=immortal_role[,immortal_role...];provider_role=...`.
    pub fn parse(spec: &str) -> Result<Self, String> {
        let mut entries: HashMap<String, BTreeSet<String>> = HashMap::new();
        for clause in spec.split(';').map(str::trim).filter(|c| !c.is_empty()) {
            let (provider, immortal) = clause
                .split_once('=')
                .ok_or_else(|| format!("role map clause {clause:?} is not provider=role"))?;
            let provider = provider.trim();
            if provider.is_empty() {
                return Err(format!("role map clause {clause:?} has an empty provider role"));
            }
            let roles: BTreeSet<String> = immortal
                .split(',')
                .map(str::trim)
                .filter(|r| !r.is_empty())
                .map(str::to_string)
                .collect();
            if roles.is_empty() {
                return Err(format!("role map clause {clause:?} maps to no Immortal role"));
            }
            entries.entry(provider.to_string()).or_default().extend(roles);
        }
        Ok(Self { entries })
    }

    /// Map the provider's claimed roles, dropping anything unmapped.
    pub fn map<'a>(&self, provider_roles: impl IntoIterator<Item = &'a str>) -> BTreeSet<String> {
        provider_roles
            .into_iter()
            .filter_map(|claimed| self.entries.get(claimed))
            .flatten()
            .cloned()
            .collect()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Why a credential was not accepted.
///
/// The distinction that matters to a caller is only [`AuthError::is_unavailable`]: everything
/// else answers with one indistinguishable message, so the error cannot be used as an oracle for
/// which part of a token was wrong.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AuthError {
    #[error("no credential presented")]
    MissingCredential,
    /// A credential was presented and was not accepted. Distinct from `MissingCredential`
    /// because the two mean different things in an audit log, even though a caller is told the
    /// same thing either way.
    #[error("credential not recognised")]
    InvalidCredential,
    #[error("malformed credential: {0}")]
    Malformed(&'static str),
    #[error("credential expired")]
    Expired,
    #[error("credential not yet valid")]
    NotYetValid,
    #[error("issuer is not trusted")]
    UntrustedIssuer,
    #[error("audience mismatch")]
    AudienceMismatch,
    #[error("signing key not found")]
    UnknownKey,
    #[error("algorithm not allowed: {0}")]
    DisallowedAlgorithm(String),
    #[error("credential lifetime exceeds the permitted maximum of {max_seconds}s")]
    LifetimeTooLong { max_seconds: u64 },
    #[error("identity cannot be represented: {0}")]
    IdentityUnrepresentable(&'static str),
    /// The provider could not be reached. Distinct because it is the server's fault, not the
    /// caller's, and must not be reported as a rejected credential.
    #[error("identity provider unavailable")]
    ProviderUnavailable,
}

impl AuthError {
    /// True when the failure is the server's, not the caller's — a `503`, not a `401`.
    pub fn is_unavailable(&self) -> bool {
        matches!(self, AuthError::ProviderUnavailable)
    }

    /// What a caller is told. Deliberately uniform across every rejection reason.
    pub fn public_message(&self) -> &'static str {
        if self.is_unavailable() {
            "identity provider unavailable"
        } else {
            "invalid credentials"
        }
    }
}

/// Turns a request into an [`Identity`], or refuses it.
///
/// `&Parts` rather than a pre-extracted token because a future mTLS verifier needs connection
/// extensions. No verifier may read the body: authentication must not depend on buffering a
/// request.
#[async_trait::async_trait]
pub trait Verifier: Send + Sync + 'static {
    async fn verify(&self, parts: &axum::http::request::Parts) -> Result<Identity, AuthError>;

    /// Shown by the health endpoint, so an operator can see which verifier is live.
    fn describe(&self) -> &'static str;

    /// True for verifiers that must never run outside local development.
    fn is_development_only(&self) -> bool {
        false
    }
}

/// Pull a bearer token out of the `Authorization` header.
///
/// Shared by the token-based verifiers. The scheme is matched case-insensitively, as RFC 7235
/// requires, but the token itself is taken verbatim.
pub fn bearer_token(parts: &axum::http::request::Parts) -> Result<&str, AuthError> {
    let header = parts
        .headers
        .get(axum::http::header::AUTHORIZATION)
        .ok_or(AuthError::MissingCredential)?
        .to_str()
        .map_err(|_| AuthError::Malformed("authorization header is not valid text"))?;

    let (scheme, token) = header
        .split_once(' ')
        .ok_or(AuthError::Malformed("authorization header has no scheme"))?;
    if !scheme.eq_ignore_ascii_case("bearer") {
        return Err(AuthError::Malformed("authorization scheme is not Bearer"));
    }
    let token = token.trim();
    if token.is_empty() {
        return Err(AuthError::MissingCredential);
    }
    Ok(token)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roles(items: &[&str]) -> BTreeSet<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    fn parts_with_auth(value: &str) -> axum::http::request::Parts {
        let request = axum::http::Request::builder()
            .header(axum::http::header::AUTHORIZATION, value)
            .body(())
            .unwrap();
        request.into_parts().0
    }

    #[test]
    fn cedar_id_is_the_issuer_subject_pair() {
        let id = Identity::new(
            "https://issuer.example",
            "user-1",
            "default",
            PrincipalKind::User,
            roles(&["viewer"]),
        )
        .unwrap();
        assert_eq!(id.cedar_id(), "https://issuer.example|user-1");
    }

    /// The same `sub` from two issuers is two principals. If it were not, a token from any
    /// trusted issuer would impersonate the same-named subject at every other.
    #[test]
    fn the_same_subject_at_two_issuers_is_two_principals() {
        let a = Identity::new("iss-a", "shared", "default", PrincipalKind::User, roles(&[])).unwrap();
        let b = Identity::new("iss-b", "shared", "default", PrincipalKind::User, roles(&[])).unwrap();
        assert_ne!(a.cedar_id(), b.cedar_id());
    }

    /// Without this, `("a|b", "c")` and `("a", "b|c")` would be one principal.
    #[test]
    fn a_separator_in_either_component_is_refused() {
        for (issuer, subject) in [("iss|a", "sub"), ("iss", "sub|b")] {
            assert!(
                Identity::new(issuer, subject, "default", PrincipalKind::User, roles(&[])).is_err(),
                "({issuer}, {subject}) must not be representable"
            );
        }
    }

    #[test]
    fn an_absent_issuer_or_subject_is_refused() {
        assert!(Identity::new("", "sub", "default", PrincipalKind::User, roles(&[])).is_err());
        assert!(Identity::new("iss", "", "default", PrincipalKind::User, roles(&[])).is_err());
    }

    /// The reason the map exists: a provider group Immortal does not know about grants nothing.
    #[test]
    fn unmapped_provider_roles_are_dropped_not_passed_through() {
        let map = RoleMap::parse("immortal-ops=operator").unwrap();
        assert_eq!(map.map(["immortal-ops"]), roles(&["operator"]));
        assert_eq!(
            map.map(["admin"]),
            roles(&[]),
            "a provider group literally named admin must grant nothing"
        );
        assert_eq!(map.map(["immortal-ops", "admin"]), roles(&["operator"]));
    }

    #[test]
    fn one_provider_role_may_map_to_several() {
        let map = RoleMap::parse("staff=viewer,operator; sre=admin").unwrap();
        assert_eq!(map.map(["staff"]), roles(&["operator", "viewer"]));
        assert_eq!(map.map(["sre"]), roles(&["admin"]));
    }

    #[test]
    fn a_malformed_role_map_is_refused_rather_than_silently_empty() {
        assert!(RoleMap::parse("no-equals-sign").is_err());
        assert!(RoleMap::parse("=operator").is_err());
        assert!(RoleMap::parse("staff=").is_err());
        assert!(RoleMap::parse("").unwrap().is_empty());
    }

    #[test]
    fn bearer_tokens_are_extracted_and_the_scheme_is_case_insensitive() {
        assert_eq!(bearer_token(&parts_with_auth("Bearer abc")).unwrap(), "abc");
        assert_eq!(bearer_token(&parts_with_auth("bearer abc")).unwrap(), "abc");
        assert_eq!(bearer_token(&parts_with_auth("BEARER abc")).unwrap(), "abc");
    }

    #[test]
    fn a_non_bearer_or_absent_credential_is_refused() {
        assert_eq!(
            bearer_token(&parts_with_auth("Basic abc")).unwrap_err(),
            AuthError::Malformed("authorization scheme is not Bearer")
        );
        assert_eq!(
            bearer_token(&parts_with_auth("Bearer   ")).unwrap_err(),
            AuthError::MissingCredential
        );
        let no_header = axum::http::Request::builder().body(()).unwrap().into_parts().0;
        assert_eq!(
            bearer_token(&no_header).unwrap_err(),
            AuthError::MissingCredential
        );
    }

    /// Every rejection reads the same to a caller, so the response cannot be used to probe which
    /// part of a token was wrong. Only provider unavailability is distinguishable, because it is
    /// not a rejection.
    #[test]
    fn rejection_reasons_are_indistinguishable_to_a_caller() {
        let rejections = [
            AuthError::MissingCredential,
            AuthError::InvalidCredential,
            AuthError::Expired,
            AuthError::UntrustedIssuer,
            AuthError::AudienceMismatch,
            AuthError::UnknownKey,
            AuthError::DisallowedAlgorithm("HS256".to_string()),
        ];
        for error in &rejections {
            assert_eq!(error.public_message(), "invalid credentials");
            assert!(!error.is_unavailable());
        }
        assert!(AuthError::ProviderUnavailable.is_unavailable());
        assert_ne!(
            AuthError::ProviderUnavailable.public_message(),
            AuthError::Expired.public_message()
        );
    }
}
