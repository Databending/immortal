# Immortal Authorization Plan

**Date:** 2026-12-08 (revision 2) · **Status:** proposed, unimplemented · **Owner:** unassigned —
P1 needs one · **Audience:** whoever implements P1, and whoever signs off the role line in §6.

**Revision 2** answers R1–R8 of
[`reviews/authorization-plan/consolidated_review_report.md`](reviews/authorization-plan/consolidated_review_report.md),
which returned *revise* on all seven rubrics. Revision 1's mechanism was keyed on a string axum
never produces; §5.1 settles it. Nothing in revision 1 was implemented, so there is no migration.

**Companion documents**

| Document | Relationship |
| --- | --- |
| [`auth-plan.md`](auth-plan.md) | Partially superseded — §2 below is the full disposition |
| [`decisions/0001-worker-plane-identity.md`](decisions/0001-worker-plane-identity.md) | D1 reopened by 0002 D9; **D7 is a gate on §9, not a phase of it** |
| [`decisions/0002-deployment-tiers.md`](decisions/0002-deployment-tiers.md) | D8 defines the tiers; D9 parks the engine; the tier-2 gate lives in D8, not here |
| [`http-port-prerequisites.md`](http-port-prerequisites.md) | Implemented; supplies the lib/bin split and the test seam |
| `docs/ws-authz-plan.md` | **Does not exist.** Owns the socket plane (§8). A precondition, not a follow-up |
| `docs/queue-scoping-plan.md` | **Does not exist.** Owns identity-derived queue scoping, moved out of this plan (§9) |

---

## 1. Goals

1. No HTTP route performs a mutation for a caller whose role does not permit it.
2. Every authorization decision produces one audit record naming the action, the principal and the
   outcome.
3. A route added to `v1::router()` cannot reach a handler unclassified.
4. The decision function is one replaceable function, so 0002 D9 can be settled later without
   touching the mechanism.

Goal 3 is weaker than revision 1 claimed and §5.3 states its boundary. Goals 1–3 are P1; goal 4 is
a property of §7.

## 2. What this supersedes

Revision 1 listed sections informally and left 13 of 18 unclassified. Complete disposition of
`auth-plan.md`:

| § | Title | Disposition |
| --- | --- | --- |
| 1 | Purpose | Live |
| 2 | What exists today | **Stale** — predates `cffe301`. §3 below replaces it |
| 3 | Threat model | Live |
| 4 | Goals | Live; §1 above extends it |
| 5 | Non-goals | Live. Its socket-plane prohibition is honoured: see §8 and §9 |
| 6 | Alternatives considered | **Superseded** — it rejects this plan's mechanism and decision function. Rebutted in §4 |
| 7 | Identity | Live, implemented |
| 8 | The verifier | Live, implemented |
| 9 | Authorization with Cedar (9.1–9.5) | **Superseded entirely** by §5–§7 |
| 10 | Wiring | **Superseded wholesale.** Constraint 1 (cover `/socket.io/*`) is contradicted by §5.2; ¶3's route fold is abandoned (§5.3); ¶4's chokepoint is replaced. Constraints 2 and 3 are restated in §5.2 |
| 11 | Prerequisites | **Resolved** by `http-port-prerequisites.md` |
| 12 | Configuration | Live except its policy-directory and `ValidationMode` half, **superseded** |
| 13 | Observability | Live for the metrics shape and audit target; **superseded** where it names Cedar policy ids. Its `GET /api/v1/auth/metrics` is route 15 in §6 |
| 14 | Files | **Superseded** — it creates `src/authz/`, `policies/`, `schema.cedarschema`. §5.4 lists the real files |
| 15 | Testing | Live; §9 extends it |
| 16 | Rollout | **Superseded** by §9 |
| 17 | Decisions to confirm | Live, reduced — D1 is reopened by 0002 D9 |
| 18 | Recommended first slice | **Superseded** by §9 P1 |

`auth-plan.md` carries a status banner pointing here.

## 3. Where this starts

Authentication shipped in `cffe301`.

- `AuthLayer` runs on the `/api` router, composed in `api::router_with_auth`
  ([`src/api/mod.rs`](../src/api/mod.rs)), which `main` and the route tests both go through.
