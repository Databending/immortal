# Implementation Readiness Report — `docs/authorization-plan.md` revision 2

**Lens:** `egm-implementation-readiness` · **Two independent instances (A, B)**, merged.
**Standards:** `implementation-readiness-standard.md` (A), `re-implementation-standard.md` (B)
**Target:** `docs/authorization-plan.md` (403 lines, revision 2) · **Verdict:** revise

---

## Headline

Revision 2 is a large, mostly honest improvement. The mechanism (§5.1–§5.3) is now **correct against
axum**, which revision 1 was not, and both instances independently verified every external claim the
mechanism rests on. But as an executable instruction set it fails this standard for three independently
sufficient reasons:

1. **The middleware itself — the thing P1 ships — has no signature, no form, no extraction mechanism
   and no stated layer ordering.** Revision 1's broken signature was deleted rather than replaced.
2. **Five of the 38 table keys no longer match the route registrations**, reinstating revision 1's exact
   failure mode at 1/7 scale.
3. **§6's centrepiece decision, the payload line, is factually false against the code** — the two viewer
   routes it exempts return payload *content* inline.

**Unit scores.** Instance A: of eighteen implementable units on P1's critical path, **3 READY,
9 UNDERSPECIFIED, 6 BLOCKED**. Instance B: of twenty, **4 READY, 6 UNDERSPECIFIED, 10 BLOCKED**.
(Revision 1: 0 of 16 READY.) Either normalisation, the ratio is the point: **nothing on the decision
path is READY, and P1 cannot be executed from this document.**

---

## The unit table (merged; B's twenty-row decomposition, annotated with A's findings)

| # | Unit | State | Missing artifact |
|---|---|---|---|
| 1 | `pub fn app_router(auth) -> Router<AppState>` in `src/api/mod.rs` | **READY** | Code given verbatim §5.1; typechecks — `router_with_auth` returns `Router<AppState>` (`src/api/mod.rs:22-24`) and both consumers apply `with_state` afterwards |
| 2 | `router_with_auth` rewritten to install the authz `route_layer` | **BLOCKED** | No code. Ordering relative to `.layer(auth)` never stated; the inverted order compiles and 403s everything (F2) |
| 3 | `src/server.rs:255-268` recomposition around `app_router` | **UNDERSPEC** | Plan never says what happens to `CorsLayer::very_permissive()` (`:243`), the `ServiceBuilder{CorsLayer::permissive(), SocketIo layer}` (`:258-262`), or where `.with_state` goes (`:263`). Dropping the `ServiceBuilder` silently kills engine.io |
| 4 | `src/testing.rs:105` → `app_router(...).with_state(state)` | **READY** | — |
| 5 | `tests/http_routes.rs` URI prefixes | **UNDERSPEC** | Plan says "six `.uri(` values"; there are **ten call sites and eleven `/v1/...` literals** (`:37, :64, :82, :103, :152, :175 ×2 consumed at :181, :211, :239, :264, :289`) plus stale doc comments at `:7` and `:54` |
| 6 | `enum Verb` + `Method → Verb` | **BLOCKED** | Four variants named; no conversion fn, and **no rule for `PUT`/`OPTIONS`/`TRACE`/`CONNECT`** (F4). Decides the status code of P1's own "wrong verb answers 405" criterion |
| 7 | `enum Role { Viewer, Operator, Admin }` | **READY** | Derives given verbatim §7 |
| 8 | `&str → Option<Role>` | **UNDERSPEC** | The three literal strings are never written in the document; case-sensitivity undecided (`split_roles` does not lowercase — `src/auth/config.rs:220-222`; `RoleMap::parse` trims but does not case-fold — `src/auth/mod.rs:144-149`) |
| 9 | `enum Action` (23 variants) | **UNDERSPEC** | Never declared. Variants inferable from §6's column; no derives (the `static` needs fieldless+`Copy`); no `as_str`/`Display`, which §10's audit record needs |
| 10 | `static CLASSIFICATION` (38 rows) | **BLOCKED** | Five rows' parameter names do not match the registrations (F1); row 15's route does not exist (F6); the key's provenance (`MatchedPath::as_str()` vs `OriginalUri`) is implied, never stated |
| 11 | `fn lookup(verb, path) -> Lookup` | **UNDERSPEC** | `enum Lookup` exists only as a trailing comment `// Found(Action) | WrongVerb | Unknown`; no declaration, no derives, no visibility |
| 12 | `pub fn required_role(action) -> Role` | **READY** | Signature + exhaustive-match rule + the full 23-row mapping in §6 |
| 13 | `pub fn permits(&Identity, Action) -> bool` | **UNDERSPEC** | The predicate is never written. `>=` is inferable from "Ord is the hierarchy" + §9's "admin satisfies every action", but inferable is not stated. No behaviour for `effective_role() == None` beyond "denied" |
| 14 | `Identity::effective_role() -> Option<Role>` | **UNDERSPEC** | Depends on unit 8. Rule ("maximum of recognised names", `None` denies) is stated ✓ |
| 15 | **The layer (`authorize`)** | **BLOCKED** | §5.4 names the item and nothing else: no form, no signature, no statement of how it reads `Identity` or `MatchedPath`, how it reaches `next`, what it returns, or what happens when the `Identity` extension is absent (F2) |
| 16 | Audit record emission | **UNDERSPEC** | Nine fields + target + two denial levels given ✓; **no level for a permit**, no field rendering (`roles: BTreeSet<String>`, `kind: PrincipalKind`), no statement whether rule 2 (405 pass-through) emits a record — yet goal 2 is "every decision produces one record" |
| 17 | `validate_role_names` | **BLOCKED** | No signature, no return type, no reachable input (F5), call site given only as "startup" |
| 18 | The second of "both startup checks" (§9 P1) | **BLOCKED** | Never named anywhere in the document (F7) |
| 19 | Sub-admin test fixtures in `src/testing.rs` | **BLOCKED** | Not in §5.4's modified list (which lists `testing.rs` only for "call `app_router`"); "a role one step below" `viewer` is undefined (F8/F12) |
| 20 | `tests/authz_routes.rs` per-row sweep | **BLOCKED** | Depends on 19; row 15 unsatisfiable (F6); one stated criterion is factually false (F3); no stated predicate |
| — | `pub mod authz;` in `src/auth/mod.rs` | **READY** | Declaration site stated explicitly |

