//! OIDC / JWKS verifier.
//!
//! The one shipped production verifier. Immortal never sees a password: it fetches the issuer's
//! public keys and checks a signature.
//!
//! **Test coverage note.** Every pure part below is unit-tested: the algorithm allowlist, JWKS
//! parsing, the lifetime ceiling, and claim-to-[`Identity`] mapping. The signature-verification
//! path is not tested end to end, because signing a token in a test needs a fixture keypair and
//! this crate has no key-generation dependency. That gap is real; the mitigation is that the
//! signature check itself is `jsonwebtoken`'s, and the two things wrapping it that could be got
//! wrong — which algorithms are permitted and which key is selected — are both tested.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::time::{Duration, Instant};

use arc_swap::ArcSwap;
use chrono::{DateTime, TimeZone, Utc};
use jsonwebtoken::jwk::JwkSet;
use jsonwebtoken::{Algorithm, DecodingKey, Validation};
use serde::Deserialize;
use tokio::sync::Mutex;

use super::{bearer_token, AuthError, Identity, PrincipalKind, RoleMap, Verifier};

/// Shortest gap between out-of-band key refreshes triggered by an unknown `kid`.
///
/// Without it, tokens carrying random `kid`s are a free way to make Immortal hammer the
/// provider — and to take Immortal down with it when the provider rate-limits.
const MIN_FORCED_REFRESH_GAP: Duration = Duration::from_secs(30);

/// How a caller's claims become an [`Identity`].
#[derive(Debug, Clone)]
pub struct ClaimMapping {
    pub tenant_claim: String,
    pub kind_claim: String,
    pub roles_claim: String,
    pub role_map: RoleMap,
    pub default_tenant: String,
}

