# Design critic (Skeptical Architect) — `docs/authorization-plan.md`

**Verdict: revise.** The shape is right and is a genuine improvement on the predecessor: deciding
before dispatch from the matched route is the correct answer to RC1. But the mechanism's **key** is
wrong in both directions, its **completeness guarantee is not structural** despite the claim, it
**converts 405 and HEAD into 403**, and its phase order **re-commits RC4's bypassability bullet**
while §8 simultaneously says doing so would be false.

## RC1 scorecard

| RC1 defect | Status |
| --- | --- |
| 1. `authorize` cannot reach request extensions | **Eliminated in substance** — the decision is made before the handler, so nothing must be read back out. But the table's stated *reason*, "Nothing is passed through extensions", is **false**: the identity travels through extensions (`src/auth/layer.rs:109`, read back `:123-132`). See M3. |
| 2. Post-hoc; the effect already happened | **Eliminated.** `route_layer` wraps the endpoint, invoked only after a path match. `DELETE /workflow/kill/{id}` genuinely cannot execute. |
| 3. Marker records a call, not a decision; action-blind | **Relocated, not eliminated.** The action no longer comes from a handler, which kills the paste-the-wrong-action hole. But two new silent-failure modes with the same blast radius replace it: a route registered *after* the `route_layer` call is not covered at all (fail-**open**, B2), and a table key that does not equal the runtime `MatchedPath` denies everything (fail-closed, B1). The predecessor's §10 fold — which *was* structural — was dropped without being superseded. |
| 4. 500s engine.io polling, misses the 101 upgrade | **Eliminated**, and for the stated reason (`src/server.rs:239-246`). The price is that the socket plane has neither authentication nor authorization — RC4's bypassability bullet, unresolved. See B4. |

**New defects the old mechanism did not have:** 405→403 and HEAD→403 with attacker-reachable
unbounded `error`-level audit records (B3); fail-open on routes appended after the layer (B2); a
table key that differs between the test harness and production (B1).

## Blockers

### B1 — §4's keys match neither production nor the test harness, and §10 Q2's premise is false
§10 Q1 expects `/v1/history/{id}`; §10 Q2 says `route_layer` on `v1::router()` "keeps the table's
keys free of the `/api` prefix"; §4's table is keyed on bare paths with no prefix at all. All three
are wrong. `nest` flattens (`axum-0.8.7/src/routing/path_router.rs:206-244`) and `MatchedPath` is set
from the outer router's concatenated template; axum's own test asserts that a layer applied *inside*
a nested router observes `"/{a}/{b}"` (`extract/matched_path.rs:280-297`). Production yields
`/api/v1/history/{id}` (`src/server.rs:240` + `src/api/mod.rs:11`); the test seam yields
`/v1/history/{id}` (`src/testing.rs:105`, no `/api` nest; tests drive `/v1/...`).

Why it matters: the two environments differ by exactly `/api`, so a table keyed for the tests passes
P1's "all 85 tests still pass" and then **denies all 37 routes in production** — a total
control-plane outage, with no audit record because §7 lands in P2 (M6). The fail-closed posture
converts a keying mistake into an outage and the plan has no check that would surface it.

**Fix:** move the root composition into the library (one `pub fn app_router(auth) -> Router` doing
`Router::new().nest("/api", router_with_auth(auth))`) and have both `src/server.rs:240` and
`src/testing.rs:105` call it; key `CLASSIFICATION` on the full `/api/v1/...` template; close Q1 and
Q2 in the document citing the two axum tests, because neither is actually open.

### B2 — §3 rule 1 is not the structural guarantee it claims; a route added after the layer is unauthorized, silently
"A route added anywhere, by anyone, is dead until it is classified" is false. `route_layer` applies
only to routes registered *before* the call (`axum-0.8.7/src/docs/routing/route_layer.md:4-7`;
implementation maps over `self.routes` as they stand, `path_router.rs:326-333`). `v1::router()` is a
single `.route()` chain whose established style appends at the **end** (`src/api/v1/mod.rs:13-71`;
the queues block was appended exactly that way), which is precisely where a `.route_layer(...)`
terminator would be bypassed. A `.merge()` after the call escapes the same way. The only guard is
axum's panic when *zero* routes exist (`path_router.rs:319-324`), which cannot fire here.

So the failure mode is fail-**open**, invisible to every test, and depends on textual ordering —
strictly weaker than the predecessor's mechanism, which at least ran for every route in its subtree.
This also silently contradicts two surviving documents: `auth-plan.md` §10 ¶3 (the `const ROUTES`
fold, *not* the chokepoint paragraph, so it still stands) and
`http-port-prerequisites.md:483-486`, which justifies leaving the four run-route aliases alone
*because* of that fold.

**Fix:** either keep the fold (build `v1::router()` from `CLASSIFICATION`, making rule 1 unreachable
by construction), or apply the layer at a composition point different from the route list —
`route_layer` on `api::router()` inside `router_with_auth`, so appending to `v1::router()` cannot
escape it — and delete the "added anywhere, by anyone" claim, which no runtime rule can support.

