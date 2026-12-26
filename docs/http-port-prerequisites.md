# HTTP Port Prerequisites

**Status:** all items implemented 2026-12-04, uncommitted.

**Audience:** maintainers of the Immortal server and of any client against `/api/v1`.

**Scope.** `auth-plan.md` §11 lists eight prerequisites and names this document as their owner. This
document is the work order for them. Nothing here is an authentication or authorization change; every
item stands on its own merits.

Items are numbered in execution order. §4 is the normative dependency statement.

## 0. State of the work

| Item | State |
| --- | --- |
| 2.1 No route-level test is possible | **done** — `[lib]` target, `src/lib.rs`, `AppState` test seam, `tests/http_routes.rs`, CI `test` job |
| 2.2 No handler can return a client error | **done** — `AppError::{Forbidden, BadRequest, NotFound}`; four cron routes converted; four false-`200` handlers fixed; pool `.unwrap()`s returned |
| 2.3 Blob routes take a raw Redis key | **done** — `BlobTarget` with a four-arm `BlobField`; keys built server-side; `404` absent, `400` undecodable |
| 2.4 `update_cron` discards its path id | **done** — `400` on mismatch, `404` when absent |
| 2.5 `get_history` cannot be scoped or paged | **done** — `Scope`/`EffectiveQueues` in the data layer, intersection, `limit` default 100 clamped `1..=1_000`, `offset` |
| 2.6 `FetchLogs` set-valued variants | **done** — HTTP refuses non-`Workflow` with `400`; `TaskQueue` deleted |
| 2.7 Socket.IO joins a room carrying the instance | **done** — unconditional join removed, `history:subscribe`/`history:unsubscribe` added, per-target routing, both `on_disconnect` refcount bugs fixed. **Breaks the UI** (authorized, §3) |
| 2.8 Run handlers log the body and panic | **done** — body never logged, routing fields at `info`, `AppError` on dispatch failure |

Tests: 40 pass — 31 unit (21 pre-existing, 6 for `Scope`, 4 for history subscriptions) and 9
route-level. Verified with
`RUSTFLAGS="--cfg tokio_unstable" cargo +nightly test --lib --bins --tests`.

2.1 cost more than this document estimated, in a way worth recording: the binary's crate root held
live code the library modules call, so the library had to absorb the gRPC service implementation
(`impl Immortal for ImmortalService` — the orphan rule forbids it in the binary once both the trait
and the type are foreign), the log-ingestion pipeline it calls, the worker-registry state types
`service` imports, the logging counters, `immortal_ttl` and `Notification`. `src/server.rs` went
from 1779 lines to 291: it is now argument parsing, wiring and `main`. That is the right shape, but
it is a larger change than "add a `[lib]` target".

## 1. Purpose

Make the HTTP port able to carry an access decision. A route can be *unprotected*, which is today's
state and is at least legible, or *apparently protected* — a check that returns `Allow` for one
resource while the handler reads or writes another. The second is worse, because the decision record
then does not describe the effect. Items 2.1 through 2.6 are in that category. 2.7 is the test
harness all of them are verified by.

Two items from `auth-plan.md` §11 are **not** prerequisites and are listed in §6 instead, with the
reasons.

## 2. The items

**P1** means an `auth-plan.md` §9.2 policy row is unenforceable or produces the wrong effect until the
item lands. **P2** means the policy row works but the result is unobservable or the implementation is
unpleasant. 2.7 carries no policy row; it is P1 because every other item's acceptance test needs it.

### 2.1 No route-level test is possible — P1

Every acceptance criterion below describes a request and a response. The crate cannot express one.

`Cargo.toml` declares two `[[bin]]` targets and no `[lib]`; there is no `src/lib.rs`. A file under
`tests/` compiles as its own crate and can only `use` a library target. There are no
`[dev-dependencies]`, no `tests/` directory, and `.gitlab-ci.yml` runs no `cargo test`.

