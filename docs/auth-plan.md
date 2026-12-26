# Immortal Authentication and Authorization Plan

**Status:** partially superseded, partially implemented.

> **Its authorization half is replaced by [`authorization-plan.md`](authorization-plan.md)** —
> §9, §10, §14, §16, §18 wholesale, plus §6 and the Cedar halves of §12 and §13. That document's §2
> carries the complete per-section disposition of this one; read it before implementing anything
> from §9 onward. The **authentication** half (§7 identity, §8 the verifier) is implemented as of
> `cffe301`, so §2 "What exists today" is stale. §11 is resolved by
> [`http-port-prerequisites.md`](http-port-prerequisites.md).

**Audience:** maintainers of the Immortal server, the API/UI, and deployment infrastructure.

**Supersedes:** `auth-authz-plan.md`, which failed review (`reviews/auth-authz-plan/`). That document
specified five workstreams at implementation altitude over undecided ground. This one covers the
first workstream only, at decision altitude, and names the others as separate documents.

## 1. Purpose

Give Immortal's HTTP control plane a verified caller identity and a policy-driven access decision,
without Immortal ever issuing or storing a credential. Authentication verifies a token an external
provider issued; authorization asks Cedar whether that caller may perform this action on this
resource.

## 2. What exists today

| Fact | Where |
| --- | --- |
| `/api/v1/*` is nested with no auth layer; 29 route registrations | [api/mod.rs:7](../src/api/mod.rs#L7), [api/v1/mod.rs:13-50](../src/api/v1/mod.rs#L13) |
| `AppState.pub_key: JwtPublicBytes` is loaded from `jwt.pem` and read nowhere | [state/mod.rs:14](../src/state/mod.rs#L14), [server.rs:510-522](../src/server.rs#L510) |
| That load `.expect("no file found")`s — the server **panics at boot** without `jwt.pem` | [server.rs:514](../src/server.rs#L514) |
| `EXTERNAL_AUTH_JWK_URIS` is set in `.env` and referenced nowhere in the source | `.env` |
| `src/middleware/mod.rs` is empty **and** `mod middleware` is declared nowhere, so it is not compiled | [server.rs:103-117](../src/server.rs#L103) |
| Socket.IO accepts every connection; namespace is `/api`, engine.io HTTP path is the crate default `/socket.io` | [server.rs:1691](../src/server.rs#L1691), [ws.rs:448](../src/ws.rs#L448) |
| `CorsLayer` is installed twice — `very_permissive()` and `permissive()` | [server.rs:1680](../src/server.rs#L1680), [server.rs:1697](../src/server.rs#L1697) |
| REST/Socket.IO bind plaintext `0.0.0.0:3001`; gRPC binds `0.0.0.0:10000`, unauthenticated | [server.rs:1707](../src/server.rs#L1707), [server.rs:1572](../src/server.rs#L1572) |
| No health or readiness endpoint exists anywhere | grep `healthz\|fn health` → 0 hits |
| `src/metrics.rs` is a `sysinfo` sampler, not a registry; operational counters are `AtomicU64` + a JSON snapshot route | [metrics.rs](../src/metrics.rs), [server.rs:124-183](../src/server.rs#L124) |
| `model.conf` (a Casbin model) has been **deleted** per [decision 0001](decisions/0001-worker-plane-identity.md) D1; tracked, so recoverable | — |

## 3. Threat model

The HTTP port is reachable by anyone who can route to it. Today that means: start or kill any
workflow, delete any history, read every workflow's inputs, outputs and logs, create and delete
schedules, and read any Redis key through the blob routes. There is no record of who did it.

In scope: an unauthenticated network peer, and an authenticated caller acting beyond its role.
Out of scope for this version: a caller with gRPC access (§5), a hostile workflow author (§5), and
network-level attackers (TLS is an ingress concern, §5).

The highest-value properties, in order: **no anonymous mutation**, **an audit record for every
mutation**, and **destructive operations restricted by role**. Everything else in this plan serves
those three.

## 4. Goals

- Verify tokens from one OIDC provider that publishes a JWKS, chosen by the operator.
- Express all access rules as Cedar policy validated against a schema, not as Rust conditionals.
- Make an unprotected route impossible to add: structurally, not by convention.
- Fail closed on any misconfiguration that would widen access.
- Carry a `tenant` through identity and policy so multi-tenancy later is a keyspace migration.
- Emit an audit record for every denial and every allowed mutation.
- Add under 100 µs of fixed cost per request, measured rather than asserted.

## 5. Non-goals for the first version

Each of these was in the superseded plan and is deliberately removed. Several were the sole source
of a review blocker.

- **Any credential store.** No users, passwords, sessions, refresh tokens, login UI, or signing key.
- **More than one verifier.** No forwarded-header mode, no RFC 7662 introspection, no verifier chain,
  no multi-issuer. One JWKS verifier, plus a static-token verifier **used only by tests**.
- **TLS termination.** Assumed at ingress. A bearer token on a plaintext listener is replayable, so
  this is a hard deployment requirement, not a preference: §12 adds a startup check that refuses a
  non-loopback bind without `IMMORTAL_TLS_TERMINATED_AT_INGRESS=true`.
- **Multi-tenancy enforcement.** The tenant is **recorded, not enforced**. It is carried on `Identity`
  and in every audit record; no policy conditions on it and the Redis keyspace is untouched. This is
  not a matter of policy authoring: `workflow_queue` and `activity_queue`
  ([service.rs:129](../src/service.rs#L129), [service.rs:143](../src/service.rs#L143)) are keyed by
  task-queue string alone, so a dispatch carries no tenant to compare against and a cross-tenant
  dispatch would fail silently rather than be denied. Enforcement requires re-keying those maps to
  `(tenant, task_queue)`, which is its own piece of work.
- **Socket.IO per-event authorization.** The upgrade is authenticated (§10) and connect requires a
  coarse `UseEventStream`, but individual subscriptions are not authorized. Consequence, stated
  plainly: any principal who may connect may read any workflow's logs and metrics. With the three
  roles in §9.3 that is not a policy violation, because all three may read everything. **It becomes
  one the moment a queue-scoped policy is written, so queue-scoped policy must not be enabled until
  `ws-authz-plan.md` lands.**
- **The broadcast fan-out rework.** `history-update` is joined unconditionally and every client
  receives every notification. Pre-existing, and a correctness bug independent of auth — it belongs
  in `ws-fanout-fix.md` along with the never-cancelled producer task, the drifting refcount, and
  `logs:unsubscribe` letting any client stop another's producer.
- **Workflow confinement.** Authorizing `RunWorkflow` on `(workflow_type, task_queue)` scopes who may
  start what. The started workflow then executes with the engine's full authority and may dispatch to
  any task queue. Task-queue scoping is an intent boundary, not a confinement boundary.
- **The gRPC worker plane's transport.** `docs/worker-plane-transport.md` (replacing `mtls-plan.md`)
  owns port 10000: PKI, certificate contents, the TLS listener, rotation, and the `SpiffeVerifier`
  that turns a peer certificate into a principal. Per
  [decision 0001](decisions/0001-worker-plane-identity.md) D4, **this document owns the shared
  substrate** — `Identity`, the `Verifier` trait, `authorize()`, the Cedar schema and policy
  loading — and therefore also owns the worker-plane *policy*: the `RegisterWorker`, `PollTask` and
  `CompleteTask` actions, `PrincipalKind::Worker`, and the workload → task-queue allowlist. Those are
  **not** in §9 and are not claimed to be; the superseded plan asserted they were "already in the
  schema" when only the entity existed, which is how a real work item came to look finished. They
  land here when the transport document lands. Until it does, port 10000 must be unreachable
  from outside the cluster — anything that reaches it performs the same mutations this plan
  authorizes, with no audit record, which makes HTTP authorization decorative in a deployment that
  exposes it. §12 logs the gRPC bind address at startup so this is visible.
- **A metrics subsystem, an alerting integration, hot policy reload, a shadow/log-only mode, and a
  policy-check CLI.** §13 and §15 explain what replaces each.

## 6. Alternatives considered

| Option | Why not first |
| --- | --- |
| **Casbin** (`model.conf` was committed at the repo root; `README.md` listed it; `mtls-plan.md` §4 committed to deriving `(sub, dom, obj, act)`) | Rejected by [decision 0001](decisions/0001-worker-plane-identity.md) D1. Lighter dependency and already the project's stated direction, but Cedar's schema validation catches policy/schema mismatches at load, which is the failure mode most likely to cause an outage here. **Consequences, all now applied:** `model.conf` deleted, `README.md` repointed at Cedar and this plan, and `mtls-plan.md` §4/§7.1's `subject` field/§8 marked void — its `usr_*` subject reservation is superseded by §7's entity-id form. |
| **OPA/Rego as an external PDP** | A network hop and a second process on every authorization decision, against a control plane whose handlers are already Redis-bound. Revisit only if policy needs to be shared with other services. |
| **A role enum in Rust** | Sufficient for the three roles in §9.3 and nothing beyond. Rejected because every rule change becomes a deploy. |
| **Gateway-only authorization** | Viable for coarse route-level rules, and worth keeping as a complement. Rejected as the primary mechanism because the resource identity for most routes is in a path parameter or body the gateway would have to re-parse. |
| **Authorization as a tower layer** | Rejected: the resource for most routes comes from a path parameter, a query string, or a parsed body, which a layer cannot see without re-parsing the request. §10 makes the chokepoint a runtime invariant instead. |

## 7. Identity

Produced only by a verifier, never from request-controlled data outside one.

- `subject` — the provider's `sub`.
- `issuer` — the issuer that verified it.
- `cedar_id` — **`"{issuer}|{subject}"`**, the Cedar entity id. `sub` alone is unique per issuer, not
  globally, so the pair is what makes a principal identifiable and an audit record truthful.
- `tenant` — from a configurable claim, defaulting to `"default"`. The scope axis is called `tenant`,
  per [decision 0001](decisions/0001-worker-plane-identity.md) D3. An earlier draft of this section
  argued for `namespace` on the grounds that it matched `IMMORTAL_NAMESPACE`; that was overruled
  because `namespace` already means the Kubernetes namespace everywhere Immortal is deployed — and
  SPIFFE's `/ns/` segment reads that way too, so the collision would land exactly where both appear.
  `IMMORTAL_NAMESPACE` and `ArchiveLogEnvelope.namespace` keep their names: they genuinely record the
  Kubernetes namespace the server ran in, not a tenancy scope, so no migration is needed or wanted.
  `AlertEventV1.tenant` is already `tenant`.
- `kind` — `User` or `Service`, from a configurable claim.
- `roles` — Immortal role names, mapped from provider claims.
- `email`, `display_name` — audit and UI only. Deliberately **not** declared in the Cedar schema, so
  they cannot be used for access.
- `expires_at` — token `exp`.

**Role mapping is strict by default.** `IMMORTAL_AUTH_ROLE_MAP` is the only path from a provider
claim to an Immortal role; unlisted provider roles are dropped, not passed through. Pass-through
would mean any token carrying a group named `admin` becomes an administrator, since providers
routinely let end users influence group claims. An empty role map in a non-`disabled` mode is a
startup warning: every principal is role-less, which is safe and useless.

Token-sourced values are self-asserted by the provider. They may appear in `permit` conditions,
never as the guard of a `forbid` (§9.4).

**Relationship to the worker plane** (accepted as [decision 0001](decisions/0001-worker-plane-identity.md)
D2, against that record's own initial recommendation to collapse the two types): `Identity` is human
and service identity on the HTTP port;
`Peer` is workload identity on the gRPC port. They are distinct types with distinct lifecycles —
`Peer` is per-stream from `TlsConnectInfo` and deliberately not re-checked per frame, which does not
fit a per-request `Verifier`. Both eventually produce a Cedar principal; neither wraps the other.

## 8. The verifier

One trait, so an operator can compile in a bespoke verifier without touching the request path, and
one shipped implementation.

```rust
async fn verify(&self, parts: &http::request::Parts) -> Result<Identity, AuthError>;
```

`&Parts` rather than a pre-extracted token: a future mTLS verifier needs connection extensions, and
no verifier may read the body — authentication must not depend on buffering a request.

**`OidcVerifier`.** JWKS fetched at startup from discovery or an explicit URL, refreshed on a timer,
retained across refresh failures, with at most one out-of-band refresh per 30 s on an unknown `kid`.
Validates `exp`/`nbf` with configurable leeway, exact `iss`, `aud` containment, and an `alg`
allowlist of asymmetric algorithms only — accepting HMAC where a JWKS publishes asymmetric keys is
the classic algorithm-confusion hole. Rejects a token whose `exp - iat` exceeds a configured maximum,
since §5 accepts no revocation and relies on short lifetimes.

**`DisabledVerifier`.** Local development only. Requires `IMMORTAL_AUTH_MODE=disabled`, warns at
startup and every 60 s, and is reported by the health endpoint. Authorization still runs against real
policy, so policy bugs surface in development.

**`StaticTokenVerifier`.** Test fixtures only; not a documented deployment mode. Tokens are compared
in constant time against a `blake3` digest.

## 9. Authorization with Cedar

### 9.1 The entity contract

Entities are built per request from data the call site already holds, plus any metadata fetch the
contract requires. There is no entity store.

**Every action declares the exact attribute set its resource entity must carry, and a handler that
cannot supply them returns an error rather than omitting them.** This is the correctness-critical
rule in this plan. The alternative — omit what the handler lacks — makes a policy's meaning depend on
which route it was reached through, since `kill_workflow` and `delete_history` hold only a
`Path<Uuid>` ([api/v1/server.rs:118](../src/api/v1/server.rs#L118),
[api/v1/server.rs:77](../src/api/v1/server.rs#L77)) while the list and detail routes already hold
full metadata.

Consequence to accept explicitly: the destructive id-only routes must fetch
`WorkflowHistoryMetadata` before authorizing. That is one Redis read on `DELETE /workflow/kill/{id}`
and `DELETE /history/{id}` — both already-destructive, non-hot paths.

Entity ids: `Immortal::User::"{issuer}|{sub}"`, `Immortal::Workflow::"{workflow_id}"`,
`Immortal::Cron::"{cron_id}"`, `Immortal::TaskQueue::"{name}"`, `Immortal::System::"{tenant}"`.

### 9.2 Action catalog

This table is the contract. §10 makes it the router's source, so it cannot drift.

| Routes | Action | Resource |
| --- | --- | --- |
| `POST /workflow/run`, `/run/workflow` | `RunWorkflow` | `Workflow` from body (`workflow_type`, `task_queue`) |
| `POST /activity/run`, `/run/activity` | `RunCall` | `TaskQueue` from body — this route dispatches a **Call**, not an activity (§11) |
| `DELETE /workflow/kill/{id}` | `KillWorkflow` | `Workflow`, metadata fetched |
| `GET /history` | `ListWorkflows` | `System`, plus a `task_queues` filter derived from the principal (§11) |
| `GET /history/{id}` | `ReadWorkflowHistory` | `Workflow`, metadata fetched |
| `DELETE /history/{id}` | `DeleteWorkflowHistory` | `Workflow`, metadata fetched |
| `GET /history/blob`, `/blob/download` | `ReadWorkflowHistory` | `Workflow` from the typed reference (§11) |
| `POST /logs`, `/logs/v2` | `ReadWorkflowLogs` | `Workflow`, `Worker`, or `TaskQueue` per variant (§11) |
| `GET /logging/metrics`, `/alerting/metrics` | `ReadMetrics` | `System` |
| `GET /alerts` | `ReadAlerts` | `System` |
| `GET /workers`, `/task-queues` | `ReadWorkers`, `ListTaskQueues` | `System` |
| `GET /workflows/{tq}`, `/activities/{tq}` | `ReadRegistry` | `TaskQueue` from the path |
| `GET /workflow-queue`, `/activity-queue`, `/running-activities`, `/running-calls` | `ReadQueueDepth` | `System` |
| `GET /crons`, `/crons/{id}` | `ReadCron` | `Cron` |
| `POST /crons` | `CreateCron` | `Cron` from body |
| `PATCH /crons/{id}`, `/{id}/status` | `UpdateCron` | `Cron` **from the body's `id`** (§11) |
| `DELETE /crons/{id}` | `DeleteCron` | `Cron` |
| socket connect | `UseEventStream` | `System` |

`/workflows/{tq}` and `/activities/{tq}` resolve a `TaskQueue` rather than `System` because the queue
is already in the path; flattening them would make queue-scoped read policy inexpressible later.

### 9.3 Roles and policies

Three roles, hierarchical: `admin in operator`, `operator in viewer`. The hierarchy is declared in
the policy directory, not in a separate config surface.

- `viewer` — every read action.
- `operator` — adds `RunWorkflow`, `RunCall`, `KillWorkflow`, and the cron mutations.
- `admin` — adds `DeleteWorkflowHistory`.

Policies carry no `tenant` condition in this version, consistent with §5 — the tenant is recorded,
not enforced. Shipped policy comments
must describe exactly what their body does; the superseded plan shipped two whose comments claimed
conditions the bodies did not implement.

### 9.4 Fail-closed semantics

Cedar skips a policy whose condition raises an evaluation error
(`cedar-policy-core::authorizer`, `ErrorHandling::Skip` sets `satisfied = false`). A skipped `permit`
denies, which is safe. **A skipped `forbid` does not prohibit** — if any `permit` matched, the request
is allowed. Three rules follow:

1. Guard every optional attribute read with `has`.
2. Prefer expressing a prohibition as an absent `permit` over a `forbid` that depends on an
   attribute.
3. A non-empty `Response::diagnostics().errors()` on an `Allow` is a **hard denial** plus an audit
   record, never a warning.

Plus a startup pass: refuse to start if any loaded `forbid` reads an attribute not guaranteed by
§9.1 at every call site of the actions it scopes.

### 9.5 The decision call

One function, one signature, used by every call site:

```rust
fn authorize(&self, identity: &Identity, action: Action, resource: &ResourceRef, source: Source)
    -> Result<(), Denied>;
```

`Action` is an enum of values. There is no extractor-based variant: the superseded plan's
`Authorized<Action::KillWorkflow, _>` used an enum variant as a type parameter, which does not
compile, and a second entry point would mean two things to keep in step.

Policies are loaded and validated against the schema at startup under `ValidationMode::Strict`; a
validation error aborts startup with the diagnostic. Reload is out of scope (§5) — restart to reload.

## 10. Wiring

**`AuthLayer`** verifies the credential, inserts `Identity` into request extensions, and 401s on
failure. It makes no authorization decision. Three constraints, stated rather than sketched, because
the superseded plan's router snippet got all three wrong:

1. It must cover `/api/*` **and** the engine.io HTTP path `/socket.io/*`, which is at the router
   root, not under `/api`. These are two distinct paths and must be layered once each — not once
   globally, which would authenticate the health routes and verify `/api` twice.
2. Health and readiness routes must be registered **after** all layers, or merged from a separate
   `Router` last. `Router::layer` wraps every route registered before the call.
3. Exactly one `CorsLayer`, built from `IMMORTAL_CORS_ORIGINS`. `AuthLayer` sits inside CORS so
   preflights are not challenged, and 401/403 responses must carry CORS headers or the browser
   surfaces an opaque error and the UI cannot tell it should re-authenticate.

**Browser credential delivery.** The UI sends the token as a header on `/api/*` and on the
Socket.IO polling upgrade via `transportOptions.polling.extraHeaders`. The handshake `auth` payload
is **not** supported: `AuthLayer` rejects before the socket exists, so a connect-time `TryData` read
is unreachable. Pure-WebSocket clients are therefore unsupported in this version.

**The completeness guarantee is structural, not tested.** `const ROUTES: &[RouteClass]` holds
`{ method, path, action: Option<Action> }` for every route, and `v1::router()` is built by folding
over it. A new route cannot exist without a classification, and `None` requires an explicit
`Unauthenticated` marker. `axum::Router` exposes no route enumeration, so a test that "walks the
router" — the superseded plan's mechanism — cannot be written, and could only have proven a route was
*classified* anyway, not that its handler authorized.

**The chokepoint is a runtime invariant.** `AuthLayer` inserts an `AuthzPending` marker; `authorize`
replaces it with `AuthzPerformed`; a response middleware converts any 2xx still carrying
`AuthzPending` into a 500 plus an audit record. A forgotten `authorize` call fails closed in
production, not just in CI.

## 11. Prerequisites

This plan cannot be implemented against the current API. These are API-shape changes, valuable with
or without authentication, and they must land first —
[http-port-prerequisites.md](http-port-prerequisites.md) owns them.

- **`BlobRef.path` is a caller-supplied Redis key** passed straight to `GET`
  ([api/v1/server.rs:142](../src/api/v1/server.rs#L142)). Replace it with a typed
  `(workflow_id, field)` reference the server resolves. Authorizing a parsed id while reading the raw
  key is a confused deputy.
- **`update_cron` discards its path id** and mutates `cron.id` from the body
  ([api/v1/cron.rs:49](../src/api/v1/cron.rs#L49)). Reject a mismatch, or the §9.2 row is a bypass.
- **`get_history` hardcodes a 100-row window with no pagination**
  ([api/v1/server.rs:234](../src/api/v1/server.rs#L234)). Post-filtering it would hand a
  narrowly-scoped principal an empty page with no signal. Add cursor pagination and push a derived
  task-queue set into the `task_queues` argument `get_all` already accepts.
- **`FetchLogs` has `Worker` and `TaskQueue` variants** that resolve to sets of workflows
  ([ws.rs:47-51](../src/ws.rs#L47)) — but only on the Socket.IO path. On the two HTTP log routes the
  `Worker` arm is commented out and `TaskQueue` is a no-op ([utils/log.rs:108](../src/utils/log.rs#L108),
  [:149](../src/utils/log.rs#L149)), and `/logs/v2` returns an empty page for either
  ([api/v1/server.rs:353](../src/api/v1/server.rs#L353)), so §17.4's "hardest resource-derivation
  problem" is dead code within this document's scope. On Socket.IO `TaskQueue` is a no-op arm and the two collide —
  `to_room_id_hashed` normalizes a `TaskQueue` request into a `Worker` one
  ([ws.rs:61](../src/ws.rs#L61)), so identical strings yield the same room. Decide whether they
  survive. If they do, a multi-target request authorizes as a conjunction over every resolved target.
- **`/activity/run` dispatches a Call, not an activity** ([api/v1/run.rs:27](../src/api/v1/run.rs#L27)).
  Rename it, or policy authors will scope by an activity name nothing matches.
- **Four cron routes return `AnyhowError`**, whose `IntoResponse` is an unconditional 500, and
  `kill_workflow` swallows errors into a 200 `Json(())`. A 403 has nowhere to go through them today.
- **`run_workflow` and `run_activity` both `println!` the whole request body** — which carries
  application payloads — and `.unwrap()` the service call.
- **Four run routes map to two handlers** — `/run/workflow` and `/workflow/run`, `/run/activity` and
  `/activity/run` ([api/v1/mod.rs:15-20](../src/api/v1/mod.rs#L15)). Every §9.2 row and every
  `ROUTES` entry would need both spellings, or one spelling goes unprotected.

## 12. Configuration

`IMMORTAL_AUTH_MODE` (`oidc` | `disabled` | `static`, **no default** — an unset value is a startup
error. This plan originally defaulted to `disabled` so phase 1 would not break existing
deployments; its review graded that a blocker, because a deployment that forgets to configure
authentication would then run unauthenticated with nothing to catch it. Not breaking existing
deployments is what the rollout phases are for, not what a default should buy. `static` is test
fixtures only and is not a deployment mode) · `IMMORTAL_AUTH_CONFIG` · `IMMORTAL_OIDC_ISSUER` · `IMMORTAL_OIDC_AUDIENCE` ·
`IMMORTAL_OIDC_JWKS_URL` · `IMMORTAL_OIDC_JWKS_REFRESH_SECS` · `IMMORTAL_OIDC_LEEWAY_SECS` ·
`IMMORTAL_OIDC_MAX_TOKEN_LIFETIME_SECS` · `IMMORTAL_AUTH_ROLE_MAP` · `IMMORTAL_AUTH_TENANT_CLAIM` ·
`IMMORTAL_POLICY_DIR` · `IMMORTAL_AUTHZ_AUDIT` (`denials` | `all`) · `IMMORTAL_CORS_ORIGINS` ·
`IMMORTAL_TLS_TERMINATED_AT_INGRESS` · `IMMORTAL_POLICY_BYPASS`.

Every variable this plan references appears in that list. The claim-mapping file needs a parser —
`toml` is not currently a dependency.

`IMMORTAL_POLICY_BYPASS` is the break-glass. It must bypass **authorization**, not authentication:
the risk being mitigated is a policy that locks out every admin, against which disabling
authentication does nothing because the same policy still evaluates. It is loudly logged, reported by
the health endpoint, and refuses to coexist with `IMMORTAL_AUTH_MODE=disabled`.

Startup refuses to proceed when: a required variable for the selected mode is missing; the policy set
fails schema validation; the §9.4 `forbid` pass fails; or the bind address is non-loopback without
`IMMORTAL_TLS_TERMINATED_AT_INGRESS=true`. Startup logs the gRPC bind address and whether auth is
enforced.

## 13. Observability

**Metrics follow the house pattern**, not a Prometheus stack: an `AuthMetrics` struct of `AtomicU64`
counters with a `Serialize` snapshot at `GET /api/v1/auth/metrics`, matching `LoggingMetrics`
([server.rs:124-183](../src/server.rs#L124)) and `AlertingMetrics`. There is no registry, exporter or
histogram support in this crate, and introducing one is its own piece of work. Counters: verification
outcomes by result, authorization decisions by action and decision, JWKS refresh outcomes, and
policy-validation failures.

**Audit records** are structured `tracing` events on an `immortal::audit` target: subject, issuer,
tenant, kind, roles, action, resource, source, policy ids, and outcome. `denials` (the default)
records denials and allowed mutations; `all` adds allowed reads. Tokens, credentials and workflow
payloads never appear. Policy ids go to the audit record, never to the response body.

Durable audit is out of scope; `tracing` to stdout is what this version provides, and a compliance
deployment needs a sink this plan does not specify. A policy-validation failure increments a counter
and logs at `error` — routing it through `src/alerting/` would require new variants in three closed
single-variant enums plus a fingerprint refactor, which belongs to that subsystem's own plan.

## 14. Files

**Created:** `src/auth/{mod,identity,verifier,oidc,layer}.rs` · `src/authz/{mod,engine,action,entity,routes}.rs` ·
`policies/00-default.cedar` · `schema.cedarschema` · `tests/auth/` · `GET /healthz`, `/readyz`,
`/api/v1/auth/metrics` handlers.

**Modified:** `src/server.rs` (module declarations, router layering, `AppState` construction, startup
checks, one `CorsLayer`, `SocketIo::builder().with_state` for the policy engine) · `src/state/mod.rs`
(drop `pub_key`, add the policy engine and verifier, drop the vestigial
`without_validation_arguments`) · `src/error/mod.rs` (`Unauthenticated`, `InvalidCredential`,
`Forbidden`; note `AppError::Error`'s body has no `type` field, so the new variants define their own
shape) · `src/api/v1/{mod,run,server,cron}.rs` (build from `ROUTES`; convert handlers to
`Result<_, AppError>`) · `src/ws.rs` (connect middleware) · `README.md` (remove the `jwt.pem` step,
amend the Casbin todo) · `Cargo.toml` (deps, and a `[dev-dependencies]` section, which does not exist
yet).

**Already applied on sign-off of [decision 0001](decisions/0001-worker-plane-identity.md)**, so not
work this plan still carries: `model.conf` deleted; `README.md` repointed at Cedar and this plan, and
its `jwt.pem` section corrected; `mtls-plan.md` given a status banner marking §4, §7.1's `subject`
field and §8 void; `auth-authz-plan.md` marked superseded.

**Deleted:** `src/middleware/` · `jwt.pem` and its `.gitignore` entry · the three
Socket.IO echo handlers `message`, `message-with-ack`, `history-notifications`
([ws.rs:470](../src/ws.rs#L470), [ws.rs:475](../src/ws.rs#L475), [ws.rs:528](../src/ws.rs#L528)) —
they take arbitrary data and echo it, and deleting them is cleaner than classifying them.

**Dependencies:** `cedar-policy` 4.15, `jsonwebtoken` 12, a JWKS fetcher, and `toml` are genuinely
new. `arc-swap`, `async-trait`, `ipnet`, `subtle` and `reqwest` are **already in `Cargo.lock`** —
`rust-s3`'s HTTP client *is* `reqwest 0.12.24`, and it already carries `native-tls`, so specifying
`rustls-tls` only is not achievable (Cargo unions features); state which stack the JWKS client uses.
Dev-dependencies: a key generator, a JWKS HTTP stub, and `tower`'s `util` feature for `oneshot`.

## 15. Testing

- **Fixtures generated, never checked in** — keys that expire make CI fail on a date.
- **Verifier units:** expired, not-yet-valid, wrong audience, wrong issuer, `alg: none`,
  HMAC-signed-with-the-public-key, unknown `kid`, over-long lifetime, malformed. Algorithm confusion
  gets its own test.
- **Claim mapping:** table-driven over real-shaped claim sets from several providers, asserting
  identical `Identity` output. This is the evidence for provider portability — nothing else is.
- **Policy:** a (role, action, resource) matrix against the shipped policies. Plus the §9.4 tests: a
  `forbid` whose guard errors must deny, and `diagnostics().errors()` on an `Allow` must deny.
- **Integration:** one request per §9.2 row, asserting 401 unauthenticated, 403 under-privileged,
  2xx authorized. **Harness note:** `AppState` construction currently requires a live Redis *and* a
  working kubeconfig via `KubeClient::try_default()` ([server.rs:1609](../src/server.rs#L1609)), so
  this needs an `AppState` test constructor or a seam that lets `api::router()` be built in isolation.
  That refactor is part of this work, not an assumption.
- **Chokepoint:** a route whose handler omits `authorize` must return 500, not 2xx.
- **Structural:** every `ROUTES` entry has an action or an explicit `Unauthenticated` marker.

## 16. Rollout

| Phase | Change | Gate to next | Rollback |
| --- | --- | --- | --- |
| 1 | §11 prerequisites | Existing suite green; no API consumer broken | Revert; independent of auth |
| 2 | Scaffolding, `ROUTES`-built router, health endpoints, `jwt.pem`/`middleware` removal. `IMMORTAL_AUTH_MODE` must be set explicitly — see §12 | Server boots with `IMMORTAL_AUTH_MODE` set; chokepoint test green | Revert |
| 3 | `OidcVerifier` enabled; UI sends tokens | Every known caller authenticating; verification-failure counter flat | `IMMORTAL_AUTH_MODE=disabled` |
| 4 | Enforce authorization on `/api/*` with a wildcard `permit` and `IMMORTAL_AUTHZ_AUDIT=all` | A full business week of audit showing every principal and action, with no denial that should have been an allow | `IMMORTAL_POLICY_BYPASS` |
| 5 | Replace the wildcard with the §9.3 policies | 403 rate at steady state at or near zero; break-glass rehearsed once | Restore the wildcard policy |
| 6 | Socket.IO connect authentication and `UseEventStream` | UI reconnects cleanly; no token-expiry churn | Revert the connect middleware |

Phase 4 replaces the superseded plan's shadow mode. A wildcard `permit` plus `audit=all` gives
identical observability through the real decision path, with no second code path, no synthetic
anonymous identity, and nothing that violates §7's "produced only by a verifier" invariant.

Phase 3 depends on the UI obtaining a token (§17). Phases 1–2 do not, and are worth landing
regardless.

## 17. Decisions to confirm before implementation

1. **Does the UI have, or can it get, an OIDC client?** This gates phases 3–6. If not, the only
   callers that can authenticate are machine clients, and the plan stops after phase 2.
2. **Which provider, and does it issue an `aud` Immortal can pin?**
3. **Where does the policy directory come from** — baked into the image, a mounted ConfigMap, or
   fetched? §5 excludes reload, so this only needs to be a deploy-time answer, but it must be an
   answer before the loader is written.
4. **Do `FetchLogs::Worker` and `TaskQueue` survive** (§11)? Deleting them removes the hardest
   resource-derivation problem in the catalog.
5. **Is ingress TLS actually terminated today** for port 3001? §12's startup check will refuse to
   boot if the answer is no and the bind is non-loopback.
6. **What actually reaches ports 3001, 10000 and 6669 under the production manifests, and from
   where?** Carried over as D7 from [decision 0001](decisions/0001-worker-plane-identity.md), which
   leaves it open and calls it the highest-leverage unassigned item in the repo. It is a fact about
   the deployment, not a design choice, it needs no code, and it decides whether this plan or the
   worker-plane transport goes first. Three separate plans have now asked it independently.

## 18. Recommended first slice

Prove the whole path on one route before touching breadth. After §11 lands:

1. `Identity` and `StaticTokenVerifier`.
2. `AuthLayer` on `/api/*` only, 401 on a missing or bad credential.
3. `PolicyEngine`: schema, the §9.3 policies, strict validation at startup, the §9.4 `forbid` pass.
4. `ROUTES` with every route classified, and `v1::router()` folded from it.
5. `authorize` wired into exactly one handler — `DELETE /api/v1/workflow/kill/{id}`, the clearest
   privileged mutation and a single path parameter.
6. The `AuthzPending` chokepoint, with a deliberately unauthorized route proving it returns 500.
7. One integration test: 401 without a token, 403 as `viewer`, 2xx as `operator`.

That exercises config, layering, extensions, entity construction with a metadata fetch, Cedar
evaluation, the chokepoint, audit, and error mapping — without OIDC, Socket.IO, or the fan-out. The
remaining 28 routes then land as mechanical, independently reviewable units.