---

## Blockers

### F1 — Five of the 38 catalog keys do not match the route registrations
§6 rows 34–36 write `{tq}`; `src/api/v1/mod.rs:45,46,48` register `{task_queue}`. Row 37 writes
`/queued-workflows/{id}`; `:52` registers `{workflow_id}`. Row 38 writes
`/queued-activities/{id}/{aid}`; `:56` registers `{workflow_id}/{activity_id}`. `MatchedPath` yields the
registered template verbatim, so as written those five rows key nothing and `pause_queue`,
`resume_queue`, `reorder_queue_workflows`, `cancel_queued_workflow` and `cancel_queued_activity` — five
mutations — fall to rule 1 and answer 403 for everyone, in production and in the harness. This is RC1 in
miniature, in a table the consolidated review recorded as character-exact and said "should survive the
revision intact". The per-row sweep would catch it on first run, which is the mitigation working; it is
still a defect in the document that is the single source of truth for the table.

### F2 — The layer has no signature, no form, and no stated position relative to `AuthLayer`
§5.3 states three rules and never says what the layer *is*. Three mutually incompatible implementations
all satisfy the prose: `middleware::from_fn(authorize)` with an `Identity` extractor argument;
`middleware::from_fn` reading `parts.extensions.get::<Identity>()`; or a hand-written
`tower::Layer`/`Service` pair, which is the established house pattern (`src/auth/layer.rs:49-119`) and
the one a reader will copy. They differ in observable behaviour on the case the document never covers:
**no `Identity` in extensions.** With an extractor you inherit `AppError::Forbidden` by accident
(`src/auth/layer.rs:123-133`); with a hand-written layer you must choose.

**And the ordering is load-bearing and unstated.** `PathRouter::layer` and `PathRouter::route_layer`
both call `endpoint.layer(...)` (`path_router.rs:285-341`), so **the last-applied layer is the
outermost**. `router().route_layer(authz).layer(auth)` is correct;
`router().layer(auth).route_layer(authz)` compiles and puts authz *outside* authentication, the
`Identity` is absent from extensions on every request, and **every route 403s** — every test red for a
reason the document does not explain. The plan does not close this choice, and it is the same class of
fail-closed-at-API-scale failure R1 exists to prevent.