- `IMMORTAL_AUTH_MODE` has no default; unset refuses the start.
- Tier 1 (0002 D8: Redis only, `disabled` mode, every caller admin) is live.
- 85 tests pass.

**Nothing authorizes.** Every authenticated caller reaches every route. That is correct in tier 1,
where holding `admin` is the point, and it is why 0002 D8's tier-2 recommendation is gated.

## 4. Alternatives considered

`auth-plan.md` §6 rejected both halves of this plan. Both rejections rested on premises that have
since been shown false, which is why that section is superseded rather than reconciled.

| Rejected there | Why the rejection does not hold |
| --- | --- |
| **"Authorization as a tower layer"** — "the resource for most routes comes from a path parameter, a query string, or a parsed body, which a layer cannot see without re-parsing the request" | True, and irrelevant: this layer builds no resource. The rejection assumed resource-conditioned policy. 0002 D9 establishes that no v1 rule can condition on a principal-to-resource relation, because no resource records whose it is (§5.5) |
| **"A role enum in Rust"** — "every rule change becomes a deploy" | `auth-plan.md` §9.5 specifies restart-to-reload for Cedar policy, so a rule change was already a deploy. The argument did not distinguish the options it was used to decide between |
| **Casbin** | Rejected by 0001 D1. Unchanged here; 0002 D9 parks the successor question |
| **OPA/Rego as an external PDP** | Unchanged: a network hop per decision against Redis-bound handlers |
| **Gateway-only authorization** | Unchanged as the primary mechanism, and now partly moot — a gateway cannot see the socket plane either (§8) |

## 5. The mechanism

### 5.1 The lookup key

**`/api/v1/...`, the full prefixed template.** Revision 1 keyed on `/v1/...` and listed this as an
open question; it is not open. A layer applied *inside* a nested router observes the outer router's
prefix: axum's own test `can_extract_nested_matched_path_in_middleware_on_nested_router` asserts
`"/{a}/{b}"` for a layer inside a router nested at `/{a}`
(`axum-0.8.7/src/extract/matched_path.rs:280-297`). `Cargo.lock` carries two axum versions —
`immortal` resolves **0.8.7**; the 0.7.9 is `tonic`'s and does not touch this router. Placement does
not change the string, so revision 1's second open question — which placement keeps the keys free of
the `/api` prefix — rested on a false premise and is withdrawn with the first.

**The harness and production must compose identically, or the key is untestable.** Today they do
not: `src/testing.rs:105` mounts `router_with_auth` directly, so tests drive `/v1/...`, while
`main` nests it at `/api` and serves `/api/v1/...`. Keying the table on either one alone yields a
suite that passes while production denies all 38 routes. P1's first unit therefore moves the root
composition into the library:

```rust
// src/api/mod.rs
pub fn app_router(auth: AuthLayer) -> Router<AppState> {
    Router::new().nest("/api", router_with_auth(auth))
}
```

`src/server.rs` and `src/testing.rs` both call it. Six `.uri(` values in
[`tests/http_routes.rs`](../tests/http_routes.rs) gain the `/api` prefix. This divergence is a
latent defect today, independent of authorization: the route tests already exercise paths the
server does not serve.

### 5.2 Placement

`route_layer` on `api::router()`, inside `router_with_auth`, so it wraps the whole `/v1` nest as one
unit. `Router::layer` wraps only what was registered before the call, and `v1::router()`'s house
style appends new routes at the end — so a layer applied *inside* `v1::router()` would be escaped by
the likely mistake. Wrapping the nest is not escapable that way, because `v1::router()` is complete
before it is nested.

`route_layer` rather than `layer` because it must not wrap the fallback: an unmatched path has no
`MatchedPath` and must stay a 404.

Restated from superseded `auth-plan.md` §10, because they still bind:

- Health and readiness routes register **after** all layers, or merge from a separate `Router` last.
- Exactly one `CorsLayer`. There are two today — `very_permissive()` then `permissive()`
  ([`src/server.rs`](../src/server.rs)) — and the outer one emits `allow-origin: *`. A 403 does
  carry CORS headers, so this does not block P1, but cookie-based credentials cannot work until it
  is one layer. A bearer header is unaffected.
- `OPTIONS` never reaches this layer; CORS answers preflight above it. Recorded so no one classifies
  a verb that cannot arrive.

### 5.3 The rules

