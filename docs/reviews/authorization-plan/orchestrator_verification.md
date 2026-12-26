# Orchestrator verification — `docs/authorization-plan.md`

**Date:** 2026-12-04 · **Target:** `docs/authorization-plan.md` (253 lines) at `cffe301`
**Purpose:** every load-bearing external claim, verified by the orchestrator independently of the
seven rubrics. Where a rubric and this file disagree, this file wins.

Verified against `axum 0.8.7` in `~/.cargo/registry/src/index.crates.io-*/axum-0.8.7/`
(`Cargo.lock:364-365` resolves 0.8.7; `Cargo.toml:39` requests 0.8.4).

---

## The eight claims the review was asked to settle

### 1. Does `MatchedPath` yield the route template, and is it the *inner* template inside a `nest`?

**Template: yes. Inner: NO — it is the full, prefixed template.** This is the single most
consequential finding in the review.

axum's own test, asserting the value seen by a layer applied **inside** the nested router:

```rust
// axum-0.8.7/src/extract/matched_path.rs:280-297
async fn can_extract_nested_matched_path_in_middleware_on_nested_router() {
    async fn extract_matched_path<B>(matched_path: MatchedPath, req: Request<B>) -> Request<B> {
        assert_eq!(matched_path.as_str(), "/{a}/{b}");   // full path, not "/{b}"
        req
    }
    let app = Router::new().nest(
        "/{a}",
        Router::new()
            .route("/{b}", get(|| async move {}))
            .layer(map_request(extract_matched_path)),
    );
```

The extension-based variant at `:300-318` asserts the same string. The cause is that
`nest(Router)` **flattens** rather than nesting a service: each inner route is re-registered on the
outer `PathRouter` at the concatenated path, so there is one `route_id_to_path` holding the full
template, and `MatchedPath` is set once from it before the endpoint is called.

Consequences for the plan:
- §4's 37 keys (`/history/{id}`, `/queues/{task_queue}`, …) match **nothing**.
- §10 Q1's stated expectation, `/v1/history/{id}`, is **also wrong for production**. Production is
  `Router::new().nest("/api", api::router_with_auth(..))` (`src/server.rs:240`) over
  `Router::new().nest("/v1", v1::router())` (`src/api/mod.rs:11`), so the value is
  **`/api/v1/history/{id}`**.
- §10 Q2's rationale — "the former keeps the table's keys free of the `/api` prefix" — is **false**.
  Because `nest` flattens, both candidate placements observe the identical string. Q2 is immaterial
  to the keys.

`MatchedPath` is available before dispatch and therefore to a `route_layer`: it is set at the
matching router ahead of the endpoint call. The `matched-path` feature is on by default.

### 2. Does the layer run for matched routes only, and what happens on 404 and 405?

**404: preserved. 405: NOT preserved — it becomes 403. HEAD: becomes 403.**

- **404 is safe.** `Router::route_layer` rebuilds only `path_router`, passing `fallback_router`,
  `default_fallback` and `catch_all_fallback` through untouched
  (`axum-0.8.7/src/routing/mod.rs:329-334`). A path matching no route never reaches the layer, so
  `unknown_route_is_not_found` (`tests/http_routes.rs:82`) keeps passing.
- **405 is not.** The chain is `Router::route_layer` → `PathRouter::route_layer`
  (`path_router.rs:311-341`, which maps `endpoint.layer(layer.clone())` over existing routes) →
  `Endpoint::layer` (`routing/mod.rs:761-775`), which for a `MethodRouter` calls
  **`MethodRouter::layer`, not `MethodRouter::route_layer`** (`mod.rs:770-772`). And
  `MethodRouter::layer` maps the layer onto the **fallback** too — `fallback: self.fallback.map(layer_fn)`
  (`method_routing.rs:990`) — and that fallback is what produces the 405. axum's paired tests make
  the asymmetry explicit: under `MethodRouter::route_layer` a method with no route yields
  `METHOD_NOT_ALLOWED` (`method_routing.rs:1436-1438`), which is the behaviour the plan assumes, but
  that is *not* the path `Router::route_layer` takes.

  So `PUT /api/v1/history` (path exists, method does not) runs `authorize`, misses `CLASSIFICATION`,
  and answers **403 instead of 405**, with an `error`-level audit record §7 defines as "a deployment
  defect, not a caller's mistake".
