# Codebase details (technical accuracy / code reuse) — `docs/authorization-plan.md`

**Verdict: revise.** The document's factual accuracy about *data* is excellent — §2, the `get_opt`
trap, the `Scope::narrow` claim, the `queues.rs` line range, the 37-route count, the 85-test count
and the `/socket.io` claim are all exactly right, several to the character. The failure is
concentrated in one place: **§3's mechanism rests on three axum behaviours and the plan is wrong
about all three.** §4 and §10 Q1/Q2 are built on the wrong one. The architecture survives; §3, §4's
keys and §10 Q1–Q2 must be rewritten.

All claims re-verified against the tree at `cffe301` and against `axum 0.8.7` (`Cargo.lock:364-365`),
not against the predecessor's record.

## Blockers

### B1 — `MatchedPath` is the **full** template `/api/v1/history/{id}`. §4's keys and §10 Q1's premise are both wrong; with rule 1, every one of the 37 routes answers 403
`Router::nest` with a `Router` does not create a nested service — it **flattens**: each inner route
is re-registered on the outer `PathRouter` at the prefixed path
(`axum-0.8.7/src/routing/path_router.rs:206-244`, key line `:227`
`let path = path_for_nested_route(prefix, inner_path);`, helper at `:535-546`). There is therefore
one `route_id_to_path` holding `"/api/v1/history/{id}"`, and `MatchedPath` is set from it once
(`path_router.rs:392-399`).

Proven by axum's own test: a layer applied **inside** the nested router sees the full prefixed
template — `extract/matched_path.rs:280-297` asserts `"/{a}/{b}"`, and the extension variant at
`:299-318` asserts the same.

So §4's keys match **nothing**; §10 Q1's expectation `/v1/history/{id}` is **also** wrong (it is
`/api/v1/history/{id}`, from `src/server.rs:240` + `src/api/mod.rs:11`); and under rule 1, P1 as
specified is a **total API outage** plus 37 `error`-level records per request wave. §10 Q1's "the
table's keys change and nothing else does" is the right instinct, but the plan ships the wrong value
in two places and calls it an open question while §3/§4 are already built on it.

CONFIRMED sub-claims: `MatchedPath` holds the **template**, not the concrete path
(`matched_path.rs:16-22`, `:158-168`); `matched-path` is a **default** feature
(`axum-0.8.7/Cargo.toml:81-88`) and the project takes default features (`Cargo.toml:39`); axum 0.8
syntax is `{id}` and all 37 registrations use it (`src/api/v1/mod.rs:16-70`).

### B2 — The tested stack and the served stack mount at **different prefixes**, so a `MatchedPath`-keyed table cannot be validated by the tests §1 relies on
`src/testing.rs:105` returns `api::router_with_auth(...)` with **no `/api` nest**; every route test
drives `/v1/...` (`tests/http_routes.rs:37, 64, 82, 103, 152, 211, 239`). Production adds `/api` at
`src/server.rs:240`. So in tests `MatchedPath == "/v1/logging/metrics"`, in production
`"/api/v1/logging/metrics"`.

§1's "composed once in `api::router_with_auth`, which `main` and the route tests both go through" is
true of the *layer* and **false of the path prefix** — the only thing this mechanism keys on. A
single table is green in one and 403-on-everything in the other. Resolve before P1 (nest `/api` in
`test_router`, or derive keys from a shared `const API_PREFIX`); the plan does not mention it.

### B3 — `route_layer` wraps only routes registered **before** the call, so "a route added anywhere, by anyone, is dead until it is classified" is false — a route added after is fully **open**
`axum-0.8.7/src/docs/routing/route_layer.md:4-7`: "the middleware is only applied to existing
routes… Additional routes added after `route_layer` is called will not have the middleware added."
Implementation: `path_router.rs:311-341` maps over `self.routes` as they stand. The repo already
knows this — `src/auth/layer.rs:14` says so in a comment.

The actual failure mode is worse than "costs availability, not safety": appending `.route(...)` after
`.route_layer(...)` in `src/api/v1/mod.rs` yields a route that is authenticated but **unauthorized**,
silently, with no startup error and no 403. §3's bullet about a route registered *outside*
`v1::router()` covers a different and less likely mistake.

