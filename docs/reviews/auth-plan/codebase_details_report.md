# Codebase Details Audit — `docs/auth-plan.md` vs the source

**Rubric:** technical accuracy and code reuse. 3 blockers, 4 majors, 10 minors.

**Headline: this document's factual accuracy is unusually high.** Of ~45 checkable `file:line`
claims, every line number checked was exact, and no citation pointed at the wrong file. The failures
concentrate in three places: a cost claim in §9.1 wrong by an order of magnitude, a test-harness
prerequisite in §15 bigger than stated, and a `FetchLogs` claim true of the Socket.IO path but false
of the two HTTP routes §9.2 classifies.

> Reviewer note: this rubric's adapter had no write tool; the orchestrator transcribed the report.
> **[verified]** marks claims the orchestrator independently re-checked with `cargo`/source reads.

## ⬤🔴 Blockers

### B1 — §9.1's "that is one Redis read" is false; it is 2 to ~11 round trips and it loads application payloads

`WorkflowHistoryMetadata::get_opt` (`src/history_metadata.rs:53`) issues, in sequence:
`HGETALL` (`:59`); one `get_blob_ref` **per workflow argument** (`:92-102`); one for the output
(`:109-117`); and `LRANGE` on the activities list (`:120-122`) — **unconditional, even when
`full == false`**. And `get_blob_ref` (`src/history.rs:1040`) is itself `EXISTS` + `STRLEN` +
`GET`, where the `GET` loads **up to `max_size`, defaulting to 100_000 bytes** (`:1046`, `:1059`).

**[verified: all of the above read directly. The per-argument blob loop and the `LRANGE` sit outside
the `if full` block at `:124`, so they run on every call.]**

So a two-argument workflow costs ≈ **11 round trips** and **deserializes up to 100 KB of workflow
input and output into the authorization path**. The minimum is 2, never 1.

This is a blocker, not a nit, because §9.1 is the section the plan itself labels "the
correctness-critical rule in this plan" and the quantified cost is the stated basis for accepting the
rule. It also collides with §4's 100 µs budget and with §13's intent that payloads stay out of the
auth and audit path. The decision probably survives — these are destructive routes — but the number
must be corrected and the payload read avoided (see R1).

### B2 — §15's `tests/auth/` cannot compile: the package has no library target

**[verified: no `src/lib.rs`; `Cargo.toml` declares only `[[bin]] server` (`:71-73`) and
`[[bin]] worker` (`:77-79`); no `[lib]` section.]** `pub mod api; pub mod state; pub mod error;` are
declared inside the **binary** crate root at `src/server.rs:103-117`. A file under `tests/` compiles
as its own crate and can only `use` a **library** target — so `tests/auth/` cannot reach `AppState`,
`api::router()`, `AppError`, or the proposed `authz` module **at all**.

The repo's convention is inline unit tests in the bin (`#[cfg(test)] mod` in five files), all
synchronous, no async harness, no dev-dependencies — which is why `[dev-dependencies]` does not
exist. **The unstated prerequisite is adding a `[lib]` target or splitting `src/server.rs` into lib +
thin bin**, a larger refactor than the `AppState` constructor §15 names, touching the module list and
every `crate::` path in `src/api/`, `src/state/`, `src/error/`. Secondary: `tests/auth/` as a
*directory* is not auto-discovered without `main.rs`.

### B3 — §9.2 classifies `GET /crons` with a resource it cannot supply, which §9.1 turns into a guaranteed error

**[verified: `src/api/v1/cron.rs:13-20` — `get_crons(State(state))` has no cron id anywhere in the
request; `get_cron` at `:22-36` takes `Path(cron_id)`.]** Under §9.1's rule, the `ReadCron`/`Cron`
row makes `GET /crons` **fail unconditionally**. The table handles the analogous case correctly one
row away (`GET /history` → `ListWorkflows` on `System`), so the fix is a separate `ListCrons` row —
but as written the contract is self-inconsistent, and §10 makes this table the router's source.

