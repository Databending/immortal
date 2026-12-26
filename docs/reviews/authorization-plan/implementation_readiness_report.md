# Implementation readiness — `docs/authorization-plan.md`

**Verdict: revise (do not replace).** The document's *content* is unusually accurate — §4's catalog
is exactly the 37 registrations and §5's role assignment covers exactly the 21 actions with none left
over. But the **critical path for P1 is blocked at unit 1**: the chokepoint signature in §3 does not
compile in axum 0.8, the `const` beside it does not compile either, and the key the whole mechanism
looks up is **not the string the plan assumes, in either of the two placements §10 Q2 leaves open** —
and it differs between the test seam and production. That is the same *class* of failure as the
predecessor's RC1 defect 1 and blocker 18: the mechanism is specified in prose no signature can
implement.

Verified against axum 0.8.7 / axum-core 0.5.5 / http 1.4.0 source in `~/.cargo/registry`.

## Blockers

### B1 — `Option<Identity>` does not compile in axum 0.8 (same class as predecessor RC1 defect 1)
**Scope:** §3 lines 59-66; `src/auth/layer.rs:121-133`.
In axum 0.8, `Option<T>` as an extractor requires `T: OptionalFromRequestParts`, a **separate trait**
from `FromRequestParts` (`axum-core-0.5.5/src/extract/option.rs:38-51`). `Identity` implements only
`FromRequestParts` (`src/auth/layer.rs:123`); a crate-wide grep for `OptionalFromRequestParts`
returns **zero hits**. The trait-bound error points at the whole `from_fn` call and is one of axum's
least legible diagnostics.

The *rest* of the signature is fine: `from_fn` requires "zero or more `FromRequestParts` extractors,
exactly one `FromRequest` extractor as the second-to-last argument, `Next` last"
(`axum-0.8.7/src/middleware/from_fn.rs:23-29`), so `(_, MatchedPath, Method, Request, Next)` is legal
ordering; `MatchedPath` (`extract/matched_path.rs:67`) and `Method`
(`axum-core-0.5.5/src/extract/request_parts.rs:19`) are both `FromRequestParts<()>`, the state
`from_fn` uses (`from_fn.rs:114`). Only the `Option` is wrong.

**Decision the plan must make:** either (a) write it as `identity: Identity` — its rejection is
already `AppError::Forbidden` → 403, exactly the fail-closed behaviour §3 wants — or (b) add
`impl OptionalFromRequestParts for Identity` to `src/auth/layer.rs` as a listed P1 file change. Note
(a) also makes the `Unauthenticated` dead code visibly dead (M2).

### B2 — `const CLASSIFICATION: &[(Method, &str, Classification)]` cannot be a `const` (predecessor blocker 18, inherited)
**Scope:** §3 line 57.
`http::Method` is `struct Method(Inner)` where `Inner::ExtensionAllocated(AllocatedExtension)` and
`AllocatedExtension(Box<[u8]>)` (`http-1.4.0/src/method.rs:44-67`, `:317`). So `Method` is not `Copy`
and `needs_drop::<Method>()` is true. A `const ITEM: &[T] = &[…]` relies on static promotion of the
array temporary, and promotion is refused for types that need drop — the initializer fails to
borrow-check. The predecessor's blocker 18 recurs for a different reason with the same symptom: the
plan's one named data structure does not exist in the form written.

**Decision — one of:** `static CLASSIFICATION: [(Method, &'static str, Classification); 37]` (an
owned array in a `static` is allowed; `Method::GET` is an associated `const`, `method.rs:71`); a
crate-local `#[derive(Copy)] enum Verb { Get, Post, Patch, Delete }` as the key — which **also**
resolves M3 (HEAD/405) by construction and permits a genuine `const`; or
`LazyLock<HashMap<(Method, &str), Classification>>`. Whichever is chosen, state the arity, the
derives, and whether the lookup returns `Option<Classification>` by value (needs `Copy`) or
`Option<&Classification>`.

### B3 — `MatchedPath` is the full path including **every** nest prefix, so all 37 keys are wrong — and the correct key differs between the test seam and production
**Scope:** §4 lines 117-150; §10 Q1 lines 243-245.
Verified from source, not inferred. `Router::nest` **flattens**: for each inner route it concatenates
`prefix + inner_path` and re-registers it in the outer `PathRouter`, wrapping the endpoint in
`StripPrefix + SetNestedPath` (`axum-0.8.7/src/routing/path_router.rs:206-244`).
`set_matched_path_for_request` runs once at the matching router, *before* the endpoint is called
(`path_router.rs:392-399`), and `append_nested_matched_path` prepends any outer prefix
(`extract/matched_path.rs:127-142`). axum's own test is explicit: a layer *inside* a nested router
sees `/{a}/{b}`, the full template (`extract/matched_path.rs:279-297`).

