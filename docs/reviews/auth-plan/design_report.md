# Design Review — `docs/auth-plan.md`

**Rubric:** architecture and design. **Verdict: not implementable as written.** 11 blockers.

The document is a large improvement on what it supersedes, and several things are right that are
usually wrong (no credential store, the `issuer|sub` entity id, strict role mapping, §11 naming the
API defects that block the work, §9.2 genuinely covering all 29 registrations). But its **two
load-bearing novel mechanisms** — §10's `AuthzPending` chokepoint and §9.1/§9.4's attribute contract
— do not hold as described, and §16 has a phase that bricks the API and a phase whose gate cannot
fail.

> Reviewer note: this rubric's adapter had no write tool; the orchestrator transcribed the report.
> **[verified]** marks claims the orchestrator independently re-checked. Cedar crate claims were
> marked unverified by the reviewer; the orchestrator has since verified them against
> `cedar-policy-core 4.15.0` source and annotates them below.

## ⬤🔴 Blockers

### B1 — the chokepoint converts the *response*, not the *side effect*. "Fails closed" is false.

§10 claims "A forgotten `authorize` call fails closed in production." A response middleware runs
**after** the handler returned. On `DELETE /workflow/kill/{id}` the handler has already called
`kill_workflow` (`src/api/v1/server.rs:118-133`) before any middleware sees the response. **The
workflow is already dead.** The caller gets a 500, indistinguishable from a transient fault, so a
well-behaved client **retries** — running the same unauthorized mutation again. Same for
`delete_history`, which also writes `ARCHIVE_DELETE_PENDING_KEY` and deletes S3 objects first.

This is a post-hoc detector, not a fail-closed invariant. Either rename it honestly, or move
enforcement earlier. The only designs that genuinely fail closed before the effect: a single service
seam requiring a proof-of-authorization token minted by `authorize`, or a typestate on the handler's
state handle. The first is cheap here because every mutation funnels through
`state.immortal_service`.

### B2 — the marker records *that a call happened*, not *what was decided*. `let _ =` defeats it.

§9.5 returns `Result<(), Denied>`; §10 says `authorize` "replaces it with `AuthzPerformed`" — so the
marker flips on **call**, independent of outcome. `let _ = authorize(&id, Action::DeleteWorkflowHistory, &r, src);`
compiles (`#[must_use]` on `Result` is a warning, and `let _` silences it), flips the marker, and
returns 2xx. **An unauthorized delete returns 200.** Worse under §11's conjunction rule: a loop that
authorizes target 1 and fails target 2 has already flipped the marker.

**Fix:** the marker must carry the decision (`Allowed{action, resource}` / `Denied`), and the
middleware must require `Allowed` for a 2xx, not merely "not Pending".

### B3 — §10 and §9.5 are mutually unimplementable: `authorize` cannot reach request extensions

§9.5's signature receives no `&mut Parts`, no request, no extensions handle. Request extensions are
moved into the handler's extractors, and a tower layer wrapping the handler cannot observe a
mutation the handler made after it returned. The mechanism needs interior mutability — `AuthLayer`
inserts an `Arc<OnceLock<AuthzOutcome>>` keeping its own clone, and `authorize` takes it as a
parameter. **So §9.5's "one signature, no second entry point" claim must change**, which is the one
thing §9.5 is most insistent about. The plan asserts both and they cannot coexist.

### B4 — the chokepoint 500s every engine.io polling request and never sees the WebSocket upgrade

**[verified: `src/server.rs:1692-1699` — the SocketIo layer is applied via
`.layer(ServiceBuilder::new().layer(CorsLayer::permissive()).layer(layer))` on the **whole router**,
outside `.nest("/api", api::router())`.]** engine.io HTTP requests are answered *inside that layer*
and never reach an axum handler, so nothing can call `authorize`.

Two symmetric failures:
- §10 constraint 1 requires `AuthLayer` to cover `/socket.io/*`, so `AuthzPending` is inserted on the
  handshake. The handshake responds **200 from inside the layer** → the chokepoint converts it to
  **500**. Every long-poll GET and polling POST does the same. **Socket.IO is dead from §16 phase
  2/3** — long before phase 6, where the plan thinks it is touching Socket.IO.
- The WebSocket upgrade responds **101**, not 2xx, so it passes the chokepoint unchecked — exactly
  the transport phase 6 wants to gate.

The chokepoint and the socket plane are architecturally disjoint. Scope the chokepoint explicitly to
the axum `/api/*` subtree and give the socket plane a separate invariant.

### B5 — the per-action attribute contract cannot be expressed in a Cedar schema, surrendering the reason §6 chose Cedar