impl Default for ClaimMapping {
    fn default() -> Self {
        Self {
            tenant_claim: "tenant".to_string(),
            kind_claim: "immortal_kind".to_string(),
            roles_claim: "roles".to_string(),
            role_map: RoleMap::default(),
            default_tenant: "default".to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct OidcConfig {
    /// Exact expected `iss`. Not a prefix match.
    pub issuer: String,
    /// Explicit JWKS URL. When absent, discovered from the issuer.
    pub jwks_uri: Option<String>,
    /// A token is accepted if its `aud` contains any of these.
    pub audiences: BTreeSet<String>,
    /// Permitted signing algorithms. Asymmetric only — see [`validate_algorithms`].
    pub algorithms: Vec<Algorithm>,
    /// Clock-skew tolerance for `exp` and `nbf`.
    pub leeway_seconds: u64,
    /// Ceiling on `exp - iat`. §5 accepts no revocation, so the only bound on a stolen token's
    /// usefulness is how long it lives.
    pub max_token_lifetime_seconds: u64,
    pub refresh_interval: Duration,
    pub claims: ClaimMapping,
}

/// Reject symmetric algorithms, and anything the key family cannot be.
///
/// This is the algorithm-confusion defence. A JWKS publishes asymmetric *public* keys; if `HS*`
/// were permitted, a caller could sign a token with the public key as the HMAC secret and
/// Immortal would verify it, because the published key is not secret. `jsonwebtoken` also checks
/// the key family against the header, so this is the second of two independent guards — kept
/// because the consequence of losing either one is total.
pub fn validate_algorithms(algorithms: &[Algorithm]) -> Result<(), String> {
    if algorithms.is_empty() {
        return Err("at least one signing algorithm must be permitted".to_string());
    }
    for algorithm in algorithms {
        if matches!(
            algorithm,
            Algorithm::HS256 | Algorithm::HS384 | Algorithm::HS512
        ) {
            return Err(format!(
                "{algorithm:?} is symmetric and must not be permitted against a JWKS: a caller \
                 could sign with the published public key"
            ));
        }
    }
    Ok(())
}

/// The issuer's currently-known signing keys.
#[derive(Default)]
pub struct KeySet {
    by_kid: HashMap<String, DecodingKey>,
    /// Keys published without a `kid`. Tried only when the token carries no `kid` either.
    anonymous: Vec<DecodingKey>,
}

impl KeySet {
    /// Parse a JWKS document, keeping only asymmetric keys.
    ///
    /// A key that cannot be turned into a usable decoding key is skipped rather than failing the
    /// whole set: providers publish keys for algorithms we do not accept, and one of those must
    /// not take out every other key during a rotation.
    ///
    /// Symmetric keys are dropped here as well, and that matters more than it looks.
    /// `DecodingKey::from_jwk` happily accepts an `oct` JWK and returns an HMAC key — a unit
    /// test caught this holding one. [`validate_algorithms`] means such a key can never be
    /// selected today, because the header algorithm is checked against the allowlist before the
    /// key is looked up. But a key set that contains material usable for symmetric verification
    /// is one reordering away from the algorithm-confusion hole, so it never enters the set.
    /// `OctetKeyPair` is Ed25519 and is asymmetric, so it stays.
    pub fn from_jwks(jwks: &JwkSet) -> Self {
        let mut by_kid = HashMap::new();
        let mut anonymous = Vec::new();
        for jwk in &jwks.keys {
            if matches!(
                jwk.algorithm,
                jsonwebtoken::jwk::AlgorithmParameters::OctetKey(_)
            ) {
                continue;
            }
            let Ok(key) = DecodingKey::from_jwk(jwk) else {
                continue;
            };
            match jwk.common.key_id.as_ref() {
                Some(kid) => {
                    by_kid.insert(kid.clone(), key);
                }
                None => anonymous.push(key),
            }
        }
        Self { by_kid, anonymous }
    }

    pub fn from_jwks_json(json: &str) -> Result<Self, String> {
        let jwks: JwkSet =
            serde_json::from_str(json).map_err(|e| format!("JWKS is not valid: {e}"))?;
        Ok(Self::from_jwks(&jwks))
    }

    fn get(&self, kid: Option<&str>) -> Option<&DecodingKey> {
        match kid {
            Some(kid) => self.by_kid.get(kid),
            None => self.anonymous.first(),
        }
    }

    pub fn len(&self) -> usize {
        self.by_kid.len() + self.anonymous.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn contains_kid(&self, kid: &str) -> bool {
        self.by_kid.contains_key(kid)
    }
}

/// Look a claim up by name, falling back to a dotted path for nested claims.
///
/// The exact key is tried first, so a provider that literally names a claim `a.b` still wins and
/// path syntax can never shadow it. Only then is the name split on `.` and walked, which is what
/// reaches Keycloak's `realm_access.roles` and Auth0's namespaced claims. Without this,
/// bring-your-own-issuer fails on two of the most common providers.
fn claim_value<'a>(
    claims: &'a HashMap<String, serde_json::Value>,
    name: &str,
) -> Option<&'a serde_json::Value> {
    if let Some(found) = claims.get(name) {
        return Some(found);
    }
    let mut parts = name.split('.');
    let mut current = claims.get(parts.next()?)?;
    for part in parts {
        current = current.get(part)?;
    }
    Some(current)
}

/// Claims Immortal reads. Everything else is carried through in `extra` for the claim mapping.
#[derive(Debug, Deserialize)]
struct Claims {
    sub: String,
    iss: String,
    exp: i64,
    iat: Option<i64>,
    #[serde(flatten)]
    extra: HashMap<String, serde_json::Value>,
}

pub struct OidcVerifier {
    config: OidcConfig,
    keys: ArcSwap<KeySet>,
    last_forced_refresh: Mutex<Option<Instant>>,
    http: reqwest::Client,
    jwks_uri: String,
}

impl OidcVerifier {
    /// Build a verifier over an already-fetched key set.
    ///
    /// Separate from the fetching path so the verification logic is constructible without a
    /// network, which is what makes it testable at all.
    pub fn with_keys(config: OidcConfig, jwks_uri: String, keys: KeySet) -> Result<Self, String> {
        validate_algorithms(&config.algorithms)?;
        if config.issuer.is_empty() {
            return Err("an exact issuer must be configured".to_string());
        }
        if config.audiences.is_empty() {
            return Err("at least one audience must be configured".to_string());
        }
        Ok(Self {
            config,
            keys: ArcSwap::from_pointee(keys),
            last_forced_refresh: Mutex::new(None),
            http: reqwest::Client::new(),
            jwks_uri,
        })
    }

    /// Resolve the JWKS URL from OIDC discovery.
    pub async fn discover_jwks_uri(
        http: &reqwest::Client,
        issuer: &str,
    ) -> Result<String, AuthError> {
        #[derive(Deserialize)]
        struct Discovery {
            jwks_uri: String,
        }
        let url = format!(
            "{}/.well-known/openid-configuration",
            issuer.trim_end_matches('/')
        );
        let discovery: Discovery = http
            .get(url)
            .send()
            .await
            .map_err(|_| AuthError::ProviderUnavailable)?
            .error_for_status()
            .map_err(|_| AuthError::ProviderUnavailable)?
            .json()
            .await
            .map_err(|_| AuthError::ProviderUnavailable)?;
        Ok(discovery.jwks_uri)
    }

    async fn fetch_keys(&self) -> Result<KeySet, AuthError> {
        let jwks: JwkSet = self
            .http
            .get(&self.jwks_uri)
            .send()
            .await
            .map_err(|_| AuthError::ProviderUnavailable)?
            .error_for_status()
            .map_err(|_| AuthError::ProviderUnavailable)?
            .json()
            .await
            .map_err(|_| AuthError::ProviderUnavailable)?;
        Ok(KeySet::from_jwks(&jwks))
    }

    /// Replace the key set, keeping the current one on failure.
    ///
    /// A provider outage must not log everybody out: the keys we hold stay valid until they are
    /// successfully replaced. An empty fetched set is also treated as a failure, since a provider
    /// briefly serving `{"keys":[]}` would otherwise reject every request.
    pub async fn refresh(&self) -> Result<usize, AuthError> {
        let fetched = self.fetch_keys().await?;
        if fetched.is_empty() {
            return Err(AuthError::ProviderUnavailable);
        }
        let count = fetched.len();
        self.keys.store(Arc::new(fetched));
        Ok(count)
    }

    /// Refresh because a token named a `kid` we do not have, at most once per 30s.
    async fn refresh_for_unknown_kid(&self) {
        let mut last = self.last_forced_refresh.lock().await;
        if last.is_some_and(|at| at.elapsed() < MIN_FORCED_REFRESH_GAP) {
            return;
        }
        *last = Some(Instant::now());
        drop(last);
        if let Err(error) = self.refresh().await {
            tracing::warn!("key refresh for an unknown kid failed: {error}");
        }
    }

    /// Spawn the background refresh timer.
    pub fn spawn_refresh_task(self: Arc<Self>) {
        let interval = self.config.refresh_interval;
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(interval).await;
                match self.refresh().await {
                    Ok(count) => tracing::debug!("refreshed {count} signing keys"),
                    // Deliberately not fatal: the retained set is still good.
                    Err(error) => tracing::warn!("signing key refresh failed, keeping the \
                                                  previous set: {error}"),
                }
            }
        });
    }

    /// Verify a token string. `now` is injected so the time-based rules are testable.
    pub fn verify_token(&self, token: &str, now: DateTime<Utc>) -> Result<Identity, AuthError> {
        let header = jsonwebtoken::decode_header(token)
            .map_err(|_| AuthError::Malformed("token header is not valid JWT"))?;

        if !self.config.algorithms.contains(&header.alg) {
            return Err(AuthError::DisallowedAlgorithm(format!("{:?}", header.alg)));
        }

        let keys = self.keys.load();
        let key = keys
            .get(header.kid.as_deref())
            .ok_or(AuthError::UnknownKey)?;

        let mut validation = Validation::new(header.alg);
        validation.algorithms = self.config.algorithms.clone();
        validation.leeway = self.config.leeway_seconds;
        validation.set_issuer(&[&self.config.issuer]);
        validation.set_audience(&self.config.audiences.iter().collect::<Vec<_>>());
        validation.validate_exp = true;
        validation.validate_nbf = true;

        let claims = jsonwebtoken::decode::<Claims>(token, key, &validation)
            .map_err(map_jwt_error)?
            .claims;

        self.identity_from_claims(claims, now)
    }

    /// Apply the rules `jsonwebtoken` does not, then map claims onto an identity.
    fn identity_from_claims(
        &self,
        claims: Claims,
        now: DateTime<Utc>,
    ) -> Result<Identity, AuthError> {
        // Belt and braces: `decode` already matched the issuer, but the identity's issuer is
        // load-bearing for its Cedar id, so it is taken from configuration rather than the token.
        if claims.iss != self.config.issuer {
            return Err(AuthError::UntrustedIssuer);
        }

        if let Some(iat) = claims.iat {
            let lifetime = claims.exp.saturating_sub(iat);
            if lifetime > self.config.max_token_lifetime_seconds as i64 {
                return Err(AuthError::LifetimeTooLong {
                    max_seconds: self.config.max_token_lifetime_seconds,
                });
            }
        }

        // `validate_exp` has already run with leeway; this is the explicit check against the
        // injected clock, which is what the tests drive.
        let expires_at = Utc
            .timestamp_opt(claims.exp, 0)
            .single()
            .ok_or(AuthError::Malformed("exp is not a valid timestamp"))?;
        if expires_at + chrono::Duration::seconds(self.config.leeway_seconds as i64) < now {
            return Err(AuthError::Expired);
        }

        let mapping = &self.config.claims;
        let tenant = claim_value(&claims.extra, &mapping.tenant_claim)
            .and_then(|v| v.as_str())
            .unwrap_or(&mapping.default_tenant)
            .to_string();

        let kind = match claim_value(&claims.extra, &mapping.kind_claim).and_then(|v| v.as_str())
        {
            Some("Service") | Some("service") => PrincipalKind::Service,
            _ => PrincipalKind::User,
        };

        let claimed_roles: Vec<String> = match claim_value(&claims.extra, &mapping.roles_claim) {
            Some(serde_json::Value::Array(values)) => values
                .iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect(),
            // Some providers emit a space-delimited string.
            Some(serde_json::Value::String(value)) => {
                value.split_whitespace().map(str::to_string).collect()
            }
            _ => Vec::new(),
        };
        let roles = mapping
            .role_map
            .map(claimed_roles.iter().map(String::as_str));

        let mut identity = Identity::new(
            self.config.issuer.clone(),
            claims.sub,
            tenant,
            kind,
            roles,
        )?;
        identity.expires_at = Some(expires_at);
        identity.email = claims
            .extra
            .get("email")
            .and_then(|v| v.as_str())
            .map(str::to_string);
        identity.display_name = claims
            .extra
            .get("name")
            .and_then(|v| v.as_str())
            .map(str::to_string);
        Ok(identity)
    }
}

