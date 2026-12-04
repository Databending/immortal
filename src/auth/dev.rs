//! Verifiers for local development and test fixtures. Neither is a deployment mode.

use std::collections::BTreeSet;

use super::{bearer_token, AuthError, Identity, PrincipalKind, Verifier};

/// Accepts every request and synthesizes one identity.
///
/// `auth-plan.md` §8 left the synthesized identity unspecified, and its own review called both
/// obvious choices bad: an identity with no roles makes development useless, and one with `admin`
/// is a silent bypass that behaves differently from production.
///
/// So the roles are configured explicitly and default to none. A developer who wants to exercise
/// an operator path has to say so, which keeps the bypass visible in configuration rather than
/// implied by the mode. Authorization still runs against real policy either way, so policy bugs
/// surface in development rather than in the first deployment.
#[derive(Debug, Clone)]
pub struct DisabledVerifier {
    identity: Identity,
}

impl DisabledVerifier {
    /// The issuer recorded on the synthesized identity. Not a URL, so it can never collide with
    /// a real one and an audit record cannot be mistaken for a verified login.
    pub const ISSUER: &'static str = "immortal:auth-disabled";

    pub fn new(tenant: impl Into<String>, roles: BTreeSet<String>) -> Result<Self, AuthError> {
        Ok(Self {
            identity: Identity::new(
                Self::ISSUER,
                "local-development",
                tenant,
                PrincipalKind::User,
                roles,
            )?,
        })
    }
}

#[async_trait::async_trait]
impl Verifier for DisabledVerifier {
    async fn verify(
        &self,
        _parts: &axum::http::request::Parts,
    ) -> Result<Identity, AuthError> {
        Ok(self.identity.clone())
    }

    fn describe(&self) -> &'static str {
        "disabled (development only: every request is accepted)"
    }

    fn is_development_only(&self) -> bool {
        true
    }
}

/// Matches a bearer token against a fixed set, for test fixtures.
///
/// Tokens are stored and compared as `blake3` digests, whose `PartialEq` is constant-time, so a
/// test fixture cannot be turned into a timing oracle if one ever escapes into something
/// long-lived.
pub struct StaticTokenVerifier {
    tokens: Vec<(blake3::Hash, Identity)>,
}

impl StaticTokenVerifier {
    pub fn new() -> Self {
        Self { tokens: Vec::new() }
    }

    pub fn with_token(mut self, token: &str, identity: Identity) -> Self {
        self.tokens.push((blake3::hash(token.as_bytes()), identity));
        self
    }
}

impl Default for StaticTokenVerifier {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait::async_trait]
impl Verifier for StaticTokenVerifier {
    async fn verify(&self, parts: &axum::http::request::Parts) -> Result<Identity, AuthError> {
        let presented = blake3::hash(bearer_token(parts)?.as_bytes());
        // Every entry is compared, so the time taken does not reveal which one matched or how
        // far down the list it was.
        let mut found: Option<&Identity> = None;
        for (digest, identity) in &self.tokens {
            if *digest == presented {
                found = Some(identity);
            }
        }
        // A token was presented; it just is not one of ours.
        found.cloned().ok_or(AuthError::InvalidCredential)
    }

    fn describe(&self) -> &'static str {
        "static tokens (test fixtures only)"
    }

    fn is_development_only(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roles(items: &[&str]) -> BTreeSet<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    fn parts(auth: Option<&str>) -> axum::http::request::Parts {
        let mut builder = axum::http::Request::builder();
        if let Some(value) = auth {
            builder = builder.header(axum::http::header::AUTHORIZATION, value);
        }
        builder.body(()).unwrap().into_parts().0
    }

    /// The default must not be a silent administrator.
    #[tokio::test]
    async fn the_disabled_verifier_grants_no_roles_unless_configured() {
        let verifier = DisabledVerifier::new("default", roles(&[])).unwrap();
        let identity = verifier.verify(&parts(None)).await.unwrap();
        assert!(identity.roles.is_empty());
        assert!(verifier.is_development_only());

        let configured = DisabledVerifier::new("default", roles(&["operator"])).unwrap();
        let identity = configured.verify(&parts(None)).await.unwrap();
        assert!(identity.has_role("operator"));
    }

    /// Its issuer must be distinguishable from a real one in an audit record.
    #[tokio::test]
    async fn the_disabled_identity_is_not_mistakable_for_a_verified_login() {
        let verifier = DisabledVerifier::new("default", roles(&[])).unwrap();
        let identity = verifier.verify(&parts(None)).await.unwrap();
        assert_eq!(identity.issuer, DisabledVerifier::ISSUER);
        assert!(!identity.issuer.starts_with("http"));
        assert!(identity.cedar_id().starts_with("immortal:auth-disabled|"));
    }

    #[tokio::test]
    async fn static_tokens_match_only_themselves() {
        let identity = Identity::new(
            "https://issuer.example",
            "fixture",
            "default",
            PrincipalKind::Service,
            roles(&["viewer"]),
        )
        .unwrap();
        let verifier = StaticTokenVerifier::new().with_token("good-token", identity);

        let accepted = verifier.verify(&parts(Some("Bearer good-token"))).await.unwrap();
        assert_eq!(accepted.subject, "fixture");

        assert!(verifier.verify(&parts(Some("Bearer wrong"))).await.is_err());
        assert!(verifier.verify(&parts(None)).await.is_err());
    }
}