R8 asked for self-narration to be deleted; **what sits in the exact place the signature belongs is
"Revision 1 claimed … that was false and is withdrawn". Deleting a non-compiling signature is not the
same as specifying one.**

### F3 — "An unknown path under `/api/v1` answers 403" is false, and the document says so itself two sections earlier
`PathRouter::nest` flattens and registers only concrete paths (`path_router.rs:206-244`); there is no
wildcard for the nest, so `/api/v1/no-such-route` fails `node.at` and returns `Err((req, state))`
(`:388`, `:418`), falling to `fallback_router`/`catch_all_fallback` — **404**, as
`unknown_route_is_not_found` (`tests/http_routes.rs:76-90`) already asserts at `/v1`. §5.3 states this
correctly; §9 P1's criterion contradicts it, and the adjacent criterion "an unmatched path answers 404"
describes the same request.

Consequence for the implementer: **rule 1 is reachable only for a route that is registered in
`v1::router()` but absent from `CLASSIFICATION`** — which cannot be provoked without adding a route, and
the document gives no test construction and no visibility for `authorize` that would let a test build
its own three-level router. Two of P1's criteria are the same request and one of the two answers is
wrong. Implementing the criterion literally would also break a passing test, colliding with "no
previously passing test changes behaviour".

### F4 — `PUT`, `OPTIONS`, `TRACE`, `CONNECT` have no rule
`Verb` is `Get|Post|Patch|Delete`. §5.2 records that `OPTIONS` never reaches the layer — true in
production (`tower-http-0.6.7/src/cors/mod.rs:679-690` short-circuits *every* `OPTIONS`, verified) but
**false in the harness**, which has no CORS layer at all (`src/testing.rs:100-106`) — the very divergence
§5.1 exists to abolish. For a method outside the enum the implementer must choose between "treat as
rule 1 → 403" and "treat as rule 2 → `next` → 405", and that choice decides whether P1's "a wrong verb
answers 405" criterion passes when written with `PUT`, which is the obvious method to write it with.

### F5 — `validate_role_names` has no reachable input
`RoleMap.entries` is private and the type exposes only `parse`, `map`, `is_empty`
(`src/auth/mod.rs:127-171`) — there is no accessor for the mapped targets. `AuthConfig` exposes only
`mode`; `Settings` and its `Disabled { roles }` are private (`src/auth/config.rs:58-67`, `:97-99`), and
`AuthConfig::build(self)` consumes the config and returns `Box<dyn Verifier>` (`:116`), erasing both.
`src/server.rs` is a **separate crate** (`use immortal::auth::config::AuthConfig;`, `:48`), so it cannot
read the role map at all; and `Settings` is invisible even to `crate::auth::authz`, a sibling module.
**`src/auth/config.rs` is not in §5.4's modified-file list.**