Keyed on `(Verb, &str)`. `Verb` is a `Copy` enum of `Get`, `Post`, `Patch`, `Delete` — not
`http::Method`, which has drop glue and so cannot sit in a `const` table. `HEAD` normalises to `Get`
before lookup, because axum dispatches `HEAD` to a `get` handler without rewriting the method.

1. **Path absent under every verb** → 403, audit at `error`. An unclassified route is dead.
2. **Path present, this verb absent** → call `next` and let axum answer **405**. Without this rule
   `route_layer` turns every method mismatch into a 403, because it wraps the method router's 405
   fallback.
3. **Path and verb present** → permit when the identity's role satisfies the action (§7), else 403
   and an audit record.

An unmatched path never reaches the layer, so 404 is preserved by construction.

**The boundary on goal 3.** A route appended inside `v1::router()` cannot escape. A route added to
`api::router()` after the nest, or to the root router beside `/api`, is outside this layer
altogether — as `/socket.io` already is (§8). Revision 1 claimed "a route added anywhere, by anyone,
is dead until classified"; that was false and is withdrawn.

**The route fold is abandoned.** Superseded `auth-plan.md` §10 ¶3 built the router by folding over a
`ROUTES` const, which made classification a compile-time requirement. A fold cannot hold
heterogeneous handler types in a `const`, and rule 1 is the price paid instead: drift costs
availability on the new route rather than exposure. A macro co-locating route and classification
would restore the compile-time property and is the obvious future upgrade; it is not P1.

### 5.4 Files

**Created:** `src/auth/authz.rs` — `Verb`, `Role`, `Action`, `CLASSIFICATION`, `required_role`,
`permits`, `authorize`, `validate_role_names`. Declared in [`src/auth/mod.rs`](../src/auth/mod.rs).
Tests: `tests/authz_routes.rs`.

**Modified:** `src/api/mod.rs` (`app_router`, the `route_layer`) · `src/server.rs` (call
`app_router`, startup checks) · `src/testing.rs` (call `app_router`) · `tests/http_routes.rs` (six
URIs) · `src/auth/mod.rs` (`Identity::effective_role`, module declaration).

The 403 is `AppError::Forbidden`, which exists and already maps to
`{"type":"Forbidden","message":"Forbidden"}` ([`src/error/mod.rs`](../src/error/mod.rs)). No new
error variant.

### 5.5 What it cannot do

The layer decides from verb, path and identity. It builds no resource, so it cannot express a rule
about a particular workflow or queue. Three consequences:

- Per-resource rules need an explicit call inside the handler that holds the resource. The layer is
  the floor, never the ceiling.