## 🟡 Major

- **M1 — §11's `FetchLogs` claim is true of Socket.IO and false of the two HTTP routes §9.2
  classifies.** The enum citation (`src/ws.rs:47-51`) is exact, and resolution-to-workflow-sets
  exists at `src/ws.rs:406-441` — but **only on the Socket.IO path**. The HTTP routes go through
  `fetch_log_history_from_redis` (`src/utils/log.rs:37`), where **both** non-Workflow arms are dead:
  **[verified: `src/utils/log.rs:108-148` — the entire `FetchLogs::Worker` body is commented out;
  `:149` is `FetchLogs::TaskQueue(ref _task_queues) => {}`.]** And `/logs/v2` rejects them before
  Redis entirely **[verified: `src/api/v1/server.rs:353-358` — `let FetchLogs::Workflow(workflow) =
  &payload.fetch_type else { return Ok(Json(TieredLogPage { logs: vec![], next_cursor: None })) };`]**.
  Consequences: "`TaskQueue` is a no-op arm today" understates it — on HTTP, `Worker` is a no-op too;
  §9.2 promises multi-target derivation for routes that today return `[]`, so the correct HTTP
  behaviour is to **reject** non-Workflow variants, not authorize a conjunction; and §17 Q4 calls
  this "the hardest resource-derivation problem in the catalog" when within this plan's HTTP scope it
  is **dead code**. The plan never cites `src/utils/log.rs`, which is where the behaviour of the
  routes it classifies actually lives.
- **M2 — §9.2 names a route path that does not exist.** `/blob/download`; the real path is
  `/history/blob/download` (`src/api/v1/mod.rs:23`). Graded major only because §9.2 is declared the
  router's source, so a wrong literal becomes a wrong literal in `ROUTES`.
- **M3 — §5's tenant-enforcement scope omits `call_queue`, the queue the `RunCall` route uses.** Both
  cited maps are exact (`src/service.rs:129`, `:143`), but there is a **third** dispatch map,
  `pub call_queue:` **[verified at `src/service.rs:110`]**, keyed by neither tenant nor task queue —
  `queue.insert(call.call_type.clone(), queue2)` (`:2389`). `start_activity_internal` — the handler
  behind `POST /activity/run`, which §9.2 maps to `RunCall` — pushes onto it. So the re-keying work
  item is **three** maps, and the Call path needs `task_queue` promoted into the key at all.
- **M4 — §11's error-handling bullet under-enumerates; several handlers panic rather than 500.**
  `DELETE /history/{id}` does the same swallow (`src/api/v1/server.rs:111-114`), and four more
  handlers `.unwrap()` the pool/Redis and therefore **panic** instead of returning any status
  (`:148`, `:152-160`, `:170-201`, `:209`, `:231`). §11 is the phase-1 work order and currently
  misses the routes that can return neither 403 nor 500. Related: `AnyhowError`'s response **leaks
  the error string** (`src/error/mod.rs:128-132`, `format!("Something went wrong: {}", self.0)`)
  where `AppError::Error` deliberately hides it — so the §14 conversion is also a leak fix.

## 🟢 Minor

