# Codebase Details Report — `docs/authorization-plan.md` revision 2

**Lens:** `egm-codebase-details` · **Two independent instances (A, B)**, merged; where they diverge the
divergence is recorded.
**Standards:** `implementation-readiness-standard.md` (A), `re-implementation-standard.md` (B)
**Target:** `docs/authorization-plan.md` (403 lines, revision 2) · **Verdict:** revise

Sources read: the target; the revision-1 consolidated report; `auth-plan.md`; `0002`;
`http-port-prerequisites.md` §§6–8; and axum 0.8.7 / http 1.4.0 / tower-http 0.6.7 under
`~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/`. Every claim below carries the file and line
actually read.

**Headline.** Revision 2 fixes the axum layer of revision 1 — every load-bearing axum claim in
§5.1–§5.3 is **verified true**, including the one that killed revision 1. But it reintroduces the same
class of defect in a new place (five of its 38 table keys are mis-spelled), its one sign-off decision
rests on a premise that is **false in the code**, and two of P1's done-criteria contradict each other.

---

## Part 1 — Verification ledger

### `Cargo.lock` / axum version — **verified true**
Two axum versions: `0.7.9` (`Cargo.lock:337-339`) and `0.8.7` (`:364-366`). `immortal` depends on
`axum 0.8.7` (`:1912`) and `tonic 0.14.2` (`:1960`), which itself uses `axum 0.8.7` (`:4587`).
`Cargo.toml:39` requests `axum = "0.8.4"` with default features, so `matched-path` is on — required,
since the extension insert is `#[cfg(feature = "matched-path")]`.
**Nit (B):** the `0.7.9` is *not* the tonic `immortal` uses; it arrives via `tonic 0.12.3` (`:4558`),
pulled in by `console-api` (`:692`) / `console-subscriber` (`:716`). "The 0.7.9 is tonic's" is true in
substance, imprecise in attribution. One clause would make it checkable.

### 1. §5.1 — lookup key `/api/v1/...`, the axum citation, and two-level nesting — **verified true, both halves**
The cited test exists and says exactly what the plan claims:
`axum-0.8.7/src/extract/matched_path.rs:280-297`,
`can_extract_nested_matched_path_in_middleware_on_nested_router`, asserts
`matched_path.as_str() == "/{a}/{b}"` (`:282`) for `map_request` applied **inside** a router nested at
`/{a}` (`:286-291`).

The *proposed* composition — two levels of `nest` — yields the same answer, traced rather than
inferred:
- `PathRouter::nest` (`path_router.rs:206-244`) **flattens**: for each inner route it computes
  `path_for_nested_route(prefix, inner_path)` (`:227`, defined `:535-546`) and re-registers the
  endpoint on the outer `PathRouter` (`:234-239`), wrapping it with `(StripPrefix, SetNestedPath)`
  (`:229-233`). It does not create a nested service.
- So `api::router()` holds `/v1/history/{id}` in one node; `app_router`'s `nest("/api", …)`
  re-registers it as `/api/v1/history/{id}` in the root node.
- `MatchedPath` is set **once**, in the root `PathRouter::call_with_state` (`:392-399`), from
  `self.node.route_id_to_path` — the fully concatenated template — and before dispatch.
- `append_nested_matched_path` (`matched_path.rs:127-142`) only concatenates when a *previous*
  `MatchedPath` exists, which happens with `nest_service`, not `nest`.
- Handler-side corroboration: `extracting_on_handler_in_deeply_nested_router`
  (`matched_path.rs:186-203`) asserts `/{a}/{b}/{c}`.

So the layer, sitting between `StripPrefix`/`SetNestedPath` and the method router, observes
`/api/v1/history/{id}`. **Two levels of nesting do not change the string.**

**One unmentioned consequence (Nit).** `nest` wraps each endpoint with `StripPrefix::layer(prefix)`
*outside* the authz layer, so by the time the layer runs `req.uri().path()` is `/v1/history/abc`, not
the full path. Harmless because the plan keys on `MatchedPath`, but an implementer who reaches for
`req.uri()` instead gets the wrong string with no error. Worth one clause — and the document never
states that the layer reads `MatchedPath` at all.

### 2. §5.1 — the harness/production divergence, and "six `.uri(` values" — **divergence true; the count is false**
- `src/testing.rs:105` is exactly `crate::api::router_with_auth(AuthLayer::new(verifier)).with_state(state)`
  — no `/api` nest. True.
- `src/server.rs:256` is `.nest("/api", immortal::api::router_with_auth(auth_layer))`. True.
- `src/api/mod.rs:10-12` — `router()` is `Router::new().nest("/v1", v1::router())`; `:22-24` —
  `router_with_auth` is `router().layer(auth)`. True.
- So the harness drives `/v1/...` while `main` serves `/api/v1/...`, and the plan's "latent defect
  today" framing is correct.