Scope is also undecided: §7 names `IMMORTAL_AUTH_ROLE_MAP` only, while `IMMORTAL_AUTH_DISABLED_ROLES`
(`config.rs:98`) and the role list inside `IMMORTAL_AUTH_STATIC_TOKENS` (`:230-235`) are equally
unvalidated strings reaching `Identity.roles`. The prior review's remedy named the first two
explicitly; revision 2 covers one of three. No signature, no return type, no error type, and no
statement of *which* startup path calls it (§9's "refuses the boot" cannot apply to `src/testing.rs`).

### F6 — Row 15 (`GET /auth/metrics`) is in the table P1's gate must sweep, and P1 does not create it
§5.4's "Created" list is `src/auth/authz.rs` and `tests/authz_routes.rs`; no handler, no `.route()`
line, no `AuthMetrics` struct, and `src/api/v1/mod.rs` is not even in the Modified list. A `oneshot`
against `/api/v1/auth/metrics` answers 404, so "a per-row sweep asserts all 38 rows, each as a permitted
role and as a role one step below" is unsatisfiable as written. Either the row leaves the table until
the route lands, or P1 grows a handler the file list does not contain (and then owes the `AuthMetrics`
counters live `auth-plan.md` §13 also mandates — currently unowned by any phase).

### F7 — "Both startup checks" names a deliverable the document never defines
§9 P1's "what lands" column and §5.4's "`src/server.rs` (call `app_router`, startup checks)" are both
plural; the document specifies exactly one (`validate_role_names`, §7). No second candidate is stated
anywhere — not the CORS collapse (§13 Q3 says explicitly it is not a P1 blocker), not the
`IMMORTAL_AUTH_MODE` check (already shipped, `config.rs:84-88`). §7's exhaustiveness argument is
explicitly a *compile* error, not a startup check. An implementer cannot ship "both" of something when
only one exists.

### F8 — P2's rollback does not work
"Set `IMMORTAL_AUTH_DISABLED_ROLES=admin` and tier 1 behaviour returns" — `VAR_DISABLED_ROLES` is read
**only** inside the `AuthMode::Disabled` arm (`src/auth/config.rs:95-99`). In `oidc` mode, which is what
P2 ships, the variable is inert. Restoring tier 1 requires `IMMORTAL_AUTH_MODE=disabled` **and**
`IMMORTAL_AUTH_DISABLED_ROLES=admin`, which is exactly how `0002` D8 defines tier 1 (`:44-48`). The
variable's name invites precisely this misreading ("roles that are disabled" vs "roles granted by
`disabled` mode") and the plan fell into it. **A rollback column whose entry is a no-op is worse than an
empty one.**

### F9 — The payload line, §6's "one decision needing sign-off", rests on a false premise
§6 asserts: "`GET /history/{id}` returns `args` as `BlobRef`s and stays viewer; fetching the blob
becomes operator." `WorkflowHistoryMetadata::get_opt` builds each arg with
`get_blob_ref(con, key, None, Some(meta))` (`src/history_metadata.rs:150-164`) and the output the same
way (`:166-179`); `get_blob_ref` defaults `max_size` to **100 000 bytes** and, for any blob at or under
it, returns `loaded: true, data: Some(data)` (`src/history.rs:1039-1067`). `BlobRef` derives `Serialize`
with `pub data: Option<Vec<u8>>` and `pub metadata` (`:1158-1175`).

So **route 7 (`GET /history/{id}`, viewer) already returns the caller's workflow argument and output
bytes inline** for every payload under 100 KB — as does **route 6 (`GET /history`, viewer)**, since
`get_all` calls the same `get_opt` per id (`src/history_metadata.rs:411`). `ReadWorkflowPayload` at
operator on routes 9/10 therefore buys nothing: the same bytes are viewer-readable one route over.

The judgement call is defensible as a *goal*; the document presents it as already true of the code, and
**the sign-off it asks for would be given against a false description.** Fixing it is not a wording
change — either routes 6 and 7 become operator (gutting `viewer`), or `get_opt` grows a
`max_size: Some(0)` / metadata-only mode, which is code this plan does not schedule.

---

## Majors

**F10 — `src/server.rs`'s remaining composition is unspecified.** §5.1 gives `app_router` and says
"`src/server.rs` and `src/testing.rs` both call it", but `server.rs:255-268` also applies two CORS
layers and the SocketIo layer and then `.with_state`. Dropping the `ServiceBuilder` block silently kills
engine.io (the layer is what intercepts `/socket.io`); the plan never writes the replacement expression,
never says `with_state` stays in `server.rs`, and never says `app_router` deliberately excludes them —
so "the harness and production compose identically" remains true only of the nest, which is the part
that matters for the key but not the part an implementer is reading the sentence to learn. The tonic
service is a separate `Server::builder()` on port 10000 (`:298-323`) and is unaffected.

**F11 — "`HEAD` on a GET route answers as before" has no "before".** No test in the repository issues a
`HEAD` or a wrong method (`grep -n 'HEAD\|method("PUT' tests/` → no matches). The criterion has no
reference point in the suite; the expected value (200, empty body, per `method_routing.rs:1385-1390`) has
to be inferred and written from scratch, and the plan does not name the route to write it against.
`/api/v1/logging/metrics` is the only GET route that answers 200 against an unconnected pool.

**F12 — "A role one step below" is undefined at the bottom of the lattice.** 11 of the 23 actions (18 of
38 rows) are `viewer`. One step below `Viewer` is `effective_role() == None`, i.e. an identity with no
recognised role name. That fixture is constructible — `DisabledVerifier::new(tenant, roles)` is public
(`src/auth/dev.rs:27-37`) and `Identity::new` accepts an empty role set (`src/auth/mod.rs:79-108`), so
`viewer_verifier()`/`operator_verifier()`/`no_role_verifier()` are three two-line siblings of
`admin_verifier()` (`src/testing.rs:86-89`) behind `test_router_with_verifier` (`:100-106`) — but the
document never says that is what "one step below" means, and §5.4's modified-file list mentions
`src/testing.rs` **only** for "call `app_router`". The fixtures are unnamed work.

**F13 — P2's gate needs infrastructure that does not exist and is not named.** "With `oidc` against a
test issuer" requires a local JWKS endpoint and signed tokens; `AuthConfig::build` in oidc mode performs
real discovery and a real initial fetch and fails the build if the provider is unreachable
(`src/auth/config.rs:138-152`). The in-process path exists — `OidcVerifier::with_keys` and
`KeySet::from_jwks_json` are public (`src/auth/oidc.rs:214`, `:540`) — but **nothing in the crate signs a
JWT**: `grep "jsonwebtoken::encode|EncodingKey"` over `src/` returns zero hits, and the oidc unit tests
construct `Claims` structs directly and sign nothing (`:461-499`). So P2 needs a keypair fixture, a JWKS
document, a signing helper and a `testing.rs` entry point, none of which appear in §5.4 or in any
phase's "what lands". **`static-token` mode already produces a role-bearing identity from a token**
(`config.rs:100-105`, `:224-241`; test at `:344-355`) and would satisfy the identical assertion at a
fraction of the cost. The plan does not consider it.

**F14 — Residual supersession contradictions.** §2 declares `auth-plan.md` §12 "Live except its
policy-directory and `ValidationMode` half". §12 as it stands still lists
`IMMORTAL_AUTHZ_AUDIT (denials | all)` and `IMMORTAL_POLICY_BYPASS` and still says startup refuses when
"the policy set fails schema validation; the §9.4 `forbid` pass fails" (`auth-plan.md:359-373`) — all
dead with §9, all live by this disposition. §13's "`denials` (the default) records denials and allowed
mutations" (`:385-386`) directly contradicts §10's "One record per decision", and §2's row 13
supersedes §13 only "where it names Cedar policy ids". §10 also drops §13's `source` field without
saying so. Separately, `0002` D9's parked note still lists "the route fold" and "the `authorize()`
chokepoint" among the engine-independent work (`:100-101`), and `http-port-prerequisites.md:481-486`
still justifies the run-route aliases *because of* the fold. The D8 gate bullet *did* land correctly
(`:77-83`, conditioned on P2 **and** the socket plane **and** D7), the "Decides for" header *does* name
this document (`:9-10`), `auth-plan.md:3-9` carries the banner, and `http-port-prerequisites.md:527-530`
carries the §8 paragraph. **R6 is ~85% done.**

**F15 — No intra-P1 ordering beyond "first unit", against a one-commit rollback.** §5.1 calls the
composition "P1's first unit"; nothing orders units 2–20. P1's rollback is "revert one commit", which
implies a single squashed commit, but the criterion "no previously passing test changes behaviour"
implies intermediate green states. The composition move alone (units 1, 3, 4, 5) is green and
independently revertible, and it is the one unit the document itself calls a pre-existing latent defect;
the plan does not say whether to land it separately. If P1 is one commit it is a very large one and the
criterion cannot be evaluated incrementally.

---

## Nits

- §3's "85 tests pass" may be stale: instance B counted 78 `#[test]`/`#[tokio::test]` under `src/` and
  16 under `tests/` (94) at `7b7b53c`, which added `src/loki.rs` with 7. The review verified 85 at
  `cffe301`, so the number was right when written. `0002` says 83 (`:176-177`) from the same command.
- §6's "`/healthz` and `/readyz` … are root-level, outside this layer" reads as present-tense fact;
  neither route exists anywhere in `src/` (grep: only doc mentions).
- §5.5 still says `owner` "is a `WorkerOwner { worker_id, instance_id }`"; it is `Option<WorkerOwner>`
  (`src/history_metadata.rs:35`). The prior review listed this correction; it was not made. Immaterial
  to the argument.
- §6 cites `immortal-lib/proto/immortal.proto:195` for `input`; `:195` is the message header, the field
  is `:198`. `RequestStartActivityOptionsV1.activity_input` is `:213`. Both claims are substantively
  correct.
- §5.2 "route_layer on `api::router()`" could be read as *inside* `fn router()`, which would make the
  deliberately-unauthenticated `api::router()` (`src/api/mod.rs:8-12`) 403 everything. "inside
  `router_with_auth`" resolves it, but the two phrases are in one sentence.
- Three doc comments become false after P1 and are not in the modified list: `src/auth/mod.rs:11-14`
  ("There is no authorization. Nothing calls an `authorize()`"), `src/auth/layer.rs:9-12`,
  `tests/http_routes.rs:7`.
- §13 Q3's "it touches the same file as `app_router`" is wrong: CORS is in `src/server.rs:243/257/258-262`,
  `app_router` in `src/api/mod.rs`.
- The companion table calls `ws-authz-plan.md` "A precondition, not a follow-up" while §9 schedules the
  same work as P3, a follow-up phase gated on D8. Both are defensible readings of §8; side by side they
  read as a contradiction. **For the record: neither missing document blocks P1 or P3's start**, and the
  plan's own "Owner: unassigned" blocks nothing in P1 — it blocks only §6's role-line sign-off, which
  §11's risk row correctly places before P2.

---

## External claims — verified independently by both instances

| Claim | Verdict |
|---|---|
| (a) A layer inside a **doubly** nested router observes `/api/v1/...` | **True.** `nest` flattens and re-registers each inner route at the concatenated path, wrapping the existing endpoint — which already contains our layer — with `StripPrefix`/`SetNestedPath` *outside* (`path_router.rs:221-241`). `MatchedPath` is set once from the root `route_id_to_path` before the endpoint is called (`:392-399`), so the layer reads the full template. The cited single-nest test is exact: `assert_eq!(matched_path.as_str(), "/{a}/{b}")` at `matched_path.rs:282`. **Note the layer must read the extension, not `req.uri().path()`**, which at that point is `/v1/...` (post-`/api` strip, pre-`/v1` strip) — the document never says which. |
| (b) `route_layer` on `api::router()` makes a route appended inside `v1::router()` inescapable | **True.** `v1::router()` is complete before nesting; `PathRouter::route_layer` maps over all `self.routes` as they stand after the nest (`path_router.rs:326-333`). |
| (c) Rule 2: path present, verb absent → `next` → 405 | **True.** `Router::route_layer` → `PathRouter::route_layer` → `Endpoint::layer` → `MethodRouter::layer` (`routing/mod.rs:761-775`), which maps the 405 fallback too (`method_routing.rs:990`). `MatchedPath` *is* populated for a method mismatch, because path matching precedes method dispatch. Pass-through yields the method router's 405. |
| (d) 404 preserved because `route_layer` does not wrap the fallback | **True.** `routing/mod.rs:329-334` carries `fallback_router` and `catch_all_fallback` through untouched. |
| (e) axum dispatches `HEAD` to `get` without rewriting the method | **True** (`method_routing.rs:1385-1390`, `get_accepts_head`), so layer-level `HEAD→Get` normalisation suffices. And **no `head()` or `any()` registration exists in `src/`**, so `head_takes_precedence_over_get` (`:1392-1398`) is not a hazard today. |
| (f) `http::Method` drop glue; a `Copy` `Verb` permits the `static` | **True** in effect — `Method` is not `Copy` and a four-variant fieldless enum is, so `static CLASSIFICATION: &[(Verb, &str, Action)]` promotes. Conditional on `Action` also being fieldless, which the document states for `Verb` and not for `Action`. |
| (g) `Cargo.lock` has two axum versions; `immortal` resolves 0.8.7 | **True.** `Cargo.lock:337-339` (0.7.9) and `:364-366` (0.8.7); `Cargo.toml:39` requests `0.8.4` with default features, so `matched-path` is on — required, since the extension insert is `#[cfg(feature = "matched-path")]`. |

**Also verified in the plan's favour:** `AppError::Forbidden` → `{"type":"Forbidden","message":"Forbidden"}`
exactly (`src/error/mod.rs:44`, `:131-138`); the two CORS layers with `permissive` outermost emitting `*`
(`src/server.rs:243`, `:260`); `get_opt` fabricating `task_queue = "default"` at **exactly**
`src/history_metadata.rs:142`; `run.rs`'s deliberate no-logging comment at `:12-16`; the four
bare-`Json` handlers at `queues.rs:308, 337, 349, 361` (revision 1's one-handler-too-wide range is
fixed); `RunningProperties<T>` carrying no payload (`src/worker_state.rs:53-79`), so
`ReadRunningWork`-as-viewer is sound; and the `PurgeQueue` composition — `GET /queues/{task_queue}`
returns `QueuedWorkflow.workflow_id` and `QueuedActivity.activity_id`+`workflow_id` with no payload
(`src/api/v1/queues.rs:44-79`, `:319-335`), exactly what routes 37/38 need, **so the privilege boundary
does compose away and the demotion to operator is honest** (though the plan cites the wrong action as
the id source). The catalog is complete in both directions: all 37 `.route()` registrations appear, no
phantoms beyond the deliberate row 15, 23 distinct actions, each action on exactly one row with exactly
one role. **P2's route-number list is arithmetically correct**: "1–5, 8, 9, 10, 21, 22, 27–30, 33–38" is
exactly the twenty non-viewer rows — with the caveat that "permitted the rest" includes row 15, which
404s.

---

## R1–R8

- **R1 (settle the key) — answered in mechanism, broken in artifact.** `app_router` given verbatim;
  both call sites named and correct (`src/server.rs:256`, `src/testing.rs:105` — those are the only
  two); keys on `/api/v1/...`; Q1 and Q2 closed with the right citation and the right reason. Then five
  of the 38 keys are written wrong (F1) and the test-file change is miscounted by five (unit 5).
- **R2 (rule 1's three defects) — answered.** Placement, 403-vs-405, `HEAD` normalisation, the
  withdrawn claim and the `OPTIONS` note are all present and all correct against axum. Residue: methods
  outside `Verb` (F4) and the harness's missing CORS layer, which makes the `OPTIONS` note true of
  production only.
- **R3 (make the artifacts compile; build the role vocabulary) — partially answered, and evasive on the
  item that killed revision 1.** Fixed: the `static`/`Copy`-verb table, `Role` with derives and
  ordering, the `{"admin"}`-without-`{"viewer"}` rule, `permits`/`required_role` reconciled,
  `AppError::Forbidden` named, a file list, a module declaration site. Not fixed: the layer's signature
  (F2 — **removed rather than replaced**), `Lookup`, `Action`, `&str→Role`, the `permits` body, and the
  startup-check call site, which is still the word "startup" (F5, F7).
- **R4 (make §8 a precondition) — answered except ownership.** "Safe to document" deleted; the gate
  moved to `0002` D8 and verified landed with all three conditions; the third option listed; "P1 and P2
  restrict mutation. They do not restrict reading" stated plainly; queue scoping moved out. Still no
  owner for `ws-authz-plan.md` or for this plan. And F9 means §8 now *understates* the read exposure:
  payload bytes are viewer-readable over HTTP too, not only anonymously over the socket.
- **R5 (redraw the phases) — partially answered.** Rollback column restored; the sweep and the role-map
  validation are P1 criteria; "all 85 tests pass" replaced with the stronger wording; P4 cut; the audit
  record folded into P1 for the stated correct reason. But P2's rollback is a no-op (F8), P2's gate
  needs a nonexistent issuer (F13), three of P1's criteria are not mechanically checkable as written
  (F3, F6, F11/F12), and sequencing inside P1 is unstated (F15).
- **R6 (close the supersession) — largely answered.** The 18-row disposition is complete and every
  title matches `auth-plan.md`'s actual headings; the banner, the `0002` "Decides for" line, the
  `http-port-prerequisites.md` §8 paragraph and the companion register all landed and read correctly;
  the fold is explicitly abandoned with the price named. Residue in F14.
- **R7 (granularity and catalog) — answered, with one false premise.** The enum is argued rather than
  deleted, which R7 permitted; `ReadQueueDepth` is split and the split is correct against source;
  `CancelQueued`/`PurgeQueue` is resolved and the composition verified; `Unauthenticated` is deleted;
  route 15 is classified. The argument for 23 actions is the weakest part (the action remains a pure
  function of `(verb, matched_path)`, so the audit field adds no information the two fields beside it
  lack — the plan asserts the value without meeting that objection), but it is an argument. **The
  payload line is the failure (F9).**
- **R8 (prose; delete the self-narration) — not answered; regressed.** Goals, Alternatives, Risks,
  numbered subsections, front matter and a single audit field list with `tenant` all landed. The
  self-narration did not shrink — roughly fourteen "revision 1 claimed X; that was false and is
  withdrawn" passages in 403 lines against six in 253 before: a higher rate, not a lower one.

### On whether that provenance helps an implementer build

Four passages do, and should stay — the `get_opt` fabrication trap (§5.5), §10 ¶3's explanation of why
the two log levels are safe only once rule 2 exists, §7's `RoleMap` correction (it is the entire reason
`validate_role_names` exists), and §5.3's withdrawn goal-3 boundary (it tells me what the mechanism does
*not* guarantee, which is a constraint, not a confession). **The other ten are a dialogue with a review
I am not holding.** Two of them actively cost me: §5.3's "Revision 1 claimed … withdrawn" occupies the
position where the layer's signature belongs, and §6's "Four changes from revision 1, three of them
corrections" organises the catalog's rationale by *what changed* rather than by *what is true*, so I
must reconstruct the current rule from a diff against a document I have never read. The test is simple
and the plan fails it in ten places: **delete the sentence, and if nothing I must do changes, it was not
for me.**