### B4 — `route_layer` **does** run on 405s and on `HEAD`, so method mismatch and every `HEAD` on a `GET` route become 403s logged at `error`
`Router::route_layer` → `PathRouter::route_layer` (`path_router.rs:311-341`) → `Endpoint::layer`
(`routing/mod.rs:761-775`) → **`MethodRouter::layer`**, not `MethodRouter::route_layer` — and
`MethodRouter::layer` maps the layer onto `fallback` too (`method_routing.rs:967-993`, specifically
`:990 fallback: self.fallback.map(layer_fn)`). The 405 is produced by that fallback. And `HEAD` falls
through to the `get` endpoint (`method_routing.rs:1157-1158`, test `get_accepts_head` at `:1385-1390`).

Consequences the plan does not state:
- `POST /api/v1/history` (path exists, method does not) reaches `authorize`, misses `CLASSIFICATION`,
  and answers **403 instead of 405**, with an `error`-level record §7 defines as "a deployment defect".
- `HEAD` on any of the ~24 `GET` routes is served **200 today** and becomes **403** after P1. The
  table has no `HEAD` rows. A live regression for proxies, probes and `fetch(..., {method:'HEAD'})`,
  invisible to the 85 tests (none issues `HEAD`).

A mitigation that *does* hold and should be recorded: `OPTIONS` never reaches the layer — tower-http's
`Cors` short-circuits **every** `OPTIONS`, preflight or not (`tower-http-0.6.7/src/cors/mod.rs:679-690`),
and both CORS layers are outside the nest.

What `route_layer` correctly buys (CONFIRMED): 404s are **not** affected — it is not applied to
`fallback_router` or `catch_all_fallback` (`routing/mod.rs:329-335`), so `/api/v1/no-such-route` stays
404 (`tests/http_routes.rs:82` already pins this).

## Majors

- **M1 — `authorize(identity: Option<Identity>, …)` does not compile.** In axum 0.8, `Option<T>` is
  an extractor only via `T: OptionalFromRequestParts`
  (`axum-core-0.5.5/src/extract/option.rs:38-51`); `src/auth/layer.rs:123-133` implements
  `FromRequestParts` only. The fix is ~6 lines, but as written the plan's only mandated signature is
  not implementable — the exact class of defect RC1 was about.
- **M2 — Rule 3 is undefined for `identity == None`**, the one case the signature makes
  representable. §5's `permits(identity: &Identity, action)` takes a non-optional reference. It is
  unreachable in the shipped composition (`AuthLayer` is strictly outside, `src/api/mod.rs:22-24`,
  and the identity is in extensions by then, `src/auth/layer.rs:109`), but `api::router()` without
  auth is `pub` (`src/api/mod.rs:8-12`), so a `v1::router()` mounted without `AuthLayer` carries the
  authorize layer and hits the undefined arm. State: deny, `AppError::Forbidden`, log at `error`.
- **M3 — `Classification::Unauthenticated` cannot mean what it says at this position**, and no §4 row
  uses it. Inside `AuthLayer`, no request without an accepted credential reaches the layer
  (`src/auth/layer.rs:107-116` returns 401 without calling inner), so "reachable without a role"
  cannot be "reachable without authentication"; rule 2 reduces to "any authenticated caller". All 37
  rows are `Requires`, so the variant and rule 2 ship **unexercised** and P1's done-column does not
  test them. Delete it for v1, or state plainly that it means "any authenticated principal,
  role-free".
- **M4 — `ReadQueueDepth` is factually wrong for all four routes it is assigned to; none returns a
  depth, and §5 grants it to `viewer`.**
  `GET /workflow-queue` (`src/api/v1/server.rs:708-730`) returns the queue entries' `.1`, which is
  `ClientStartWorkflowOptionsV1` (`src/service.rs:133-146`) — **the caller's workflow arguments**, the
  same body `run_workflow` deliberately refuses to log at any level (`src/api/v1/run.rs:10-16`).
  `GET /activity-queue` (`:732-752`) returns `RequestStartActivityOptionsV1` (`src/service.rs:147-164`).
  `GET /running-calls` (`:778-793`) returns `RunningProperties<CallProperties>` and
  `GET /running-activities` (`:795-810`) `RunningProperties<ActivityProperties>` — **running** work,
  not queued, a different resource lumped under one action. Four payload-dumping routes share one
  `Read*` action whose name says "depth", and §5 derives the role from the name. A correctness
  problem in the catalog, not a naming quibble; carried over from `auth-plan.md:219` unexamined.