Cedar types attributes **per entity type**, not per action. §9.1 declares one `Immortal::Workflow`
whose attribute set differs by action: `{workflow_type, task_queue}` from the body for `RunWorkflow`,
fetched metadata for `KillWorkflow`/`ReadWorkflowHistory`/`DeleteWorkflowHistory`. The schema must
therefore declare the union with most members **optional** — and optional attributes are exactly what
`ValidationMode::Strict` cannot check an unguarded read of. §6's justification for Cedar over Casbin
("schema validation catches policy/schema mismatches at load") is surrendered for the one entity type
carrying every destructive action.

It also breaks §9.1's own rule: `permit(... action == Action::"RunWorkflow" ...) when { resource.status != "Completed" }`
passes load-time validation (the attribute is declared, just optional) and **skips at runtime** on
every request — which under §9.4 rule 3 becomes a hard deny on every `RunWorkflow`. A total outage
from a policy that validated.

**Fix:** split the type by derivation path (`Immortal::WorkflowRequest` with
`{workflow_type, task_queue}`; `Immortal::Workflow` with all-required metadata attributes) and declare
every contract attribute **required**. Strict validation then does §9.4's job for free.

### B6 — §9.4's startup `forbid` pass is not implementable as described, not sufficient, and not necessary

**Not implementable:** there is no machine-readable artifact for "guaranteed by §9.1" — those are
markdown tables, and §14's file list has no slot for the `Action → required attributes` map.
"The actions it scopes" is undefined for the common shapes: `forbid(principal, action, resource) when {...}`
scopes *all* actions including future ones, and an action narrowed **in the condition** is invisible
to a scope-only analysis. Walking "reads an attribute" needs a policy-AST traversal over
`getAttr`/`hasAttr` nodes inside `if-then-else`, `&&` short-circuits, set operations and `like`.

**Not sufficient:** attribute absence is one of several Cedar runtime error classes. Type errors,
arithmetic overflow, extension-function failures, and — given §9.1's "There is no entity store" —
dereferencing an entity absent from the per-request slice all produce a skipped `forbid` invisible to
this pass. An incomplete entity slice fails open through exactly the hole §9.4 exists to close.

**Not necessary:** rule 3 ("a non-empty `diagnostics().errors()` on an `Allow` is a hard denial")
already closes the runtime hole for *every* error class.

**And rule 3's cost is unaccounted:** it makes any erroring policy deny every request in its scope.
One typo is a broad outage, and with "restart to reload" (§9.5) the MTTR is a redeploy.
**Recommendation:** replace the startup pass with a strictly stronger one-line check — **no `forbid`
may carry a `when`/`unless` clause at all** — plus rule 3 as the runtime net.

> **Orchestrator addendum:** the reviewer marked Cedar claims unverified. Verified since, in
> `cedar-policy-core-4.15.0/src/authorizer.rs:56` and `:136`: `enum ErrorHandling { #[default] Skip }`
> with `ErrorHandling::Skip => false`. The enum is **private** with one variant, so fail-open on an
> erroring `forbid` is not a configurable default — which strengthens this finding: the three rules
> are the only available mitigation.

### B7 — the role hierarchy has no home; Cedar policy text cannot declare entity parentage

§9.3: "The hierarchy is declared in the policy directory." **[verified:
`cedar-policy-core-4.15.0/src/ast/entity.rs:533` —
`Entity::new(uid, attrs, indirect_ancestors, parents, tags, extensions)`. Parentage is entity data
supplied per request; `principal in Role::"operator"` is *evaluated against* the hierarchy, it does
not define it.]** §14 creates only `policies/00-default.cedar` and `schema.cedarschema` — **no
entities file and no module that builds role entities**. The hierarchy exists nowhere, and §9.1's
entity-id list has no `Immortal::Role::`, so the schema does not declare the type §9.3's policies are
written against.

### B8 — §16 phase 2 bricks the entire API

Phase 2's gate is "Server boots unchanged with no new config; **chokepoint test green**", but
`authorize` is not wired into handlers until phase 4. For the chokepoint to be testable it must be
installed, and for `AuthzPending` to exist `AuthLayer` must be installed. So in phase 2 every
`/api/*` request gets `AuthzPending`, no handler calls `authorize`, and **every 2xx becomes a 500** —
plus Socket.IO dead per B4. Both escapes are bad: make the marker conditional on enforcement (then
the chokepoint is untested in the default mode) or move all 29 call sites into phase 2 (then phase 2
is the whole project). **The chokepoint must land in the same phase as its call sites.**

