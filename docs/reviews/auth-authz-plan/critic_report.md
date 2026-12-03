# Stage 7 — Critic Review

**Target:** `docs/auth-authz-plan.md` (FeatureRange = 1..End)
**Reviewers:** `egm-design`, `egm-structural`, `egm-style` (Goldfish, zero-context, run in parallel)
**Standard:** `resources/document_standards/feature-spec-standard.md` (design, structural)
**Verdict:** does not pass — all three reviewers independently

Findings are deduplicated across the three reviewers; the originating reviewer is noted in brackets.

## Orchestrator verification note

**One claim is wrong.** `egm-design` N1 states `src/middleware/mod.rs` "does not exist (no
`middleware` module in the repo) — it is not 'an empty file'". The file **does** exist and is 0
bytes (`ls -la src/middleware/` → `-rw-r--r-- 0 mod.rs`). The reviewer conflated "the module is
never declared" with "the file is absent". The accurate statement, which `egm-zoom-out` got right,
is that the file exists, is empty, and `mod middleware` appears nowhere — so it is not compiled.
Everything else in N1 (no health endpoint anywhere; namespace is `/api`; `pub_key` loaded but
unread) is correct.

Verified correct on spot-check: principle 7 is "Deny-by-default" and principle 5 is "Fail closed",
so §10.1's "matches §4.5" cites the wrong principle; the §11.1 sketch contains both `.layer(cors)`
and `.layer(CorsLayer::permissive())`, reproducing the duplication its own prose condemns, with no
`IMMORTAL_CORS_ORIGINS`; the `src/authz/` code span wraps mid-span and renders as the nonexistent
path `src/authz/ coverage.rs`; `src/api/v1/mod.rs` has **29** `.route()` registrations, not the 26
two reviewers assumed; `get_history` hardcodes `Some(100)` limit and `None` offset with no
pagination; `kill_workflow` returns `Json(())` on both the `Ok` and `Err` arms; the §10.5 policy
comments claim conditions their bodies do not implement; the starter policy set spans ~50 lines, not
"ten"; RFC 8693 is Token Exchange, not the space-delimited `scope` definition (RFC 6749 §3.3).

## Blockers