- **M5 — `CancelQueued` (operator) composes to `PurgeQueue` (admin)**, defeating §4's own
  justification for splitting them. `purge_task_queue` (`src/service.rs:2738-2756`) drops every
  pending workflow and activity; `cancel_queued_workflow` (`:2686-2702`) and
  `cancel_queued_activity` (`:2705-2734`) drop one each, irreversibly, and `GET /queues/{task_queue}`
  hands the operator the exact ids and positions to iterate (`src/api/v1/queues.rs:319-335`, ids at
  `:287-301`). Either `CancelQueued` is admin, or `PurgeQueue` is operator, or the plan states the
  admin gate is only about blast radius.
- **M6 — §5's "`RoleMap` already maps provider groups onto these three names" is half false.**
  "Drops anything unmapped": **CONFIRMED** (`src/auth/mod.rs:158-166`, test `:326-336`). "Onto these
  three names": **REFUTED**. `RoleMap::parse` (`:134-156`) accepts any string right of `=`;
  `IMMORTAL_AUTH_DISABLED_ROLES` goes through `split_roles` with no allowlist
  (`src/auth/config.rs:98`, `:220-222`); static tokens likewise (`:230-235`). So
  `IMMORTAL_AUTH_ROLE_MAP=staff=viewR` parses, boots, and yields a principal with a role `permits`
  has never heard of — after P1 that is 403 on every route with no startup error. Decision 0002
  `:199-201` already lists this as unbuilt tier-3 work; this plan makes it P1-critical and does not
  mention it.
- **M7 — P4's acceptance criterion covers one route out of at least ten that expose queue-scoped
  data.** `Scope` is threaded through exactly one entry point:
  `WorkflowHistoryMetadata::get_all` (`src/history_metadata.rs:373-390`), called from `get_history`
  (`src/api/v1/server.rs:312-318`, `&Scope::All`) and `src/service.rs:2480`. No other handler takes a
  scope. `GET /queues`, `/queues/{task_queue}`, `/workflow-queue`, `/activity-queue`,
  `/running-activities`, `/running-calls`, `/workers`, `/task-queues`, `/workflows/{task_queue}`,
  `/activities/{task_queue}` and `/history/blob` all return queue-attributable data with no filter.
  P4's gate can pass while an identity scoped to queue `a` reads everything about queue `b` through
  ten other routes — including one that takes the queue name straight off the path.
- **M8 — The 403's response contract is unspecified, though the codebase already has it.**
  `AppError::Forbidden` exists, is documented as detail-free on purpose, and renders
  `{"type":"Forbidden","message":"Forbidden"}` (`src/error/mod.rs:42-44`, `:131-138`); `AuthLayer`
  already routes its own rejections through `AppError` for exactly this reason
  (`src/auth/layer.rs:66-84`). The plan never says to use it, so an implementer may invent a second
  403 shape on the one response the UI has to detect.
- **M9 — §10 Q2 has no decision content and its rationale is false.** Layer placement does not affect
  `MatchedPath` at all; because `nest` flattens (B1), both candidate positions observe the same full
  string. Q2 is answerable today: immaterial to the keys; choose on where the table lives.
- **M10 — §10 Q3: a 403 **does** carry CORS headers, but the two-layer stack already emits an invalid
  combination.** Order verified: `src/server.rs:227` builds `very_permissive`, `:241` applies it,
  `:242-246` applies `ServiceBuilder::new().layer(CorsLayer::permissive()).layer(socketio_layer)`.
  The second `.layer` is applied last, so the outermost CORS is **`permissive`**; the stack is
  `permissive → SocketIoLayer → very_permissive → routes`. CORS headers attach on the way out
  regardless of status (`tower-http-0.6.7/src/cors/mod.rs:742-768`), so Q3's requirement is met.
  **But** the outer layer's `extend` overwrites same-named headers (`:764-765`), so the response
  carries `access-control-allow-origin: *` from `permissive` **plus**
  `access-control-allow-credentials: true` from `very_permissive`, which the Fetch spec forbids
  together — every credentialed browser request is already rejected, not just a 403. "which should be
  one layer before this is relied on" is correct but understates a live defect. The predecessor's
  `:1680`/`:1697` citations are stale; current lines are `227`/`241`/`244`.