- **Production:** `src/server.rs:240` nests `/api` over `api::router()` = `.nest("/v1", v1::router())`,
  so `MatchedPath = "/api/v1/history/{id}"`.
- **Test seam:** `testing::test_router` returns `api::router_with_auth(..)` **as the root router**
  (`src/testing.rs:95-106`) and every test URI is `/v1/...` (`tests/http_routes.rs:37`, `:81`, `:107`,
  `:152`, `:175`, `:211`, `:239`, `:264`, `:289`), so `MatchedPath = "/v1/history/{id}"`.

Q1's premise is **wrong for production** and the table's bare keys are wrong for both. Because the
plan is fail-closed, a table keyed for the test seam yields **403 on all 37 routes in production
while all 85 tests pass** — the exact failure mode P1's "all 85 tests still pass" is built to miss.

**Decision:** key on the production string **and** change the test seam to mount at `/api` (or derive
the prefix once and prepend it, stated explicitly). This is not "the keys change and nothing else
does": `src/testing.rs` and all nine URIs in `tests/http_routes.rs` move, which the plan lists
nowhere.

### B4 — §10 Q2 is not cosmetic, its rationale is false, and rule 1's guarantee is placement-dependent and false for the natural reading
**Scope:** §3 line 45, lines 70-71, 113-115; §10 lines 246-247.
1. **Q2's rationale is false.** Because `nest` flattens and `MatchedPath` is set once from the root
   router's `route_id_to_path`, both placements yield the identical string (B3). There is no key
   difference.
2. **The placements are not behaviourally equivalent.** `route_layer` leaves `fallback_router`
   untouched (`routing/mod.rs:329-334`); `layer` wraps it too (`:311-317`). With `.layer()`, an
   unmatched path inside `/api` reaches `authorize` with no `MatchedPath`, and the non-`Option`
   `MatchedPath` extractor rejects with **500 "No matched path found"**
   (`extract/rejection.rs:173-182`), breaking `unknown_route_is_not_found`, which asserts 404
   (`tests/http_routes.rs:76-90`). Only `route_layer` preserves 404.
3. **Rule 1's guarantee is false where the plan puts the layer.** `route_layer`/`layer` wrap only
   routes registered *before* the call — the codebase already carries this warning
   (`src/auth/layer.rs:14`). If applied at the end of `v1::router()`, a route added *after* is **not
   wrapped at all**: reachable and unauthorized, not "dead until it is classified". §3 only admits the
   root-router hole; this second, nearer hole is unstated and is the likelier mistake, because the
   natural way to add a route is to append `.route(...)` at the end of the chain.

**Decision:** name the exact installation site and expression (my read: `api::router_with_auth`
should compose `router().route_layer(middleware::from_fn(authorize)).layer(auth)`, which covers
`/api` wholesale, preserves 404, keeps authorize inside `AuthLayer`, and is append-safe); and restate
rule 1's guarantee with its real boundary.

### B5 — There is no `Role` type, no ordering, and no path from `Identity.roles` to a decision
**Scope:** §5 lines 163-180; `src/auth/mod.rs:59`, `:122-171`; `src/auth/config.rs:98`.
`Identity.roles` is `BTreeSet<String>`. There is no `Role` enum anywhere in `src/` and no ordering.
§5's "`RoleMap` … already maps provider groups onto these three names" is **false as a code claim**:
`RoleMap::parse` accepts *any* target string (`src/auth/mod.rs:144-153`;
`RoleMap::parse("staff=wizard")` succeeds), and `IMMORTAL_AUTH_DISABLED_ROLES` is `split_roles` of an
unvalidated env string (`src/auth/config.rs:98`). So `Identity.roles` can legitimately contain names
that are not viewer/operator/admin.

**Decisions the plan must make, all four:** (a) the `Role` type, where it lives, and how
`viewer < operator < admin` is realised (derived `PartialOrd` on declaration order, or an explicit
`rank()`); (b) `&str → Option<Role>` and what happens to an unmapped name (silently ignored, or
refused at startup — §5's "the hierarchy lives here and nowhere else" argues for startup validation
of `IMMORTAL_AUTH_ROLE_MAP`/`IMMORTAL_AUTH_DISABLED_ROLES` targets, a new config check in a module
the plan does not touch); (c) how `permits` combines a set with a minimum (max role held ≥ required,
presumably — say it); (d) the relationship between §5's `permits(&Identity, Action) -> bool` and §6's
`required_role`, two differently-named functions for one surface, never reconciled.