### B3 — Rule 1 turns every 405 and every HEAD into a 403 plus an `error`-level audit record
`Router::route_layer` → `PathRouter::route_layer` (`path_router.rs:311-341`) → `Endpoint::layer`
(`routing/mod.rs:761-775`) → **`MethodRouter::layer`**, which layers the 405 fallback too
(`method_routing.rs:990`). axum's paired tests make the asymmetry explicit: under
`MethodRouter::route_layer` a method with no route returns `METHOD_NOT_ALLOWED` (`:1436-1438`), but
that is not the path `Router::route_layer` takes. And a `get` route answers HEAD without rewriting
the method (`:1385-1390`).

So `PUT /api/v1/history` answers 403 rather than 405, and **HEAD on all 24 GET routes becomes 403**.
This is a behaviour regression in P1 (so line 194's "deliberately behaviour-preserving" is false),
no existing test can catch it, and §7's "denials from rule 1 log at `error` … not a caller's
mistake" is exactly backwards for both cases — any authenticated caller can emit unbounded
`error`-level records by spraying wrong methods, poisoning the only signal the plan gives operators.

**Fix:** rule 1 must distinguish two cases. Path in `CLASSIFICATION` under *no* method → deployment
defect, 403 + `error`. Path present but this method absent → call `next` and let axum answer 405.
Normalise HEAD to GET before lookup, and say so in §4.

### B4 — §6 P3's claim is contradicted by §8 inside the same document, and P4 before P5 violates a surviving section of `auth-plan.md`
§8 says the socket plane "passes through no verifier and no authorization", streams history and
logs, and that "tier 2's threat model has a hole … **and saying otherwise would be false**". P3's
done-column then says "This is what makes tier 2 safe to document." Both cannot hold. Verified:
`history:subscribe` (`src/ws.rs:550`), `logs:subscribe` (`:625`), `metrics:subscribe` (`:714`) are
all reachable with no credential; `on_connect` discards the handshake payload (`:499-514`). So P1–P4
deliver **no enforceable confidentiality property**: `ReadWorkflowHistory`, `ReadWorkflowLogs` and
`ReadMetrics` are obtainable anonymously. The mutation half does survive (every `socket.on` handler
is a read, echo or unsubscribe), so the honest statement is "this plan restricts mutation by role and
does not restrict reads at all until P5".

Worse, P4 lands *before* P5, which directly violates `auth-plan.md` §5 — a section this plan does
**not** supersede and in fact cites as live in §9: "queue-scoped policy must not be enabled until
`ws-authz-plan.md` lands." That file still does not exist.

Finally, P5 is the only phase with no done-criterion: "Stated as its own invariant, below" points at
§8, which states **two undecided options**, not an invariant.

**Fix:** move the socket plane ahead of P3/P4 — or ship the one-line interim (refuse the namespace in
`on_connect` unless a verifier accepts the handshake) in P1 — and delete P3's "safe to document"
sentence. Give P5 a real done-criterion and reorder P4 after it.

### B5 — P4 has no decided source for an identity's `Scope`, and leaves 12 queue-addressed routes unscoped
P4's criterion presupposes "an identity scoped to queue `a`", but nothing says where the scope comes
from: a claim, an env var, a role name? §2 asserts `task_queue` is the only principal-to-resource
relation that exists, and §3 routes it around the decision function — so
`permits(identity, action) -> bool` structurally **cannot** express the one resource-attribute rule
the system has, and identity → `Scope` is an unmade design decision in a phase that depends on it.
That is a Zero-Decision Rule failure.

It is also incomplete: `Scope::narrow` reaches only the collection listing
(`src/history_metadata.rs:384-390`). The queue-addressed routes take the queue in the path, so after
P4 a principal scoped to queue `a` still reads and *pauses* queue `b`. §3 says per-resource rules
"grow an explicit check" but names no route and no phase that grows one.

## Majors

- **M1 — P1's safety argument rests on a deployment claim the code contradicts.**
  `IMMORTAL_AUTH_DISABLED_ROLES` **defaults to empty** (`src/auth/config.rs:98`, "Default: none" at
  `:28`), so a role-less tier 1 is legal and bootable today and reaches every route; after P1 it 403s
  on all 37. Add to the startup check: refuse to boot in `disabled` mode with an empty role set.
- **M2 — §5 fixes the role vocabulary but adds no validation of role-map targets**, so P3 can lock
  out every operator with no error anywhere. `RoleMap::parse` accepts any target string
  (`src/auth/mod.rs:144-153`). Decision 0002 lists this under "Tier 3 work that does not exist"; with
  §5 fixing the set to three names at compile time the check becomes cheap, and this plan is where it
  belongs.
- **M3 — §3's RC1 table row 1 is factually wrong, and §3's signature does not compile.** The identity
  does pass through extensions. And `identity: Option<Identity>` requires `OptionalFromRequestParts`
  in axum 0.8 (`axum-core-0.5.5/src/extract/option.rs:38-51`); `src/auth/layer.rs:123` implements
  only `FromRequestParts`. Specify either the `OptionalFromRequestParts` impl or a direct extensions
  read, and say which denial a missing identity produces (it should be 500/`error`, not 403 — inside
  `AuthLayer` an absent identity is impossible, so it means the layer was moved).
- **M4 — §4's startup check guards the harmless direction** ("an action nothing routes to" is a
  dead-code smell) and the dangerous direction it admits it cannot catch. Enumerating variants needs
  `strum::EnumIter`, which **is** already a dependency (`Cargo.toml:54`), or a hand-written
  `const ALL` — which is precisely the "second declarative surface that can drift from the enum" §5
  rejects three paragraphs earlier.