## Nits

- **N1** `WorkflowHistoryMetadata::owner` is `Option<WorkerOwner>`, not `WorkerOwner`
  (`src/history_metadata.rs:35`). §2 drops the `Option`.
- **N2** The socket.io **namespace** is literally `"/api"` (`src/server.rs:238`
  `io.ns("/api", on_connect)`), while the engine.io **HTTP path** is `/socket.io`. One clause would
  stop a reader concluding the `/api` nest covers it.
- **N3** `ReadWorkers` subsumes `ReadRegistry`: `get_workers` already returns each worker's
  `registered_workflows`/`registered_activities` (`src/api/v1/server.rs:518-519`), so the
  `/workflows/{task_queue}` split buys nothing at viewer level.
- **N4** `ReadWorkflowHistory` covers both `GET /history/{id}` (metadata) and the two blob routes,
  which return **payloads** (`src/api/v1/server.rs:90-141`, four-arm `BlobField`, keys built
  server-side). Defensible as one action, worth one sentence: viewer-level metadata read implies
  viewer-level payload read.
- **N5 (reuse)** The §4 startup check needs `Action` variant enumeration. `strum` with `derive` is
  already a dependency (`Cargo.toml:54`) and already used for `Display`/`AsRefStr`/`EnumString`
  (`src/error/mod.rs:9`, `src/history.rs:17`); `EnumIter` is in the same feature. No new dependency.
- **N6** `const CLASSIFICATION: &[(Method, &str, Classification)]` — `http::Method` carries drop glue
  via its extension variant (`http-1.4.0/src/method.rs:44-67`), so a const-promoted slice does not
  borrow-check. Use a `static`, a `Copy` verb enum, or `LazyLock`.
- **N7** Worth citing as the user-visible symptom of the `get_opt` trap: because `get_opt` never
  returns `None`, `GET /history/{id}` answers **200 with a fabricated record** for any well-formed id
  (`src/api/v1/server.rs:287-299`). The failure shape §3 describes is already live on a read route.
- **N8** `src/history_metadata.rs:126` `serde_json::from_str(f).unwrap()` panics the request on an
  unparseable `owner`. Out of scope; noted since §2 cites that struct.

## CONFIRMED — do not re-litigate

**axum / tower mechanics**
1. axum resolves to **0.8.7**; `matched-path` is a default feature.
2. `MatchedPath` yields the route **template**, not the concrete path.
3. `MatchedPath` is populated **before** dispatch and is visible to a `route_layer`.
4. `route_layer` differs from `layer` only by **not** covering `fallback_router` /
   `catch_all_fallback`, so 404 stays 404. 405 and `HEAD`-via-`GET` **do** reach it (B4).
5. axum 0.8 path syntax is `{param}`; all 37 registrations use it.
6. `nest(Router)` flattens rather than nesting a service.

**The §4 catalog**
7. Exactly **37** `.route()` registrations in `v1::router()` (`src/api/v1/mod.rs:16-70`); the §4 table
   has exactly 37 method+path pairs over **21** distinct actions. 29 + 8 `queues.rs` routes = 37, as
   §4 claims.
8. **Every path string and parameter name matches the registration character-for-character** —
   `{id}`, `{task_queue}`, `{workflow_id}`, `{activity_id}` — modulo the missing prefix (B1).
9. `POST /run/activity` and `POST /activity/run` are **aliases of one handler**
   (`src/api/v1/mod.rs:20-21` → `run::run_activity`), which dispatches a **Call** onto `call_queue`
   (`src/api/v1/run.rs:56-77` → `src/service.rs:2411-2441`), not an activity. One `RunCall` for both
   is **correct**. Same for the two `RunWorkflow` aliases.
10. `GET /history/blob` and `/history/blob/download` read only workflow-scoped blobs via a
    server-built key; nothing broader. `ReadWorkflowHistory` is acceptable (see N4).