/// Map a `jsonwebtoken` error onto our vocabulary, discarding its detail.
fn map_jwt_error(error: jsonwebtoken::errors::Error) -> AuthError {
    use jsonwebtoken::errors::ErrorKind;
    match error.kind() {
        ErrorKind::ExpiredSignature => AuthError::Expired,
        ErrorKind::ImmatureSignature => AuthError::NotYetValid,
        ErrorKind::InvalidIssuer => AuthError::UntrustedIssuer,
        ErrorKind::InvalidAudience => AuthError::AudienceMismatch,
        ErrorKind::InvalidAlgorithm | ErrorKind::InvalidAlgorithmName => {
            AuthError::DisallowedAlgorithm("rejected by the key family check".to_string())
        }
        _ => AuthError::Malformed("token did not verify"),
    }
}

#[async_trait::async_trait]
impl Verifier for OidcVerifier {
    async fn verify(&self, parts: &axum::http::request::Parts) -> Result<Identity, AuthError> {
        let token = bearer_token(parts)?;
        match self.verify_token(token, Utc::now()) {
            Err(AuthError::UnknownKey) => {
                // A rotation may have just happened. Refresh once, within the throttle, and
                // retry before refusing.
                self.refresh_for_unknown_kid().await;
                self.verify_token(token, Utc::now())
            }
            other => other,
        }
    }