- **M5 — the catalog's completeness claim is true today and false against the surviving §13.**
  `auth-plan.md` §13 is declared standing and mandates `GET /api/v1/auth/metrics` — route 38, inside
  the layer's subtree, absent from §4, therefore 403 the day it lands. Identical to a major the
  predecessor review raised, unaddressed a second time.
- **M6 — P2 after P1 makes P1's denials unobservable, and contradicts §3.** Rule 1 specifies an
  `error`-level record as part of the mechanism; §6 lands all audit in P2. That is exactly the
  configuration in which B1's keying risk becomes unrecoverable. Fold §7's record into P1 — it is a
  `tracing` event in the function that already computed the decision.
- **M7 — §9's "a test that walks the router" non-goal excuses the absence of the one test that would
  validate the mechanism.** The non-goal is literally correct, but the needed test is not a router
  walk: it is one `oneshot` per `CLASSIFICATION` row through the shipped router asserting not-403 as
  `admin`. That catches B1 and B3 on the first run. Candour about an impossible test is standing in
  for a possible one.
- **M8 — P1's done-criterion cannot fail on the ways P1 actually breaks.** No test exercises HEAD or
  a wrong method (B3), and every test drives `/v1/...` rather than `/api/v1/...` (B1), so both
  regressions pass the gate. The implementer also needs a `viewer_verifier()` beside
  `admin_verifier()` (`src/testing.rs:86-89`), which the plan should name.
- **M9 — §5 has one prose row and an inconsistent destructiveness principle.** "the cron mutations"
  is the only entry not written as variants. Under that inference the table does cover all 21
  actions. But §4 justifies `PurgeQueue` by irreversibility while `DeleteCron` — equally irreversible
  — sits at `operator`. State the actual boundary principle.
- **M10 — the "outside `v1::router()`" concession is currently vacuous and will stop being so.**
  Today the root router holds only the `/api` nest, so nothing is outside. But `auth-plan.md` §10
  constraint 2 and §14 both plan `/healthz` and `/readyz` at the root. Give a rule for root-level
  routes: unauthenticated by design, enumerated here, disclosing no auth posture.

## Nits

- **N1** — §3 table row 4's "§7 covers it separately" should be §8, in the table carrying the plan's
  central argument.
- **N2** — §3 states the placement as decided; §10 Q2 lists it as open. Pick one.
- **N3** — §10 Q3 is answerable from source and is not blocking: the authorize layer sits inside
  `CorsLayer` (`src/server.rs:241`), so a 403 does carry CORS headers. The real defect is the two
  stacked layers emitting an invalid combination. Downgrade Q3 to a cleanup item.
- **N4** — `Classification::Unauthenticated` is dead and misleadingly named. Everything under `/api`
  is already behind `AuthLayer`, which 401s first, so a route marked `Unauthenticated` is still
  authentication-only. Rename to `NoRoleRequired` or drop it.
- **N5** — the carried-over "three paths carrying multiple methods" is now four
  (`/history/{id}`, `/crons`, `/crons/{id}`, `/queues/{task_queue}`).

## Verified correct — do not re-litigate

§4's catalog (37 registrations, all covered, 21 distinct actions, no phantom rows); §5's role table
covers all 21 with no gaps; §2's premise (`owner` is `Option<WorkerOwner>`, no human-creator field
anywhere); the `get_opt` trap (`src/history_metadata.rs:142-145`); `Scope`/`EffectiveQueues` exist
and short-circuit `Empty` before Redis; the four bare-`Json` handlers; §1 in full; §8's gRPC claim;
RC2, RC3 and RC5 are genuinely gone (RC2/RC3 dissolve with D9's parking, RC5 is closed by the
implemented prerequisites and the new CI `test` job). Only RC1 (relocated, B2/B3) and RC4's
bypassability bullet (B4) survive.

## Standards compliance

- *Feature-spec — Alternatives Rule*: **passes**; §3's comparison is real, though one row is
  mis-justified (M3) and one self-undermining (B4).
- *Feature-spec — Risks & Limits*: **mixed**. §3's "What it cannot do" and §8 are unusually candid,
  but in two places the candour substitutes for the design rather than bounding it (B4's P3
  contradiction, M7's non-goal).
- *Implementation-readiness — Zero-Decision Rule*: **fails** on B5, M3, M4, M9.
- *Implementation-readiness — Phasing*: **fails** on B4, M6, M8.
- *Target Scope / Test Plan*: no file list, no test plan beyond the done-columns.