### B6 — P1's second done-criterion is not executable as specified
**Scope:** §6 line 188.
"A route removed from `CLASSIFICATION` answers 403." `CLASSIFICATION` is a private item in
`src/auth/authorize.rs`; `tests/` files compile as separate crates (that is why `src/testing.rs`
exists, `src/testing.rs:17-18`), so no test can remove an entry. Nor can a test add an unclassified
route: appending `.route(...)` after the `route_layer` call produces a route the layer never sees
(B4.3), so the test would observe **200, not 403** — and would read as a failure of the test rather
than of the layer.

**Decision:** give the lookup a public, table-parameterised form
(`pub fn classify(table: &[Entry], method: &Method, path: &str) -> Option<Classification>`) and assert
on *that*, plus one end-to-end assertion against a deliberately-unclassified route registered
*before* the layer in a test-only router; or state a different criterion.

### B7 — P1 depends on a mechanism P2 delivers; P1 is not self-contained
**Scope:** §3 lines 70-71 vs §6 line 189, §7 lines 202-212.
§3 rule 1 requires an unclassified route to "emit an audit record at `error`"; §7's record is
explicitly P2. There is no audit module in the repo — `grep -i audit src/` returns four hits, all doc
comments. So P1 either ships rule 1 without its logging half, or pulls §7's field list forward into
P1 — which is the right answer, since a denial nobody can see is not shippable.

### B8 — The plan has no file-change list and no statement of the module's public surface or its call sites
**Scope:** whole document. Direct violation of the standard's Target Scope requirement.
The only hint is the comment `// src/auth/authorize.rs` inside the §3 code block. Not stated
anywhere: that `src/auth/mod.rs` needs `pub mod authorize;` (its `pub mod` list is at `:16-19`, and
the module doc at `:11-14` asserts "There is no authorization" and must change); which function
installs the layer and in which file; where the startup check is called from (`src/server.rs` has one
composition site at `:239-252`); whether `src/testing.rs` grows a `viewer_verifier()`; and which test
file is created. For P1 the real list is: `src/auth/authorize.rs` (new), `src/auth/mod.rs`,
`src/api/mod.rs` **or** `src/api/v1/mod.rs`, `src/server.rs`, `src/testing.rs`,
`tests/http_routes.rs` (B3), `tests/authorization.rs` (new). An implementer must derive all seven.

## Majors

- **M1 — The startup check has no location, no function, no mechanism, and no `Action::ALL`.**
  §4 lines 154-157 name no function, no module, no call site, and do not say whether it is a runtime
  panic, a `Result` from a loader, or a unit test. It cannot be a `const` assertion: `Method`'s
  `PartialEq` is not `const fn`. It needs an `Action::ALL`. **`strum 0.27.2` with `features=["derive"]`
  is already a direct dependency (`Cargo.toml:54`)**, so `#[derive(strum::VariantArray)]` or
  `EnumIter` is free — but the plan must pick one. Also worth deciding on merit: the check's only
  yield is "an action nothing routes to", a dead-code smell, not a safety property; a `#[test]` gives
  the same signal without adding a crash mode to `main`, and a boot panic runs *after* the
  Redis/kube/socket setup above it. Note `testing::test_router` would not call a `main`-only check, so
  under "panic" the check is unexercised by the suite.
- **M2 — `Classification::Unauthenticated` is dead twice over, and three routes the plan keeps in
  force are unclassified.** No §4 row uses it; and the layer sits *inside* `AuthLayer`, which rejects
  an unauthenticated caller with 401 before dispatch, so the variant is unreachable by construction —
  as is the `None` arm of B1's `Option`. I grepped: there is **no** route in the repo that must be
  reachable without a role, and `src/server.rs` registers no root-level `.route()`. **But** this plan
  keeps `auth-plan.md` §13 in force, and §13 mandates `GET /api/v1/auth/metrics`
  (`auth-plan.md:371`) — inside the layer's subtree, absent from §4, therefore **403 by rule 1** —
  plus §14's `/healthz`, `/readyz` (`:390`), whose correct home *is* `Unauthenticated`.