**But the count of six is wrong.** `tests/http_routes.rs` has **ten** `.uri(` call sites — lines 37,
64/65, 82, 103/104, 152, 181, 211, 239, 263, 287/288 — carrying **eleven** `/v1`-prefixed string
literals, because `.uri(uri)` at `:181` iterates the two-element array `["/v1/logs", "/v1/logs/v2"]` at
`:175`. Three of the eleven are inside `format!` (`:152`, `:264`, `:289`), which a naive
search-and-replace on `"/v1` will miss. Revision 1's review said nine; both are wrong, and revision 2
is wrong by more. `tests/auth_layer.rs` builds its own throwaway router (`:28-33`) and is unaffected.
No doctest or doc example drives a `/v1/...` API path (`/v1/` in `src/loki.rs` and
`src/log_archiver.rs` is Loki's own `/loki/api/v1/`). `src/testing.rs` has exactly two consumers, both
in `tests/http_routes.rs`. The stale module doc at `tests/http_routes.rs:7` ("The router here is
`api::router()`") is already wrong today and is not mentioned.

### 3. §5.2 — `route_layer` on `api::router()` wraps the whole `/v1` nest — **verified true**
Traced end to end:
- `v1::router()` (`src/api/v1/mod.rs:13-71`) is one `.route()` chain returning a complete `Router`.
  Every route exists before the function returns.
- `api::router()` calls `nest("/v1", v1::router())`; `PathRouter::nest` (`path_router.rs:221-241`)
  iterates **all** of the inner router's routes and registers each on `api`'s own node. Flattening
  therefore *helps* here: it guarantees `api`'s `self.routes` contains every v1 route the instant
  `nest` returns.
- `Router::route_layer` (`routing/mod.rs:319-335`) → `PathRouter::route_layer` (`:311-341`) maps
  `endpoint.layer(layer.clone())` over `self.routes` (`:326-333`).
- `Endpoint::layer` (`routing/mod.rs:761-775`) → `MethodRouter::layer` (`method_routing.rs:967-993`).

**The escape vector revision 1 was fail-open on is genuinely closed. This is revision 2's real
achievement and the claim is sound.** The panic guard at `path_router.rs:319-324` will not fire.

**However, two holes the document does not state:**
- **(A, Blocker B4 below)** §5.3 says "A route added to `api::router()` after the nest … is outside
  this layer altogether." Under the placement §5.2 specifies (`route_layer` applied *inside
  `router_with_auth`*, i.e. to the value `api::router()` returns), a route appended inside
  `api::router()`'s body after the `.nest("/v1", …)` line is still in `self.routes` when `route_layer`
  runs, so it **is** covered. The real hole is narrower: a route appended after the `.route_layer(...)`
  call in `router_with_auth`, or on the root router beside `/api`.
- **(B, Major M7 below)** `PathRouter::route` (`:90-104`) **merges** a new `MethodRouter` into an
  existing path's already-layered endpoint via `merge_for_path` (`:101`). So
  `.route("/v1/history/{id}", put(...))` added after `.route_layer()` yields an **unlayered PUT on a
  path the table claims to cover** — fail-open on a classified path, not a new path. §5.3's boundary
  statement does not cover it.

### 4. §5.3 rule 2 — all three sub-claims **verified true**
- `set_matched_path_for_request` runs in `PathRouter::call_with_state` at `path_router.rs:392-399`,
  **before** `method_router.call_with_state(req, state)` at `:410-411`. The method is never consulted.
  So `MatchedPath` is in extensions whenever the path matched, regardless of verb.
- `Router::route_layer` reaches `MethodRouter::layer`, **not** `MethodRouter::route_layer` —
  `Endpoint::layer` at `routing/mod.rs:769-772` calls `method_router.layer(layer)`.
  `MethodRouter::layer` maps the layer onto `fallback: self.fallback.map(layer_fn)` at
  `method_routing.rs:990`. The default fallback is the 405 responder,
  `Route::new(service_fn(|_| async { Ok(StatusCode::METHOD_NOT_ALLOWED) }))` at `:752-755`. So the
  plan's stated *reason* for rule 2 is correct.
- axum's paired tests make the asymmetry explicit: `:1411-1424` (`layer`, DELETE → 401) vs
  `:1426-1439` (`route_layer`, DELETE → 405). Calling `next` from inside the wrapped fallback reaches
  the 405 service.

### 5. §5.3 — unmatched path never reaches the layer; 404 preserved — **verified true**
`Router::route_layer` (`routing/mod.rs:329-334`) passes `fallback_router`, `default_fallback` and
`catch_all_fallback` through **unchanged**, unlike `Router::layer` (`:311-316`) which layers all
three. An unmatched path hits `MatchError::NotFound` at `path_router.rs:418` and falls through to the
untouched fallback. `unknown_route_is_not_found` (`tests/http_routes.rs:76-90`) keeps passing. *This is
also what makes P1 criterion #4 unsatisfiable — Blocker B3.*

### 6. §5.3 — HEAD→GET normalisation — **verified true, with an unstated hole**
`MethodRouter::call_with_state` (`method_routing.rs:1120-1175`) dispatches `call!(req, HEAD, head)` at
`:1157`, then `call!(req, HEAD, get)` at `:1158`. The macro (`:1121-1140`) compares `*req.method()` and
never rewrites it, so a HEAD routed to a `get` handler still carries `Method::HEAD`. Confirmed by
`get_accepts_head` at `:1384-1390`. **Normalising in the layer is necessary and sufficient for the
catalog as it stands.**

**The hole (Major M1).** `head_takes_precedence_over_get` (`:1392-1398`) shows a separately-registered
`head()` handler wins over `get`. Under the plan's rules, a future `head()`-only route resolves as:
`lookup(Get, path)` → not found → `WrongVerb` → rule 2 calls `next` → the `head` handler **runs
unauthorized**. Normalisation is fail-open against a `head()` registration. No `head()` exists today
(`src/api/v1/mod.rs:2` imports only `delete, get, patch, post`), so this is latent, not live. The plan
states the normalisation as unconditionally safe and does not record the condition.

### 7. §7 — `http::Method` drop glue; the `static` form; the `Verb` variant set
**Drop glue — true.** `http-1.4.0/src/method.rs:44-45` — `#[derive(Clone, PartialEq, Eq, Hash)] pub
struct Method(Inner)`; **not `Copy`**. `Inner` at `:52-67` includes
`ExtensionAllocated(AllocatedExtension)` where `pub struct AllocatedExtension(Box<[u8]>)` (`:317`) — a
heap allocation. Non-`Copy` with an allocating variant ⇒ `needs_drop` is true ⇒ static promotion of a
`const` array temporary is refused.

**`static` — verified in principle**, conditional on `Action` also being a fieldless enum, which the
document states for `Verb` and not for `Action`.

**Variant set — complete for the catalog.** `src/api/v1/mod.rs:2` is
`use axum::routing::{delete, get, patch, post}`. Across all 37 registrations (lines 16–70) there is
**no `put()`, no `head()`, no `any()`, no `options()`, no `trace()`**. It is *not* complete for the set
of methods that arrive — see Blocker B5.

### 8. §6 — the catalog, audited exhaustively in both directions
**Count — verified.** Exactly **37** `.route()` registrations in `src/api/v1/mod.rs:16-70`. Table rows
1–38 minus the declared phantom row 15 = 37. Arithmetic checks.

**Distinct actions — verified 23.** `RunWorkflow, RunCall, KillWorkflow, ListWorkflows,
ReadWorkflowHistory, DeleteWorkflowHistory, ReadWorkflowPayload, ReadWorkflowLogs, ReadMetrics,
ReadAlerts, ReadWorkers, ListTaskQueues, ReadRegistry, ReadQueuedWork, ReadRunningWork, ReadCron,
CreateCron, UpdateCron, DeleteCron, ReadQueues, PurgeQueue, ControlQueue, CancelQueued`. Each appears
**exactly once** with exactly one role. **11 viewer / 11 operator / 1 admin = 23.** §7's role
assignment is the same surface, so no duplication or omission is possible. P2's denial list "1–5, 8,
9, 10, 21, 22, 27–30, 33–38" expands to exactly the 20 non-viewer rows — **correct**.

**No missing registration, one declared phantom.** Row 15 (`GET /auth/metrics`) is declared and
justified by live `auth-plan.md:378`. Correct to include; see Blocker B3 for its interaction with P1's
gate.

**Five rows do not match the code character-for-character.** Blocker B1.

### 9. §6 — the payload line — **the deciding half is verified FALSE**
- `GET /history/{id}` → `get_wf_history` (`src/api/v1/server.rs:287-299`) returns
  `Json<Option<WorkflowHistoryMetadataVersion>>` built from
  `WorkflowHistoryMetadata::get_opt(&mut con, id, true)` (`:292`).
- `WorkflowHistoryMetadata` (`src/history_metadata.rs:31-47`) has `args: Vec<BlobRef>` (`:37`) and
  `output: Option<BlobRef>` (`:39`).
- `BlobRef` (`src/history.rs:1166-1175`) has `pub loaded: bool` (`:1172`) and **`pub data:
  Option<Vec<u8>>`** (`:1173`), and derives `Serialize` (`:1166`) with no skip.
- `get_opt` builds each arg with
  `get_blob_ref(con, &workflow_args_key(workflow_id, i), None, Some(arg_metadata))`
  (`src/history_metadata.rs:155-161`) and the output the same way (`:171-178`) — **`max_size = None`**.
- `get_blob_ref` (`src/history.rs:1039-1078`) resolves `max_size.unwrap_or(100_000)` at `:1045`, and
  for any blob **≤ 100 KB** returns `loaded: true, data: Some(data)` at `:1057-1066`.

**So `GET /history/{id}` inlines the caller's workflow arguments and output verbatim whenever each is
under 100 KB** — the common case. Activity inputs do the same via `ActivityHistoryMetadata::get_opt`
(`src/history_metadata.rs:628-634`, also `None`), and `full=true` loads every activity (`:185-195`).

Worse, it is not confined to route 7. `GET /history` → `get_history` (`src/api/v1/server.rs:301-329`)
calls `get_all`, which calls `Self::get_opt(con, &wf_id, full)` at `src/history_metadata.rs:411` — and
the arg/output inlining at `:150-179` is **not gated on `full`**. So **route 6 (`ListWorkflows`,
viewer) returns inlined payloads for up to `limit` workflows per request** (`HISTORY_MAX_LIMIT` is
1 000, `src/api/v1/server.rs:80`).

The supporting claim is true: `src/api/v1/run.rs:10-16` documents that the body "is deliberately not
logged at any level", and `run_workflow` logs only `workflow_type` and `task_queue` (`:23-27`). Line 13
is the cited sentence.

The blob routes do return content: the `get_blob_ref` handler (`src/api/v1/server.rs:216-236`) returns
`Json<BlobEncoding>` = raw bytes or a UTF-8 string; `download_blob_ref` (`:244-279`) returns the bytes
as an attachment.

**Verdict: the premise "`GET /history/{id}` returns `args` as `BlobRef`s and stays viewer" is false as
a statement about payload *content*, and the split `ReadWorkflowPayload` is built to draw does not
exist in the data layer.** Blocker B6.

**Nit (B).** `BlobRef.path` is the raw Redis key despite the in-source comment claiming otherwise
(`src/history.rs:1168` vs `:1050`), so "returns `args` as `BlobRef`s" hands a viewer the keyspace
layout too.

### 10. §6 — `ReadQueuedWork` vs `ReadRunningWork` — **verified true**
- `workflow_queue` is
  `HashMap<String, VecDeque<Box<(String, ClientStartWorkflowOptionsV1, Option<watch::Sender<i32>>)>>>`
  (`src/service.rs:133-146`, type at `:140`). `get_workflow_queue` (`src/api/v1/server.rs:708-730`)
  serialises `(workflow_id, ClientStartWorkflowOptionsV1)` pairs (`:720-727`).
- `ClientStartWorkflowOptionsV1` is at `immortal-lib/proto/immortal.proto:195-201`, with
  `common.Payloads input = 3` at `:198`. The plan's `:195` anchor is the message header; the field is
  three lines down. Accurate enough.
- `activity_queue` holds `RequestStartActivityOptionsV1` (`src/service.rs:147-163`, type at `:153`),
  whose `common.Payload activity_input = 3` is at `immortal.proto:213`. `get_activity_queue`
  (`:732-752`) serialises `item.0` — the options — at `:747`.
- `running_calls` (`:778-793`) returns `RunningProperties<CallProperties>`; `running_activities`
  (`:795-810`) returns `RunningProperties<ActivityProperties>`.
- **The "no payload" claim is exactly right.** `RunningProperties<T>` (`src/worker_state.rs:53-63`) =
  start, timeout, kill_state, heartbeat_timeout, max_duration, worker_id, worker_instance_id,
  additional_properties. `CallProperties` (`:66-68`) = `last_heartbeat` only. `ActivityProperties`
  (`:71-79`) = workflow_id, latest_run_id, index, last_heartbeat, scheduled, latest_run_start,
  workflow_epoch. **No payload field in any of them.**

**So splitting `ReadQueueDepth` into operator `ReadQueuedWork` and viewer `ReadRunningWork` is correct
and well-grounded. This is the best-verified change in revision 2. Keep it.**

**Major (B).** The plan writes `RunningProperties<_>`, but the struct's payload-bearing slot is
`additional_properties: T` (`worker_state.rs:62`), and a *third* live instantiation —
`RunningProperties<ClientStartWorkflowOptionsV1>` (`service.rs:105`) — **does** carry the caller's
input. It is only safe because `running_workflows` has no route (the handler is commented out,
`server.rs:812-826`). A reader checking the plan's citation finds a generic and cannot confirm the
claim. Name `CallProperties` and `ActivityProperties`, and say that `running_workflows` is
deliberately unrouted. **Nit (A/B):** routes 23/24 return `ActivityProperties`/`CallProperties`
extracted from the tuple (`server.rs:790`, `:807`), not `RunningProperties<_>` whole.

### 11. §6 — `PurgeQueue` demoted to operator — **conclusion holds; cited premise is wrong**
- Enumeration is **complete and unpaginated**: `queued_workflows` (`src/api/v1/queues.rs:254-273`) and
  `queued_activities` (`:276-306`) iterate the entire `VecDeque` with `.iter().enumerate()` — no limit,
  no cap, no cursor. `QueueSnapshot::names()` (`:220-232`) unions every queue with workers, pending
  work, running work, or a paused flag, so no queue class is omitted. `get_queue` 404s for any name not
  in `names()` (`:324-328`).
- Cancellation removes each item: `cancel_queued_workflow` (`src/service.rs:2686-2702`) locates and
  `queue.remove(index)`s, then `queues.retain(|_, q| !q.is_empty())`; `cancel_queued_activity`
  (`:2705-2734`) does the same plus `fail_queued_activity_waiters(..., "cancelled")`.
- Purge does **nothing** cancellation does not: `purge_task_queue` (`:2738-2756`) is
  `queues.remove(task_queue)` on both maps plus the same `fail_queued_activity_waiters` with the
  message `"queue purged"`. No other key is cleared; `call_queue` is untouched by both. **The reachable
  end state is identical.**

**But the plan names the wrong action as the id source (Major M2).** The ids needed to cancel come from
`GET /queues/{task_queue}` → `TaskQueueDetail { workflows, activities }` (`src/api/v1/queues.rs:319-335`),
whose `QueuedActivity.activity_id` is `activity_id.unwrap_or_else(|| options.idempotency_key.clone())`
(`:290-292`) — the same value `cancel_queued_activity` matches on via
`Self::queued_activity_id(&item.0, &item.4)` (`src/service.rs:2718`). `GET /activity-queue`
(`ReadQueuedWork`) returns only `item.0`, the options (`src/api/v1/server.rs:747`), so for a **retry**
entry (where `item.4` is `Some`) it does **not** expose the addressable activity id. Moreover
`activity_id` is commented out of `RequestStartActivityOptionsV1` (`proto:211`), so only
`idempotency_key` (`:222`) is exposed, which equals the cancellation id *only* for first-run entries.

So the composition runs through **`ReadQueues`, which the plan assigns to viewer** — not through
`ReadQueuedWork`. That makes the demotion argument *stronger* than stated (a viewer hands the ids over)
and the plan's cited premise wrong. Revision 1's review cited `queues.rs:319-335` correctly; revision 2
replaced a correct citation with an incorrect one.

**Nit.** Purge is atomic under one lock acquisition; N iterated cancels are not, so "reach the same
state" holds only absent concurrent enqueues.

### Does the same composition argument dissolve any other boundary? — **contested between instances**
- **Instance B:** "Nothing composes to `DeleteWorkflowHistory` — no other route deletes history, and
  `KillWorkflow`/`PurgeQueue`/`CancelQueued` all act on live or pending work. But **viewer composes up
  to the operator-only `ReadWorkflowPayload`**" (Blocker B6).
- **The design lens found the opposite** on the admin boundary: `ClientStartWorkflowOptionsV1.workflow_id`
  is caller-supplied (`immortal.proto:200`) and `start_workflow_internal` applies no uniqueness check
  (`src/service.rs:2564-2567`), so an operator with `RunWorkflow` can start a workflow under an existing
  id and have the worker overwrite that record's metadata hash, args and output blobs
  (`WorkflowHistoryMetadata::store`, `src/history_metadata.rs:218-312`).

**The two readings differ on whether overwriting a history record is equivalent to deleting it. This
needs settling before §13 Q2 can be answered.** `ReadQueues` (viewer) vs `ReadQueuedWork` (operator)
survives *as a payload boundary only* — everything except `input`/`activity_input` is on the viewer
side.

### 12. §7 / `RoleMap` — **verified true in every particular**
- There is no `Role` type anywhere under `src/`.
- `Identity.roles: BTreeSet<String>` (`src/auth/mod.rs:59`); the only accessor is
  `has_role(&self, role: &str)` (`:117-119`).
- `RoleMap::parse` (`:134-156`) validates only that the provider key is non-empty (`:141-143`) and that
  at least one target remains after trimming (`:150-152`). It accepts **any** target string.
- `RoleMap::map` (`:159-166`) drops unmapped provider groups via
  `filter_map(|claimed| self.entries.get(claimed))`, with a test asserting a provider group literally
  named `admin` grants nothing (`:327-336`).
- `IMMORTAL_AUTH_DISABLED_ROLES` is `split_roles(get(VAR_DISABLED_ROLES).as_deref().unwrap_or(""))`
  (`src/auth/config.rs:98`) — an unvalidated comma split (`:220-222`) defaulting to empty, documented
  "Default: none" at `:28`.
- **"Revision 1 claimed `RoleMap` 'already maps onto these three names'; it does not" — verified
  true.** `validate_role_names` at startup is a real and necessary fix.
- `Identity::effective_role` does not exist.

**Two gaps in the fix (Major M3).** The plan validates only `IMMORTAL_AUTH_ROLE_MAP`, leaving
`IMMORTAL_AUTH_DISABLED_ROLES` (`config.rs:98`) and `IMMORTAL_AUTH_STATIC_TOKENS` roles (`:230`,
`:235`, same `split_roles`) unvalidated with the identical 403-on-everything failure; and the
`&str → Role` mapping itself is never written, including no case policy — `RoleMap::parse` trims but
does not case-fold (`src/auth/mod.rs:144-149`), so whether `IMMORTAL_AUTH_ROLE_MAP=staff=Viewer` boots
or is refused is undecided, and `validate_role_names` cannot be written without that answer.

**Also (B, Major M6):** §7's "`RoleMap` already drops provider groups that map to nothing" conflates
two things: `map` drops groups with **no entry** (`:162`), while a clause that maps to nothing is a
**parse error** (`:150-152`). Roles arriving from a provider at runtime *are* covered transitively,
because `map` emits only configured targets — but the plan never says that, so a reader cannot tell
whether the startup check is sufficient.

### 13. §5.4 — the file list — **all files exist; `AppError::Forbidden` verified; omissions**
Every named file exists: `src/api/mod.rs`, `src/server.rs`, `src/testing.rs`, `tests/http_routes.rs`,
`src/auth/mod.rs`. `src/auth/authz.rs` is new and `src/auth/mod.rs:16-19` already declares four sibling
modules, so `pub mod authz;` is coherent.

`AppError::Forbidden` exists at `src/error/mod.rs:44` and maps to
`(StatusCode::FORBIDDEN, Json(json!({"type":"Forbidden","message":"Forbidden"})))` at `:131-138`.
**Exactly as the plan states.** `Identity::effective_role` does not exist.

Omissions — Major M4.

### 14. §5.5 — `get_opt`, `owner`, the bare-`Json` handlers
- **`get_opt` never returns `None` on the success path — true.** `WorkflowHistoryMetadata::get_opt`
  (`src/history_metadata.rs:114-216`) has no `Ok(None)`; it ends `Ok(Some(Self{…}))` at `:200-215`.
  Fabricates `task_queue` from `meta.get("task_queue").cloned().unwrap_or("default".to_string())` at
  `:142-145`. The `:142` anchor is the start of the `let`. **Still the plan's best catch.** (Minor
  ambiguity: `ActivityHistoryMetadata::get_opt` *does* return `Ok(None)` at `:584-586`; the plan's
  unqualified "`get_opt`" is pinned only by its line citation.)