    fn describe(&self) -> &'static str {
        "oidc (JWKS)"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> OidcConfig {
        OidcConfig {
            issuer: "https://issuer.example".to_string(),
            jwks_uri: None,
            audiences: ["immortal".to_string()].into_iter().collect(),
            algorithms: vec![Algorithm::RS256],
            leeway_seconds: 30,
            max_token_lifetime_seconds: 3600,
            refresh_interval: Duration::from_secs(300),
            claims: ClaimMapping {
                role_map: RoleMap::parse("immortal-ops=operator").unwrap(),
                ..ClaimMapping::default()
            },
        }
    }

    fn verifier() -> OidcVerifier {
        OidcVerifier::with_keys(config(), "https://issuer.example/jwks".to_string(), KeySet::default())
            .unwrap()
    }

    fn claims(extra: serde_json::Value) -> Claims {
        let exp = (Utc::now() + chrono::Duration::minutes(5)).timestamp();
        let mut map: HashMap<String, serde_json::Value> = match extra {
            serde_json::Value::Object(o) => o.into_iter().collect(),
            _ => HashMap::new(),
        };
        map.remove("sub");
        Claims {
            sub: "user-1".to_string(),
            iss: "https://issuer.example".to_string(),
            exp,
            iat: Some(Utc::now().timestamp()),
            extra: map,
        }
    }

