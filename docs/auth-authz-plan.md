# Immortal Authentication and Authorization Plan

**Status:** superseded by `auth-plan.md`. Failed review (`reviews/auth-authz-plan/`); kept for the
review trail only. Do not implement from this document.

**Audience:** maintainers of the Immortal server, the API/UI, and deployment infrastructure.

## 1. Purpose

Immortal currently has no authentication or authorization on any surface. `src/api/mod.rs` nests
`/api/v1/*` with no auth layer, `src/middleware/mod.rs` is an empty file, and the Socket.IO namespace
accepts every connection. `AppState` carries a `pub_key: JwtPublicBytes` loaded from a `jwt.pem` file
in the process working directory, but nothing ever reads it — it is dead weight that will be removed
by this work, not extended.

This plan adds two separable layers:

- **Authentication** — establish *who is calling*, by verifying a credential that Immortal did not
  issue. Immortal will never store users, hash passwords, issue sessions, run a login UI, or hold a
  signing key. It is a *resource server* only.
- **Authorization** — decide *whether that caller may perform this action on this resource*, using
  [Cedar](https://www.cedarpolicy.com/) as the policy engine. Policy lives in `.cedar` files supplied
  by the operator, not in Rust `if` statements scattered through handlers.

The two layers meet at exactly one type, `Identity`, and one function, `authorize()`.

## 2. Goals

- Work with **any** identity provider that can produce a verifiable bearer credential: Auth0,
  Keycloak, Okta, Entra ID, Cognito, Clerk, WorkOS, Zitadel, Dex, Ory Hydra, Firebase, a corporate
  OIDC gateway, or an operator's own JWT issuer.
- Also work behind an authenticating reverse proxy (Envoy ext_authz, oauth2-proxy, Pomerium, ALB OIDC,
  Cloudflare Access, an API gateway) where the identity arrives as trusted headers rather than a JWT.
- Keep provider integration behind one trait so an operator can compile in a bespoke verifier without
  forking the request path.
- Express all access rules as Cedar policy, validated against a schema, reloadable without a restart.
- Produce one authorization decision point that every HTTP route and every Socket.IO event passes
  through, so a new route cannot silently ship unprotected.
- Fail closed on every misconfiguration that would otherwise widen access.
- Carry a `tenant` through identity and policy now, so multi-tenancy becomes a keyspace migration
  rather than an authorization redesign.
- Emit an audit record for every denial and every privileged mutation.
- Add no measurable latency to the hot read paths (history list, log pages, metrics ticks).

## 3. Non-goals

- **Any built-in credential store.** No users table, no password hashing, no sessions, no refresh
  tokens, no password reset, no MFA, no `/login` route, no signing key. If a deployment needs those,
  the provider supplies them.
- **Token issuance or exchange.** Immortal does not mint tokens for workers, the UI, or itself.
- **A permission UI.** Policy is text managed like any other deployment artifact (file, ConfigMap,
  git). A policy editor can come later and would write the same files.
- **The gRPC worker plane.** Deferred by decision (§5). Worker authentication to the tonic `Immortal`
  service stays on network-level trust in this version; §14 documents the seam and the interim
  requirement so this choice does not become accidental.
- **Multi-tenant data isolation in Redis.** Keyspaces stay single-tenant (§13).
- **Field-level redaction** of workflow inputs and outputs. Authorization is per resource, not per
  payload field. A principal that may read a workflow's history may read its payloads.
- **Rate limiting and quota.** Separate concern, separate layer.

## 4. Design principles

1. **Immortal verifies, never issues.** Every credential originates outside the process. The only
   secret material Immortal holds is whatever is needed to *verify* (public keys fetched from JWKS,
   or a shared secret for the explicitly-dev static mode).
2. **One decision point.** `authorize(&identity, action, &resource, &context)` is the only thing that
   grants access. Handlers do not reimplement checks.
3. **Authentication produces data; authorization consumes it.** A verifier's job ends at producing an
   `Identity`. It makes no access decisions, so a new provider cannot introduce a new rule.
4. **Policy is data, code is mechanism.** Adding a role, scoping a team to a task queue, or granting
   read-only access to an auditor is a policy edit, not a code change.
5. **Fail closed, loudly.** Unverifiable credential → 401. No policy matched → 403. Unparseable
   policy at startup → refuse to start. Unparseable policy at reload → keep the last good set, raise
   an alert, and never silently fall back to permissive.
6. **Auth-off is a deliberate, visible choice.** A `disabled` mode exists for local development. It
   requires an explicit env value, logs a warning every 60 seconds, and is reported by the health
   endpoint so it cannot be mistaken for a secured deployment.
7. **Deny-by-default, including for broadcast.** A fan-out stream is an access path. Anything pushed
   to a client must be filtered by that client's permissions, not just gated at subscribe time.

## 5. Decisions recorded

| Question | Decision |
| --- | --- |
| Surfaces covered | axum REST (`/api/v1/*`) and Socket.IO. The tonic worker plane is deferred (§14). |
| Tenancy | Single-tenant deployments now, but tenant is modelled in `Identity` and in the Cedar entity graph and enforced in policy. Redis keyspaces are not migrated (§13). |
| Provider model | Built-in OIDC/JWKS verifier, plus a `Verifier` trait with forwarded-header and static-token implementations. |

## 6. Architecture

```text
            credential (Authorization: Bearer … | trusted headers | handshake auth)
                                        |
                              +---------v---------+
                              |    AuthLayer      |   tower layer, HTTP path
                              |  (tower::Service) |   runs for /api/* and the
                              +---------+---------+   Socket.IO upgrade request
                                        |
                              +---------v---------+
                              |  Arc<dyn Verifier>|   oidc | forwarded | static | disabled
                              +---------+---------+
                                        |
                                   Identity  ──────────► request extensions
                                        |
          +-----------------------------+-----------------------------+
          |                                                           |
   axum handler                                             Socket.IO connect mw
   Caller extractor                                     HttpExtension<Identity>
          |                                                           |
          +-----------------------------+-----------------------------+
                                        |
                              +---------v---------+
                              |    PolicyEngine   |   cedar-policy
                              |  schema + policies|   Authorizer::is_authorized
                              +---------+---------+
                                        |
                                 Allow / Deny ──────────► audit + metrics
```

Authentication is a layer because it is uniform: one credential, one `Identity`, no knowledge of the
route. Authorization is **not** a layer, because the resource identity usually comes from a path
parameter, a query string, or a parsed JSON body — information a tower layer does not have without
re-parsing the request. Authorization therefore happens in handlers, through a small number of
helpers, and §11.4 covers how we stop a new route from forgetting to call one.

## 7. Identity model

`src/auth/identity.rs`:

```rust
/// Everything Immortal knows about a caller after authentication.
/// Produced only by a `Verifier`. Never constructed from request-controlled data
/// outside a verifier.
#[derive(Clone, Debug)]
pub struct Identity {
    /// Stable, provider-scoped principal id. `sub` for OIDC. Used as the Cedar entity id.
    pub subject: String,
    /// Which verifier/issuer established this identity. Part of the audit record.
    pub issuer: String,
    /// Tenant scope. `"default"` for single-tenant deployments (§13).
    pub tenant: String,
    /// Kind of principal, so policy can distinguish a person from a CI job.
    pub kind: PrincipalKind,
    /// Role / group names, already mapped from provider claims to Immortal role names.
    pub roles: BTreeSet<String>,
    /// OAuth scopes, if the provider issued any. Kept separate from roles on purpose.
    pub scopes: BTreeSet<String>,
    /// Optional human-facing identifiers, for audit records and the UI. Never used for access.
    pub email: Option<String>,
    pub display_name: Option<String>,
    /// Residual claims the operator wants available to policy, flattened to Cedar-safe values.
    pub attributes: BTreeMap<String, AttrValue>,
    /// Token expiry, when known. The connection-scoped surfaces re-check this (§12.4).
    pub expires_at: Option<DateTime<Utc>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, strum::Display)]
pub enum PrincipalKind {
    /// A human, interactive session.
    User,
    /// A machine principal: CI, a script, another service. Typically client-credentials.
    Service,
}

#[derive(Clone, Debug)]
pub enum AttrValue {
    Bool(bool),
    Long(i64),
    String(String),
    Set(Vec<AttrValue>),
}
```

`AttrValue` exists because Cedar attributes are typed and schema-validated. Arbitrary JSON from a
token cannot be handed to Cedar unchanged; nested objects and nulls are dropped during mapping with a
debug log rather than failing the request.

### 7.1 Claim mapping

Providers disagree about claim names, so mapping is configuration, not code. Roles might be at
`roles`, `groups`, `https://example.com/claims/roles`, `realm_access.roles` (Keycloak), or
`cognito:groups`. The mapping config supports dotted paths and an optional rename table:

```toml
# immortal-auth.toml
[identity]
subject_claim   = "sub"
email_claim     = "email"
name_claim      = "name"
tenant_claim    = "org_id"        # optional; omitted => "default"
roles_claims    = ["realm_access.roles", "groups"]
scopes_claim    = "scope"          # space-delimited per RFC 8693, or an array
kind_claim      = "token_use"      # optional
service_kind_values = ["access", "client_credentials"]

# Provider role name -> Immortal role name. Unlisted roles pass through verbatim
# unless strict = true, in which case they are dropped.
[identity.role_map]
strict = false
"immortal-admins"   = "admin"
"platform-oncall"   = "operator"
"everyone"          = "viewer"

# Extra claims exposed to Cedar as principal attributes.
[identity.attributes]
department = { claim = "department", type = "string" }
team_ids   = { claim = "teams",      type = "set<string>" }
```

Role names reaching policy are therefore stable regardless of provider, which is what makes policies
portable between a Keycloak deployment and an Entra deployment.

## 8. The `Verifier` trait

`src/auth/verifier.rs`:

```rust
#[async_trait::async_trait]
pub trait Verifier: Send + Sync + 'static {
    /// Human-readable name, for logs, metrics labels, and the health endpoint.
    fn name(&self) -> &'static str;

    /// Extract and verify a credential from request parts, producing an identity.
    ///
    /// Returning `Err(AuthError::Missing)` means "no credential presented" and maps to 401 with a
    /// `WWW-Authenticate` challenge. `Err(AuthError::Invalid)` means a credential was presented and
    /// failed verification; it maps to 401 and is always audited.
    async fn verify(&self, parts: &http::request::Parts) -> Result<Identity, AuthError>;

    /// Optional readiness probe: a JWKS verifier reports whether it has usable keys.
    async fn ready(&self) -> VerifierHealth { VerifierHealth::Ready }
}
```

Taking `&Parts` rather than a pre-extracted token string is deliberate: the forwarded-header verifier
needs several headers, the OIDC verifier needs one, and a future mTLS verifier needs the peer
certificate from connection extensions. No verifier may read the body — authentication must not
depend on buffering a request.

### 8.1 `OidcVerifier` (the default)

Covers any provider that publishes a JWKS. Configured either by discovery URL or explicitly.

- **Discovery.** `GET {issuer}/.well-known/openid-configuration` once at startup, then use
  `jwks_uri`. Explicit `jwks_url` skips discovery for providers with non-standard layouts.
- **Key cache.** JWKS fetched on startup and refreshed on a timer (default 300 s). An unknown `kid`
  triggers at most one out-of-band refresh per 30 s window; this bounds the thundering herd during
  provider key rotation. Keys are kept across refresh failures until a successful fetch replaces
  them, so a provider outage does not immediately invalidate every request.
- **Validation.** `exp` and `nbf` with a configurable leeway (default 60 s), `iss` exact match
  against the configured issuer set, `aud` must contain the configured audience, and `alg` must be in
  an allowlist (default `RS256, RS384, RS512, ES256, ES384, PS256`). `none` and the HMAC algorithms
  are rejected in JWKS mode — accepting HMAC where asymmetric keys are published is the classic
  algorithm-confusion hole.
- **Multiple issuers.** The config accepts a list. Each entry has its own audience, claim mapping,
  and JWKS cache, so a deployment can accept the UI's tokens from one provider and CI's tokens from
  another. Issuer selection reads the token's `iss` *after* parsing the header and payload but
  *before* signature verification, which is safe because the selected key set still has to verify
  the signature.
- **Opaque tokens.** A provider that issues opaque access tokens is handled by RFC 7662
  introspection instead: same verifier, `mode = "introspection"`, with a short-TTL positive cache
  keyed by a hash of the token. Negative results are not cached.

Crates: `jsonwebtoken` 12 for verification, `jwks` 0.8 (or a thin hand-rolled fetch over `reqwest`)
for key sets. `openidconnect` 4.1 is deliberately *not* used — it is built around the client/login
flow Immortal does not perform, and pulling it in for discovery alone adds a large surface for one
HTTP GET.

### 8.2 `ForwardedHeaderVerifier`

For deployments where a proxy already authenticated the caller. Reads configurable headers
(`X-Forwarded-User`, `X-Forwarded-Email`, `X-Forwarded-Groups` by default; also fits
`X-Auth-Request-*` from oauth2-proxy and `Cf-Access-Authenticated-User-Email`).

This mode trusts whatever reaches the socket, so it is only safe when Immortal is unreachable except
through the proxy. Two guards are therefore mandatory, not optional:

1. `trusted_proxies` — a required list of CIDRs. The immediate peer address must match or the request
   is rejected before headers are read. An empty list is a startup error.
2. A required shared `proxy_secret` header, so a request that reaches Immortal through an unexpected
   path (a misconfigured Service, a port-forward, a sidecar bypass) cannot assert an identity.

The startup log states plainly that identity is delegated, and names the trusted CIDRs.

### 8.3 `StaticTokenVerifier`

A small set of pre-shared bearer tokens, each bound to a fixed identity, for CI and smoke tests in
environments without a provider. Tokens are read from env or a mounted secret file, never from Redis
or a config file in the image, and are compared in constant time against a stored hash. This is the
one mode that resembles a built-in credential, so it is off by default, requires the token to be at
least 32 bytes, and its use is labelled distinctly in audit records.

### 8.4 `DisabledVerifier`

Local development. Returns a fixed identity (`subject = "local-dev"`, `kind = Service`, roles from
config, default `["admin"]`). Requires `IMMORTAL_AUTH_MODE=disabled`, logs a warning on startup and
every 60 s thereafter, and sets `auth: "disabled"` in the health payload. Authorization still runs
against real policy in this mode, so policy bugs surface in development rather than in production.

### 8.5 Composition

`ChainVerifier` tries an ordered list and returns the first success, which is how a deployment accepts
both human OIDC tokens and a CI static token. `AuthError::Missing` from every member yields 401;
`AuthError::Invalid` from any member short-circuits the chain, so a malformed token is reported rather
than silently falling through to a weaker mode.

## 9. Configuration surface

Env vars follow the existing `IMMORTAL_*` convention (`IMMORTAL_NAMESPACE` already exists in
`src/server.rs`). A file covers the parts too structured for env.

| Variable | Default | Meaning |
| --- | --- | --- |
| `IMMORTAL_AUTH_MODE` | *required* | `oidc` \| `forwarded` \| `static` \| `chain` \| `disabled` |
| `IMMORTAL_AUTH_CONFIG` | `/etc/immortal/auth.toml` | Path to the auth/claim-mapping file |
| `IMMORTAL_OIDC_ISSUER` | — | Issuer URL; shorthand for a single-issuer config |
| `IMMORTAL_OIDC_AUDIENCE` | — | Required audience |
| `IMMORTAL_OIDC_JWKS_URL` | — | Overrides discovery |
| `IMMORTAL_OIDC_JWKS_REFRESH_SECS` | `300` | Key refresh interval |
| `IMMORTAL_OIDC_LEEWAY_SECS` | `60` | Clock skew tolerance |
| `IMMORTAL_AUTH_TRUSTED_PROXIES` | — | Required CIDR list in `forwarded` mode |
| `IMMORTAL_AUTH_PROXY_SECRET` | — | Required shared secret in `forwarded` mode |
| `IMMORTAL_AUTH_STATIC_TOKENS_FILE` | — | Path to the static-token secret in `static` mode |
| `IMMORTAL_POLICY_DIR` | `/etc/immortal/policies` | Directory of `*.cedar` files |
| `IMMORTAL_POLICY_SCHEMA` | `/etc/immortal/schema.cedarschema` | Cedar schema path |
| `IMMORTAL_POLICY_RELOAD_SECS` | `30` | Policy re-scan interval; `0` disables reload |
| `IMMORTAL_AUTHZ_AUDIT` | `denials` | `off` \| `denials` \| `all` |

A missing or unparseable required variable is a startup failure, not a warning. The one mode that
runs without any provider config is `disabled`, and it has to be named explicitly.

## 10. Authorization with Cedar

### 10.1 Why Cedar

It fits the shape of the problem better than a role enum or a hand-rolled matcher:

- Decisions are **attribute- and relationship-aware**, so "this team may operate the workflows on
  the task queues it owns" is expressible without a bespoke join in Rust.
- Policies are **analyzable**: `cedar-policy`'s validator checks every policy against the schema, so
  a typo like `Action::"KillWorkflow"` against `Immortal::Cron` is caught at load, not at 3 a.m.
- Evaluation is **pure and fast** — single-digit microseconds for a small policy set, no I/O, no
  network. Nothing is cached because nothing needs to be.
- It is **deny-by-default** with explicit `forbid` that overrides `permit`, which matches §4.5.
- Policy is **portable text** that reviews well in a pull request.

The cost is one more language for operators to learn and a non-trivial dependency
(`cedar-policy` 4.15 plus its parser). That is accepted. A deployment that only needs
"admins write, everyone else reads" gets that from the ten-line starter policy set in §10.5 and never
touches Cedar again.

### 10.2 Schema

`schema.cedarschema`, shipped as the default and validated at startup:

```cedarschema
namespace Immortal {
  entity Tenant;

  entity Role in [Role];

  entity User in [Role, Tenant] = {
    "kind":       String,          // "User" | "Service"
    "subject":    String,
    "issuer":     String,
    // Entity-typed, so "same tenant" is one equality rather than a string compare.
    "tenant":     Tenant,
    "email"?:     String,
    "scopes":     Set<String>,
    "department"?: String,
    "team_ids"?:  Set<String>,
  };

  entity TaskQueue in [Tenant] = {
    "name":   String,
    "tenant": Tenant,
  };

  entity Workflow in [TaskQueue, Tenant] = {
    "name":       String,          // registered workflow name
    "task_queue": String,
    "tenant":     Tenant,
    "status"?:    String,          // Running | Completed | Failed | ...
  };

  entity Activity in [TaskQueue, Tenant] = {
    "name":       String,
    "task_queue": String,
    "tenant":     Tenant,
  };

  entity Cron in [Tenant] = {
    "id":            String,
    "workflow_name": String,
    "task_queue":    String,
    "tenant":        Tenant,
  };

  entity Worker in [TaskQueue, Tenant] = {
    "identity":   String,
    "task_queue": String,
    "tenant":     Tenant,
  };

  // Deployment-wide operational surfaces: queues, metrics, alerts, workers list.
  entity System in [Tenant] = {
    "tenant": Tenant,
  };

  action ReadWorkflow, ReadWorkflowLogs, ReadWorkflowHistory
    appliesTo { principal: [User], resource: [Workflow],
                context: { "source": String } };

  action RunWorkflow
    appliesTo { principal: [User], resource: [Workflow],
                context: { "source": String } };

  action KillWorkflow, DeleteWorkflowHistory
    appliesTo { principal: [User], resource: [Workflow],
                context: { "source": String } };

  action RunActivity
    appliesTo { principal: [User], resource: [Activity],
                context: { "source": String } };

  action ListWorkflows, ListTaskQueues, ReadQueueDepth, ReadRegistry
    appliesTo { principal: [User], resource: [System],
                context: { "source": String } };

  action ReadWorkers
    appliesTo { principal: [User], resource: [System],
                context: { "source": String } };

  action ReadMetrics, ReadAlerts
    appliesTo { principal: [User], resource: [System],
                context: { "source": String } };

  action ReadCron, CreateCron, UpdateCron, DeleteCron
    appliesTo { principal: [User], resource: [Cron],
                context: { "source": String } };
}
```

`context.source` is `"http"` or `"socketio"`, which lets an operator write a policy such as "service
principals may not open Socket.IO subscriptions" without new action names.

### 10.3 Entities are built per request, not stored

Immortal has no entity store and does not need one. For each decision it constructs a tiny, ephemeral
`Entities` set:

- the `User` entity from the `Identity`, with `Role` and `Tenant` parents taken from
  `Identity::roles` and `Identity::tenant`, and `tenant` also set as an entity-typed attribute so
  policies can compare it directly;
- the `Role` hierarchy from config (`admin in operator`, `operator in viewer`), so policies written
  against `viewer` apply to admins without restating;
- the resource entity, with the attributes already on hand at the call site;
- the `Tenant` entity.

Four to eight entities per request. No Redis read is added to the authorization path. Where a policy
needs an attribute the handler does not already have (for example `Workflow.status` on a route that
only has the id), the entity simply omits it; a policy referencing a missing optional attribute
evaluates to a denial under Cedar's semantics, so this is safe but must be documented for policy
authors. Routes whose policies are expected to use `status` fetch metadata first — the list and detail
routes already do.

### 10.4 Action catalog

Every existing surface maps to exactly one action and one resource. This table is the contract; a new
route without a row here fails the completeness test in §18.

| Surface | Action | Resource |
| --- | --- | --- |
| `POST /api/v1/workflow/run`, `POST /api/v1/run/workflow` | `RunWorkflow` | `Workflow` from body (`name`, `task_queue`) |
| `POST /api/v1/activity/run`, `POST /api/v1/run/activity` | `RunActivity` | `Activity` from body |
| `DELETE /api/v1/workflow/kill/{id}` | `KillWorkflow` | `Workflow` from id |
| `GET /api/v1/history` | `ListWorkflows` | `System`, then per-row `ReadWorkflow` filter |
| `GET /api/v1/history/{id}` | `ReadWorkflowHistory` | `Workflow` from id |
| `DELETE /api/v1/history/{id}` | `DeleteWorkflowHistory` | `Workflow` from id |
| `GET /api/v1/history/blob`, `/blob/download` | `ReadWorkflowHistory` | `Workflow` from blob ref |
| `POST /api/v1/logs`, `/logs/v2` | `ReadWorkflowLogs` | `Workflow` from `LogFilter.fetch_type` |
| `GET /api/v1/logging/metrics`, `/alerting/metrics` | `ReadMetrics` | `System` |
| `GET /api/v1/alerts` | `ReadAlerts` | `System` |
| `GET /api/v1/workers` | `ReadWorkers` | `System` |
| `GET /api/v1/task-queues` | `ListTaskQueues` | `System` |
| `GET /api/v1/workflows/{tq}`, `/activities/{tq}` | `ReadRegistry` | `System` |
| `GET /api/v1/workflow-queue`, `/activity-queue`, `/running-activities`, `/running-calls` | `ReadQueueDepth` | `System` |
| `GET /api/v1/crons`, `/crons/{id}` | `ReadCron` | `Cron` |
| `POST /api/v1/crons` | `CreateCron` | `Cron` from body |
| `PATCH /api/v1/crons/{id}`, `/{id}/status` | `UpdateCron` | `Cron` from id |
| `DELETE /api/v1/crons/{id}` | `DeleteCron` | `Cron` from id |
| socket connect | `ListWorkflows` | `System` — a baseline check that rejects a principal with no read access at all |
| socket `logs:subscribe` | `ReadWorkflowLogs` | `Workflow` from the request |
| socket `metrics:subscribe` | `ReadMetrics` | `System` |
| socket `history-update` fan-out | `ReadWorkflow` | `Workflow` per emitted notification (§12.3) |

`GET /api/v1/history` is the one route that needs two checks: `ListWorkflows` to call it at all, then a
per-row `ReadWorkflow` filter so a principal scoped to one task queue sees only its own rows. The
filter runs against already-fetched metadata, so it costs one in-process Cedar call per row — fine at
page sizes, and worth revisiting if a deployment lists tens of thousands of rows per page.

### 10.5 Starter policies

Shipped as `policies/00-default.cedar`, enough for the common deployment:

```cedar
// Admins may do anything within their tenant.
permit (
  principal in Immortal::Role::"admin",
  action,
  resource
) when {
  resource.tenant == principal.tenant
};

// Operators may run, kill, and manage schedules, but not delete history.
permit (
  principal in Immortal::Role::"operator",
  action in [
    Immortal::Action::"RunWorkflow",
    Immortal::Action::"RunActivity",
    Immortal::Action::"KillWorkflow",
    Immortal::Action::"CreateCron",
    Immortal::Action::"UpdateCron",
    Immortal::Action::"DeleteCron"
  ],
  resource
);

// Viewers get every read surface.
permit (
  principal in Immortal::Role::"viewer",
  action in [
    Immortal::Action::"ReadWorkflow",
    Immortal::Action::"ReadWorkflowLogs",
    Immortal::Action::"ReadWorkflowHistory",
    Immortal::Action::"ListWorkflows",
    Immortal::Action::"ListTaskQueues",
    Immortal::Action::"ReadQueueDepth",
    Immortal::Action::"ReadRegistry",
    Immortal::Action::"ReadWorkers",
    Immortal::Action::"ReadMetrics",
    Immortal::Action::"ReadAlerts",
    Immortal::Action::"ReadCron"
  ],
  resource
);

// History deletion is destructive: admins only, and never for a running workflow.
forbid (
  principal,
  action == Immortal::Action::"DeleteWorkflowHistory",
  resource
) unless {
  principal in Immortal::Role::"admin"
};
```

The capability this unlocks beyond a role enum — and the reason for Cedar — looks like this:

```cedar
// A team may operate only the task queues it owns.
permit (
  principal in Immortal::Role::"team-operator",
  action in [Immortal::Action::"RunWorkflow", Immortal::Action::"KillWorkflow"],
  resource
) when {
  // `team_ids` is optional in the schema, so guard before reading it: an
  // unguarded read of a missing attribute is an evaluation error, which Cedar
  // treats as a denial but which shows up in diagnostics as a policy bug.
  principal has team_ids && principal.team_ids.contains(resource.task_queue)
};

// Service principals are read-only outside business hours and never interactive.
forbid (
  principal,
  action,
  resource
) when {
  principal.kind == "Service" && context.source == "socketio"
};
```

### 10.6 Loading, validation, reload

`src/authz/engine.rs`:

```rust
pub struct PolicyEngine {
    inner: ArcSwap<LoadedPolicies>,   // lock-free reads on the hot path
    authorizer: Authorizer,
    config: PolicyConfig,
}

struct LoadedPolicies {
    schema: Schema,
    policies: PolicySet,
    role_hierarchy: RoleHierarchy,
    /// Content hash of the inputs, so reload is a no-op when nothing changed.
    fingerprint: [u8; 32],   // blake3, already a dependency
    loaded_at: DateTime<Utc>,
}
```

- **Startup.** Read the schema (`Schema::from_cedarschema_file`), concatenate every `*.cedar` in the
  policy directory in lexical order into one `PolicySet` (`PolicySet::from_str`), then run
  `Validator::new(schema).validate(&pset, ValidationMode::Strict)`. Any validation error aborts
  startup with the full diagnostic. There is no permissive fallback.
- **Reload.** A `tokio` interval task re-reads and re-validates. Identical fingerprint → no-op.
  Valid and changed → `ArcSwap::store`, log the policy ids and the new fingerprint. Invalid → keep the
  previous set, increment `immortal_policy_reload_failures_total`, and emit an `AlertEvent` through
  the alerting system now being built (this is exactly the class of durable operational condition
  that system is for).
- **Reads.** `ArcSwap::load` per decision: an atomic pointer read, no lock, no allocation.

### 10.7 The decision call

```rust
impl PolicyEngine {
    pub fn authorize(&self, req: &AuthzRequest<'_>) -> Result<(), Denied> {
        let loaded = self.inner.load();
        let entities = req.entities(&loaded.role_hierarchy, &loaded.schema)?;
        let cedar_req = Request::new(
            req.principal_uid()?,
            req.action_uid()?,
            req.resource_uid()?,
            req.context()?,
            Some(&loaded.schema),
        )?;
        let response = self.authorizer.is_authorized(&cedar_req, &loaded.policies, &entities);
        match response.decision() {
            Decision::Allow => Ok(()),
            Decision::Deny => Err(Denied {
                action: req.action,
                resource: req.resource_uid_string(),
                // Policy ids that contributed, for the audit record. On a deny with no
                // reason, the denial is "no policy matched" rather than an explicit forbid.
                reasons: response.diagnostics().reason().map(ToString::to_string).collect(),
                errors: response.diagnostics().errors().map(ToString::to_string).collect(),
            }),
        }
    }
}
```

Evaluation errors in `diagnostics().errors()` (a policy touching a missing attribute, for instance)
do not make a request succeed — Cedar still returns `Deny` — but they are logged at `warn` because
they usually mean a policy bug rather than a genuine access denial.

## 11. Wiring into axum

### 11.1 `AuthLayer`

A `tower::Layer` applied to the `/api` subtree and to the Socket.IO service. It extracts and verifies
the credential, inserts `Identity` into request extensions, and short-circuits with 401 on failure.
It makes no authorization decision. Health and readiness endpoints are mounted outside it.

```rust
let app = axum::Router::new()
    .nest("/api", api::router().layer(AuthLayer::new(verifier.clone())))
    .route("/healthz", get(health))      // unauthenticated by design
    .layer(cors)
    .layer(
        ServiceBuilder::new()
            .layer(CorsLayer::permissive())
            .layer(AuthLayer::new(verifier.clone()))   // covers the socket.io upgrade
            .layer(socketio_layer),
    )
    .with_state(app_state);
```

The duplicated `CorsLayer` already present in `src/server.rs` is tidied up as part of this change, and
CORS must be reviewed alongside auth: `CorsLayer::very_permissive()` plus credential-bearing requests
is the wrong combination once there is something to steal. The plan replaces it with an explicit
allowed-origin list from `IMMORTAL_CORS_ORIGINS`.

### 11.2 `Caller` extractor

```rust
pub struct Caller(pub Identity);

impl<S: Send + Sync> FromRequestParts<S> for Caller {
    type Rejection = AppError;
    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        parts.extensions.get::<Identity>().cloned().map(Caller)
            // Only reachable if a route was mounted outside AuthLayer.
            .ok_or(AppError::Unauthenticated)
    }
}
```

### 11.3 Authorizing in a handler

Two shapes. For a resource known from the path, an extractor does it declaratively:

```rust
pub async fn kill_workflow(
    State(state): State<AppState>,
    caller: Caller,
    Authorized(workflow): Authorized<Action::KillWorkflow, WorkflowFromPath>,
) -> impl IntoResponse {
    // Unreachable unless policy allowed it.
    state.immortal_service.kill_workflow(&workflow.id).await
}
```

For a resource that only exists after the body is parsed — `run_workflow` takes the workflow name and
task queue from `ClientStartWorkflowOptionsVersion` — the check is an explicit line, placed before any
side effect:

```rust
pub async fn run_workflow(
    State(state): State<AppState>,
    caller: Caller,
    Json(options): Json<ClientStartWorkflowOptionsVersion>,
) -> Result<StatusCode, AppError> {
    let resource = WorkflowRef::from_start_options(&options)?;
    state.authz.require(&caller, Action::RunWorkflow, &resource, Source::Http)?;

    state.immortal_service.start_workflow_internal(options, None).await?;
    Ok(StatusCode::CREATED)
}
```

This handler also shows two bugs worth fixing in the same pass: it `println!`s the whole request and
`.unwrap()`s the service call. Workflow start options can carry application payloads, so the log line
is a data-leak risk; it becomes a `tracing::debug!` with the payload omitted, and the `unwrap`
becomes `?`.

### 11.4 Making an unprotected route impossible to ship

A tower layer cannot do the authorization, so the safety net is a test, not a type. `src/authz/
coverage.rs` holds a table mapping every `(method, path)` in the router to the action from §10.4, and
a test walks `api::router()` to assert that every registered route appears in it. A new route fails
CI until it is classified, including as an explicit `Unauthenticated` classification for anything
genuinely public. This is cheap, and it catches the realistic failure — a forgotten check — rather
than the unrealistic one.

### 11.5 Error mapping

`AppError` grows three variants, all with bodies matching the existing shape:

| Variant | Status | Body `type` | Notes |
| --- | --- | --- | --- |
| `Unauthenticated` | 401 | `Unauthenticated` | Sets `WWW-Authenticate: Bearer realm="immortal"` |
| `InvalidCredential` | 401 | `InvalidCredential` | Includes `error="invalid_token"`; never echoes the token |
| `Forbidden(Denied)` | 403 | `Forbidden` | Body names the action and resource type, not the policy ids |

Policy ids go to the audit log, not to the client: telling a caller which `forbid` stopped them is an
information leak about the deployment's policy. 404-vs-403 is resolved in favour of 403 — Immortal is
an internal control plane, and existence-hiding is not worth the added complexity here.

## 12. Wiring into Socket.IO

### 12.1 Connect

`AuthLayer` sits on the HTTP path, so the upgrade request is authenticated before the socket exists
and `Identity` lands in the request extensions. socketioxide 0.16 exposes those through
`HttpExtension<T>`, which is available without the `extensions` feature. A connect middleware
(`ConnectHandler::with`, present in 0.16.3) runs before the handler and rejects the connection by
returning `Err`:

```rust
async fn auth_connect(
    HttpExtension(identity): HttpExtension<Identity>,
    State(authz): State<Arc<PolicyEngine>>,
) -> Result<(), ConnectRejected> {
    authz.require(&identity, Action::ListWorkflows, &SystemRef, Source::Socketio)
        .map_err(ConnectRejected::from)
}

io.ns("/", ws::on_connect.with(auth_connect));
```

Browsers cannot set headers on a WebSocket handshake, so the UI has two supported options: the
Socket.IO handshake `auth` payload (available as `TryData<T>` in the connect middleware), or
`transportOptions.polling.extraHeaders` for the initial polling request. The plan supports both —
header first, handshake `auth` as fallback — because the handshake payload is the only option for a
pure-WebSocket client.

### 12.2 Per-event authorization

`logs:subscribe` and `metrics:subscribe` join rooms derived from a client-supplied request. Today any
connected client may join any room, so a connect-time check alone would let any authenticated viewer
read any workflow's logs. Each subscribe handler therefore authorizes its own target before
`socket.join`, using `HttpExtension<Identity>` (implemented for message parts as well as connect
parts) and acking an error on denial rather than silently ignoring the request.

`logs:unsubscribe` and `metrics:unsubscribe` need no check — leaving a room you are in is never a
privilege escalation.

### 12.3 Broadcast fan-out is an access path

`src/ws.rs` currently calls `socket.join("history-update")` unconditionally for every connection and
spawns **one** process-wide task that emits every `Notification` to the whole room. Every connected
client therefore receives every workflow's history updates. That is already more coupling than it
looks, and under authorization it is a straightforward leak: a viewer scoped to one task queue would
receive notifications for all of them.

The fix is part of this work, not a follow-up:

- Keep the single consumer task — one subscriber per process is the right shape and the reason it
  exists.
- Replace the single `history-update` room with per-scope rooms. Where policy is role-based, the scope
  key is the principal's role set; where it is task-queue-scoped, the key is the task queue, and a
  socket joins one room per task queue it may read. The notification carries its task queue, so
  routing is a room lookup rather than a per-socket policy call.
- Fall back to a per-socket Cedar check only when a notification's scope cannot be resolved to a room,
  so the correctness guarantee does not depend on getting the room mapping exhaustive on day one.

While there, the `tokio::select!` in that task interleaves a 400 ms `sleep` with `rx.recv()` in a way
that drops notifications under load and delays them when idle. Reworking it to drain the receiver and
batch on a tick is in scope, since the room change touches the same code.

### 12.4 Long-lived connections and expiry

An HTTP request is authorized against a token that was valid moments ago. A socket can outlive its
token by hours. On each authorized event the handler compares `Identity::expires_at` against now; an
expired identity closes the socket with a `token_expired` reason, and the UI reconnects with a fresh
token. A connection whose principal has not sent an event is re-checked by a sweep task on the same
interval. Revocation before expiry is explicitly out of scope — it needs provider-side introspection
on a timer, and short token lifetimes are the standard answer.

## 13. Multi-tenant readiness

Per the decision in §5, tenant is modelled and enforced in policy but Redis keyspaces are untouched.

Already present: `tenant: String` on `AlertEvent`/`AlertRule` defaulting to `"default"`, and
`tenant=default` hardcoded in the log-archive S3 prefixes in `src/log_archiver.rs` and
`src/utils/log.rs`.

This work adds:

- `Identity::tenant`, from a configurable claim, defaulting to `"default"`.
- A Cedar `Tenant` entity that is a parent of every resource entity, with the default policies scoped
  by `resource in principal.tenant`. A cross-tenant request is denied by policy even though the data
  is not yet partitioned.
- A startup check: if `IMMORTAL_TENANT_MODE=single` (the default) and a token presents a tenant other
  than the configured one, the request is rejected at authentication with a distinct audit reason.
  This makes the boundary visible rather than silently collapsing to `"default"`.

What is deliberately left: Redis keys (`immortal::*`), history ids, log stream names, and the S3
prefixes stay single-tenant. Turning the policy boundary into a data boundary is a separate migration
whose scope is the keyspace, not authorization, and it must not be mistaken for being done because
policies mention tenants.

## 14. The gRPC worker plane (deferred)

Workers connect to the tonic `Immortal` service and call `register_worker`, `call`, `completed_activity`,
`completed_workflow`, `notify`, and friends. These are fully privileged operations — `start_workflow`
and `completed_workflow` mutate execution state — and they are unauthenticated today.

This version leaves that unchanged, which makes network isolation a **requirement**, not a
recommendation: the gRPC port must not be reachable from outside the cluster or mesh. That belongs in
the deployment documentation as a hard constraint, and the startup log states the gRPC bind address
and whether it is loopback-only.

The seam for the next version:

- A `tonic::service::Interceptor` (or a tower layer on the tonic service) that runs the same
  `Arc<dyn Verifier>` against request metadata, so a worker presenting a client-credentials token from
  the same provider produces the same `Identity`.
- A `PrincipalKind::Worker` variant and `Immortal::Worker` entity, already in the schema (§10.2), with
  actions `RegisterWorker`, `PollTask`, `CompleteTask` scoped by task queue — which is the interesting
  policy, since it lets an operator confine a worker's credential to the queues it should serve.
- mTLS as an alternative verifier, since a mesh usually provides worker identity already and a
  `SpiffeVerifier` reading the peer certificate fits the trait without touching the request path.

What must not happen in the meantime: Immortal issuing worker tokens itself. That would be the
built-in auth this plan exists to avoid.

## 15. Observability and audit

Metrics, alongside the existing `src/metrics.rs`:

| Metric | Labels | Purpose |
| --- | --- | --- |
| `immortal_auth_requests_total` | `verifier`, `outcome` | Verification success/failure rates |
| `immortal_auth_duration_seconds` | `verifier` | Verification latency, including JWKS stalls |
| `immortal_jwks_refresh_total` | `issuer`, `outcome` | Key rotation health |
| `immortal_jwks_keys` | `issuer` | Gauge; `0` means the next unknown `kid` fails |
| `immortal_authz_decisions_total` | `action`, `decision`, `source` | Denial hot spots |
| `immortal_authz_duration_seconds` | `action` | Cedar evaluation cost |
| `immortal_policy_reload_failures_total` | — | Feeds the alert in §10.6 |
| `immortal_policy_loaded_at` | — | Gauge; staleness detection |

Audit records are structured `tracing` events on a dedicated `immortal::audit` target so they can be
routed to their own sink:

```json
{
  "target": "immortal::audit",
  "event": "authz.denied",
  "subject": "auth0|6f3c…",
  "issuer": "https://login.example.com/",
  "tenant": "default",
  "kind": "User",
  "roles": ["viewer"],
  "action": "KillWorkflow",
  "resource": "Immortal::Workflow::\"0191e4…\"",
  "source": "http",
  "policy_ids": ["forbid-destructive-non-admin"],
  "request_id": "01JA…"
}
```

`IMMORTAL_AUTHZ_AUDIT=denials` (the default) records denials and every allowed mutation;
`all` records allowed reads too, which is loud but what a compliance deployment will ask for. Tokens,
raw credentials, `Authorization` header values, and workflow payloads never appear in an audit record.

## 16. Failure modes

| Failure | Behaviour |
| --- | --- |
| Policy directory missing or unparseable at startup | Refuse to start, with the Cedar diagnostic |
| Policy invalid at reload | Keep last good set, increment failure counter, raise an alert |
| JWKS unreachable at startup | Refuse to start in `oidc` mode — starting without verifiable keys means rejecting every request anyway, and failing visibly beats a crash-looping 401 wall |
| JWKS unreachable later | Serve from cache; alert when the cache is older than `3 × refresh interval` |
| Unknown `kid` | One rate-limited refresh, then 401 `InvalidCredential` |
| Clock skew | `leeway_secs`; skew beyond it is a 401 with a distinct audit reason so it is diagnosable |
| Request reaches `forwarded` mode from outside `trusted_proxies` | Reject before reading identity headers |
| Route mounted outside `AuthLayer` | `Caller` extractor rejects with 401; coverage test fails in CI |
| Token expires mid-socket | Socket closed with `token_expired`; client reconnects |

## 17. Performance

The hot paths are the history list, log pages, and metrics ticks. Per request this plan adds:

- **JWT verification**: one signature check against a cached key. ~20–60 µs for RS256, ~15 µs for
  ES256. No I/O in steady state.
- **Entity construction**: a handful of small allocations.
- **Cedar evaluation**: single-digit microseconds for a policy set of this size, pure CPU.

Total well under 100 µs, against handlers that already do Redis round trips and, in the log paths, S3
reads. No decision cache is proposed; caching authorization decisions would add an invalidation
problem on policy reload in exchange for microseconds. If profiling later shows JWT verification
dominating a very chatty client, the answer is a short-TTL cache keyed by a hash of the token and
bounded by the token's own `exp` — not a decision cache.

The one path that needs watching is the per-row `ReadWorkflow` filter on `GET /api/v1/history`
(§10.4), which is linear in page size.

## 18. Testing

- **Verifier unit tests.** Locally generated RS256/ES256 key pairs; assert rejection of expired,
  not-yet-valid, wrong-audience, wrong-issuer, `alg: none`, HMAC-signed-with-public-key, unknown-`kid`,
  and structurally malformed tokens. `alg` confusion gets its own test because it is the classic hole.
- **Claim mapping tests.** Table-driven, with real-shaped claim sets from Keycloak, Auth0, Entra, and
  Cognito, asserting identical `Identity` output for equivalent inputs. This is the test that proves
  "any auth provider".
- **Policy tests.** A fixture matrix of (role, action, resource) with expected decisions, run against
  the shipped default policies. Cedar's own validator covers schema conformance; these cover intent.
- **Route coverage test.** §11.4 — every registered route is classified.
- **Integration tests.** An axum test server with `StaticTokenVerifier` and a fixture policy set, one
  request per row of the §10.4 table, asserting 401 without a credential, 403 with the wrong role, and
  2xx with the right one.
- **Socket.IO tests.** Connect without a credential is rejected; `logs:subscribe` for an unauthorized
  workflow acks an error and does not join the room; an expired identity closes the socket.
- **Fan-out test.** Two sockets with different scopes; assert each receives only its own
  `history-update` notifications. This is the regression test for §12.3.

## 19. Rollout

1. **Scaffolding.** `src/auth/` and `src/authz/` modules, `Identity`, `Verifier`, `AuthLayer`,
   `PolicyEngine`, schema and default policies, config loading, error variants, metrics. Remove
   `JwtPublicBytes` and the `jwt.pem` read. Nothing enforced yet; `AuthLayer` runs in a
   log-only mode that records what *would* have happened.
2. **Observe.** Deploy with `IMMORTAL_AUTH_MODE` set and enforcement off. The audit log now shows
   which principals hit which routes, which is how an operator writes their first real policy set
   without locking themselves out. Also surfaces callers nobody remembered.
3. **Enforce REST.** Turn on enforcement for `/api/v1/*`. Route-by-route rollout is possible through
   an allowlist env var, but the coverage test means the default is all-or-nothing.
4. **Enforce Socket.IO.** Connect middleware, per-event checks, and the §12.3 fan-out rework. Needs a
   coordinated UI change to send a credential on the handshake.
5. **Tighten.** Replace `CorsLayer::very_permissive()` with an origin allowlist; remove the
   `run_workflow` payload `println!`; document the gRPC network-isolation requirement.
6. **Worker plane.** Separate piece of work, per §14.

Steps 1–2 are safe to land independently and are where most of the code is. Step 4 cannot land before
the UI change.

## 20. Dependencies to add

| Crate | Version | Why |
| --- | --- | --- |
| `cedar-policy` | `4.15` | Policy engine, validator, authorizer |
| `jsonwebtoken` | `12` | JWT verification |
| `jwks` | `0.8` | JWKS fetch and parse (or a thin `reqwest` fetch if the surface proves too opinionated) |
| `arc-swap` | `1` | Lock-free policy swap on the hot path |
| `async-trait` | `0.1` | `Verifier` trait with async methods |
| `ipnet` | `2` | `trusted_proxies` CIDR matching |
| `subtle` | `2` | Constant-time comparison for static tokens and the proxy secret |
| `reqwest` | `0.12` | JWKS/discovery/introspection HTTP, `rustls-tls` only |

`blake3` (policy fingerprinting), `chrono`, `serde`, `thiserror`, `strum`, `tower`, and `tower-http`
are already dependencies. `reqwest` is the only heavyweight addition; `rust-s3` already pulls in an
HTTP client, so consolidating on one is worth checking before adding a second.

`openidconnect` is deliberately excluded (§8.1).

## 21. Risks

- **Operator lock-out.** A wrong policy can deny everyone including admins. Mitigations: the
  log-only rollout phase, a `immortal policy check --as <subject> --action <a> --resource <r>` CLI for
  dry-run evaluation, and a documented break-glass procedure (set `IMMORTAL_AUTH_MODE=disabled`, which
  is why authorization still runs against real policy in that mode — only authentication is bypassed).
- **Cedar as a learning cost.** Real, and the reason the default policy set must be good enough that a
  simple deployment never edits it.
- **Socket.IO auth is the awkward surface.** Browser handshake constraints, long-lived connections,
  and the fan-out rework make §12 the largest source of bugs here. It is sequenced last for that
  reason.
- **The gRPC gap.** Until §14 lands, a deployment that exposes the gRPC port is wide open, and REST
  auth may create a false sense of completeness. Hence the explicit startup log and documentation
  requirement.
- **Claim mapping assumptions.** Provider claim shapes vary more than documentation suggests, and
  nested or non-scalar claims are dropped during mapping. The mapping tests are the defence; the
  log-only phase is the safety net.
- **Audit log volume.** `IMMORTAL_AUTHZ_AUDIT=all` on a busy deployment is a lot of events. Default
  is `denials`.

## 22. Open questions

1. **Does the UI have a token to send?** Everything in §12 assumes the browser can obtain one from
   the provider. If the UI has no OIDC client today, that is a separate piece of work and it gates
   step 4.
2. **Should `GET /api/v1/history` filter rows or refuse the request** when the principal's scope is
   narrower than the query? Filtering is friendlier; refusing is more honest about what was asked.
   The plan assumes filtering.
3. **One policy set or per-tenant policy sets?** Single-tenant now makes this moot, but the loader's
   shape is easier to decide before there is a dependency on it.
4. **Is `403` right, or should unauthorized resources 404?** The plan chooses 403 (§11.5).
5. **Where does policy live in production** — mounted ConfigMap, baked into the image, or pulled from
   S3 (which `rust-s3` already makes possible)? Affects whether reload needs to watch a remote source.