---

## The question this lens exists to answer

**A competent Rust engineer who has never seen revision 1 cannot write P1 from this document without
making design decisions it has not made.** The decisions they would have to make, in the order they
would hit them:

1. Where the two CORS layers and the SocketIo layer go (F10).
2. What form the layer takes and whether it sits inside or outside `AuthLayer` (F2).
3. What happens when no `Identity` is present (F2).
4. What a `PUT` does (F4).
5. What `Lookup` and `Action` actually are (units 9, 11).
6. What string a role name is and whether case matters (unit 8).
7. What `permits` compares (unit 13).
8. What level a permit logs at and how a `BTreeSet` renders in a `tracing` event (unit 16).
9. What `validate_role_names` takes, returns, reads and requires in new accessors (F5).
10. What the second startup check is (F7).
11. What "one step below viewer" means and which fixtures to build (F12).
12. Whether row 15 gets a handler or leaves the table (F6).
13. How to write a test for a 403 that axum will answer 404 (F3).

**The architecture is right and now provably right. The artifact is roughly two pages of specification
short of executable, and it has two factual defects — the five keys and the payload premise — that a
reader following the document faithfully would ship.**

---

## Shortest path to a passing revision

1. **Write the middleware.** Give it a form (`middleware::from_fn` is sufficient and
   `identity: Identity` compiles correctly against `src/auth/layer.rs:123-133`), a full signature, and
   the exact `router_with_auth` expression with the `.route_layer(...)` **before** `.layer(auth)`, with
   one sentence saying why the order is load-bearing. Add the `Method → Verb` function with an explicit
   arm for every non-`Verb` method. (Closes F2, F4; unblocks units 4, 9, 13, 14.)