### B9 — phase 4 is not equivalent observability to a shadow mode, and its gate cannot fail

A shadow mode evaluates **the policy you intend to ship** and logs the counterfactual. A wildcard
`permit` evaluates a policy that is `Allow` for every input, so the audit log contains **no
information about what §9.3's policies would have decided**. Everything phase 5 is risky about — a
handler deriving the wrong resource, a missing attribute a §9.3 policy reads, a role map producing no
roles — is invisible in phase 4 and surfaces all at once at phase 5. **Phase 5 remains a flag day;
the plan's central rollout claim is wrong.**

The gate is also vacuous: under a wildcard permit there are no denials, so "no denial that should
have been an allow" is satisfied the moment phase 4 ships and the business week buys nothing.

**Fix:** either (a) two `is_authorized` calls per request — enforce with the wildcard set, evaluate
and log with the §9.3 set, which is the same engine and the same entities, so it is genuinely "shadow
mode with no second code path" — or (b) admit the flag day and shrink phase 5 to one action at a time.

### B10 — the default configuration is "authentication off", and the startup checks do not catch it

§12 defaults `IMMORTAL_AUTH_MODE` to `disabled`; §8 says `DisabledVerifier` "**Requires**
`IMMORTAL_AUTH_MODE=disabled`" — which is the default, so the requirement guards nothing. §12's
refusal list does **not** include "mode `disabled` on a non-loopback bind".

Concrete path: operator upgrades, hits the TLS check, sets `IMMORTAL_TLS_TERMINATED_AT_INGRESS=true`,
boots. Mode unset → `DisabledVerifier` → `0.0.0.0:3001` with full authority — today's posture, plus a
`/healthz` advertising it and a README claiming Cedar. **§4's "fail closed on any misconfiguration
that would widen access" is contradicted by the plan's own default.**

**Fix:** default `oidc`; require `disabled` to be set explicitly **and** refuse it on a non-loopback
bind.

### B11 — phases 4–5 enforce on `/api/*` while the same data is readable anonymously over Socket.IO until phase 6

**[verified: `src/server.rs:1691` registers `on_connect` on `/api` with no auth.]** During phases
4–5, a principal denied `ReadWorkflowLogs` on `POST /api/v1/logs/v2` opens a socket and emits
`logs:subscribe` for the same workflow **with no token at all**. The enforcement milestone the
rollout treats as the payoff is trivially bypassable for the entire read surface for two phases, and
§3 ranks "read every workflow's inputs, outputs and logs" top-three. §5's "any principal who may
connect may read any workflow's logs" is an acceptable non-goal *after* connect is authenticated; it
is a much larger statement while connect is anonymous.

## 🟡 Major (19, abridged)

- **M1** — the chokepoint is action- and resource-blind. `delete_history` and `get_wf_history` have
  identical signatures (`State<AppState>, Path<Uuid>`), so an `Action::ReadWorkflowHistory` pasted
  into `delete_history` satisfies the chokepoint and lets a `viewer` delete history reserved for
  `admin`. Fix: record the `Action` and cross-check against `ROUTES[MatchedPath]`.
- **M2** — covering `/socket.io/*` forces `AuthLayer` outside `SocketIoLayer`, i.e. effectively
  global, colliding with constraint 2. The only resolution is an internal allowlist of
  unauthenticated prefixes — the exact artifact §10 claims cannot exist, ungoverned by `ROUTES`.
- **M3** — `const ROUTES` as specified carries no handler, so folding it registers nothing; and even
  fixed, nothing ties handler to action. What is enforced is the **spelling** of a convention, not
  protection. An `Unauthenticated` entry has **no runtime net at all** — the highest-risk
  classification has zero defence in depth.
- **M4** — §9.2 omits `/healthz`, `/readyz` and `GET /api/v1/auth/metrics`, the last inside the
  `AuthLayer` subtree. `/healthz`'s posture disclosures ("bypass is on") are actionable intelligence
  for an unauthenticated prober.
- **M5** — `GET /crons` cannot satisfy §9.1. **[verified: `src/api/v1/cron.rs:13-20` has no cron id;
  `get_cron` at `:22-36` does.]** Needs `ListCrons` on `System`, as `GET /history` already does.
- **M6** — the `UpdateCron` row prescribes "from the body's `id`" for a route whose body is
  `Json<CronStatus>` with no id. **[verified: `src/api/v1/cron.rs:61-71`.]**