The blocking problem is not the module list — it is that **`AppState` cannot be constructed**.
[state/mod.rs:12-18](../src/state/mod.rs#L12) requires a `pub_key` from `get_file_as_byte_vec()`,
which `.expect("no file found")`s on `jwt.pem` ([server.rs:63](../src/server.rs#L63)); an
`Arc<ImmortalService>` built inline in `main` from twenty fields, one of which needs
`KubeClient::try_default()` ([server.rs:156](../src/server.rs#L156)); and a live `bb8` Redis pool.
Cron state is a Kubernetes ConfigMap rather than Redis
([cron.rs:89-106](../src/cron.rs#L89)), so 2.4's test needs a kube seam as well.

`auth-plan.md` §15 already states this and assigns it: "`AppState` construction currently requires a
live Redis *and* a working kubeconfig … this needs an `AppState` test constructor or a seam that lets
`api::router()` be built in isolation. That refactor is part of this work, not an assumption." That
assignment and this item are the same work. This document owns it; `auth-plan.md` §15 should cite
2.1 rather than restate it.

The moves 2.1 turned out to require are listed in §0.

**Change.**

1. Add `[lib] name = "immortal", path = "src/lib.rs"` declaring the module list currently at
   [server.rs:103-118](../src/server.rs#L103).
2. Move the crate-root items the library modules consume out of the binary: `IMMORTAL_TTL` and
   `immortal_ttl()` ([server.rs:120](../src/server.rs#L120), [:186](../src/server.rs#L186)), called
   from [history.rs:25](../src/history.rs#L25), [history_metadata.rs:8](../src/history_metadata.rs#L8)
   and [timeline.rs:3](../src/timeline.rs#L3); the `LoggingMetrics` / `LOGGING_METRICS` /
   `LoggingMetricsSnapshot` / `logging_metrics_snapshot()` group
   ([server.rs:125-193](../src/server.rs#L125)), called from
   [api/v1/server.rs:443](../src/api/v1/server.rs#L443); and `Notification`
   ([lib.rs:74](../src/lib.rs#L74)), consumed by [ws.rs:26](../src/ws.rs#L26).
   `immortal_ttl()` self-initializes from its own env var, so no init ordering follows.
3. Rewrite the four imports that reach the binary's crate root through descendant visibility:
   [api/v1/mod.rs:6](../src/api/v1/mod.rs#L6) (`crate::AppState`),
   [api/v1/server.rs:11](../src/api/v1/server.rs#L11) (`crate::{ActivitySchema, WfSchema}`, which
   come from `immortal_worker_lib::models`), and the two call sites in step 2.
4. Move `api::router()` and `AppState` assembly into the library so the test builds the *shipped*
   router rather than a reconstruction of it. Give `AppState` a test constructor that takes the Redis
   pool and accepts an absent `pub_key` and an absent `cron_manager`; `CronManager` needs a trait or
   an `Option<KubeClient>` seam so cron routes are reachable without a cluster.
5. `[dev-dependencies]`: `tower` is already a dependency and `tokio` already carries `macros` and
   `rt-multi-thread`, so the harness is `tower::ServiceExt::oneshot` against the `Router` plus
   `http-body-util` for the body. No HTTP client and no bound socket.
6. CI: add a `cargo test` job carrying `RUSTFLAGS="--cfg tokio_unstable"` — `console-subscriber` is a
   non-optional dependency and does not compile without it, whatever `ENABLE_TOKIO_CONSOLE`
   ([server.rs:184](../src/server.rs#L184)) is set to — and a `services:` block providing Redis.
   `.gitlab-ci.yml` has no `services:` block today and caches only `target/release`, so the test job
   gets its own cache key and its own debug-profile build.

`src/models/` is currently declared by both binaries ([server.rs:111](../src/server.rs#L111),
[worker.rs:3](../src/worker.rs#L3)) and so compiles into each separately; moving it into the library
ends that. `src/models/serverless.rs` is commented out of its own `mod.rs` and stays dead.

**Done when** a test under `tests/` drives a route through the shipped router and asserts a status,
and CI runs it on every branch.

### 2.2 No handler can return a client error — P1

Three distinct failures, all of which swallow a status:

**Unconditional 500.** Four cron routes return `AnyhowError`
([cron.rs:41](../src/api/v1/cron.rs#L41), [:53](../src/api/v1/cron.rs#L53),
[:65](../src/api/v1/cron.rs#L65), [:76](../src/api/v1/cron.rs#L76)), whose `IntoResponse`
([error/mod.rs:126](../src/error/mod.rs#L126)) is an unconditional `INTERNAL_SERVER_ERROR` carrying
`format!("Something went wrong: {}", self.0)`.

**False success.** Four handlers report success on failure: `kill_workflow` returns `Json(())` with
`200` on both arms ([api/v1/server.rs:118](../src/api/v1/server.rs#L118)), `delete_history` the same
([:111](../src/api/v1/server.rs#L111)), `get_wf_history` returns `Json(None)` with `200`
([:218](../src/api/v1/server.rs#L218)), and `get_history` returns `Json(vec![])` with `200`
([:262](../src/api/v1/server.rs#L262)). The last is the ambiguity 2.5 and 2.6 exist to remove, in the
route 2.5 changes.

**Panic.** `get_blob_ref`, `download_blob_ref`, `get_wf_history` and `get_history` `.unwrap()` the
pool or connection checkout ([:148](../src/api/v1/server.rs#L148), [:170](../src/api/v1/server.rs#L170),
[:209](../src/api/v1/server.rs#L209), [:231](../src/api/v1/server.rs#L231)) and panic the request
task, so the client gets a dropped connection and no status.

`AppError` is the existing status-carrying type ([error/mod.rs:34-40](../src/error/mod.rs#L34)) and is
already the return type of `get_logs` and `get_logs_v2`. But its only variants are `InvalidUuid`,
`InvalidChrono`, `InvalidBody(garde::Report)` and `Error(anyhow::Error)` — three fixed `400`s and a
`500`. There is **no** variant that can produce a `403`, and none that can carry a plain `400`
message. So a denial from inside a handler — which `auth-plan.md` §9.1 requires for
`kill_workflow`, `delete_history` and `get_wf_history`, all of which must load metadata before they
can decide — has nowhere to go.

**Change.** Add `AppError::Forbidden` (no internal detail in the body) and
`AppError::BadRequest(String)`. Return `AppError` from the four cron routes in place of
`AnyhowError`. Give the four false-success handlers real statuses on their error arms. Convert the
four pool `.unwrap()`s. Drop the internal error string from the response body.

Note that `AppError::Error` hides its detail only outside `APP_ENV=DEV`
([error/mod.rs:96-110](../src/error/mod.rs#L96)); under `DEV` it returns `err.to_string()` and a
backtrace. The conversion is a leak fix in production only, and that is worth stating where someone
might rely on it.

**Done when** a handler returns `403` and the client receives `403`; a Redis failure arrives as `500`
rather than a dropped connection; and no error response carries an internal message.

### 2.3 The blob routes take a raw Redis key from the caller — P1

`GET /history/blob` and `GET /history/blob/download`
([mod.rs:22-23](../src/api/v1/mod.rs#L22)) deserialize `BlobRef { path, encode }`
([api/v1/server.rs:72](../src/api/v1/server.rs#L72)) from the query string and pass `path` to
`get_blob_raw` ([history.rs:1018](../src/history.rs#L1018)), which does `con.get(key)` on it
unmodified.

No workflow id appears in the request. Blobs are plain `SET … EX` keys
([history.rs:976](../src/history.rs#L976)), so a caller-supplied key reads **any** blob in the
instance — any workflow's arguments or output, any activity's input, any run's output — with no
reference to the workflow a decision was made about. The check and the effect would be the same
untrusted input, which is what makes this unfixable by a policy in front of the route.

Three panic paths on the same two handlers: a key of another Redis type returns `WRONGTYPE`, which is
`.unwrap()`ed; `get_blob_raw::<String>` on binary payload data fails to decode and is `.unwrap()`ed
([:152](../src/api/v1/server.rs#L152), [:172](../src/api/v1/server.rs#L172)), so `encode=true`
against any non-UTF-8 blob panics; and `download_blob_ref` `.unwrap()`s the `Option`
([:184](../src/api/v1/server.rs#L184), [:201](../src/api/v1/server.rs#L201)), so an **absent** blob
panics. Blobs carry a TTL and [history.rs:982-990](../src/history.rs#L982) documents that one can
expire out from under live metadata, so that last one is an ordinary path, not an edge case.

**Change.** Replace the API type with `workflow_id: Uuid` plus a `field` enum whose arms are the four
builders that actually produce a client-visible `BlobRef`:

| Arm | Builder | Constructed at |
| --- | --- | --- |
| `WorkflowArg { index }` | `workflow_args_key` | [history_metadata.rs:96](../src/history_metadata.rs#L96) |
| `WorkflowOutput` | `workflow_output_key` | [history_metadata.rs:112](../src/history_metadata.rs#L112) |
| `ActivityInput { activity_id }` | `activity_input_key` | [history_metadata.rs:557](../src/history_metadata.rs#L557) |
| `ActivityRunOutput { activity_id, run_id }` | `run_output_blob_key` | [history_metadata.rs:788](../src/history_metadata.rs#L788) |

`activity_output_key` ([history.rs:1116](../src/history.rs#L1116)) is **not** one of them: it appears
only in deletion key lists and one commented-out read, and nothing ever writes it. An enum including
it would carry a permanently-null arm and would omit activity input, which is live.

Build the key server-side from those builders. Return `404` for an absent blob and `400` for an
undecodable one.

Leave the domain `BlobRef.path` as a Redis key and **delete its misleading comment** at
[history.rs:1169](../src/history.rs#L1169). Making it logical is a stored-format change, not a
comment fix: `path` is resolved as a key by `BlobRef::to_payload`
([history.rs:1187](../src/history.rs#L1187)), fed to `EXPIRE` by four `refresh_ttl` sites
([history_metadata.rs:244](../src/history_metadata.rs#L244)), and serialized into Redis inside
`StatusSummary::Completed` ([history.rs:1153](../src/history.rs#L1153)) — so it would need a resolver
accepting both shapes for the TTL window. A second comment at
[history_metadata.rs:238](../src/history_metadata.rs#L238) already documents the key meaning, so the
codebase contradicts itself rather than having one stale comment.

This leaves raw Redis keys in history *responses*. That is acceptable for this item — the server no
longer accepts one back, which is what makes the route authorizable — but it is a disclosure of
internal key structure and belongs on the list for whoever owns the response types.

**Considered and rejected:** a server-minted opaque reference (`base64(workflow_id ‖ key) ‖ MAC`,
verified on read). It needs no key-shape enumeration and no change to stored `BlobRef`s, but it adds
key management and leaves refs unreadable in logs. Revisit if the enum proves brittle.

**Done when** no caller-supplied string reaches `get_blob_raw`, and neither blob handler can panic on
a wrong-type, undecodable or absent blob.

### 2.4 `update_cron` discards its path id — P1

[cron.rs:49](../src/api/v1/cron.rs#L49) binds `Path(_cron_id)` and never reads it; the cron that gets
mutated is whichever `cron.id` the body names. `PATCH /crons/{id}`
([mod.rs:35](../src/api/v1/mod.rs#L35)) is what a policy rule can scope by. The body is not. A
principal permitted to patch cron A patches cron B by changing one field.
`update_cron_status` ([cron.rs:61](../src/api/v1/cron.rs#L61)) uses its path id, so this is one
handler, not a pattern.

**Change.** Reject a path/body id mismatch with `400`, and return `404` when no cron matches the path
id — `update_cron` currently falls through an `if let Some(index)` with no `else`
([cron.rs:145-157](../src/cron.rs#L145)) and reports success for a cron that does not exist.
Depends on 2.2 for both statuses.

`auth-plan.md` §9.2 classifies this route's resource as "`Cron` from the body's `id`" and must become
path-derived with it.

**Done when** `PATCH /crons/{A}` carrying `id: B` modifies neither A nor B and returns `400`, and a
patch to a nonexistent cron returns `404`.

### 2.5 `get_history` cannot be scoped or paged — P1

[api/v1/server.rs:225](../src/api/v1/server.rs#L225) calls `get_all(con, Some(100), None, …)` at
[:234](../src/api/v1/server.rs#L234). `HistoryFilter`
([:64](../src/api/v1/server.rs#L64)) exposes no `limit` or `offset` even though the data layer accepts
both ([history_metadata.rs:308](../src/history_metadata.rs#L308)), so no caller can reach row 101.

`GET /history` is a collection route, so enforcement has to narrow the result rather than allow or
deny the call. **The obvious way to do that is unsafe.** `get_all_workflow_ids` does
`task_queues.unwrap_or_default()` and passes the length to Lua
([history_metadata.rs:277](../src/history_metadata.rs#L277)), which gates the filter on
`num_task_queues > 0` ([get_all_workflows.lua:103](../src/lua/get_all_workflows.lua#L103)). So
`None`, `Some(vec![])` and "no filter" are one wire value: a principal whose permitted set is **empty**
would receive every workflow in the instance. An authorization-derived set cannot be passed through a
parameter with no representation for "scoped to nothing".

The same parameter is also already caller-supplied — `HistoryFilter.task_queues` is forwarded into it
at [:236](../src/api/v1/server.rs#L236) — so putting a trusted set in the same slot as an untrusted
one repeats 2.3's defect in a different place.

**Change.**

1. Add a distinct scope type to the data layer: `enum Scope { All, Queues(Vec<String>) }`, with
   `Queues(vec![])` short-circuiting to an empty result **before** Redis. Pass it as its own argument,
   separate from the caller's `task_queues` filter.
2. Intersect the two explicitly in the handler. An empty intersection returns an empty page by
   construction, not by Lua cardinality.
3. Expose `limit` and `offset` on `HistoryFilter`, defaulting `limit` to the current `100` — not the
   data layer's `10` ([history_metadata.rs:262](../src/history_metadata.rs#L262)), which would change
   every existing caller's page size — and clamping it `1..=1_000`, matching `get_logs_v2`
   ([:359](../src/api/v1/server.rs#L359)). Uncapped, one request forces an O(index) Lua walk plus one
   `get_opt` per row ([history_metadata.rs:337](../src/history_metadata.rs#L337)) against
   single-threaded Redis.

**Deliberately not here.** A cursor. The index is an `LPUSH`ed list
([history.rs:395](../src/history.rs#L395)) with no sort key, scanned newest-first and deduplicated in
Lua, so stable paging needs a storage change. Offsets over that index give duplicates and gaps; this
item makes rows past the hundredth reachable and leaves the skew. `auth-plan.md` §11 asks for cursor
pagination in the same bullet as the pushdown and should be amended to match.

**Also not here.** A "this result was narrowed" signal. `get_history` returns a bare JSON array
([:255](../src/api/v1/server.rs#L255)); adding a flag means an envelope, which breaks the client, or
a header, which is worse for a UI that must branch on it. With `viewer` holding every read action in
`auth-plan.md` §9.3, nothing narrows in v1 and the signal has no consumer yet. It belongs with the
first role that narrows.

**Done when** `Scope::Queues(vec![])` returns an empty page, a caller filter outside the scope cannot
widen it, `limit` is clamped and defaults to 100, and rows past the hundredth are reachable.

### 2.6 `FetchLogs`'s set-valued variants are dead on HTTP — P1

`FetchLogs` ([ws.rs:47](../src/ws.rs#L47)) has `Workflow`, `Worker(Vec<String>)` and
`TaskQueue(Vec<String>)`; the latter two name sets resolving to many workflows.

**HTTP: both are dead.** `POST /logs` and `POST /logs/v2`
([mod.rs:24-25](../src/api/v1/mod.rs#L24)) go through `fetch_log_history_from_redis`
([utils/log.rs:37](../src/utils/log.rs#L37)), where the whole `Worker` arm is commented out
([:108](../src/utils/log.rs#L108)) and `TaskQueue` is `=> {}` ([:149](../src/utils/log.rs#L149)).
`get_logs_v2` ([api/v1/server.rs:349](../src/api/v1/server.rs#L349)) returns an empty page with
`next_cursor: None` for any non-`Workflow` variant before reaching Redis
([:353](../src/api/v1/server.rs#L353)). So a set-valued request gets `200` and an empty list, and once
a policy sits in front of the route an operator has three indistinguishable explanations for no logs:
denied, dead arm, or genuinely empty.

**Socket.IO: `Worker` works, `TaskQueue` does not.** The `TaskQueue` producer arm is `=> {}`
([ws.rs:443](../src/ws.rs#L443)), so a subscriber joins a room nothing emits into.

**Change.**

- HTTP: reject a non-`Workflow` variant with `400` (needs 2.2's variant). An empty success for an
  unsupported request shape is wrong independently of everything else.
- Socket.IO: keep `Worker`; **delete `TaskQueue`**. It is a no-op in both producers, so no client can
  depend on its data, and deleting it removes a whole resource-derivation problem from
  `auth-plan.md` §17.4 rather than solving it.
- If `Worker` is to be authorized, a set-valued subscription must authorize as a conjunction over
  every resolved target — one unpermitted member denies the subscription rather than silently pruning
  it.

**Two defects this item does not fix, recorded so they are not rediscovered.** The `Worker` arm
resolves via `History::get_workflows`, which pages first and filters in memory afterwards
([history.rs:621-677](../src/history.rs#L621)), while `get_all` filters in Lua and then pages over
the filtered list. The same permitted set therefore yields different results on the two transports,
and `get_workflows` does no dedup over an `LPUSH`ed index. And the room id is a 64-bit
`DefaultHasher` digest of the normalized JSON ([ws.rs:68](../src/ws.rs#L68)); authorization decides on
the pre-image while delivery happens on the digest, and a 64-bit non-cryptographic hash cannot
guarantee the injectivity that makes those equivalent. Using the normalized JSON directly, or
`blake3` at full width (already a dependency), would make room identity collision-free by
construction.

**Done when** a set-valued log request over HTTP is refused, and `FetchLogs::TaskQueue` does not
exist.

### 2.7 Every Socket.IO connection joined a room carrying the whole instance — P1

`on_connect` ran `socket.join("history-update")` unconditionally, with no request, no filter and no
subscription payload. The producer emitted every `Notification` into that room, and `Notification`
([lib.rs:74](../src/lib.rs#L74)) carries `WorkflowHistory` or `WorkflowHistoryMetadata` for every
workflow in the instance — metadata embedding `BlobRef`, whose `data` field is `Option<Vec<u8>>`.

`auth-plan.md` §9.2 classifies socket connect as `UseEventStream` on `System`, so the decision
record would have shown an `Allow` on one resource while the connection received the metadata of
every workflow there is. This was 2.3's defect without even a caller-supplied string to decide on:
the room was a global singleton, and no check placed before the join could narrow it.

**Change, as implemented.** History updates are opt-in. The unconditional join is gone; a socket
receives nothing until it sends `history:subscribe` naming what it wants, and then only that:

```
history:subscribe   {"type":"Workflow","spec":"<uuid>"}   // one workflow, incl. its activity runs
history:subscribe   {"type":"Workers"}                    // worker add/remove, ids only
history:unsubscribe {"type":"Workflow","spec":"<uuid>"}
```

There is deliberately no catch-all variant — "everything" is the request shape that cannot be
authorized, so it is not expressible. The `history-update` event name is unchanged; only the
requirement to ask for it is new.

Routing is per socket rather than per room. The alternative is a process-wide fan-out task, and a
task outliving the socket that spawned it is precisely what made the previous design's refcounting
wrong in two separate ways. One `broadcast::Receiver` per subscribed socket is how
`tokio::sync::broadcast` is meant to be used: it ends with its socket and needs no refcount at all,
so the whole class of bug below is gone rather than fixed.

Subscriber and producer agree on one target string through `workflow_target`/`workers_target`
([ws.rs](../src/ws.rs)), because a drift between the two sides would mean a subscription silently
matches nothing — a failure that looks exactly like "no activity".

**Two refcounting defects were fixed on the way, both client-invisible.**

*The global counter.* The handler called `dec_and_maybe_stop(&state, "history-update")` — a
literal, not the loop variable — from inside the per-`job_id` loop, against a counter shared by
every connected client and incremented once per socket on connect. A socket with N job
subscriptions decremented it N times and cancelled the producer **for everyone**; a socket with no
job subscriptions has no `by_socket` entry, never entered the loop, and leaked its increment
permanently. Both are moot now: there is no counter.

*The per-job counter.* The loop decremented twice per element — once after leaving the logs room,
once after the metrics room — an unconditional 2x over-decrement. Since `dec_and_maybe_stop` treats
`*e <= 1` as the last subscriber, the first call could zero the count and cancel a producer other
sockets were still using while the second no-oped on the removed key.

It is unconditional because `job_id` is already namespaced by its producer:
`FetchLogs::to_room_id_hashed` returns `logs:<hash>` ([ws.rs:66](../src/ws.rs#L66)) and
`MetricsRequest::to_room_id_hashed` returns `metrics:<hash>` ([ws.rs:42](../src/ws.rs#L42)). So
logs and metrics can never share a `subs` key, one element is one subscription of one kind, and
subscribing to both yields two distinct elements. There was no both-kinds case needing two
decrements, hence no under-decrement to trade against and no kind-aware data structure required —
the kind was already recoverable from the prefix. Now one decrement per element.

The commented-out block above the live handler is a dead duplicate of it, not a missing cleanup.

**Breaking for the UI, and authorized.** The UI received this stream by connecting; it now has to
send `history:subscribe`. There is no transition period and no compatibility shim — see §3.

**Done when** a connection receives no workflow data until it subscribes, and a subscription names
what it covers. Both hold: the receiver is not even spawned until the first subscribe, and every
notification is checked against the socket's own target set before it is emitted.

### 2.8 Both run handlers log the request body and panic on dispatch — P2

`run_workflow` ([run.rs:6](../src/api/v1/run.rs#L6)) and `run_activity`
([run.rs:27](../src/api/v1/run.rs#L27)) each `println!("{:?}")` the entire deserialized body, which
carries application payloads, and then `.unwrap()` the service call.

**Change.** Remove the body from the log line entirely — do not reduce it to "non-payload fields",
since nothing defines which fields of `ClientStartWorkflowOptionsVersion` and `CallVersion` are
payload. Log the workflow or call type and the task queue at `info` via `tracing`. Replace `.unwrap()`
with `AppError` from 2.2.

Note: `start_activity_internal` blocks on `rx.recv().await` with no timeout
([service.rs:2395](../src/service.rs#L2395)), so `POST /activity/run` with a `call_type` no worker
serves pins the request indefinitely. Returning an error instead of panicking does not address that.
A dispatch timeout is out of scope here and belongs with whoever owns the call queue.

**Done when** no request body reaches stdout and neither handler can panic on a dispatch failure.

## 3. Decisions taken

Recorded because `auth-plan.md` §11 left them open and the items above assume them.

| Decision | Taken |
| --- | --- |
| Blob reference shape | `workflow_id` + four-arm `field` enum; domain `BlobRef` unchanged, comment deleted (2.3) |
| Cron id mismatch | Reject with `400`, `404` when absent (2.4) |
| History cursor | Out of scope; `limit`/`offset` with a clamp instead (2.5) |
| Narrowed signal | Deferred to the first narrowing role (2.5) |
| `FetchLogs::Worker` | Survives on Socket.IO, refused on HTTP (2.6) |
| `FetchLogs::TaskQueue` | Deleted (2.6) |
| Lib split | Cheap `[lib]` plus the four root-item moves; router and `AppState` move too (2.1) |
| Test harness | `tower::oneshot` against the shipped `Router`; Redis service container in CI (2.1) |

Still open, and each is a question for someone outside this document:

1. **Who owns the UI, and does it read `BlobRef.path` from a history response and pass it back?** The
   code says it can — `path` is in the response and the API accepts it — so 2.3 is a coordinated
   change unless the UI only ever uses the download route. This gates 2.3's rollout, not its design.
2. **Does anything but the UI call `/api/v1`?** §5 assumes not.
3. ~~**Does the UI need `history-update` before it can subscribe?**~~ **Decided 2026-12-04:** ship
   together and break the UI. Asked as "do you want me to break the UI and finish 2.7?", answered
   "Yes, break it". No transition period and no compatibility shim: the UI loses its event stream
   until it sends `history:subscribe`. Recorded here because the break is authorized, not
   overlooked.

## 4. Sequencing

Normative:

- **2.1 first.** Nothing else is verifiable until it lands, and it is the only item whose cost is not
  yet known — the `AppState` seam, not the module list, is the unknown.
- **2.2 second.** 2.4 needs its `400` and `404`, 2.6's HTTP half needs its `400`, 2.3 needs its `404`,
  and 2.8 needs its error type. The document previously called 2.4 independent; it is not.
- **Then 2.3, 2.4, 2.5, 2.6, 2.7 in any order.** 2.3, 2.5 and 2.2 all touch
  `src/api/v1/server.rs`; sequence them rather than parallelising if more than one person is working.
- **2.8 last.** It is the only P2 and nothing depends on it.

## 5. Client impact

| Item | Breaking | What changes for a caller |
| --- | --- | --- |
| 2.1 | no | — |
| 2.2 | yes | Failures that returned `200` or `500` now return a real status. A client treating `200` as success must handle errors |
| 2.3 | yes | `path` query parameter replaced by `workflow_id` + `field` |
| 2.4 | yes | `PATCH /crons/{A}` carrying `id: B` fails instead of retargeting |
| 2.5 | no | `limit`/`offset` are additive; the array response shape and the 100-row default are unchanged |
| 2.6 | yes | A set-valued log request returns `400` instead of an empty `200`; `FetchLogs::TaskQueue` is rejected as an unknown variant |
| 2.7 | yes | A Socket.IO client receives nothing until it sends `history:subscribe`. There is no way to subscribe to the whole instance |
| 2.8 | no | — |

The UI is the only known client (§3, open question 2).

## 6. Not prerequisites

Both appear in `auth-plan.md` §11. Neither blocks the auth work, and both are breaking client changes,
so they should not compete for the same window.

**`/activity/run` dispatches a Call, not an activity.** [run.rs:27](../src/api/v1/run.rs#L27) takes
`Json<CallVersion>` and calls `start_activity_internal`
([service.rs:2354](../src/service.rs#L2354)), which keys `call_queue` by `call.call_type`. The route
name is wrong. But `auth-plan.md` §9.2 already classifies it as `RunCall` with the task queue as the
resource, so the failure this was meant to prevent — a policy scoping by an activity name that is
never populated — cannot occur against the catalog as written. It is a naming cleanup.

**Four run routes, two handlers.** [mod.rs:15-20](../src/api/v1/mod.rs#L15) registers `/run/workflow`
and `/workflow/run` to one handler and `/run/activity` and `/activity/run` to the other.
`auth-plan.md` §10 builds the router by folding `const ROUTES`, where a route cannot exist without a
classification, so an alias cannot be left unprotected by construction. The decision is also already
made in the code: [mod.rs:14](../src/api/v1/mod.rs#L14) and [:18](../src/api/v1/mod.rs#L18) mark
`/run/workflow` and `/run/activity` `// DEPRECATE`. Retiring them behind a `308` is housekeeping.

If both land, they interact: `/activity/run` is the surviving spelling and the rename would move it,
so the end state is one canonical path with `308`s from both old spellings.

## 7. Testing

2.1 is the prerequisite for all of it. Each item lands with its own test:

- **2.2** — a cron route returns `400` on bad input and `500` on a Redis failure, not `500` for both;
  `kill_workflow` on a nonexistent workflow does not return `200`; a `Forbidden` returns `403`.
- **2.3** — a request naming a workflow cannot read another workflow's blob; `encode=true` against a
  binary blob returns `400` rather than panicking; an expired blob returns `404`. Worth writing
  before the change so it fails first.
- **2.4** — `PATCH /crons/{A}` with `id: B` leaves both unchanged and returns `400`.
- **2.5** — `Scope::Queues(vec![])` yields an empty page; a caller `task_queues` filter outside the
  scope does not widen the result; `limit=10_000_000` is clamped; omitting `limit` still returns 100.
- **2.6** — a set-valued request to `POST /logs` is refused; `FetchLogs` no longer deserializes
  `TaskQueue`.
- **2.7** — a fresh connection receives no `history-update` payload before subscribing.
- **2.8** — no request body appears in captured output, and a dispatch error returns a status.

`auth-plan.md` §16's phase 1 gate reads "existing suite green; no API consumer broken". The existing
suite is six `#[cfg(test)]` modules and 21 synchronous test functions, none of which touch a route,
and CI runs none of them. Read the gate as these tests.

## 8. Relationship to the other documents

`auth-plan.md` phase 1 is this document. Four of its sections need amending once these items land, and
none of the amendments are in this document's gift:

| `auth-plan.md` | Amendment |
| --- | --- |
| §9.2 | Cron resource becomes path-derived (2.4); the two HTTP log routes lose their set-valued cases (2.6) |
| §11 | The cursor leaves the pushdown bullet (2.5); two bullets move to §6 above |
| §15 | The `AppState` harness note becomes a reference to 2.1 rather than a restatement |
| §17.4 | Multi-target derivation is dead code in HTTP scope and gone from Socket.IO (2.6) |

`mtls-plan.md` and [decision 0001](decisions/0001-worker-plane-identity.md) cover the gRPC worker
plane and share only the `Identity` and `authorize()` substrate that D4 assigns to `auth-plan.md`.

[`authorization-plan.md`](authorization-plan.md) now owns `auth-plan.md` §9 and §16, so the §9.2
amendment above is carried into that document's §6 catalog rather than back into `auth-plan.md`. Item
2.5's `Scope`/`EffectiveQueues` work is the floor the pending `queue-scoping-plan.md` builds on; the
authorization layer itself needs none of it, because it builds no resource.

Decision 0001's D1 (Cedar) is **reopened** by [decision 0002](decisions/0002-deployment-tiers.md) D9,
which parks the engine choice; D3 (`tenant`) is decided, not open. One consequence for 2.5: D3 makes
`tenant` the scope axis, and `tenant` appears nowhere in the workflow data layer —
`WorkflowHistoryMetadata` ([history_metadata.rs:32-47](../src/history_metadata.rs#L32)) carries
`task_queue` and `worker_id` but no tenant, and the Lua filters on neither. 2.5 therefore builds
`task_queue` scoping, which is the axis the data supports, not the axis D3 named. Tenant scoping of
`GET /history` needs the storage change 2.5 excludes. That is a gap to state, not one this item can
close.