2. **Re-derive the 38 keys from `src/api/v1/mod.rs:16-70` by copy, not by hand**, restoring
   `{task_queue}`, `{workflow_id}` and `{activity_id}`. Add a done-criterion that the classified
   verb-set of each path equals its registered verb-set. (Closes F1 and the method-merge fail-open;
   unblocks unit 10.)
3. **Re-decide the payload line against `src/history.rs:1039-1067`.** Routes 6 and 7 return payload
   content today. (Closes F9.)
4. **Move `validate_role_names` into `AuthConfig::from_lookup`**, extend it to
   `IMMORTAL_AUTH_DISABLED_ROLES` and `IMMORTAL_AUTH_STATIC_TOKENS`, add `src/auth/config.rs` to the
   file list, and name the second startup check or delete the word "both". (Closes F5, F7; unblocks
   units 17, 18.)
5. **Rewrite P1's done-column as concrete requests**: name the route and expected status for the HEAD
   case and the wrong-verb case, delete or correct "unknown path → 403", state what row 15 asserts,
   define "one step below viewer", state that the sweep asserts `!= 403` rather than 200, and list the
   three verifier fixtures. (Closes F3, F6, F11, F12; unblocks units 19, 20.)
6. **Fix P2's rollback** to the pair `IMMORTAL_AUTH_MODE=disabled` + `IMMORTAL_AUTH_DISABLED_ROLES=admin`,
   and either name the OIDC signing fixture as work or re-express P2 against `static-token`. (F8, F13.)
7. **Three one-line cross-document edits**: `0002` D9's "route fold", `http-port-prerequisites.md:483-485`'s
   fold justification, and §2's disposition of `IMMORTAL_POLICY_BYPASS` / `IMMORTAL_AUTHZ_AUDIT`. (F14.)