§13's exemplars are **two different patterns** an implementer must choose between — `LOGGING_METRICS`
is a file-level `static` read by a free function (`src/server.rs:136`), `AlertingMetrics` is an
instance field reached through state (`src/alerting/mod.rs:168`) — and one field is `AtomicUsize`,
not `AtomicU64` (`src/server.rs:133`). §13's "three closed single-variant enums" is really **five**
in `src/alerting/mod.rs` (`:33`, `:39`, `:45`, `:55`, `:61`); three is defensible, so name them. The
fingerprint claim is **correct** (`:111-122` matches exhaustively and hardcodes a rule key at `:119`).
§14's "already in `Cargo.lock`" is literally true but **none of those crates is in `Cargo.toml`'s
`[dependencies]`** — each still needs an entry; "in the lock" only means no new tree resolution. §2's
`.env` row is true but `.env` is gitignored, so it is the one row a fresh reader cannot verify. §14's
README entry contradicts the "already applied" paragraph eight lines later. §15's "or a seam that
lets `api::router()` be built in isolation" offers an option **already satisfied** — `pub fn router()`
takes no arguments (`src/api/mod.rs:6`); what is missing is `AppState` plus B2's lib target. §15's
harness note omits a **third** requirement: `AppState` construction also needs `jwt.pem` on disk,
because `pub_key: get_file_as_byte_vec().await` (`src/server.rs:1703`) `.expect()`s (`:514`). §15
does not mention the convention it departs from, and note `src/activities/mod.rs:1` and
`src/workflows/mod.rs:1` are `pub mod test;` — **not** `#[cfg(test)]` — so those modules ship in the
`worker` binary. If `FetchLogs::Worker`/`TaskQueue` survive, `to_room_id_hashed` **collides** them
(`src/ws.rs:61-65` normalizes `TaskQueue(x)` into `&Worker(x)` before hashing), so two different
subscriptions share one room and one producer — unmentioned in §11 and §17. **In the plan's favour:**
§14 listing module declarations only in `src/server.rs` is **correct** — `src/worker.rs:2-4` declares
only `activities`, `models`, `workflows`, so `src/auth/` and `src/authz/` need no second declaration.
An earlier review of the superseded plan claimed otherwise; this plan is right.

## Existing code the plan should reuse but does not mention

- **R1 (fixes B1).** `crate::history::workflow_meta_key` is already public (`src/history.rs:1084`),
  and `src/lua/get_all_workflows.lua:86-89` already demonstrates the exact cheap read an authz entity
  needs: `HGET` of `status`, `task_queue`, `worker_id`, `worker_instance_id`. **A single `HMGET` on
  the meta hash gives §9.1's attribute set in one round trip with no payload load** — which makes
  §9.1's claim true as written instead of requiring `get_opt`.
- **R2.** `blake3` is already a direct dependency (`Cargo.toml:65`) and already used for exactly this
  purpose (`src/alerting/mod.rs:119`, `src/utils/log.rs:165`). §8's `StaticTokenVerifier` needs no new
  dependency; §14 lists `subtle` as if the digest side were the open question.
- **R3.** `AppState` already derives `FromRef` and hand-implements `FromRequestParts`
  (`src/state/mod.rs:12`, `:19-29`), so putting the verifier and engine on `AppState` gets per-handler
  extraction for free.
- **R4.** **Cron entities need no fetch at all** — `src/api/v1/cron.rs:29-33` resolves a `CronSpec` by
  id from the in-memory `cron_manager.installed3`. §9.1 frames entity construction entirely around
  Redis fetches; for `Cron` the data is in process memory behind a `Mutex`.
- **R5.** `get_all` already accepts `offset` (`src/history_metadata.rs:311`) and all filtering is
  already **inside a Lua script** with task-queue/worker/status predicates implemented server-side.
  Pushing a derived task-queue set down is parameter wiring, not new filtering.
- **R6.** `History::get_workflows(limit, offset, _, Some(worker_ids), _)` — live at `src/ws.rs:407-410`
  — is the worker→workflow-set resolver M1's dead HTTP arm needs.
- **R7.** `tower` (`Cargo.toml:49`) and `tower-http` with `cors` (`:41`) are already direct
  dependencies, so §10's single `CorsLayer` needs no dependency change.

## Existing code the plan proposes to duplicate

- **D1.** `GET /api/v1/auth/metrics` + `AuthMetrics` + snapshot would be the **third** hand-rolled
  copy of the same boilerplate. §13 is honest that this is the house pattern; it should also say a
  third copy is a deliberate acceptance of triplication, and that the two existing copies disagree on
  static-vs-instance.