- **M3 — Rule 1's key is ambiguous (path vs `(method, path)`), and the method-keyed reading turns
  every 405 and every `HEAD` into a 403 plus an `error`-level "deployment defect".** The `const` is
  keyed `(Method, &str, …)`; the prose says "A **path** absent from `CLASSIFICATION`". Under the
  method-keyed reading, `route_layer` wraps the whole `MethodRouter`, so `PUT /v1/history` reaches
  `authorize` with a valid `MatchedPath`, misses the table, and answers **403 instead of 405**. And
  axum routes `HEAD` to `get` handlers by default, so `HEAD` on any of the 24 GET routes is
  `(HEAD, "/history")` → absent → 403 **and an `error`-level record**. Any authenticated caller can
  flood the error log and any alerting built on it. Under the path-keyed reading,
  `DELETE /history/{id}` and `GET /history/{id}` collapse to one entry and §5's admin/viewer split
  becomes unexpressible. **Decision:** key on `(method, path)`, and state the three fallbacks —
  method-miss returns 405 not 403, `HEAD` maps to the `GET` row, `OPTIONS` is handled by CORS outside
  the layer.
- **M4 — The 403 is unspecified: body, headers, error type, and CORS.** `AppError::Forbidden` already
  exists with a fixed body and the right doc rationale (`src/error/mod.rs:42-44`, `:131-138`), and the
  `Identity` extractor already returns it (`src/auth/layer.rs:131`). The plan never says to use it, so
  an implementer may hand-roll a second 403 shape, and a denial becomes indistinguishable from the
  extractor's "no layer ran" 403 in both body and logs. Also undecided: whether the response carries
  `WWW-Authenticate` (it must not). On CORS: in production CORS is applied *outside* the nest
  (`src/server.rs:241-246`), so a 403 does carry headers — but **two** `CorsLayer`s are stacked, which
  yields two `Access-Control-Allow-Origin` values and is rejected by browsers, so `auth-plan.md`
  constraint 3 is unmet *today*. And the test seam has **no** CORS layer (`src/testing.rs:105`), so no
  test can assert it. **No phase owns the CORS collapse.**
- **M5 — No derives, no lookup function, no `Action` surface for §7.** `Action` is named in P1 but
  never declared — no variant list in code form, no derives. P1 needs at minimum
  `Copy, Clone, Debug, PartialEq, Eq`, a `VariantArray`/`EnumIter` for M1, and a stable
  `as_str()`/`Display` for the §7 record. `Classification` likewise has no derives. And **the lookup
  is never specified**: no function name, no signature, no return type for a miss. The prose implies a
  linear scan of 37 entries, which is correct and cheap — but say so, or an implementer reaches for
  `phf` or a `LazyLock<HashMap>` and you have taken a dependency decision by accident.
- **M6 — §5's role assignment is complete but partly prose where the code is a `match`.** Credit
  first: I enumerated it — viewer 11, operator +8, admin +2, exactly the 21 in §4, none unassigned,
  none duplicated. Better than most such tables. But "adds … **the cron mutations**" is prose for
  three variants in a construct whose entire justification is exhaustiveness-by-`match`. The
  asymmetry it conceals is a live trap: `DeleteCron` is `operator` while `DeleteWorkflowHistory` is
  `admin`. Enumerate all 21 arms.
- **M7 — §13's authorization counters have no phase.** The header keeps §13 in force; §13 requires an
  `AuthMetrics` counter of "authorization decisions by action and decision". §6's five phases include
  audit (P2) but no metrics, and §9's non-goals do not drop them.
- **M8 — No test plan, and the one enforcement test the plan needs is unnamed.** §9 correctly declines
  a router-walking test but then names **no** test that proves enforcement, leaving the plan's
  strongest claim untested on purpose. Two feasibility notes: **the viewer fixture is constructible
  today** — `DisabledVerifier::new("default", BTreeSet::from(["viewer".into()]))`
  (`src/auth/dev.rs:27-37`) behind `testing::test_router_with_verifier` (`src/testing.rs:100-106`) —
  so P1's third criterion is executable, modulo B3's prefix and modulo `GET /workers` actually
  returning 200 against `unconnected_redis_pool()`, which the plan asserts without checking (the
  existing suite uses `/v1/logging/metrics` precisely because it touches no Redis,
  `tests/http_routes.rs:52-56`; `get_history` against that pool is a **500**, `:96-111`). And **CI now
  runs the suite**: `.gitlab-ci.yml:66-91` has a `test` job with a Redis service. The predecessor
  review's "no `cargo test` in CI anywhere" is **RESOLVED**; phase gates are enforceable. Good news
  the plan does not claim and should.

## Nits

- **N1** — §4's completeness claim is **true**: 37 registrations in `src/api/v1/mod.rs:13-71`, all
  distinct; the §4 table has exactly the same 37 `(method, path)` pairs, no phantoms; 21 actions is
  also exact. Recorded so the next pass does not re-count.