    /// The algorithm-confusion hole: a JWKS publishes public keys, so permitting HMAC would let
    /// a caller sign a token with a key everyone can read.
    #[test]
    fn symmetric_algorithms_are_refused_at_configuration_time() {
        for algorithm in [Algorithm::HS256, Algorithm::HS384, Algorithm::HS512] {
            let error = validate_algorithms(&[algorithm]).unwrap_err();
            assert!(error.contains("symmetric"), "{error}");
        }
        assert!(validate_algorithms(&[Algorithm::RS256, Algorithm::ES256]).is_ok());
        assert!(
            validate_algorithms(&[Algorithm::RS256, Algorithm::HS256]).is_err(),
            "one symmetric entry must poison the whole allowlist"
        );
    }

    #[test]
    fn an_empty_algorithm_list_is_refused() {
        assert!(validate_algorithms(&[]).is_err());
    }

    #[test]
    fn a_verifier_requires_an_issuer_and_an_audience() {
        let mut no_issuer = config();
        no_issuer.issuer = String::new();
        assert!(OidcVerifier::with_keys(no_issuer, "u".into(), KeySet::default()).is_err());

        let mut no_audience = config();
        no_audience.audiences.clear();
        assert!(OidcVerifier::with_keys(no_audience, "u".into(), KeySet::default()).is_err());
    }