- **D2, recorded so it is not re-raised.** §14 deletes `src/middleware/` and puts the layer in
  `src/auth/layer.rs`. Decision 0001 D2 said "say so or delete it"; the plan takes the second branch,
  which D2 explicitly permits. **Consistent.**

## Verified CORRECT — do not re-litigate

**§2, every row.** 29 route registrations, counted individually, all distinct `(method, path)` pairs;
cited range exact. `pub_key` at `src/state/mod.rs:14`, written only at `src/server.rs:1703`, **read
nowhere**. `.expect("no file found")` on **line 514** exactly. `EXTERNAL_AUTH_JWK_URIS` at `.env:21`,
zero occurrences in `src/`. `src/middleware/mod.rs` exists and is **0 bytes**, and `mod middleware`
appears nowhere. Socket.IO accepts every connection (`src/ws.rs:448`, `Data` discarded at `:450`);
namespace `/api` at `src/server.rs:1691`; engine.io path is the crate default. Two `CorsLayer`s at
**`:1680`** and **`:1697`**. Binds `0.0.0.0:3001` at **`:1707`** and `0.0.0.0:10000` at **`:1572`**.
No health endpoint: 0 grep hits. `src/metrics.rs` is a `sysinfo` sampler with no registry.
**§5.** `workflow_queue` `:129`, `activity_queue` `:143`, both keyed by task-queue string alone. All
fan-out facts correct: unconditional `join("history-update")` (`src/ws.rs:483`), never-cancelled
`CancellationToken` (`:506-507`), commented-out disconnect cleanup (`:707-715`), `logs:unsubscribe`
decrementing regardless of subscriber (`:631-648`).
**§6/§7.** `mtls-plan.md`'s void banner (`:3-15`) and `usr_*` reservation (`:253`). `IMMORTAL_NAMESPACE`
genuinely records the k8s namespace (`src/server.rs:417`) and `ArchiveLogEnvelope.namespace` is that
field (`:297-300`) — **so §7's "no migration needed" is right**. `AlertEventV1.tenant` is already
`tenant` (`src/alerting/mod.rs:72`). All of D1–D4 and D7 exist and say what §5–§7 attribute to them.
**§9.1 apart from B1.** `kill_workflow` at `:118` and `delete_history` at `:77`, both `Path<Uuid>`-only
— exact. List/detail routes do already hold full metadata (`:210`, `:232`).
**§9.2 completeness.** All 29 registrations enumerated and diffed: **every one covered by exactly one
row at the correct method, and no existing route missing.** Every named handler exists. No route is
registered outside `/api/v1`, so "socket connect" closes the set. §18's "remaining 28" is consistent.
Caveats: B3 and M2 only.
**§10.** The engine.io path really is at the router root, outside `.nest("/api", …)`. The
`Router::layer` ordering constraint is correct. The `ROUTES`-fold is feasible against axum 0.8 despite
three paths carrying multiple methods — the existing router already registers `/history/{id}` twice,
`/crons` twice and `/crons/{id}` three times, so repeated `.route()` merges rather than panics. §10's
rejection of a router-walking test is right: `axum::Router` exposes no enumeration.
**§11 apart from M1/M4.** All six prerequisites real at the cited lines.
**§12.** `toml` absent from both `Cargo.toml` and `Cargo.lock`.
**§14.** `AppError::Error`'s body has no `type` field (`src/error/mod.rs:106-113`) while three
`BAD_REQUEST` arms do. `without_validation_arguments` vestigial — two occurrences repo-wide. The three
echo handlers at `src/ws.rs:470`, `:475`, `:528`, all exact. `jwt.pem` in `.gitignore:9`. All
dependency claims verified; `[dev-dependencies]` absent. All four "already applied" items verified.
**§15.** `KubeClient::try_default()` on **`src/server.rs:1609`** exactly, feeding `CronManager::new`
→ `cron_manager` → `immortal_service` → `AppState`.