- **HEAD is not.** A `get` route answers HEAD without rewriting the method
  (`method_routing.rs:1385-1390`, `get_accepts_head` asserts 200). With the table keyed `(Method, &str)`
  and only `GET` rows, **HEAD on every one of the 24 GET routes becomes 403**. No existing test
  issues a HEAD.

**So §6 P1's "deliberately behaviour-preserving in tier 1" is false**, and the regression is
invisible to all 85 tests.

### 3. Are the §4 action assignments sane?

The method+path **set** is exact (not re-litigated; confirmed anyway: 37 `.route()` registrations at
`src/api/v1/mod.rs:16-70`, 37 method+path pairs across 25 table rows, 21 distinct actions, every path
string and parameter name matching character-for-character modulo the missing prefix). Three
assignment defects:

- **`POST /activity/run` → `RunCall` is CORRECT.** `/run/activity` and `/activity/run` are aliases of
  one handler (`mod.rs:20-21` → `run::run_activity`), which dispatches a **Call** onto `call_queue`
  (`src/api/v1/run.rs:56-77` → `src/service.rs:2411-2441`). The user's suspicion is answered: it is
  not an activity, and one `RunCall` for both is right.
- **`ReadQueueDepth` is factually wrong for all four routes it covers**, and §5 grants it to
  `viewer`. Verified: `get_workflow_queue` (`src/api/v1/server.rs:708-730`) returns the queue
  entries' `.1`, i.e. `ClientStartWorkflowOptionsV1` — **the caller's workflow arguments**, the same
  body `run_workflow` deliberately refuses to log (`src/api/v1/run.rs:10-16`). `get_activity_queue`
  (`:732-752`) returns `RequestStartActivityOptionsV1`. `/running-calls` and `/running-activities`
  (`:778-810`) return `RunningProperties<..>` — *running* work, a different resource from queued
  work. Four payload-returning routes share one action whose name says "depth", and §5 derives the
  role from the name.
- **`CancelQueued` (operator) composes to `PurgeQueue` (admin).** `purge_task_queue`
  (`src/service.rs:2738-2756`) drops all pending work; `cancel_queued_workflow` (`:2686-2702`) drops
  one, irreversibly, and `GET /queues/{task_queue}` hands the operator the ids to iterate
  (`src/api/v1/queues.rs:319-335`). §4's justification for splitting `PurgeQueue` out
  ("discards queued work irreversibly, and pause/resume do not") is true of pause/resume and not of
  the operator action beside it.

The four bare-`Json` handlers are exactly as described — `get_queues:308`, `pause_queue:337`,
`resume_queue:349`, `purge_queue:361` — and the cited range `308-373` is right, though it also
contains `get_queue:319`, which *does* return `Result` and is the counterexample to the sentence.
§3's conclusion that their missing error channel does not affect authorization is **correct**: the
403 is the layer's, produced before the handler runs.

### 4. Does any resource record which *user* created it? (§2's load-bearing premise)

**CONFIRMED — the premise is true.** `WorkflowHistoryMetadata::owner` is
`Option<WorkerOwner { worker_id: String, instance_id: Uuid }>` (`src/history_metadata.rs:25-29`,
field at `:35`) — the worker that ran the workflow. A full-crate grep for
`created_by|creator|principal|user_id|requested_by|started_by` finds no human-creator field on any
persisted resource, cron definitions included. So no v1 rule can condition on a
principal-to-resource relation other than `task_queue`, and parking D9 for owner-scoped policy is
justified.

Two caveats: §2 drops the `Option`, and the premise does **not** cover `task_queue`, which the plan
admits exists and then routes around the decision function (§3) — so `permits(identity, action)`
structurally cannot express the one resource-attribute rule the system actually has.

### 5. Does `get_opt` never return `None` and fabricate `task_queue = "default"`?

**CONFIRMED, and the line citation is exact.** `get_opt` (`src/history_metadata.rs:114-216`) has no
`Ok(None)` on the success path — an `HGETALL` of a missing key yields an empty map and the function
returns `Ok(Some(..))` at `:200`. Line 142 is precisely:

```rust
let task_queue = meta.get("task_queue").cloned().unwrap_or("default".to_string());
```