11. The four handlers at **`src/api/v1/queues.rs:308-373`** — `get_queues` (`:308`), `pause_queue`
    (`:337`), `resume_queue` (`:349`), `purge_queue` (`:361`) — return bare `Json<…>` with no error
    channel; the cited range is exact and `get_queue` (`:319`, which *does* return `Result`) is
    correctly excluded. §3's conclusion that this does **not** affect authorization correctness is
    **right**.
12. `PATCH /queues/{task_queue}/workflow-order` → `ControlQueue` vs `DELETE /queues/{task_queue}` →
    `PurgeQueue` is justified by the handlers (`src/service.rs:2765-2793` permutes; `:2738-2756`
    discards; pause/resume only gate dispatch at `:2609-2627`). But see M5.
13. No `GET` in the catalog mutates. All cron handlers match their actions (`src/api/v1/cron.rs:13-105`).
14. Predecessor §9.2 defects are fixed in §4: `ReadWorkers`/`ListTaskQueues` split onto separate
    rows, `/history/blob/download` spelled fully, the `UseEventStream` socket row dropped in favour
    of §8.

**`src/history_metadata.rs`**
15. `owner` is the worker, not a person, and a full-crate grep finds **no** human-creator field on any
    persisted resource, cron definitions included. §2's premise is **correct**.
16. `get_opt` has **no `None` return path** (`:114-216`, ends `Ok(Some(..))` at `:200`) and fabricates
    the task queue at the cited **`:142-145`**. The `#L142` citation is exact.
17. `Scope::narrow → EffectiveQueues` exists (`:64-111`); an empty set short-circuits to `Empty` at
    `:95` and `get_all` returns `Ok(vec![])` **before Redis** at `:384-387`. The trap is documented
    in-source at `:52-63`. Unit tests at `:979-1042`.
18. It is **live code, not dead** — `narrow` runs on every `GET /history` — but both call sites pass
    `Scope::All`, so non-`All` branches are exercised only by unit tests. P4's work is deriving the
    Scope, as §6 says. See M7 for the coverage gap.

**`src/server.rs`**
19. engine.io is registered **outside** the `/api` nest and the path is **`/socket.io`**
    (`socketioxide-0.16.3/src/io.rs:104`/`:78`; match at `engineioxide-0.16.2/src/service/mod.rs:152-157`).
    §3's table row and §8 are **correct**.
20. **Two** CORS layers wrap the whole app (`:227`/`:241`, then `:244`); **`permissive` wins**. See M10.
21. A 403 from a `route_layer` inside the nest **does** get CORS headers.
22. `on_connect` performs no authentication and discards the handshake payload (`src/ws.rs:499-514`).

**`src/auth/`**
23. `Identity` has `issuer`, `subject`, `tenant`, `email`, `display_name`, `kind`, `roles`,
    `expires_at` (`src/auth/mod.rs:49-66`); `email`/`display_name` are documented as UI/audit-only and
    provider-editable (`:60-63`), exactly as §7 says.
24. `RoleMap` drops unmapped provider groups (`:158-166`). Half of §5's claim; see M6.
25. `IMMORTAL_AUTH_MODE` has **no default** and an unset/blank value refuses the start
    (`src/auth/config.rs:81-88`, test `:254-260`).
26. Tier 1 is as described, issuer **`immortal:auth-disabled`** (`src/auth/dev.rs:25-37`).
27. `the_shipped_router_authenticates_before_dispatch` **exists** and does what §1 says
    (`tests/http_routes.rs:19-48`).
28. **85 tests** is exact: 69 under `src/` + 16 under `tests/`.
29. `AuthLayer` publishes `Identity` into request extensions (`src/auth/layer.rs:109`), so an inner
    `route_layer` can read it, and `AuthLayer` is strictly outside — §3's "inside `AuthLayer`" is
    **correct**. Reachability is fine; the `Option` extractor is not (M1/M2).
30. §3's "the layer runs **before** the handler, `DELETE /workflow/kill/{id}` never executes" is
    correct for a `route_layer`, and the RC1 table's four claims are each sound **given** a working
    `MatchedPath` key — correct in kind, blocked by B1 in practice.
31. §4's "`axum::Router` exposes no route enumeration" is still correct (`has_routes()` at
    `routing/mod.rs:339-341` is a bool only).