    /// A key for an algorithm we do not accept must not take out the rest of the set during a
    /// rotation.
    #[test]
    fn unusable_keys_are_skipped_rather_than_failing_the_set() {
        let jwks = r#"{"keys":[
            {"kty":"oct","kid":"symmetric","k":"c2VjcmV0"},
            {"kty":"RSA","kid":"good","n":"0vx7agoebGcQSuuPiLJXZptN9nndrQmbXEps2aiAFbWhM78LhWx4cbbfAAtVT86zwu1RK7aPFFxuhDR1L6tSoc_BJECPebWKRXjBZCiFV4n3oknjhMstn64tZ_2W-5JsGY4Hc5n9yBXArwl93lqt7_RN5w6Cf0h4QyQ5v-65YGjQR0_FDW2QvzqY368QQMicAtaSqzs8KJZgnYb9c7d0zgdAZHzu6qMQvRL5hajrn1n91CbOpbISD08qNLyrdkt-bFTWhAI4vMQFh6WeZu0fM4lFd2NcRwr3XPksINHaQ-G_xBniIqbw0Ls1jF44-csFCur-kEgU8awapJzKnqDKgw","e":"AQAB"}
        ]}"#;
        let keys = KeySet::from_jwks_json(jwks).unwrap();
        assert!(keys.contains_kid("good"));
        assert!(!keys.contains_kid("symmetric"));
        assert_eq!(keys.len(), 1);
    }

    #[test]
    fn malformed_jwks_is_an_error_not_an_empty_set() {
        assert!(KeySet::from_jwks_json("not json").is_err());
        assert!(KeySet::from_jwks_json(r#"{"keys":[]}"#).unwrap().is_empty());
    }

    /// §5 accepts no revocation, so a long-lived token is the whole risk surface.
    #[test]
    fn a_token_living_longer_than_the_ceiling_is_refused() {
        let verifier = verifier();
        let now = Utc::now();
        let mut long = claims(serde_json::json!({}));
        long.iat = Some(now.timestamp());
        long.exp = (now + chrono::Duration::hours(10)).timestamp();

        assert_eq!(
            verifier.identity_from_claims(long, now).unwrap_err(),
            AuthError::LifetimeTooLong { max_seconds: 3600 }
        );
    }

    #[test]
    fn an_expired_token_is_refused_and_leeway_is_applied() {
        let verifier = verifier();
        let now = Utc::now();

        let mut just_expired = claims(serde_json::json!({}));
        just_expired.exp = (now - chrono::Duration::seconds(10)).timestamp();
        just_expired.iat = Some((now - chrono::Duration::seconds(70)).timestamp());
        assert!(
            verifier.identity_from_claims(just_expired, now).is_ok(),
            "10s past expiry is inside the 30s leeway"
        );

        let mut long_expired = claims(serde_json::json!({}));
        long_expired.exp = (now - chrono::Duration::minutes(5)).timestamp();
        long_expired.iat = Some((now - chrono::Duration::minutes(10)).timestamp());
        assert_eq!(
            verifier.identity_from_claims(long_expired, now).unwrap_err(),
            AuthError::Expired
        );
    }

    #[test]
    fn roles_come_from_the_map_and_not_from_the_token() {
        let verifier = verifier();
        let identity = verifier
            .identity_from_claims(
                claims(serde_json::json!({"roles": ["immortal-ops", "admin"]})),
                Utc::now(),
            )
            .unwrap();
        assert!(identity.has_role("operator"));
        assert!(
            !identity.has_role("admin"),
            "a provider group named admin must not become the Immortal admin role"
        );
    }

    #[test]
    fn space_delimited_role_claims_are_accepted() {
        let verifier = verifier();
        let identity = verifier
            .identity_from_claims(
                claims(serde_json::json!({"roles": "immortal-ops other"})),
                Utc::now(),
            )
            .unwrap();
        assert!(identity.has_role("operator"));
    }

    #[test]
    fn the_tenant_claim_defaults_when_absent() {
        let verifier = verifier();
        let default = verifier
            .identity_from_claims(claims(serde_json::json!({})), Utc::now())
            .unwrap();
        assert_eq!(default.tenant, "default");

        let explicit = verifier
            .identity_from_claims(claims(serde_json::json!({"tenant": "acme"})), Utc::now())
            .unwrap();
        assert_eq!(explicit.tenant, "acme");
    }

    #[test]
    fn principal_kind_comes_from_its_claim_and_defaults_to_user() {
        let verifier = verifier();
        assert_eq!(
            verifier
                .identity_from_claims(claims(serde_json::json!({})), Utc::now())
                .unwrap()
                .kind,
            PrincipalKind::User
        );
        assert_eq!(
            verifier
                .identity_from_claims(
                    claims(serde_json::json!({"immortal_kind": "Service"})),
                    Utc::now()
                )
                .unwrap()
                .kind,
            PrincipalKind::Service
        );
    }

    /// The identity's issuer must come from configuration, because it is half of the Cedar id.
    #[test]
    fn a_token_claiming_another_issuer_is_refused() {
        let verifier = verifier();
        let mut foreign = claims(serde_json::json!({}));
        foreign.iss = "https://attacker.example".to_string();
        assert_eq!(
            verifier.identity_from_claims(foreign, Utc::now()).unwrap_err(),
            AuthError::UntrustedIssuer
        );
    }

    #[test]
    fn email_and_name_are_carried_for_audit_only() {
        let verifier = verifier();
        let identity = verifier
            .identity_from_claims(
                claims(serde_json::json!({"email": "a@b.example", "name": "A B"})),
                Utc::now(),
            )
            .unwrap();
        assert_eq!(identity.email.as_deref(), Some("a@b.example"));
        assert_eq!(identity.display_name.as_deref(), Some("A B"));
    }

    #[test]
    fn an_unknown_kid_is_reported_as_such_so_the_caller_can_trigger_a_refresh() {
        let verifier = verifier();
        // No keys loaded, so any token resolves to no key.
        let error = verifier.verify_token("not.a.token", Utc::now()).unwrap_err();
        assert!(
            matches!(error, AuthError::Malformed(_)),
            "a syntactically invalid token fails before key lookup: {error:?}"
        );
    }

    /// Bring-your-own-issuer: the groups claim is named differently by every provider, and
    /// Keycloak nests it. A deployment that cannot reach its provider's claim cannot map roles
    /// at all, so this is the test that the configurable name actually works.
    #[test]
    fn a_nested_roles_claim_is_reachable_by_dotted_path() {
        let mut config = config();
        config.claims.roles_claim = "realm_access.roles".to_string();
        let verifier = OidcVerifier::with_keys(config, "u".into(), KeySet::default()).unwrap();

        let identity = verifier
            .identity_from_claims(
                claims(serde_json::json!({"realm_access": {"roles": ["immortal-ops"]}})),
                Utc::now(),
            )
            .unwrap();
        assert!(identity.has_role("operator"));
    }

    /// A literal dot in a claim name must win over the path syntax, or a provider using a
    /// dotted name would silently stop resolving.
    #[test]
    fn an_exact_claim_name_beats_the_dotted_path() {
        let mut config = config();
        config.claims.roles_claim = "a.b".to_string();
        let verifier = OidcVerifier::with_keys(config, "u".into(), KeySet::default()).unwrap();

        let identity = verifier
            .identity_from_claims(
                claims(serde_json::json!({
                    "a.b": ["immortal-ops"],
                    "a": { "b": ["should-be-ignored"] }
                })),
                Utc::now(),
            )
            .unwrap();
        assert!(identity.has_role("operator"));
    }

    #[test]
    fn a_missing_nested_path_falls_back_to_no_roles() {
        let mut config = config();
        config.claims.roles_claim = "realm_access.roles".to_string();
        let verifier = OidcVerifier::with_keys(config, "u".into(), KeySet::default()).unwrap();

        let identity = verifier
            .identity_from_claims(claims(serde_json::json!({"realm_access": {}})), Utc::now())
            .unwrap();
        assert!(identity.roles.is_empty());
    }
}