`status` is likewise defaulted to `Running` at `:128-133`. So fetch-then-authorize would have
decided against invented data for any id a caller made up. This is the plan's best catch and should
survive the revision. Live symptom worth adding: because `get_opt` never returns `None`,
`GET /history/{id}` answers **200 with a fabricated record** for any well-formed id
(`src/api/v1/server.rs:287-299`).

### 6. Do `Scope::narrow` / `EffectiveQueues` exist and fail closed on an empty set?

**CONFIRMED.** `Scope::narrow → EffectiveQueues` at `src/history_metadata.rs:64-111`; an empty
permitted set short-circuits to `EffectiveQueues::Empty` at `:95`, and `get_all` returns
`Ok(vec![])` **before Redis** at `:384-387`. The `unwrap_or_default()`-into-"no filter" trap is
documented in-source at `:52-63`. Unit tests at `:979-1042`.

**But the plan's "already exists" oversells the wiring.** `narrow` is called on every `GET /history`
(`:384`), yet both call sites pass `Scope::All` (`src/api/v1/server.rs:318`, `src/service.rs:2480`),
so the non-`All` branches are exercised only by unit tests. And `Scope` is threaded through exactly
one entry point: at least ten other routes return queue-attributable data with no filter, including
`GET /queues/{task_queue}`, which takes the queue straight off the path. P4's gate can pass while an
identity scoped to queue `a` reads everything about queue `b` through ten other routes.

### 7. Is engine.io at `/socket.io`, outside both layers?

**CONFIRMED.** `SocketIoBuilder::new` sets `req_path("/socket.io")`
(`socketioxide-0.16.3/src/io.rs:104`, default also at `:78`); `src/server.rs:229-237` does not
override it; the match is `path.starts_with("/socket.io")`
(`engineioxide-0.16.2/src/service/mod.rs:152-157`). The layer is applied at `src/server.rs:242-246`,
outside `.nest("/api", ..)` at `:240`. So `/socket.io` can never reach a `route_layer` inside the
nest, and RC1 defect 4 is genuinely eliminated.

**One trap for readers:** the socket.io *namespace* is literally `"/api"` —
`io.ns("/api", on_connect)` at `src/server.rs:238` — which is protocol-level and unrelated to the
axum nest. Anyone grepping to verify "outside the nest" finds `"/api"` and may conclude the
opposite. `on_connect` performs no authentication and discards the handshake payload
(`src/ws.rs:499-514`, `Data(_data)`), and `history:subscribe` (`:550`), `logs:subscribe` (`:625`)
and `metrics:subscribe` (`:714`) are all reachable with no credential.

### 8. Do two CORS layers wrap the app?

**CONFIRMED, with a correction to the plan's framing.** `CorsLayer::very_permissive()` built at
`src/server.rs:227`, applied at `:241`; `CorsLayer::permissive()` at `:244` inside a second
`.layer(ServiceBuilder::new()...)` call that also carries the SocketIo layer. The second `.layer`
is applied last, so the **outermost** CORS is `permissive` and the stack is
`permissive → SocketIoLayer → very_permissive → routes`.

A 403 from a `route_layer` inside the nest **does** carry CORS headers, so `auth-plan.md` §10
constraint 3 is met and §10 Q3 is not blocking in the way the plan implies. The real defect is
larger than the plan states: the outer layer's `extend` overwrites same-named headers, so a response
carries `access-control-allow-origin: *` from `permissive` together with
`access-control-allow-credentials: true` from `very_permissive`, a combination the Fetch spec
forbids — so **every credentialed browser request is already rejected today**, not just a 403.

Separately: `OPTIONS` never reaches the layer at all, because tower-http's `Cors` short-circuits
every `OPTIONS` (`tower-http-0.6.7/src/cors/mod.rs:679-690`). That is a genuine mitigation the plan
should record.

The predecessor review's `:1680`/`:1697` citations are stale; current lines are `227`/`241`/`244`.

---

## Other claims checked

**Accurate, do not re-litigate:**
- §1 in full: `router_with_auth` (`src/api/mod.rs:22-24`); the guard test
  `the_shipped_router_authenticates_before_dispatch` exists and does what §1 says
  (`tests/http_routes.rs:19-48`); `IMMORTAL_AUTH_MODE` has no default and an unset value refuses the
  start (`src/auth/config.rs:81-88`, test `:254-260`); tier 1 is `disabled` +
  `IMMORTAL_AUTH_DISABLED_ROLES=admin` with issuer `immortal:auth-disabled`
  (`src/auth/dev.rs:25-37`). **85 tests is exact** (69 under `src/`, 16 under `tests/`).