- **No metadata is fetched**, which removes a trap as well as a cost: `get_opt` never returns `None`
  and fabricates `task_queue = "default"`
  ([`src/history_metadata.rs:142`](../src/history_metadata.rs#L142)), so fetch-then-authorize would
  have decided against invented data for any id a caller made up.
- **Handlers need no error channel.** The 403 is the layer's response, so `get_queues`,
  `pause_queue`, `resume_queue` and `purge_queue` — which return bare `Json<…>` and cannot express
  an error ([`src/api/v1/queues.rs:308`](../src/api/v1/queues.rs#L308)) — are authorized correctly
  without being touched. That they cannot report their own failures is a real defect and a separate
  one.

The premise under the first point: `WorkflowHistoryMetadata::owner` is a
`WorkerOwner { worker_id, instance_id }` — the worker that ran the workflow, not the user who
started it. No resource in Immortal records whose it is, so owner-scoped rules are unexpressible at
any price, under any engine.

## 6. The catalog

38 routes, 23 actions. Routes 1–37 are the `.route()` registrations in
[`v1::router()`](../src/api/v1/mod.rs), verified by diffing both directions. Route 15 is mandated by
live `auth-plan.md` §13 and classified here so it is not 403 on arrival. `/healthz` and `/readyz`
from live `auth-plan.md` §14 are root-level, outside this layer (§5.3).

The `Role` column is the whole of §7's table; the two are one surface, printed once.

| # | Method, path (after `/api/v1`) | Action | Role |
| --- | --- | --- | --- |
| 1, 2 | `POST /run/workflow`, `POST /workflow/run` | `RunWorkflow` | operator |
| 3, 4 | `POST /run/activity`, `POST /activity/run` | `RunCall` | operator |
| 5 | `DELETE /workflow/kill/{id}` | `KillWorkflow` | operator |
| 6 | `GET /history` | `ListWorkflows` | viewer |
| 7 | `GET /history/{id}` | `ReadWorkflowHistory` | viewer |
| 8 | `DELETE /history/{id}` | `DeleteWorkflowHistory` | **admin** |
| 9, 10 | `GET /history/blob`, `GET /history/blob/download` | `ReadWorkflowPayload` | operator |
| 11, 12 | `POST /logs`, `POST /logs/v2` | `ReadWorkflowLogs` | viewer |
| 13, 14, 15 | `GET /logging/metrics`, `GET /alerting/metrics`, `GET /auth/metrics` | `ReadMetrics` | viewer |
| 16 | `GET /alerts` | `ReadAlerts` | viewer |
| 17 | `GET /workers` | `ReadWorkers` | viewer |
| 18 | `GET /task-queues` | `ListTaskQueues` | viewer |
| 19, 20 | `GET /workflows/{task_queue}`, `GET /activities/{task_queue}` | `ReadRegistry` | viewer |
| 21, 22 | `GET /workflow-queue`, `GET /activity-queue` | `ReadQueuedWork` | operator |
| 23, 24 | `GET /running-activities`, `GET /running-calls` | `ReadRunningWork` | viewer |
| 25, 26 | `GET /crons`, `GET /crons/{id}` | `ReadCron` | viewer |
| 27 | `POST /crons` | `CreateCron` | operator |
| 28, 29 | `PATCH /crons/{id}`, `PATCH /crons/{id}/status` | `UpdateCron` | operator |
| 30 | `DELETE /crons/{id}` | `DeleteCron` | operator |
| 31, 32 | `GET /queues`, `GET /queues/{task_queue}` | `ReadQueues` | viewer |
| 33 | `DELETE /queues/{task_queue}` | `PurgeQueue` | operator |
| 34, 35, 36 | `POST /queues/{tq}/pause`, `POST /queues/{tq}/resume`, `PATCH /queues/{tq}/workflow-order` | `ControlQueue` | operator |
| 37, 38 | `DELETE /queued-workflows/{id}`, `DELETE /queued-activities/{id}/{aid}` | `CancelQueued` | operator |

**Four changes from revision 1, three of them corrections.**

**`ReadQueueDepth` was wrong for all four of its routes, and is split.** `/workflow-queue` serialises
`ClientStartWorkflowOptionsV1`, whose `input` field is the caller's workflow arguments
(`immortal-lib/proto/immortal.proto:195`); `/activity-queue` serialises
`RequestStartActivityOptionsV1` with `activity_input`. Those are not depths. `/running-activities`
and `/running-calls` return `RunningProperties<_>`, which carries timing, worker ids and heartbeats
and **no payload** ([`src/worker_state.rs`](../src/worker_state.rs)) — so `ReadRunningWork` is
genuinely a viewer read and `ReadQueuedWork` is not.

**A payload line is drawn, and it is the one decision in this document needing sign-off.**
Revision 1 gave `viewer` the blob routes under `ReadWorkflowHistory`, which made `viewer` mean "may
read workflow payloads" by accident — the same data `run_workflow` deliberately refuses to log at
any level ([`src/api/v1/run.rs:13`](../src/api/v1/run.rs#L13)). `ReadWorkflowPayload` splits
payload *content* from metadata: `GET /history/{id}` returns `args` as `BlobRef`s and stays viewer;
fetching the blob becomes operator. **`ReadWorkflowLogs` stays viewer and is the soft spot** — logs
are written by user code and can contain anything, but they are not request payloads, and treating
them as such would leave `viewer` with almost nothing.

**`PurgeQueue` drops from admin to operator**, because an operator holding `CancelQueued` and
`ReadQueuedWork` can cancel every queued item individually and reach the same state. A privilege
boundary that composes away is not a boundary. It would become one if queued-work enumeration were
restricted; it is not, so the honest assignment is operator.

**`Classification::Unauthenticated` is deleted.** No route under `/api/v1` is reachable without a
role — `AuthLayer` already rejects before this layer — so the variant was dead and absent from the
table it was supposed to appear in. A future unauthenticated route adds it back, and until then it
is not a thing to maintain.

**Consequence worth stating: `admin` now holds exactly one action.** With `PurgeQueue` demoted,
`admin` means "may destroy history" and nothing else, so the three-role hierarchy is two effective
roles plus a nominal third. Either accept that, or find a second real admin boundary before P2
ships roles that callers can actually hold.

**Why 23 actions and not a `Role` column alone.** The actions collapse to three distinct outcomes,
so as input to `required_role` the enum is ceremony. It earns its place as the audit record's action
name (§7): a log saying `operator` denied tells an operator nothing about what was attempted, and a
stable action name is also what a future per-resource rule attaches to. If the audit record were
dropped the enum should go with it.

## 7. The decision function

```rust
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Role { Viewer, Operator, Admin }          // Ord is the hierarchy

static CLASSIFICATION: &[(Verb, &str, Action)] = &[ /* §6 */ ];

fn lookup(verb: Verb, path: &str) -> Lookup;        // Found(Action) | WrongVerb | Unknown
pub fn required_role(action: Action) -> Role;        // exhaustive match on Action
pub fn permits(identity: &Identity, action: Action) -> bool;
```

`required_role` is an exhaustive `match`, so adding an `Action` without a role is a compile error.
That is the one guarantee a policy file cannot give, and the reason the interim is a `match` rather
than config: a second declarative surface that can drift from the enum is worse than none.
`permits` is the only caller of `required_role`; they are one surface under two names because the
`match` is what gives exhaustiveness and `permits` is what the layer calls.

**An identity's effective role is the maximum of its recognised role names**, so `{"admin"}` without
`{"viewer"}` is `Admin`. `Identity::effective_role() -> Option<Role>`; `None` — no recognised name —
is denied for every action. `RoleMap` already drops provider groups that map to nothing.

**Startup must validate the role-map targets.** `RoleMap` maps provider groups to arbitrary strings;
nothing checks that a target is one of these three. A typo in `IMMORTAL_AUTH_ROLE_MAP` today yields
a principal whose role name no action recognises — indistinguishable at runtime from having no role,
i.e. 403 on everything, with no error anywhere. `validate_role_names` runs at startup and refuses
the boot. Revision 1 claimed `RoleMap` "already maps onto these three names"; it does not.

Replacing this function is the whole of settling 0002 D9.

## 8. The socket plane — a precondition, not a disclosure

Revision 1 named this hole, called the design undecided, scheduled it last with no gate, and three
sections earlier claimed P3 was "what makes tier 2 safe to document". That is candour used as a
permission slip: the limitation gets accepted inside the document without the operator ever being
asked. The claim is deleted and the gate moved.

engine.io is served at `/socket.io`, registered outside the `/api` nest, so it passes through
neither `AuthLayer` nor this layer. `history:subscribe`, `logs:subscribe` and `metrics:subscribe`
are anonymous, covering four of the viewer-level reads — `ListWorkflows`, `ReadWorkflowHistory`,
`ReadWorkflowLogs`, `ReadMetrics`, the payload- and log-bearing ones.

**So, plainly: P1 and P2 restrict mutation. They do not restrict reading.** A caller who can open a
socket reads history, logs and metrics regardless of role. Three options, for
`docs/ws-authz-plan.md` to decide — the third was omitted from revision 1 and is the cheapest:

1. Authenticate in socketioxide's connect handler, where the namespace can be refused.
2. Layer `/socket.io` and accept header-only credentials.
3. **Do not register the namespace** in deployments that do not need it.

**The tier-2 gate moves to 0002 D8**, where the recommendation lives, conditioned on *both* the
socket plane and 0001 D7. It does not belong in this plan's phase table.

**D7 is removed from the phase table and not rescheduled here.** It is fact-finding about
deployment manifests; it blocks the tier-2 *claim*, not this middleware, which is worth having
either way. Four plans have now asked it, and a counter copied without being incremented has
stopped being evidence.

## 9. Phases

Queue scoping is **not** a phase here. Revision 1's P4 had no decided source for an identity's
scope, covered one of at least ten queue-exposing routes, and would have preceded the socket plane
in violation of live `auth-plan.md` §5. It moves to `docs/queue-scoping-plan.md`.

| | What lands | Done when | Rollback |
| --- | --- | --- | --- |
| **P1** | §5.1 composition, `Verb`/`Role`/`Action`/`CLASSIFICATION`, the `route_layer`, the audit record (§10), both startup checks | All of: the full suite passes and **no previously passing test changes behaviour**; a per-row `oneshot` sweep asserts all 38 rows, each as a permitted role and as a role one step below; `HEAD` on a GET route answers as before, not 403; a wrong verb answers 405; an unknown path under `/api/v1` answers 403; an unmatched path answers 404; a role-map target that is not a `Role` refuses the boot | Revert one commit; the layer is additive |
| **P2** | Roles from provider claims, end to end | With `oidc` against a test issuer, a token mapping to `viewer` is denied routes 1–5, 8, 9, 10, 21, 22, 27–30, 33–38 and permitted the rest | Set `IMMORTAL_AUTH_DISABLED_ROLES=admin` and tier 1 behaviour returns |
| **P3** | The socket plane, per `ws-authz-plan.md` (§8) | That document's criteria. **Gate on 0002 D8's tier-2 recommendation, with D7** | Option 3 of §8 |

P1 and P2 are merged where revision 1 split them: rule 1 is unrecoverable without the audit record,
because a mis-keyed table denies all 38 routes and the record is the only thing that says why.

**P1 is not behaviour-preserving**, as revision 1 claimed. Admin satisfies every action, so no
allowed request changes — but `HEAD` and wrong-verb handling do change, which is why they are
explicit criteria above rather than assumed.

## 10. The audit record

One record per decision, written only in the layer, which is the only place a decision is made.
Fields, reconciling live `auth-plan.md` §13: `subject`, `issuer`, `tenant`, `kind`, `roles`,
`action`, `verb`, `matched_path`, `outcome`. Target `immortal::audit`, matching §13.

Never the token. Never `email` or `display_name` — they exist for the UI and a provider may let the
end user edit them ([`src/auth/mod.rs`](../src/auth/mod.rs)). Live §13's `resource` and `policy ids`
fields do not apply: this mechanism has neither.

Rule-1 denials log at `error`; rule-3 denials at `warn`. Revision 1 logged rule 1 at `error` while
also turning every method mismatch into a rule-1 denial, which let any authenticated caller flood
the error log by spraying verbs. Rule 2 removes the amplifier; the levels are safe once it exists.

## 11. Risks

| Risk | Mitigation |
| --- | --- |
| The key is wrong again, and the suite cannot see it | §5.1's shared composition is P1's first unit, and the per-row sweep runs against the same `app_router` production uses |
| A route is added to the root router, outside the layer | Not mechanically prevented (§5.3). Review discipline, and §8's plane is the standing example of how it happens |
| `viewer` is drawn too tight and the UI breaks for read-only users | P2 is the first phase where any caller can hold a role below admin; the role line (§6) is signed off before then, not after |
| 0002 D9 is settled toward an engine and §7 was the wrong shape | §7 is one function behind one call site; this is the cheap part by construction |
| Tier 2 is recommended before the socket plane lands | The gate is in 0002 D8 (§8), not in this plan's prose |

## 12. Non-goals

- **Tenant enforcement.** Unchanged from live `auth-plan.md` §5: `tenant` is recorded and audited,
  never compared. Worth stating once, because it is easy to misread the two scope words as one
  thing: **`tenant` is the named axis and is unenforceable — no resource carries one. `task_queue`
  is the real axis and is unnamed in identity.** `queue-scoping-plan.md` owns closing that gap;
  `namespace` remains reserved for Kubernetes.
- Owner-scoped rules. Unexpressible (§5.5).
- Policy reload. Restart to reload.
- Repairing the four `queues.rs` handlers that cannot return an error (§5.5).
- A test that walks the router. Not possible, and it would prove classification rather than
  enforcement — which is why §9's P1 criterion is a per-row request sweep instead.

## 13. Open questions

1. **Does `ReadWorkflowLogs` belong to `viewer`?** §6 keeps it there and says why it is the soft
   spot. The alternative leaves `viewer` with metadata and counters only.
2. **Is one admin action enough?** §6: `admin` holds only `DeleteWorkflowHistory` once `PurgeQueue`
   is demoted. Either accept two effective roles or find a second boundary.
3. **The CORS collapse to one layer** (§5.2) — not a P1 blocker, but cookie credentials cannot work
   until it happens, and it touches the same file as `app_router`.