- **N2** — §3's RC1-rebuttal table is sound on all four rows; the engine.io row is correct
  (`src/server.rs:238-246`). "Runs before the handler" is structurally true for `route_layer`.
- **N3** — `api::router()` is documented as existing "only for tests that mean to drive a handler with
  no layer in front of it" (`src/api/mod.rs:8-9`). If the authorize layer is installed inside
  `v1::router()` (B4), that router becomes authorization-without-authentication and answers 403 to
  everything, silently invalidating its stated purpose.
- **N4** — §10 Q4 (D7) is correctly carried and correctly framed as parallel work; no finding.
- **N5** — §1's 85 passing tests and `the_shipped_router_authenticates_before_dispatch` both check out
  (`tests/http_routes.rs:26-50`). §1 is accurate.

## Unit-by-unit critical path for P1

| # | Unit | State | Why |
|---|---|---|---|
| 1 | `src/auth/authorize.rs` created; `pub mod authorize;` added; module doc corrected | **UNDERSPECIFIED** (B8) | File named only in a code comment; declaration site and doc correction unmentioned |
| 2 | `enum Action` (21 variants) + derives | **UNDERSPECIFIED** (M5) | Variants derivable from §4; derives and `as_str`/`VariantArray` are implementer choices |
| 3 | `enum Classification` | **UNDERSPECIFIED** (B2, M2, M5) | Written out, but `Unauthenticated` is unreachable and derives are absent |
| 4 | `CLASSIFICATION` table | **BLOCKED** (B2, B3, M3) | Does not compile as a `const`; all 37 keys are the wrong strings; the method dimension is unresolved |
| 5 | The lookup function | **BLOCKED** (B6, M5) | No name, no signature, no miss-return; must be table-parameterised and public for the done-criterion to be testable |
| 6 | `enum Role` + ordering + `&str → Role` + unknown-name policy | **BLOCKED** (B5) | Does not exist; §5's claim that `RoleMap` constrains the names is false |
| 7 | `required_role(Action) -> Role` | **UNDERSPECIFIED** (M6, B5) | Assignment complete but one group is prose; depends on unit 6 |
| 8 | `permits(&Identity, Action) -> bool` | **BLOCKED** (B5, M6) | Two names for one function, no set-vs-minimum rule, depends on 6–7 |
| 9 | `async fn authorize(...)` | **BLOCKED** (B1) | `Option<Identity>` does not compile in axum 0.8 |
| 10 | The 403 response | **UNDERSPECIFIED** (M4) | `AppError::Forbidden` exists and is the obvious answer; the plan does not choose it |
| 11 | `route_layer` installation site | **BLOCKED** (B4, B3) | Q2 left open, its rationale false, placements behaviourally different (404→500), and the natural placement falsifies rule 1 |
| 12 | Rule-1 `error` audit record | **BLOCKED** (B7) | Mechanism arrives in P2; no audit module exists |
| 13 | Startup check + call site | **UNDERSPECIFIED** (M1) | No function, no location, no test-vs-panic, no `Action::ALL`; `strum` available but unnamed |
| 14 | Test seam change (`src/testing.rs`, nine URIs) | **BLOCKED** (B3) | Required by the prefix resolution and listed nowhere; §10 Q1's "nothing else changes" is false |
| 15 | `tests/authorization.rs` | **UNDERSPECIFIED** (M8, B6) | Viewer fixture available and criteria nearly executable; the unclassified-route case is not, and the 200-route may be a 500 |
| 16 | §13 authorization counters | **MISSING** (M7) | Declared in force, owned by no phase |

**READY: 0 of 16. BLOCKED: 8. UNDERSPECIFIED: 7. MISSING: 1.**

## Verdict

**Revise.** Replacement would waste real assets: §4's catalog is verified exact, §5's role assignment
is complete, the pre-handler `route_layer` shape genuinely does defeat all four RC1 defects, and the
`Scope::narrow`/`WorkerOwner` reasoning in §2–§3 that justifies building no resource entity is
correct and is the plan's best contribution. But the plan **fails the Zero-Decision Rule at the first
four units of its own critical path**, and it fails it in the same way its predecessor did: the one
chokepoint signature it mandates does not compile (B1), and the one data structure it mandates does
not compile (B2). The highest-value single fix is **B3/B4 together** — resolve Q1 and Q2 from the
source (the answer is `/api/v1/...` and `route_layer` on `api::router()`, with the test seam moved to
mount at `/api`), because until the key string is settled, the table, the tests, the seam and rule 1's
guarantee are all unfixed. §10 Q1's "the keys change and nothing else does" is the single most
load-bearing wrong sentence in the document.