- `Identity` carries `issuer`, `subject`, `tenant`, `email`, `display_name`, `kind`, `roles`,
  `expires_at` (`src/auth/mod.rs:49-66`), and `email`/`display_name` are documented as
  UI-only and provider-editable at `:60-63`, exactly as §7 says.
- `AuthLayer` publishes `Identity` into request extensions (`src/auth/layer.rs:109`), so an inner
  `route_layer` can read it, and `AuthLayer` is strictly outside the authorize position — §3's
  "inside `AuthLayer`" is correct.
- §4's "`axum::Router` exposes no route enumeration" is still true (`has_routes()` at
  `routing/mod.rs:339-341` is a bool only).
- §8's gRPC claim: mTLS or nothing, decided once before the listener (`src/tls.rs:75-87`).
- `strum` with `derive` is already a direct dependency (`Cargo.toml:54`) and already used for
  `Display`/`AsRefStr`/`EnumString`, so `EnumIter`/`VariantArray` for the startup check costs no new
  dependency. The plan should name it.
- CI now runs the suite: `.gitlab-ci.yml` has a `test` job with a Redis service. The predecessor
  review's "no `cargo test` in CI anywhere" is **RESOLVED**; phase gates are enforceable.

**Refuted:**
- §3's "Nothing is passed through extensions" — the identity itself travels through extensions
  (`src/auth/layer.rs:109`, read back at `:123-132`). The defensible claim is narrower: the data flow
  is outer-to-inner only, so no handler mutation has to be observed.
- §5's "`RoleMap` already maps provider groups onto these three names" — half false. It does drop
  unmapped provider groups (`src/auth/mod.rs:158-166`), but `RoleMap::parse` (`:134-156`) accepts any
  target string, and `IMMORTAL_AUTH_DISABLED_ROLES` goes through `split_roles` with no allowlist
  (`src/auth/config.rs:98`). `IMMORTAL_AUTH_ROLE_MAP=staff=viewR` parses and boots.
- §1/§6's "the only deployment configuration that exists today grants `admin`" —
  `IMMORTAL_AUTH_DISABLED_ROLES` **defaults to empty** (`src/auth/config.rs:98`, documented
  "Default: none" at `:28`), so `IMMORTAL_AUTH_MODE=disabled` with the roles var unset is a legal,
  bootable, role-less tier 1 that reaches every route today and 403s on all 37 after P1.
- §3's `identity: Option<Identity>` — does not compile. `Option<T>` as an extractor requires
  `T: OptionalFromRequestParts` in axum 0.8 (`axum-core-0.5.5/src/extract/option.rs:38-51`);
  `src/auth/layer.rs:123` implements only `FromRequestParts`, and a crate-wide grep for
  `OptionalFromRequestParts` returns zero hits.
- §3's `const CLASSIFICATION: &[(Method, &str, Classification)]` — `http::Method` carries drop glue
  via `Inner::ExtensionAllocated(AllocatedExtension(Box<[u8]>))` (`http-1.4.0/src/method.rs:44-67`),
  so it is not `Copy` and `needs_drop` is true; static promotion of the array temporary is refused
  and the `const` initializer does not borrow-check. Needs a `static`, a `Copy` verb enum, or
  `LazyLock`.
- The test seam and production mount at **different prefixes**: `src/testing.rs:105` returns
  `api::router_with_auth(..)` with no `/api` nest, and every route test drives `/v1/...`
  (`tests/http_routes.rs:37`, `:103`, `:152`, `:239`). §1's "`main` and the route tests both go
  through" it is true of the *layer* and false of the *path prefix* — the only thing this mechanism
  keys on.
- "Three plans have now asked" D7 — this is the fourth.
- `grep -r authorization-plan` across the repo returns **zero hits**. Nothing links to this document;
  `auth-plan.md` still reads `Status: proposed` with no forward marker, and decision 0002's header
  still reads "Decides for: `docs/auth-plan.md` §9 and §16".

**Count drift, unresolved:** §1 says 85 tests, decision 0002 (same date) says 83,
`http-port-prerequisites.md` §0 says 40. All plausibly true at different moments; only the target
anchors to a commit.