- **`owner` — regressed.** `src/history_metadata.rs:35` is `pub owner: Option<WorkerOwner>`. The plan
  writes "`WorkflowHistoryMetadata::owner` is a `WorkerOwner { worker_id, instance_id }`", dropping the
  `Option` that revision 1's review explicitly corrected, **and dropping the line citation revision 1
  had**. The sentence appears to have been copied verbatim from `0002:96-98`, which carries the same
  error — so the correction was not applied in either place. The downstream conclusion ("no resource
  records whose it is") is still true. Nit N1 — but a provenance embarrassment in a document whose
  authority rests on citation precision.
- **The four bare-`Json` handlers and the narrowed citation — correct.** `get_queues`
  (`src/api/v1/queues.rs:308-317`), `pause_queue` (`:337-347`), `resume_queue` (`:349-359`),
  `purge_queue` (`:361-372`) all return bare `Json<…>`. `get_queue` at `:319-335` returns
  `Result<Json<TaskQueueDetail>, AppError>` and `reorder_queue_workflows` at `:374-394` returns
  `Result` too. **Revision 2's narrowed `:308` citation no longer includes the counterexample — the
  over-wide-range defect is fixed.** Nit N2: it anchors only the first of four non-contiguous handlers.

**Major (B, M4-undercount).** §5.5 and §12 name "the four `queues.rs` handlers that cannot return an
error". **Fourteen** routed handlers cannot: `get_alerting_metrics` (`src/api/v1/server.rs:41-43`),
`get_workers` (`:503-507`), `get_logging_metrics` (`:533`), `get_task_queues` (`:537-541`),
`get_registered_workflows` (`:558-563`), `get_registered_activities` (`:585-590`),
`get_workflow_queue` (`:708-712`), `get_activity_queue` (`:732-736`), `running_calls` (`:778-782`),
`running_activities` (`:795-799`), plus the four in `queues.rs`. The *argument* (the layer's 403 needs
no handler error channel) holds for all fourteen, so the conclusion survives — but §12's non-goal
"Repairing the four `queues.rs` handlers" scopes the known defect to under a third of it.

### 15. §8 — the socket plane — **core claims true; the coverage mapping is wrong; "do not restrict reading" understates it**
- `/socket.io` is outside the `/api` nest: the SocketIo tower layer is applied to the root router at
  `src/server.rs:258-262`, above the `.nest("/api", …)` at `:256`. `io.ns("/api", on_connect)` at
  `:254` is the socket.io *protocol namespace*, unrelated to the axum nest. So it passes through
  neither `AuthLayer` (installed inside the nest, `src/api/mod.rs:23`) nor the proposed `route_layer`.
  **True.**
- `on_connect` (`src/ws.rs:499-511`) performs no authentication and discards the handshake payload
  (`Data(_data)` at `:501`). **True.**
- `history:subscribe` (`:550-551`), `logs:subscribe` (`:625-626`), `metrics:subscribe` (`:714-715`) all
  exist and are anonymous. **True.**

**The arithmetic is wrong in three of four entries and misses two (Major M8, instance B):**
- **`ListWorkflows` — not covered.** `HistoryWatch` has only `Workflow(id)` and `Workers`
  (`src/ws.rs:101-108`) and there is no catch-all, pinned by a test at `:873-887` ("there must be no
  way to subscribe to the whole instance"). You must already know the id.
- **`ReadMetrics` — not covered.** `metrics:subscribe` streams `IdentifiableMetrics` →
  `MetricsResponse { worker_id, cpu_pct, mem_used, mem_total }` (`src/ws.rs:134-140`), i.e. worker
  resource telemetry. §6's `ReadMetrics` is the logging/alerting/auth counter snapshots. **The socket
  plane exposes a resource §6's table does not contain at all** — which §8 never says.
- **`ReadWorkers` — covered and unnamed.** `{"type":"Workers"}` delivers `WorkerAdded`/`WorkerRemoved`
  (`src/lib.rs:84-85`, routed at `src/ws.rs:121-123`), which is route 17, viewer.
- **`ReadWorkflowPayload` — covered and unnamed, and it is operator.**
  `Notification::WorkflowCompleted(Uuid, WorkflowHistoryMetadata)` (`src/lib.rs:78`) is serialised
  whole to the subscriber (`src/ws.rs:578-584`), and that struct carries `args: Vec<BlobRef>` with
  inlined bytes. So §8's "four of the **viewer-level** reads" is inconsistent with §6's own new payload
  line: **the socket plane leaks an operator action anonymously.**

**The plane also permits an anonymous *write* (Major M5, instance A).** `logs:unsubscribe`
(`src/ws.rs:693-710`) and `metrics:unsubscribe` (`:748-766`) compute `job_id` from caller-supplied
data (`:696`, `:751`) and then call `dec_and_maybe_stop(&state, &job_id)` (`:708`, `:764`) against the
process-wide `WsState.subs` refcount. **An anonymous socket can decrement a job it never subscribed to
and stop another client's producer.** §8's "P1 and P2 restrict mutation. They do not restrict reading"
tells an operator the residual risk is confidentiality-only; it is also availability. Also unmentioned:
the three echo handlers `message` (`:523`), `message-with-ack` (`:528`) and `history-notifications`
(`:617`), which live `auth-plan.md:415-418` schedules for deletion and which §5.4 does not delete.

### 16. §9 — P1's done-criteria and P2's rollback
- **Sub-admin fixture is constructible today.** `test_router_with_verifier(pool, verifier)`
  (`src/testing.rs:100-106`) takes any `Arc<dyn Verifier>`, and `admin_verifier()` (`:86-89`) is
  `DisabledVerifier::new("default", BTreeSet::from(["admin".to_string()]))`. A `viewer_verifier()` is a
  two-line sibling. **Feasible — but the plan never claims it and §5.4 does not list it.**
- **Criteria #4 and #5 contradict each other** — Blocker B3.
- **Row 15 cannot be swept** — Blocker B3.
- **P2's rollback is false** — Blocker B7.

### 17. §5.2 CORS — **verified true in all three parts**
- Two `CorsLayer`s: `CorsLayer::very_permissive()` built at `src/server.rs:243`, applied inner at
  `:257`; `CorsLayer::permissive()` built and applied inside the `ServiceBuilder` at `:258-262`,
  therefore **outer**. `permissive()` = `allow_origin(Any)` → `*`
  (`tower-http-0.6.7/src/cors/mod.rs:135-141`); `very_permissive()` = mirror + `allow_credentials(true)`
  (`:152-158`). Order and the "outer one emits `*`" claim are both right.
- "A 403 does carry CORS headers": both layers sit outside the nest and `Cors::call` extends response
  headers on the non-preflight path too (`:667-674`, `:691`, `Kind::CorsCall` at `:696-701`). **True.**
- "`OPTIONS` never reaches this layer": `:679-691` — `if parts.method == Method::OPTIONS { … }`
  short-circuits *every* `OPTIONS`, preflight or not, without calling the inner service. **True in
  production.**

**One residual gap the plan creates for itself.** §5.1's whole argument is that harness and production
"must compose identically, or the key is untestable" — yet `app_router` as specified unifies only the
`/api` nesting, not the layers above it. The test harness has **no CORS layer at all**
(`src/testing.rs:105`). So in the per-row sweep an `OPTIONS` request *does* reach the authz layer,
where `Verb` cannot represent it. Nit alone, **Blocker in combination with B5**.

**Nits (B):** §5.2 drops `auth-plan.md` §10 constraint 3's substantive half — "built from
`IMMORTAL_CORS_ORIGINS`" (`auth-plan.md:293`) — which is the thing that makes "exactly one `CorsLayer`"
actionable. And the second layer is nested in a `ServiceBuilder` with the socket.io layer
(`src/server.rs:258-262`), so collapsing it is not the two-line edit §5.2 implies. §13 Q3's "it touches
the same file as `app_router`" is also wrong: CORS is in `src/server.rs`, `app_router` in
`src/api/mod.rs`.

### 18. Cross-document — **all three edits landed; the document is no longer orphaned**
- `docs/auth-plan.md:3-10` — status banner, forward link, explicit per-section replacement list, and
  the pointer to §2's full disposition. **Landed.**
- `docs/decisions/0002-deployment-tiers.md:9-10` — "Decides for" now names
  `docs/authorization-plan.md`. **Landed.**
- `0002` D8 gate bullet at `:77-83` — conditioned on P2 **and** the socket plane **and** D7.
  **Landed, and exactly as R4 asked.**
- `docs/http-port-prerequisites.md:527-530`, inside "## 8. Relationship to the other documents"
  (`:512`). **Landed.**
- `grep -r authorization-plan` now returns four non-review hits: `auth-plan.md:5`, `0002:9` and `:79`,
  `http-port-prerequisites.md:527`. **Revision 1's zero-hit orphan finding is closed.**

Also verified: `auth-plan.md` has exactly **18** `##`-level sections (`:18, 25, 41, 55, 65, 112, 122,
160, 186, 282, 314, 349, 375, 394, 426, 444, 462, 480`) and §2's disposition table has exactly 18 rows
with correctly matching titles. **The partition is complete.** Three rows' dispositions do not hold up
— Major M6.

**Residual (B):** `0002:9` and `http-port-prerequisites.md:527` both say the plan owns "§9 and §16";
§2's table supersedes eight sections. Three-document inconsistency. And `0002:77-83`'s gate is a
three-way conjunction; §8 summarises it as "conditioned on *both* the socket plane and 0001 D7",
dropping its own P2 condition.

---

## Part 2 — R1–R8 closure verdicts

| | Verdict | Basis |
|---|---|---|
| **R1** | **Answered in substance, broken in execution** | The axum reasoning is correct and the citation is real. `app_router` is specified. Q1 and Q2 are closed with the right reason. **But the keys were then written wrong in five of 38 rows (B1), and the one concrete edit it quantifies is off by 4–5 (B2).** The exact failure mode R1 exists to prevent is reintroduced at 13% of API scale. |
| **R2** | **CLOSED on its three original defects** | Placement verified non-escapable; rule 2 distinguishes 405 correctly on a verified mechanism; HEAD normalised; the "added anywhere, by anyone" claim deleted; `OPTIONS` recorded. The boundary restatement is itself inaccurate (B4) and `Verb` cannot express unrepresentable methods (B5), but the three original defects are gone. |
| **R3** | **Partially answered** | `Option<Identity>` is gone. The `const`→`static` + `Copy`-verb fix is correct and verified. `Role` with `Ord`; `permits`/`required_role` reconciled explicitly; `AppError::Forbidden` named and verified; file list, module declaration site and test file given. **Still missing:** `authorize`'s signature (the actual layer entry point — the one artifact revision 1 could not compile), the `&str → Role` mapping and its case policy, where the identity comes from and what happens if absent, and the layer-ordering constraint relative to `AuthLayer` (M3, M7-A). |
| **R4** | **CLOSED on structure; the inventory is wrong** | "Safe to document" deleted. Gate moved to `0002` D8 `:77-83` — verified landed. Owner document named. Third option listed and called the cheapest. D7 removed from the phase table. The gaps: §8 understates the plane as read-only (M5) and mis-maps its coverage (M8), and P3's own done-criterion still points at a nonexistent document (M8-A). |
| **R5** | **Mostly closed** | P2 merged into P1 with a stated reason. P4 cut. Rollback column restored. Per-row sweep and role-map validation are P1 criteria. "All 85 tests pass" replaced with the stronger wording. **But P1's criteria are not all mechanically checkable (B3) and P2's rollback is false (B7).** |
| **R6** | **CLOSED structurally** | Complete 18-row disposition verified against the real headings. Banner, `0002` header line, `0002` gate bullet, `http-port-prerequisites.md` §8 paragraph — all four landed and verified. Companion register added. Route fold explicitly abandoned with rule 1 named as the price. Three dispositions don't survive scrutiny (M6), and two upstream documents still assert the fold. |
| **R7** | **Partially answered — the catalog regressed** | `ReadQueueDepth` split, and the split is **verified correct** — the single best piece of work in the revision. `Unauthenticated` deleted with a correct reason (`AuthLayer` 401s first, `src/auth/layer.rs:107-116`). Route 15 classified. `CancelQueued`/`PurgeQueue` resolved, conclusion sound, premise miscited (M2). The enum is kept and *argued* rather than cut — acceptable under R7's own terms. **The payload half fails: the one decision raised for sign-off rests on a false premise (B6).** |
| **R8** | **Not closed; arguably inverted** | Part 4. |

**Closed: R2, R4 (structure), R6.** **Partially: R1, R3, R5, R7.** **Open: R8.**

---

## Part 3 — Findings

### B1 · Blocker · `authorization-plan.md:236-237` vs `src/api/v1/mod.rs:45-58`
**Five of the 38 table keys do not match the registered route templates.** The table is the literal
source of the `static CLASSIFICATION` string keys, and the design is fail-closed, so each mismatch is a
403 on a live route.

| Row | Table writes | `src/api/v1/mod.rs` registers |
|---|---|---|
| 34 | `POST /queues/{tq}/pause` | `"/queues/{task_queue}/pause"` (`:45`) |
| 35 | `POST /queues/{tq}/resume` | `"/queues/{task_queue}/resume"` (`:46`) |
| 36 | `PATCH /queues/{tq}/workflow-order` | `"/queues/{task_queue}/workflow-order"` (`:47-50`) |
| 37 | `DELETE /queued-workflows/{id}` | `"/queued-workflows/{workflow_id}"` (`:51-54`) |
| 38 | `DELETE /queued-activities/{id}/{aid}` | `"/queued-activities/{workflow_id}/{activity_id}"` (`:55-58`) |

`MatchedPath` yields the registered template verbatim (`path_router.rs:494-496` stores the path string;
`matched_path.rs:106-121` hands it back unchanged), so `/api/v1/queues/{tq}/pause` matches nothing. The
affected handlers are `pause_queue`, `resume_queue`, `reorder_queue_workflows`,
`cancel_queued_workflow`, `cancel_queued_activity` — **five mutations, 403 for everyone**.

**This is a worse defect than a typo:** rows 31–33 in the *same table* use the full `{task_queue}`, and
nowhere does the document say `{tq}` is an abbreviation or that rows 37–38 are shortened — a reader has
no signal that these are not the literal keys. Revision 1's review recorded that every parameter name
matched character-for-character and told the next pass not to re-litigate it; revision 2 broke it.
**Rewrite the five rows to the exact registered strings and add a sentence stating that the table is
verbatim.**

### B2 · Blocker · `authorization-plan.md:116-117` vs `tests/http_routes.rs`
**"Six `.uri(` values … gain the `/api` prefix" is wrong.** Ten call sites, eleven `/v1` literals (see
ledger item 2). Three are inside `format!`, which a naive search-and-replace on `"/v1` will miss. An
implementer who edits six and stops leaves four or five tests 404ing — and §5.1's whole argument is
that this edit is P1's first unit precisely because getting it wrong is invisible. The now-stale module
doc at `tests/http_routes.rs:7` is unmentioned and already wrong today.

### B3 · Blocker · `authorization-plan.md:346` (P1 done-column) vs `:155`
**Two of P1's done-criteria are mutually contradictory, and a third is unsatisfiable.**
- "an unknown path under `/api/v1` answers **403**" and "an unmatched path answers **404**" describe
  the same request. There is exactly one flattened `matchit` node (`path_router.rs:388`), so
  `/api/v1/no-such-route` returns `MatchError::NotFound` at `:418` and falls through to the untouched
  fallback — a **404**, as §5.3 itself says at line 155 and as `unknown_route_is_not_found` already
  asserts (`tests/http_routes.rs:76-90`). There is no third category. The charitable reading is "a
  route registered but absent from `CLASSIFICATION`" (rule 1 → 403), but the document never says that
  and uses "unknown path" for the unmatched case three lines earlier. **A Zero-Decision Rule failure on
  the plan's own gate.**
- "a per-row `oneshot` sweep asserts **all 38 rows**" cannot hold for **row 15**:
  `GET /api/v1/auth/metrics` is not a registered route, so it never reaches the layer and answers 404
  under either role. The plan knows row 15 is a phantom (`:206-208`) and still writes "all 38".
- The sweep also has **no stated predicate.** "Asserts all 38 rows, each as a permitted role and as a
  role one step below" never says *what* is asserted. It cannot be a 200: `get_history` against
  `unconnected_redis_pool()` is a 500 (`tests/http_routes.rs:96-111`), and routes 9/10 need query
  parameters (`Query<BlobTarget>`, `src/api/v1/server.rs:218`, `:246`). The only workable predicates
  are "not 403" and "403". Say so.
- "a role one step below" is undefined for the 11 **viewer** rows — viewer is the floor. Presumably an
  identity with `effective_role() == None`, which is constructible
  (`DisabledVerifier::new("default", BTreeSet::new())`), but the plan does not say.

### B4 · Blocker · `authorization-plan.md:157-160` (§5.3 "The boundary on goal 3")
**The restated boundary is factually wrong — and it is the paragraph that replaces revision 1's false
guarantee.** Under the composition §5.2 specifies, a route appended inside `api::router()`'s body
*after* the `.nest("/v1", …)` line is present in `self.routes` when `PathRouter::route_layer` maps over
them (`:326-333`), so it **is** covered — the opposite of what §5.3 asserts. The real hole is: a route
appended after the `.route_layer(...)` call in `router_with_auth`, or a route on the root router beside
`/api` (as `/socket.io` is).

Compounding it, §5.2's phrasing is ambiguous between two placements that give **different** boundaries:
`api::router()` ending in `.route_layer(…)` versus `router_with_auth` doing
`router().route_layer(authz).layer(auth)`. The plan gives a code block for `app_router` (`:111-114`) but
**none** for `router_with_auth`, which is the one whose internal ordering is load-bearing. Under the
wrong ordering — `router().layer(auth).route_layer(authz)` — the authz layer sits *outside* `AuthLayer`
and no `Identity` is in the extensions (`src/auth/layer.rs:109` is where it is inserted), so **every
request is denied**. The plan nowhere states the ordering constraint. **Write the three-line
`router_with_auth` body out.**

Relatedly: `api::router()` is `pub` and documented as "the `/api` routes with **no** authentication …
for tests that mean to drive a handler with no layer in front of it" (`src/api/mod.rs:8-9`). Putting
`route_layer` there makes that comment false and gives any such caller an authz layer with no
`Identity`. **The plan never specifies what the layer does when the `Identity` extension is absent.**
(The handler-side extractor answers 403 — `src/auth/layer.rs:123-132` — but the layer is a tower layer
and reads extensions directly.)

### B5 · Blocker · `authorization-plan.md:144-154` (§5.3)
**`Verb` cannot represent every method that arrives, and the rules have no arm for the ones it
cannot.** The three rules are keyed on `(Verb, &str)` where `Verb ∈ {Get, Post, Patch, Delete}` plus
HEAD→Get. A `PUT`, `OPTIONS`, `TRACE` or `CONNECT` cannot be converted to a `Verb` at all, so **none of
the three rules applies** and the implementer must invent a fourth — exactly the design choice the
Zero-Decision Rule forbids. The two candidate answers differ observably: 403 (contradicting P1's own "a
wrong verb answers 405" criterion, since `PUT /api/v1/history` *is* a wrong verb) or call `next`
(correct, giving 405 via `method_routing.rs:752-755`).

Not hypothetical for `OPTIONS`: §5.2's "`OPTIONS` never reaches this layer" is true in production
(`tower-http-0.6.7/src/cors/mod.rs:679-691`) but **false in the test harness**, which has no CORS layer
at all (`src/testing.rs:105`) — and §5.1's own premise is that harness and production must compose
identically.

### B6 · Blocker · `authorization-plan.md:249-256` (§6, "the one decision needing sign-off")
**The payload line's deciding premise is false in the code, which voids the decision being signed off.**
See ledger item 9 for the full chain. Consequence: `ReadWorkflowPayload` as drawn gates two routes over
data a viewer already receives through two others. "`viewer` means 'may read workflow payloads' by
accident" — the thing the plan says revision 1 did — is **still true of revision 2**. Either the line
moves (routes 6 and 7 become `ReadWorkflowPayload`, gutting `viewer`), or `max_size` is threaded down so
the metadata routes stop inlining, or the split is withdrawn. All three are design decisions the plan
must make, and it currently makes none because it believes the problem does not exist. **This is the
single most consequential finding in the review.**

### B7 · Blocker · `authorization-plan.md:347` (P2 rollback) vs `src/auth/config.rs:95-99`
**P2's rollback is a no-op in the mode P2 is about.** `IMMORTAL_AUTH_DISABLED_ROLES` is read only inside
the `AuthMode::Disabled` arm (`:97-99`); the `AuthMode::Oidc` arm at `:96` never consults it. P2 is
"roles from provider claims, end to end" against `oidc`. The rollback must read
`IMMORTAL_AUTH_MODE=disabled` **and** `IMMORTAL_AUTH_DISABLED_ROLES=admin` — the tier-1 pair, exactly as
`0002` D8 `:44` and the test `admin_mode_grants_admin_to_every_caller` (`src/auth/config.rs:323-334`)
both state. As written, a reader following this cell during an incident changes one variable and
nothing recovers.

**Secondary.** Live `auth-plan.md:365-368` (which §2 blesses as Live apart from its policy-directory and
`ValidationMode` halves) specifies `IMMORTAL_POLICY_BYPASS` as the break-glass and says it "refuses to
coexist with `IMMORTAL_AUTH_MODE=disabled`". Revision 2's rollback is precisely that coexistence. **Two
live documents prescribe contradictory break-glass mechanics.**

### M1 · Major · `:145-146` — HEAD normalisation is stated as unconditionally safe; it is fail-open against a `head()` registration
See ledger item 6. Latent, not live. §5.3 is the right place to record the condition: normalisation is
sound **only while no route registers `head()` separately**, and the per-row sweep cannot detect a
violation.

### M2 · Major · `:258-261` — `PurgeQueue`'s demotion cites the wrong action as the id source
See ledger item 11. The correction also matters for the argument's reach: "a privilege boundary that
composes away" composes away through a **viewer**-level read, which is a stronger statement than the one
made.

### M3 · Major · `:302-306` (§7) and `:346` ("both startup checks") — the startup validation is under-specified and under-scoped
- **Scope:** only `IMMORTAL_AUTH_ROLE_MAP` is named. `IMMORTAL_AUTH_DISABLED_ROLES` (`config.rs:98`) and
  `IMMORTAL_AUTH_STATIC_TOKENS` roles (`:230`, `:235`) produce the *identical* failure. Revision 1's
  review explicitly asked for both the role map **and** `IMMORTAL_AUTH_DISABLED_ROLES`. The uncovered
  one is the **tier-1 default path**, i.e. the configuration every current deployment runs.
- **"Both startup checks" has no antecedent.** §5.4 names one function and §7 describes one check. The
  second is never identified. (Live `auth-plan.md:370-373` has two more — schema validation and the
  TLS-at-ingress bind check — neither of which §5.4 implements.)
- **No `&str → Role` mapping and no case policy.** `validate_role_names` cannot be written without
  that answer.
- **(B)** The inputs are also unreachable as scoped: `RoleMap.entries` is private with no accessor
  (`src/auth/mod.rs:127-171`), `enum Settings` and `Settings::Disabled { roles }` are private
  (`src/auth/config.rs:60-67`, `:97-99`), and `src/server.rs` is a separate crate. **`src/auth/config.rs`
  is absent from §5.4's modified list.**

### M4 · Major · `:170-176` (§5.4) — the file list omits necessary edits
- **The sub-role test fixtures.** P1's gate requires driving each row "as a role one step below", and
  `src/testing.rs` exposes only `admin_verifier()` (`:86-89`). The list modifies `src/testing.rs` solely
  to "call `app_router`".
- **Four doc comments that become false on P1.** `src/auth/mod.rs:11-14` ("There is no authorization.
  Nothing calls an `authorize()`, so an authenticated caller reaches every route regardless of roles");
  `src/auth/layer.rs:5-7` ("There is deliberately no authorization here and no mechanism that tries to
  guarantee every route is covered (RC1 … is still open)"); `src/api/mod.rs:19-21`;
  `tests/http_routes.rs:7`. The house style in this repo is heavy, load-bearing doc comments; leaving
  four of them asserting the opposite of the shipped behaviour is a real defect in a plan graded on
  exhaustiveness.
- **(B)** `src/auth/config.rs` (M3) and, if row 15 is to be swept, `src/api/v1/mod.rs` plus a handler.

### M5 · Major · `:317-322` (§8) — "They do not restrict reading" understates the socket plane
See ledger item 15: an anonymous socket can stop another caller's producer. The residual risk is
availability as well as confidentiality.

### M6 · Major · `:41-62` (§2 disposition) — three rows do not survive inspection
- **§14 is marked "Superseded" at `:56`, then cited as "live `auth-plan.md` §14" at `:208`** to justify
  excluding `/healthz` and `/readyz` from the catalog. Under revision 2's own disposition, nothing live
  mandates those routes — §5.4 does not create them and no `healthz` exists in the repo (confirmed:
  `auth-plan.md:37` records "grep → 0 hits", still true). The exclusion rests on a section the document
  kills.
- **§12 is "Live except its policy-directory and `ValidationMode` half"** (`:54`), which leaves
  `IMMORTAL_AUTHZ_AUDIT` (`denials` default, `auth-plan.md:359`, `:385-386`) and
  `IMMORTAL_POLICY_BYPASS` (`:360`, `:365-368`) standing as live. The first contradicts §10's "one
  record per decision"; the second contradicts P2's rollback (B7). Revision 1's blocker 25 is only half
  closed. `ValidationMode` is also a dangling reference — it lives in §9.5 (`:279`).
- **§10's row says constraint 1 "is contradicted by §5.2"** (`:52`). §5.2 says nothing about
  `/socket.io`; §5.3 (`:158-159`) and §8 do.

Also: §10's live field list is `subject, issuer, tenant, kind, roles, action, resource, source, policy
ids, outcome` (`auth-plan.md:384-385`). §10 (`:360-365`) explicitly withdraws `resource` and `policy
ids`, adds `verb` and `matched_path`, and **silently drops `source`**.

**(B) also finds §1, §4, §5 and §15 Live-but-contradicted** — see the structural and comprehension
reports, which own that finding.

### M7 · Major · `:170-171`, `:281-290` — `authorize`, the layer's actual entry point, has no signature
§5.4 lists it among the created items; §7 gives signatures for `lookup`, `required_role` and `permits`
but **not** for `authorize`. This is the one artifact revision 1 could not compile
(`identity: Option<Identity>`), and revision 2 answers the surrounding three while leaving the one in
question in prose. Unstated and unresolvable from the document: whether it is a `tower::Layer` impl or
`axum::middleware::from_fn` (rule 2's "call `next`" implies the latter, but `route_layer` requires
`L: Layer<Route>`); where `&Identity` comes from (request extensions, inserted at
`src/auth/layer.rs:109`); and what the layer does when it is **absent**, which `:121-132` shows is a
real state the codebase already handles.

**(B) adds the method-merge hole**: `PathRouter::route` merges a new `MethodRouter` into an existing
path's already-layered endpoint via `merge_for_path` (`path_router.rs:90-104`, `:101`), so a verb added
to a *classified* path after `.route_layer()` is unlayered — fail-open on a row the table claims to
cover, with rule 2 unable to see it.

### M8 · Major · `:348` (P3 done-column) — P3's own done-criterion is "That document's criteria" where that document does not exist
Revision 1's blocker 18 was "a phase whose gate is an open question is not a phase". Revision 2 adds a
real gate on the tier-2 *claim* (in `0002` D8, verified landed) — which closes R4 — but P3's done-column
is unchanged in kind: it points at `ws-authz-plan.md`, which the register itself marks "**Does not
exist**" (`:19`). The same applies to the §5/§9 prohibition, now enforced by two documents that do not
exist.

### Nits
- **N1 · `:199-200`.** `WorkflowHistoryMetadata::owner` is **`Option<WorkerOwner>`**
  (`src/history_metadata.rs:35`). Revision 1's review listed this exact correction under "claims about
  the code that need correcting"; revision 2 reverted it and dropped the line citation. Conclusion
  unaffected.
- **N2 · `:194-196`.** The `queues.rs:308` citation is now correctly narrow (the over-wide-range defect
  is fixed) but anchors only the first of four non-contiguous handlers (`:308`, `:337`, `:349`, `:361`).
- **N3 · `:206-207`.** "Routes 1–37 are the `.route()` registrations" is off by its own numbering: row
  15 is inside 1–37 and is the phantom, while row 38 is a real registration. Should read "every row
  except 15".
- **N4 · `:208-209`.** "`/healthz` and `/readyz` … **are** root-level" — they do not exist anywhere
  under `src/`. Present tense asserts a router shape the repo does not have.
- **N5.** `head_takes_precedence_over_get` (`method_routing.rs:1392-1398`) means a future `head()`
  handler is silently authorized under the `Get` row; unstated.
- **N6.** §4's quotation of `auth-plan.md:118` ("every rule change becomes a deploy") drops the first
  half of that rejection — "Sufficient for the three roles in §9.3 **and nothing beyond**" — which is the
  stronger objection given §6's own one-admin-action problem.
- **N7.** §5.1 cites `src/testing.rs:105` precisely but gives no line for `main`'s nest
  (`src/server.rs:256`).

---

## Part 4 — On provenance: has self-narration become review-narration?

R8 asked for the six self-narrating passages to be deleted. They are gone. What replaced them is worse
in kind and about the same in volume.

**Nineteen** passages have revision 1 or its review as their grammatical subject rather than the system
or the implementer: `:6-9`, `:33`, `:38`, `:94-95`, `:99-101`, `:118-119`, `:159-160`, `:162-166`,
`:239`, `:241`, `:250-251`, `:263-266`, `:298-306`, `:311-315`, `:333-336`, `:339-342`, `:350-351`,
`:354-355`, `:367-369`. Roughly one every twenty lines, in a document whose stated audience is "whoever
implements P1".

The test applied to each: **does deleting the provenance clause cost the implementer anything?**

**Four earn their place and should be kept:**
- `:94-101` (§5.1, the key). The key *is* the thing that was wrong, the citation is load-bearing, and a
  reader who finds `/v1/...` keys in an older draft needs to know which is authoritative. The one place
  where litigation and instruction coincide.
- `:367-369` (§10, the log-level amplifier). This explains *why* rule 2 must exist before rule-1
  denials may log at `error` — a live coupling between two sections, not history.
- `:302-306` (§7, role-map validation). The false claim is why the check is absent today; the
  implementer needs that to understand it is new work rather than a restatement.
- `:241-247` (§6, the `ReadQueueDepth` split). The whole point is that the old name was a lie about the
  data; you cannot state the fix without stating what it fixes.

**The other fifteen cost nothing and actively obscure. Three patterns:**

1. **The claim-and-withdrawal couplet.** `:159-160`, `:239`, `:263`, `:354-355`, `:350-351` all follow
   the form "Revision 1 claimed X; that was false and is withdrawn." The implementer never read
   revision 1. Stating the correct rule once is strictly more information per line. `:159-160` is the
   worst case: **it spends its sentence withdrawing a false claim and the *replacement* boundary it
   states is itself wrong (B4)** — the rhetorical energy went into the retraction and not into checking
   the thing that replaced it.
2. **Arguing with the reviewer in the voice of the plan.** `:33`, `:38`, `:118-119`, `:311-315` ("That
   is candour used as a permission slip"), `:339-342`. `:311-315` is the clearest instance: a paragraph
   of meta-commentary on how revision 1's §8 *functioned rhetorically*, in a section whose job is to
   tell an operator that reads are unauthenticated. The operator does not need the literary criticism,
   and the space would have been better spent naming the anonymous *write* path at
   `src/ws.rs:693-710` (M5) or correcting the coverage arithmetic (M8).
3. **The counter as evidence.** `:335-336` — "Four plans have now asked it, and a counter copied without
   being incremented has stopped being evidence." A sentence about the document corpus quoting the
   review's own sentence about the document corpus, inside a plan. It is now the fifth place that
   counter appears.

**So: revision 2 did not keep self-narration — it swapped a first-person register for a second-person
one.** The document no longer says "this plan is candid about X"; it says "the review was right that
revision 1 was wrong about X". The word count is comparable, the reader-value is lower, and it
introduces a new failure mode the earlier version did not have: **when a correction is *also* wrong
(B4, M2, N1), the confident retraction framing makes it much harder to spot, because the sentence reads
as settled rather than as a claim.**

**Concrete recommendation:** keep the four passages above; delete the other fifteen; relocate all
provenance to a single "Changes from revision 1" appendix with one line per change and no argument. The
body should be readable by someone who has never heard of revision 1 — which, per the document's own
stated audience, is exactly who will implement it.

---

## Part 5 — Nothing re-litigated

Per the consolidated report's "do not re-litigate" list, neither instance re-derived the 85-test count,
the `Scope`/`EffectiveQueues` facts, `POST /activity/run` → `RunCall`, socketioxide's default
`/socket.io` path, or `MatchedPath` yielding the template. Where those intersected a revision-2 claim
they were spot-checked rather than re-audited, and no new problem was found. One item on that list —
"`owner` is `Option<WorkerOwner>`, not `WorkerOwner`" — appears there as a *correction to be applied*,
and **it was not applied** (N1).

---

## Summary

**Verified true:** the axum foundation entire (claims 1, 3, 4, 5, 6-with-caveat, 7), the catalog's
counts, the `ReadQueueDepth` split, the `RoleMap` correction, `AppError::Forbidden`, the `get_opt` trap,
the bare-`Json` handler set, CORS, and all four cross-document edits. **R2, R4 (structure) and R6 are
closed.**

**Verified false:** the `.uri(` count, five catalog keys, the `GET /history/{id}` payload premise, the
`ReadQueuedWork` id-source premise, the `owner` type, §8's coverage mapping, and P2's rollback.

**What revision 2 broke:** five parameter-name mismatches in a table revision 1's review had verified
character-for-character and told the next pass not to touch (B1); the `Option<WorkerOwner>` correction
(N1); and a correct citation replaced with an incorrect one (M2).

**What revision 2 newly got wrong:** the restated goal-3 boundary (B4), P1's self-contradicting gate
(B3), the unrepresentable-verb hole (B5), and the sign-off decision resting on a false premise (B6).

**Not ready to implement.** The blocking set is small and mechanical except for B6, which needs a fresh
decision: B1, B2, B3, B4, B5 and B7 are each a few lines of correction; B6 requires re-drawing the
payload line against what `get_blob_ref`'s 100 KB threshold actually does, because the line as drawn
protects nothing.