- **M7** — §9.1's entity-id list omits `Worker` (used by §9.2) and `Role` (needed by §9.3).
- **M8** — **[verified: `immortal-lib/proto/immortal.proto:200`, `optional string workflow_id = 5`.]**
  So `RunWorkflow`'s entity id is caller-supplied or absent. A principal permitted on queue A can
  supply the `workflow_id` of a run on queue B; authorization never considers the chosen identifier.
- **M9** — §9.2's `task_queues` "derived from the principal" reintroduces policy as Rust
  conditionals, which §4 forbids. Cedar has no "enumerate what this principal may read" API. Dead
  code in v1 (viewer reads everything) that will diverge from policy the day scoping is written.
- **M10** — §9.1's cost is understated by an unbounded factor under composition: a multi-target
  `FetchLogs` conjunction means one metadata read **per resolved workflow**, on a UI-polled route
  with caller-controlled fan-out. Also unspecified: the empty-set case, which is vacuously true
  (allow with no decision) and, under the chokepoint, a 500.
- **M11** — §4's 100 µs budget is contradicted by §9.1 and has no protocol. §8 specifies **no
  verification cache**, so every poll re-verifies from scratch.
- **M12** — JWKS provider outage has no specified behaviour on **restart**: §12's refusal list omits
  a failed initial fetch, and there is no on-disk cache, so a provider outage concurrent with any pod
  restart is a total control-plane outage with no degraded mode. Also, unknown-`kid` during rotation
  returns 401 (indistinguishable from a bad token, so the UI logs the user out) where it should be
  503 + `Retry-After`.
- **M13** — a socket authenticated once outlives the token, defeating the only revocation mechanism.
- **M14** — the audit record cannot identify **which policy set** decided: no bundle digest, no
  bypass flag. A rolling deploy runs replicas on different policy versions and the log cannot tell
  them apart; a ConfigMap mount updates without a restart, so policy changes apply at unpredictable
  times.
- **M15** — §16's gates are mostly not falsifiable with §13's observability. A global counter cannot
  establish "every known caller is authenticating", and the default `audit=denials` records nothing
  for a read-only caller that silently stopped working.
- **M16** — fetch-before-authorize is an existence oracle, and the status code for "cannot supply the
  contract attributes" is unspecified everywhere in the plan.
- **M17** — `DisabledVerifier`'s synthesized `Identity` is unspecified; both outcomes are bad and the
  plan picks neither.
- **M18** — `tenant` is a self-asserted claim that lands in a resource **entity id**
  (`Immortal::System::"{tenant}"`), which §7's rule does not cover because it only addresses
  conditions. Harmless in v1; exactly the trap that fires the day tenancy is enforced.
- **M19** — §8's rationale for `&Parts` ("a future mTLS verifier needs connection extensions") is
  **void under D2**, which establishes mTLS identity as per-stream `Peer` that "does not fit a
  per-request `Verifier`". Only the body-buffering reason survives — and a verifier taking `&Parts`
  cannot **strip** the credential, so the raw bearer token stays in the headers for the whole request
  lifetime, in a codebase that currently `println!`s request bodies.

## 🟢 Minor

§9.2's "it cannot drift" pins the action label only — resource derivation, where all the content is,
is not in the table. §8's configurable `exp` leeway directly extends token life, the only revocation
mechanism; cap it. The chokepoint's test route must be `#[cfg(test)]`-bound, not a permanently
unclassified route in the production binary. `IMMORTAL_POLICY_BYPASS` cannot be exercised until phase
3, so phase 5's "break-glass rehearsed once" is the first run, in the phase where it matters most —
rehearse in phase 3. §12 and §14 provide no home for the `Action → attributes` map or the role
hierarchy.

## Shortest path to a defensible version

1. Fix the chokepoint's three defects together (B1, B2, M1): the cell records a **decision**,
   `authorize` takes the cell (accept the signature change), the middleware cross-checks the action
   against `ROUTES[MatchedPath]`. Scope it to `/api/*`; give the socket plane its own invariant (B4).
   Stop calling it fail-closed, and add a service-seam capability for real pre-effect enforcement.
2. Split `Workflow` into request-shaped and run-shaped types with all contract attributes
   **required**, and delete the §9.4 startup pass in favour of "no `forbid` may carry a condition" +
   rule 3 (B5, B6). Document rule 3's blast radius and restart-length MTTR.
3. Give the role hierarchy a file and a loader (B7).
4. Redraw phases: chokepoint ships with its call sites (B8); phase 4 becomes dual-evaluation (B9);
   socket connect auth moves ahead of enforcement or the namespace closes (B11); default to `oidc`
   and refuse `disabled` on a non-loopback bind (B10).
5. Answer §17 Q3 before the loader; add the policy digest and bypass flag to every audit record.