### C1. Cedar `forbid` policies fail open, and the document asserts the opposite twice
[design B1; corroborated by style M16, Stage 6 #26]

Already recorded in the Stage 6 report with the authorizer source. The design reviewer adds the part
that makes it worse: the failure is **route-dependent**. Whether `Workflow.status` is present depends
on which handler the request arrived through, so `forbid (…) when { resource.status == "Completed" }`
is inert on `kill_workflow` (which has only a `Uuid`) and active on the detail route. The same policy
text means different things at different call sites — a hidden per-route truncation of the policy
engine's input.

Recommendation: make the entity slice **total** per action. Define, as part of the §10.4 contract, the
exact attribute set each action's resource must carry; a handler that cannot supply them returns an
error, never an omission. Add a startup pass that refuses to start if any `forbid` reads an attribute
not guaranteed at every call site of the actions it scopes. At minimum treat a non-empty
`diagnostics().errors()` on an `Allow` as a hard denial plus an alert, not a `warn`.

### C2. `role_map` defaults to `strict = false`, so any token bearing a group named `admin` becomes an administrator
[design B3]

§7.1 ships `strict = false` with "Unlisted roles pass through verbatim", and §10.5 grants everything
to `Immortal::Role::"admin"`. So any token from any configured issuer carrying a group literally named
`admin` in any `roles_claims` path is a full administrator without the operator ever writing that name
down. Many IdPs let end users influence group claims (self-service groups in Entra/Keycloak, a
`profile`-scope `groups` claim, SCIM fields, Firebase custom claims). This is the exact inverse of
§4.5 and §2's "Fail closed on every misconfiguration that would otherwise widen access" — here the
default *is* the misconfiguration.

Recommendation: invert the default to `strict = true` with pass-through off, making the role map the
only path from provider claim to Immortal role. Warn at startup on an empty role map in a non-`disabled`
mode. State explicitly that token-sourced attributes are self-asserted by the IdP and must not appear
in `forbid` conditions.

### C3. TLS for the authenticated surface is never mentioned — in goals, non-goals, risks, or failure modes
[structural B3]

The plan adds bearer-token authentication to a listener `mtls-plan.md` §2.1 documents as plaintext
`0.0.0.0:3001` (confirmed: `src/server.rs:1697` binds `0.0.0.0:3001`). A bearer credential on a
plaintext listener is a replayable secret on the wire, and this is the largest security implication of
the change. TLS appears twice in the document, both about mTLS as a *future verifier*; `rustls-tls` in
§20 is outbound JWKS fetching. `mtls-plan.md` §17 explicitly hands the requirement to this plan:
"That port needs, separately: 1. Ingress-terminated TLS (one-way)."

Recommendation: add a §3 non-goal ("TLS termination — assumed at ingress"), a §16 row, and a startup
check, mirroring the §14 treatment of the gRPC port, which does this correctly.

### C4. The Cedar principal id is `subject` alone, which collides across issuers
[design B2]

`Identity::subject` is documented as "provider-scoped" and then used unmodified as the Cedar `User`
entity id, while §8.1 explicitly supports multiple issuers. `sub` is unique per issuer, not globally.
Two principals from two accepted issuers sharing a `sub` — trivial when one is a corporate IdP and the
other a test or self-service IdP, and values like `1`, `admin` or an email are common — become the
**same** Cedar entity, so any policy written against a concrete subject and every audit record names
the wrong human.

Recommendation: entity id must be `issuer + "|" + sub` or a stable hash of the pair, with `subject`
and `issuer` retained as separate attributes for display. State it in §7 and in §15's audit schema.

### C5. The Socket.IO authentication path is internally contradictory
[design B4; corroborated by structural nit 8, style B5, Stage 6 #5/#6]

Three defects in one mechanism:

1. **The handshake-`auth` fallback cannot exist as designed.** `AuthLayer` short-circuits with 401 when
   no credential is present. For a pure-WebSocket client the handshake `auth` payload travels inside
   the engine.io CONNECT packet — *after* the upgrade. The layer sees no header, 401s, and the socket
   never exists, so `TryData<T>` in the connect middleware is unreachable. §12.1's "header first,
   handshake `auth` as fallback" and §19 step 4 are mutually exclusive with the layer's stated
   behaviour.
2. **`/healthz` ends up behind auth.** It is registered before the outer `.layer(…AuthLayer…)`, and
   `Router::layer` wraps every route registered so far — so the endpoint that is supposed to report
   `auth: "disabled"` requires auth, contradicting §11.1's own sentence that health endpoints are
   mounted outside it. `/api/*` is also authenticated twice, invalidating §17's one-signature-check
   cost model.
3. **Namespace mismatch.** §12.1 writes `io.ns("/", …)`; the codebase registers `io.ns("/api", …)`, so
   the plan's wiring would add a second namespace and leave the real one untouched.

Recommendation: register health routes after the outer layers (or merge a separate `Router` last), one
`AuthLayer` per path, the socket.io path handled explicitly with its fail-closed argument re-made, and
the namespace corrected to `/api`.

### C6. Broadcast rooms re-derive RBAC inside an ABAC design, and the room key is a 64-bit non-cryptographic hash
[design B5; corroborated by style M14, Stage 6 #10]

§10.1 justifies Cedar on attribute- and relationship-awareness; §12.3 then collapses fan-out
authorization into room membership keyed by role set or task queue. Any policy that is not a pure
function of those two breaks it — including §10.5's own `team_ids` example, a `department` condition, a
`kind == "Service"` condition, or anything time-dependent. Two principals with identical roles and
different `team_ids` share a room and one receives the other's notifications.

The stated fallback is triggered by the **notification's** scope being unresolvable, not by the
**principal's** policy being inexpressible as a room — so the actual failure mode is invisible to the
fallback condition. Room membership is also computed once at connect, so a policy reload leaves it
stale in whichever direction is unsafe.

Separately: room ids are `format!("logs:{}", DefaultHasher-of-JSON)` (`src/ws.rs:34-72`) — a 64-bit
non-cryptographic hash of attacker-controlled strings. Today a collision is a curiosity; under §12.2
room identity becomes the authorization boundary for log delivery, and a collision between two
differently-scoped subscriptions is a cross-scope leak with no check behind it.

Recommendation: authorize per socket per notification (§17's own numbers say this is affordable) and
keep rooms purely as an optimisation validated against the per-socket decision; or prove at startup
that no loaded policy over `ReadWorkflow` reads anything outside the room key, and refuse to start
otherwise — stating that as a constraint on what operators may write. Either way, switch the room key
to a blake3 digest (already a dependency) before rooms become a security boundary.

### C7. `/history/blob` is a confused deputy over an arbitrary Redis key
[design B6; corroborated by zoom-out M8, Stage 6 #29]

`BlobRef { path, encode }`'s `path` **is** the Redis key, passed straight to `get_blob_raw` →
`con.get(key)`. There is no workflow id in the request to derive a resource from, and nothing
constrains the key to the history keyspace. So the §10.4 row is not implementable without an API
change; and parsing a workflow id out of the key by convention while reading the raw client-supplied
key is a textbook confused deputy — authorize against workflow A's prefix, read key B.

Recommendation: a blocking step-3 prerequisite, not an authz detail. Change the parameter to
`(workflow_id, logical_field)` and construct the key server-side, or validate `path` against a
whitelist of key templates and derive the id from the *validated* parse.

### C8. Worker- and task-queue-scoped log reads bypass task-queue scoping entirely
[design B7; corroborated by zoom-out M7, Stage 6 #11]

`LogFilter.fetch_type` is `FetchLogs::{Workflow, Worker(Vec<String>), TaskQueue(Vec<String>)}`, and
`FetchLogs::Worker` resolves to every workflow that worker has run via `get_workflows(Some(1000), …)`.
The plan authorizes this as one `ReadWorkflowLogs` on one `Workflow` — a resource that does not exist
for that request. This is the cheapest bypass of the whole scoping story: a principal authorized for
workflow X re-issues the same endpoint with `fetch_type: Worker([...])` and reads everything that
worker touched.

Recommendation: add `Worker` and `TaskQueue` resources and actions, and specify that a multi-target
log request is authorized as a conjunction over every resolved target, or rejected. Decide whether
v1's non-`Workflow` variants are retained at all — `get_logs_v2` already early-returns empty for them.

### C9. Refusing to start when JWKS is unreachable takes down the worker data plane
[design B8]

§16's "refuse to start in `oidc` mode" rests on "starting without verifiable keys means rejecting every
request anyway". That premise is false for this product: the gRPC worker plane requires no
authentication in this version and is the *data plane* — registration, dispatch, completion,
heartbeats, orphan adoption. An IdP outage coinciding with any pod restart, node drain or OOM-kill
would stop workflow execution entirely and prevent re-adoption of in-flight work. The control plane
being down is an inconvenience; the data plane being down is an incident.

Recommendation: start the process, serve gRPC, and return 503 with a distinct audit reason and a loud
alert on `/api/*` and socket connects until the first successful JWKS fetch. Report it in the health
payload. This also removes the startup-ordering coupling between Immortal and the IdP on cluster
bring-up.

### C10. The mandatory Alternatives section is absent, and the repository already holds a different answer
[structural B1 + B2, design B9; corroborated by zoom-out B1/B2, style M2]

The standard fails a spec that "proposes a single path without proving that other viable designs were
considered and rejected". There is no alternatives section at any level. §10.1 compares Cedar only
against "a role enum or a hand-rolled matcher" — not Casbin (despite `model.conf` in the repo root),
not OPA/Rego, not OpenFGA or SpiceDB, not gateway-only authorization. `mtls-plan.md` §6.2 carries an
explicit `Alternatives considered:` table with a "Why not first" column; that is the house pattern.

The cross-document collision is recorded in full in the Stage 5 report. The design reviewer adds that
§14's claim an mTLS `SpiffeVerifier` "fits the trait without touching the request path" is
unsupported: `mtls-plan.md` §7.2 specifies a tower layer on the tonic stack producing `Peer` from
`TlsConnectInfo`, captured once per stream and deliberately **not** re-checked per frame — a different
lifecycle from `Verifier::verify(&Parts) -> Identity`.

## Major

- **C11. The coverage test cannot establish the property §2 claims.** [design M1, structural M16] It proves a route was *classified*, not that the handler calls `require`, with the table's action, on the right resource, before the side effect. Adding a table row and forgetting the handler line passes CI — precisely the "realistic failure" §11.4 claims to catch. Recommendation: make it fail-closed at runtime — `AuthLayer` inserts an `AuthzPending` marker, `require` replaces it with `AuthzPerformed`, and a response middleware turns any 2xx still carrying `AuthzPending` into a 500 plus an alert. The CI test then only catches it earlier.
- **C12. `logs:unsubscribe` is a cross-principal availability attack, and §12.2's rationale is wrong.** [design M2, Stage 6 #28] The handler derives `job_id` from the client request and calls `dec_and_maybe_stop`, decrementing a process-wide refcount and cancelling the shared producer task at zero, with no check this socket ever subscribed. Any principal can silence the live log stream for every other subscriber of that room. Also `on_disconnect` decrements `history-update` once per entry in the socket's job set. Recommendation: gate on membership in this socket's own `by_socket` set and make the refcount per-socket-per-room. Correct the rationale: every event that mutates shared state is an access path, not only the ones that read data.
- **C13. `ChainVerifier`'s short-circuit rule breaks the use case it exists for.** [design M3, Stage 6 #12] With chain `[oidc, static]`, a CI client's opaque 32-byte token is an unparseable JWT to the OIDC verifier → `Invalid` → short-circuit → the static verifier is never reached. Recommendation: make membership *selective* — each verifier declares a cheap applicability predicate, exactly one may claim a credential, `Invalid` from the claimant is final, and two claimants is a startup error.
- **C14. The break-glass does not break the glass for the risk it is attached to.** [design M4, structural M9, style B2] The risk is "a wrong policy can deny everyone including admins"; the remedy bypasses *authentication* while §8.4 keeps real policy evaluating. A `forbid` with no `unless`, or a tenant mismatch against an identity carrying no tenant, still denies. Recommendation: add a real policy break-glass — a loudly-logged, health-reported `IMMORTAL_POLICY_MODE=bypass`. Cedar's forbid-wins semantics make a bootstrap `permit` impossible, so bypass is the honest answer.
- **C15. The "observe" phase cannot produce the policy set it exists to produce.** [design M5] Nothing sends credentials until step 4, and §22 Q1 admits the UI may have no OIDC client. So the audit log records "no credential" for essentially every request — route coverage, yes; *principals*, no. Recommendation: make client token work step 0 and mark §22 Q1 a gate on the whole plan. Also: step 3's per-route allowlist is a permanent, auditless mechanism for disabling authorization on a named route — if it ships it must be health-reported and alerted like `disabled` mode.
- **C16. The `System` entity collapses every operational read, making queue-scoped reads inexpressible.** [design M6] Seven routes map to one deployment-wide resource whose only attribute is `tenant`. `get_workers` returns every worker with task queues, capacities and the full registered-workflow and activity schema maps; `get_task_queues` returns every queue; and `/workflows/{task_queue}` discards a queue that is right there in the path. So §10.5's flagship "a team may operate only the task queues it owns" scopes mutation while leaving full discovery of every other team's queues, workers and argument schemas open. Recommendation: resolve a `TaskQueue` resource (the entity exists and no action uses it) for the queue-scoped routes, and filter result rows as `GET /history` does.
- **C17. The per-row history filter is silently wrong against the actual handler.** [design M7] `get_history` hardcodes `Some(100)` / `None` with no pagination and no client control. Post-filtering a fixed 100-row newest-first window means a principal scoped to one quiet task queue sees an **empty** list while its workflows sit just outside the window, with no way to page and no signal that filtering occurred. The deeper unstated cost: once authorization is attribute-based it cannot be pushed into the Redis query, so every list surface must over-fetch-and-filter or translate policy into a predicate (Cedar partial evaluation, unmentioned). Recommendation: derive an allowed task-queue set per principal and pass it into the `task_queues` argument `get_all` already accepts; add cursor pagination as a prerequisite; state what the response says about filtered rows.
- **C18. `RunWorkflow` is transitive authority, and the gRPC gap makes REST authorization decorative.** [design M12] Authorizing `RunWorkflow` on `(name, task_queue)` scopes who may start what, but the started workflow executes with the engine's full authority and its code dispatches activities, calls and child workflows to any queue. Task-queue scoping is an *intent* boundary, not a confinement boundary, and §10.5's example reads as if it were the latter. And because `start_workflow`, `completed_workflow` and `completed_activity` are reachable unauthenticated on port 10000, anything with network access performs the exact mutations REST now authorizes — without an audit record. Recommendation: say that in §21 in those words; refuse to start if the gRPC listener binds non-loopback without an explicit acknowledgement env var (it is hardcoded `0.0.0.0:10000` today); add a §3 non-goal that workflow code is not confined by the authorization of the principal that started it.
- **C19. `ForwardedHeaderVerifier`'s guards miss the realistic attack.** [design M9] In Kubernetes the immediate peer is routinely kube-proxy or the ingress pod, so operators will widen `trusted_proxies` to the pod CIDR — at which point every pod is a trusted proxy and only the shared secret remains. And nothing requires the proxy to **strip** inbound identity headers; a proxy that sets `X-Forwarded-Groups` without clearing a client-supplied one lets an authenticated user append `immortal-admins` and self-promote with both guards satisfied. Recommendation: state the strip requirement as a hard constraint on par with §14's gRPC isolation, log the trusted header names at startup, and prefer a signed assertion from the proxy over raw headers.
- **C20. Introspection mode puts a blocking IdP round-trip on the hot path with no negative cache.** [design M10] Negatives uncached plus rate limiting as an explicit non-goal means each unauthenticated request becomes one RFC 7662 POST — amplification against the IdP and a blocking call inside `AuthLayer`. §17's "No I/O in steady state" and §2's latency goal are both false in this mode, and §17 never mentions introspection. Recommendation: cache negatives too (a token does not become valid), bound the cache, add a concurrency cap and circuit breaker, decide the trip behaviour, and give introspection its own §16 and §17 rows.
- **C21. Connection identity is frozen, and §12.4's expiry check is inert for two verifiers.** [design M11] `expires_at` is `Option` and "when known" — the forwarded-header and static verifiers have no expiry, so the sweep never fires and those sockets live until restart. For *all* verifiers only expiry is re-checked: roles, tenant and attributes are captured at handshake, so a user removed from a group keeps that access for the life of the connection. Recommendation: a mandatory connection-identity TTL independent of token `exp`, defaulting short; state the worst-case group-change staleness window in §21.
- **C22. The alerting integration requires extending four closed enums, scoped nowhere.** [design M13, zoom-out M4, Stage 6 #22] Confirmed: one variant each in `AlertEventKind`, `AlertSource`, `AlertResource`, `AlertSeverity`, with per-kind rule keys. A policy-reload failure has no workflow or activity. Recommendation: scope it in §19, or downgrade §10.6/§16 to a counter plus `tracing::error!` and note the integration as contingent on the alerting plan landing a non-activity resource kind.
- **C23. The one decision point has four names and signatures.** [structural M12, Stage 6 #1, style M8] §1 "one function `authorize()`"; §4.2 four-argument `authorize`; §10.7 one-argument `PolicyEngine::authorize`; §11.3/§12.1 `require` taking `&Caller` in one place and `&Identity` in another; plus the `Authorized<…>` extractor as a fourth entry point. And `Action::KillWorkflow` is a type parameter in one snippet and a value in the next — as written the first does not compile, and the only type-level safety mechanism in the plan is sketched in code that cannot build. `Authorized` also needs `PolicyEngine` from state while §11.1's `AppState` is left unchanged.
- **C24. Default tenant scoping is described three incompatible ways and leaks in two of three policies.** [style B4, structural M3] §10.5's admin permit uses `resource.tenant == principal.tenant`; §13 claims the default policies use `resource in principal.tenant` (a different Cedar expression); and the operator and viewer permits have **no tenant condition at all**. §13's load-bearing claim that cross-tenant requests are denied is false for two of three shipped permits.
- **C25. `tenant` is a third tenancy concept beside two that exist.** [design M8, style M1] §13 misses `IMMORTAL_NAMESPACE`, which already exists and is written into every archived log envelope, and `mtls-plan.md` treats `namespace` as *the* authorization domain fed to casbin as `dom`. So §2's goal of making multi-tenancy "a keyspace migration rather than an authorization redesign" risks delivering the opposite. Recommendation: pick one word and one source of truth before any policy is written.
- **C26. §9 is not the configuration surface.** [structural M19/M20, Stage 6 #23] Defined outside it: `IMMORTAL_TENANT_MODE`, `IMMORTAL_CORS_ORIGINS`, the enforcement/log-only toggle (no `IMMORTAL_AUTH_MODE` value expresses it), and the route allowlist. Undefined anywhere: the `Role` hierarchy input (specified three ways and located nowhere), the introspection endpoint and credentials, and the `chain` member list. `mtls-plan.md` §14 is the house pattern — one table, every variable, with an "Applies to" column.
- **C27. §7's "never used for access" is retracted by §10.2.** [structural M13, style M10] `email` is declared `"email"?: String` on the `User` entity, which by construction makes it available to policy. Either drop it from the schema or retract the guarantee.
- **C28. Unsupported performance numbers with the ordering inverted.** [style M4, structural, design N7] "~20–60 µs for RS256, ~15 µs for ES256" — RSA verification with e=65537 is one small-exponent modular exponentiation; ECDSA P-256 verification needs two scalar multiplications, so RSA verify is normally *faster*. These look like signing costs, where the ordering does flip. "Single-digit microseconds" for Cedar is asserted twice with no source and an undefined policy-set size, and §17's budget omits the two `AuthLayer` traversals, the 100 per-row entity constructions and schema-validated `Request::new` builds on the history list, per-notification fan-out, and introspection entirely. The siblings cite `file.rs:line` for every behavioural claim.
- **C29. §2's absolutes are retracted by the body.** [style M3/M4, structural M15] "Add no measurable latency" is contradicted by §17's own "needs watching" path; "any identity provider" is asserted and then claimed as *proven* by a four-provider test, while §21 concedes "provider claim shapes vary more than documentation suggests"; "so a new route cannot silently ship unprotected" describes a chokepoint §6 declines to build.
- **C30. §5, §22 and the missing sections.** [structural M14/M17/M21/M23, style M19/M23] §5 "Decisions recorded" is pure duplication sitting in citation chains it adds nothing to. §22 Q2 and Q4 are decided in the body — Q4 even cites §11.5, which says "is resolved". There is no "What exists today" section (current-state facts are scattered across six sections) and no "Recommended first slice", both of which the two comparable siblings carry; §19 step 1 being "where most of the code is" is the opposite of a slice.
- **C31. Deliverables that appear only inside a risk bullet.** [structural M18, style M18, design M4] `immortal policy check` is a new CLI binary load-bearing for the first-listed risk, absent from §18, §19 and §20; the crate declares only `server` and `worker` bins. The health endpoint is the same shape of problem — §4.6, §8, §11.1 and §16 all depend on one and none exists.
- **C32. §10.5's policy comments claim conditions their bodies do not implement.** [style B1, design N4] "never for a running workflow" with no `status` condition; "read-only outside business hours and never interactive" with a body that only forbids `socketio`. These ship as `policies/00-default.cedar` and are the illustration of what Cedar unlocks, so readers will copy them.

## Nits

- §11.1's sketch reproduces the duplicated CORS it condemns, and §11.1 ("as part of this change") and §19 step 5 ("Tighten") disagree on when the CORS work lands — the wrong order on the document's own reasoning. [structural M10/M11]
- CORS/401 layer ordering is load-bearing and unstated: `AuthLayer` must sit inside CORS or preflights 401, and 401/403 responses must carry CORS headers or the browser surfaces an opaque error and the UI cannot detect it should re-authenticate. [design N3]
- §10.1 cites §4.5 for deny-by-default; that is principle 7. The `§4.n` convention addresses list items, not headings, and is never declared. [structural M6]
- "ten-line starter policy set" for a ~50-line artifact; the 5x understatement carries the entire Cedar cost/benefit argument. [style M20, structural M5]
- RFC 8693 is Token Exchange; space-delimited `scope` is RFC 6749 §3.3. [style M21, Stage 6 #38]
- Broken code span renders `src/authz/ coverage.rs`. [structural M24]
- `§7.1` names the config file `immortal-auth.toml`; `§9` defaults to `/etc/immortal/auth.toml`. [both]
- §6's diagram omits `chain`, and mixes ASCII with Unicode box-drawing where both siblings are uniformly ASCII. [structural nit 2, style]
- §15 calls the field `policy_ids`; §10.7's `Denied` calls the same data `reasons`. [structural nit 3]
- `department` and `team_ids` — illustrative operator attributes — are hardcoded into the "shipped default" schema, so adding a third requires editing a shipped file, cutting against "mapping is configuration, not code". [structural nit 4]
- `Identity::scopes` has no documented consumer anywhere. [structural nit 7]
- §11.4's `Unauthenticated` classification is unreachable: `/healthz` is mounted outside `/api`, and the test walks `api::router()`. [structural nit 8]
- §3's heading lacks the siblings' "for the first version", mixing permanent exclusions with deferred ones. [both]
- `IMMORTAL_AUTHZ_AUDIT=off` would violate §2's "every denial" goal and is never discussed. [structural nit 13]
- §19 has no gate between phases; `mtls-plan.md` §13 pairs every phase with a risk and a numeric gate. [structural nit 14]
- Policy reload does blocking file I/O plus strict validation on a runtime worker thread every 30 s; use `spawn_blocking`, and note §22 Q5 makes this genuinely I/O-bound. [design N6]
- No ceiling on token lifetime — a provider issuing 30-day access tokens satisfies every §8.1 check while §12.4 rests on short lifetimes. [design N8]
- Audit durability unaddressed: §15 routes records to `tracing`, which for the compliance deployment it invokes is not an audit log, and no counter exists for dropped audit events. [design N9]
- `run_activity` dispatches a **Call**, not an Activity, so policy authors scoping by activity name write rules that never match. [design N10, zoom-out M9]
- `kill_workflow` swallows errors into a 200 `Json(())`, and `get_blob_ref`/`download_blob_ref`/`get_history` all `.unwrap()` on Redis — a `Forbidden` has nowhere to go through those handlers today. [design N11]
- `run_activity` carries the identical payload `println!` + `.unwrap()`; only `run_workflow` is named. [all three]
- Style: a long hedging/absolutes inventory worth one editing pass — "cannot"/"never"/"exactly one"/"only" at ~20 sites, each to be checked against its mechanism; agentless constructions where the actor matters; and colloquialisms ("not at 3 a.m.", "once there is something to steal", "wide open") absent from both siblings.

## What the reviewers agreed to preserve

The verify-never-issue principle and the no-credential-store non-goals; `&Parts` rather than a
pre-extracted token, with the no-body-buffering rule; the `alg` allowlist with explicit HMAC-in-JWKS
rejection and a dedicated algorithm-confusion test; keeping JWKS keys across refresh failures with a
bounded unknown-`kid` refresh; `AttrValue` instead of raw JSON into Cedar; fingerprint-gated reload
with last-good retention and no permissive fallback; `ArcSwap` on the read path; policy ids in the
audit record but not the response body; identifying broadcast fan-out as an access path at all; the
claim-mapping test matrix as the actual evidence for the portability claim; sequential H2 numbering
with balanced fences and front matter matching the siblings; and the §10.4 HTTP table, which all three
reviewers independently verified as complete against every route registration.
