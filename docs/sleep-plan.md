# Immortal Durable Sleep Plan

**Status:** proposed, unimplemented. Revision 2, rewritten against
[`reviews/sleep-plan/consolidated_review_report.md`](reviews/sleep-plan/consolidated_review_report.md);
revision 1 failed that review.

**Audience:** maintainers of the Immortal server and the Rust worker SDK.

**Depends on:** [`replay-correctness-plan.md`](replay-correctness-plan.md) **P0a**. Sleep is
incorrect without it: a woken workflow re-runs every activity it had already completed. That plan's
P0b and P0c may land after sleep works.

**Prerequisite reading:** [`worker-protocol.md`](worker-protocol.md) §5 (worker capacity), §7.1
(epoch), §7.2 (the completion path), §7.3 (the orphan path), §8.2 (activity dedup), §10 (the
outbox). *Epoch*, *fence*, *owner*, *workflow_capacity*, *outbox* and *task queue* are used as that
document defines them.

---

## 1. Purpose

A workflow waits days or weeks — a retry tomorrow, a scheduled follow-up — without holding a worker
slot, a connection or a process. Sleep is an unticked todo (`README.md:221`) whose interfaces were
built and whose middle was not. Seven pieces are in the tree, all inert:

| Piece | Where | State |
| --- | --- | --- |
| `Sleep` RPC | [immortal.proto:507](../immortal-lib/proto/immortal.proto#L507), [grpc.rs:67](../src/grpc.rs#L67) | stub, returns `Ok(())` |
| `RequestSleepOptionsV1` | [immortal.proto:268](../immortal-lib/proto/immortal.proto#L268) | defined, unused |
| `sleep` workflow-result status | [immortal.proto:171](../immortal-lib/proto/immortal.proto#L171) | defined, handled at [service.rs:355](../src/service.rs#L355) |
| `sleep_workflow` worker action | [immortal.proto:343](../immortal-lib/proto/immortal.proto#L343) | defined, never sent or handled |
| `Sleeping` history status | [history.rs:44](../src/history.rs#L44) | stored, never set |
| `TimerScheduled` / `TimerFired` / `TimerCanceled` | [timeline.rs:123](../src/timeline.rs#L123), [:130](../src/timeline.rs#L130), [:148](../src/timeline.rs#L148) | defined, never appended |
| Redis timer ZSET helpers | [timer.rs](../src/timer.rs) | two private `async fn`s, no caller |

What this plan adds is the middle, plus the one storage property a durable sleep needs and the
engine does not have: history that outlives the sleep (§7).

## 2. Goals

1. **Durable.** The wake survives worker restart and server restart.
2. **Capacity-free.** A sleeping workflow holds no `workflow_capacity` and no task on any worker.
3. **Replay-safe.** Waking re-runs the function from the top; completed activities return stored
   output. Owned by [`replay-correctness-plan.md`](replay-correctness-plan.md), depended on here.
4. **At-least-once wake.** Duplicate wakes are possible and made harmless by a status check and
   epoch fencing (§9.3).
5. **Single-claim.** At most one live claim on a due timer, enforced by a lease.

## 3. Non-goals for the first version

- **Multi-node.** The server is single-node by construction: the workflow queue is an in-process
  `Mutex<HashMap<…>>` ([service.rs:133](../src/service.rs#L133)), the worker registry an in-memory
  `RwLock` map ([service.rs:50](../src/service.rs#L50)), activity results travel over in-process
  channels. HA is its own todo (`README.md:220`). §9.1's lease is justified by single-node crash
  recovery alone, not by clustering.
- **Signals, and so cancellable waits.** There is no signal mechanism, so a v1 sleep is
  unconditional. "Wake in 30 days unless the user upgrades first" **cannot** be expressed; the use
  cases v1 serves are those where nothing shortens the wait.
- **Timer cancellation from workflow code.** Cancelling the *workflow* mid-sleep is in scope (§9.7)
  and is `TimerCanceled`'s only producer.
- **Sub-second precision.** A sleep fires within `fire_at + [0, tick + lease]`, never before
  `fire_at`.
- **Continue-as-new.** A woken workflow replays its whole history.
- **Bounded sleep loops.** A workflow looping `sleep(1 day)` never lets its history expire (§7),
  accumulates activity records, and pays a replay that grows with every wake. Nothing in v1 bounds
  it; §11's sleeping-workflow count is the number to watch before recommending the pattern.
- **Reading the clock in workflow code.** Inherited from
  [`replay-correctness-plan.md`](replay-correctness-plan.md) §4.

## 4. Alternatives considered

Replay as the resume model is **not** re-opened here: it is how `resurrect` already works
([service.rs:2463](../src/service.rs#L2463)), and the alternative is a different execution engine.
Within that, for the timer itself: keeping the workflow loaded under `tokio::time::sleep` fails
goals 1 and 2 and is what `ctx.sleep` effectively does today by doing nothing. Redis keyspace
expiry notifications are at-most-once — a notification published while no server is subscribed is
gone and the workflow sleeps forever — where a ZSET is state you can re-read after a restart.
`src/cron.rs` (`tokio_cron_scheduler` plus a ConfigMap watcher) is in-process, non-durable across
restart, k8s-coupled and history-unaware; it is the first thing a reader points at and it is the
wrong tool, though a durable timer store is a plausible future home for its triggers. A Redis
stream with `XAUTOCLAIM`, as the alerting evaluator and log archiver use
([alerting/mod.rs:300](../src/alerting/mod.rs#L300),
[log_archiver.rs:300](../src/log_archiver.rs#L300)), delivers in insertion order where timers need
due-time order — but their claim-and-lease *shape*, including the 60 s idle constant, is reused in
§9.1. S3 offload instead of pinning history in memory needs S3 storage to exist first
(`README.md:222`); §7.2 names the memory cost that leaves on the table. Finally, the sweep is a new
thread rather than a stanza in `watchdog` ([service.rs:1035](../src/service.rs#L1035)), which would
otherwise be its natural home, because a store round trip per tick there would delay activity
heartbeat timeouts and call reaping, which are latency-sensitive in a way a timer firing 500 ms
late is not.

## 5. The mechanism, end to end

```
workflow code            worker SDK                 server                      store
-----------------------------------------------------------------------------------------------
ctx.sleep(30d) ───────▶  Sleep RPC ───────────────▶ fence(epoch, instance)
                         (timer_id = sleep seq)     read timer record ────────▶ HGET …:{id}:timers
                                                    absent → schedule ────────▶ HSET + ZADD (one
                                                                                Lua script)
                         ◀── Pending{fire_at_ms}
                         Err(SleepRequested)
workflow fn unwinds ──▶  WorkflowResult::Sleep ───▶ status = Sleeping
                         (outbox)                   capacity released
                                                    WorkflowSleeping notif
                                                    ... 30 days ...
                                                    sweep claims due ◀────────  ZRANGEBYSCORE
                                                    status==Sleeping, epoch ok
                                                    requeue_from_history
                         ◀── StartWorkflow(epoch+1)
re-runs from top ──────▶ activity(0) ─────────────▶ stored output served
                         ctx.sleep(30d) ──────────▶ record found, fired → Elapsed
                         ◀── Elapsed
continues past sleep                                next sweep sees Running
                                                    → ZREM the member
```

1. `ctx.sleep(d)` derives a replay-stable `timer_id` — the workflow's sleep **sequence number**,
   counted per run, independent of the activity counter — and calls `Sleep`.
2. The server fences: the request's `epoch` must equal the metadata epoch and its
   `worker_instance_id` must equal `owner.instance_id`. A stale run is answered `Elapsed` so it
   stops waiting; the replay plan's `start_activity` fence is what stops it doing damage afterwards.
3. First call for that `timer_id`: write the record and the ZSET member, append `TimerScheduled`,
   reply `Pending { fire_at_ms }`.
4. The SDK turns `Pending` into `Err(SleepRequested)`, which the workflow function propagates
   (§10.1). The function ends, releasing the worker's task and slot through the path that already
   handles a workflow function returning.
5. The worker reports `WorkflowResultV1 { status: Sleep(timer_id) }` through its outbox.
6. `completed_workflow_inner` sets `Sleeping`, leaves `end_time` unset, emits only
   `WorkflowSleeping` (§9.4). Capacity release and the `running_workflows` removal already happen
   unconditionally and need no change.
7. The sweep claims due timers under a lease, checks status and epoch, re-enqueues from history
   (§9.3). The dispatcher bumps the epoch; the function runs from the top; completed activities
   return stored output; the elapsed timer answers `Elapsed`; execution continues.
8. A later pass sees the workflow is no longer `Sleeping` and removes the member — the only point
   at which a timer is deleted, so a crash cannot lose one.

## 6. Protocol changes

| Change | Why |
| --- | --- |
| `RequestSleepOptionsV1` gains `string worker_instance_id = 5;` | §5 step 2's fence is otherwise unimplementable: the message carries no worker identity and a unary RPC has none ambient. `WorkflowResultV1.worker_instance_id` is the precedent. |
| `idempotency_key` carries the `timer_id`; `duration` is **milliseconds** | Both are existing fields with no stated meaning ([immortal.proto:268-273](../immortal-lib/proto/immortal.proto#L268)). The name matches the activity path's position-derived dedup key, which is what this is. |
| `rpc Sleep` returns `SleepResponseVersion`, not `google.protobuf.Empty` | The SDK branches on elapsed vs pending; without it there is no replay path. |
| New messages | `SleepResponseVersion { oneof version { SleepResponseV1 V1 = 1; } }` — capital `V1`, matching `RequestSleepOptionsVersion` ([immortal.proto:265](../immortal-lib/proto/immortal.proto#L265)); the proto is inconsistent about this casing and the generated Rust path follows it. Then `SleepResponseV1 { oneof state { Pending pending = 1; Elapsed elapsed = 2; } }`, `Pending { int64 fire_at_ms = 1; }`, `Elapsed { int64 fired_at_ms = 1; }`. |
| `WorkflowResultV1.sleep` carries the `timer_id` | A bare `string` today. The server rejects the result unless the value names a timer in that workflow's hash whose `fired_at_ms` is unset. |
| `sleep_workflow` stays unused | §10.2 tears the run down worker-side. Left in the proto rather than removed; delete it in a later cleanup. |

The RPC's signature changes, so this is not a no-op for the tree: the stub at
[grpc.rs:67](../src/grpc.rs#L67) returns `Status::unimplemented` from P2 until §9.2 lands. No
message changes shape except field 5, so an old worker keeps working — it never calls `Sleep`.

## 7. History must outlive the sleep

`IMMORTAL_TTL` defaults to 259,200 s (72 h, [lib.rs:61](../src/lib.rs#L61)), so a 30-day sleep
outlives its own history and the wake can neither rehydrate nor replay.

This is not a one-line fix because **`refresh_ttl` cannot express a TTL**: it applies
`immortal_ttl()` to every key it is given ([history.rs:990](../src/history.rs#L990)) and runs on
essentially every write — [history.rs:426](../src/history.rs#L426),
[:514](../src/history.rs#L514), [:694](../src/history.rs#L694), [:805](../src/history.rs#L805),
[history_metadata.rs:301](../src/history_metadata.rs#L301), [:718](../src/history_metadata.rs#L718)
— while `WorkflowTimelineEntryVersion::append` does its own `expire(…, immortal_ttl())`
([timeline.rs:26](../src/timeline.rs#L26)). `EXPIRE` overwrites, so any write during a sleep resets
the workflow to 72 h: the `TimerScheduled` append in the same RPC, the `store` on the sleep
completion, every late activity result.

**Make TTL writes monotonic.** Add `GT` to the `EXPIRE` in `refresh_ttl` and to `timeline.rs`'s, so
no write can shorten a key's TTL — including writes from code not yet written. The schedule path
then sets a long TTL once and nothing clobbers it. This removes the need for a `wake_at` field, an
`extend_workflow_ttl` helper, and an audit of every future write path. It costs two things:

- **A store-capability precondition (§15 D1).** `EXPIRE … GT` is Redis 7.0+. The deployment store is
  DragonflyDB on an unpinned tag (`docker-compose.yml:3`) with the `redis` crate at 0.30
  ([Cargo.toml:43](../Cargo.toml#L43)). Verify with `EXPIRE <missing-key> 100 GT`: an unsupported
  option is a syntax error, a supported one returns `0`.
- **One deliberate exclusion.** `src/log_ingest.rs:231` applies `immortal_ttl()` to log stream keys.
  Logs may expire while history does not, so that site keeps plain `EXPIRE` — stated here rather
  than left for the next contributor to "complete".

### 7.1 Which keys, and the cap

The authoritative enumeration exists in `History::delete_history`
([history.rs:262](../src/history.rs#L262)); factor it into a shared
`workflow_key_set(con, workflow_id) -> Vec<String>` used by both rather than writing a second list.
When factoring: it covers the status blob, activity args and each run's base and output blob, which
an ad-hoc list forgets; it **misses** `run_status_blob_key`
([history.rs:1127](../src/history.rs#L1127)) and the timeline key, so do not inherit those gaps; and
it walks the activities list and then each activity's runs list, which is N+1 round trips. The
timers hash (§9.1) sits under the same prefix and is covered.

Cap sleeps at `IMMORTAL_MAX_SLEEP_SECS` (default 90 days), rejecting longer with `InvalidArgument`.
A sleep whose history the store cannot be made to retain must fail at the call, not at the wake.

### 7.2 Two properties this depends on that are not the engine's to give

- **Eviction policy.** Under `allkeys-lru` or `allkeys-random`, Redis and Dragonfly evict keys
  **regardless of TTL**, so a long sleep's history can vanish under memory pressure while its ZSET
  member survives — §12's "history gone at wake" row with nothing misconfigured. A deployment using
  sleep must run `noeviction`, or a `volatile-*` policy with headroom. This belongs in the
  deployment notes too.
- **Memory.** A sleeping workflow costs its whole key set for up to 90 days: metadata, timeline,
  args and output blobs, activities list, and per activity a metadata hash plus input, output, args
  and runs. At ~1 KiB payloads and 20 activities that is tens to low hundreds of KiB, so 100,000
  sleeping workflows is multiple GiB held for a quarter — against a project whose stated goal is
  "about 10MiB to run + redis db" (`README.md:27`). No admission control in v1; §11's
  sleeping-workflow count is the number that would justify one.

## 8. Phases

Each phase leaves the test suite passing, and each end state is checkable by someone else.

- **P0 — the test harness.** None exists: `tests/http_routes.rs` builds the axum router over
  `unconnected_redis_pool()` ([testing.rs:35](../src/testing.rs#L35)), and nothing starts the gRPC
  service or a worker. Add to `src/testing.rs` a fixture that starts `ImmortalServer` plus the queue
  threads and `watchdog` over `redis_pool_from_env()` ([testing.rs:46](../src/testing.rs#L46),
  currently callerless), registers a real worker with named workflow and activity types, and returns
  shutdown handles — the spawns at [server.rs:185-190](../src/server.rs#L185) have none, so a test
  cannot drop the service. Skip when `IMMORTAL_TEST_REDIS_URL` is unset. Expose the two hooks §14
  needs: run one sweep pass synchronously, and claim a timer without reaping it.
  *End state: a test starts the service, runs a workflow through a worker to completion, and asserts
  its history status.*
- **P1 — retention.** §7: the `GT` flag, `workflow_key_set`, the sleep cap. **This phase closes the
  project's last free format break** — from here a sleeping workflow's history can be 90 days old,
  so every format in `history.rs`, `history_metadata.rs` and `timeline.rs` carries a 90-day
  compatibility window. Land the replay plan's `activity_id` reshape, and any format change the auth
  work wants, before it. *End state: §14 test 9 passes.*
- **P2 — proto.** §6, regenerate, stub returns `unimplemented`. *End state: the tree builds and no
  caller reaches the stub.*
- **P3 — timer store.** §9.1. *End state: §14 tests 5 and 6 pass against a live store.*
- **P4 — the `Sleep` RPC.** §9.2. *End state: §14 tests 7 and 8 pass, driven by a test client; no
  user code can reach sleep yet.*
- **P5 — the sleeping state.** §9.4, §9.5, §9.6. *End state: a slept workflow reports `Sleeping`
  with `end_time` unset, emits only `WorkflowSleeping`, frees its worker's capacity, and is not
  re-adopted when that worker reconnects.*
- **P6 — the wake.** §9.3. *End state: §14 tests 1, 2 and 4 pass.*
- **P7 — the SDK.** §10. *End state: §14 test 1 runs from user code calling `ctx.sleep`.*
- **P8 — edges and surfaces.** §9.7, §9.8, §11, `README.md:221` ticked, and `worker-protocol.md`
  updated: its §3.2 re-attach table gains a `Sleeping` row, its §7.2 gains the `Sleep` result status,
  and its §12 "`Sleep` RPC is a stub" row goes. *End state: §14 tests 3 and 10 pass.*

## 9. Server implementation

### 9.1 Timer storage (`src/timer.rs`, rewritten)

- `immortal:timers` — ZSET. Member `{timer_id}:{workflow_id}`, score `fire_at_ms`. `timer_id` is a
  sequence number, so it has no `:` and the member splits at its **first** colon; the remainder is
  the workflow id, which is client-supplied and may itself contain colons
  ([service.rs:2564](../src/service.rs#L2564)). The existing helper composes
  `{workflow_id}:{timer_id}` ([timer.rs:40](../src/timer.rs#L40)), which this way round is not
  parseable, and is replaced.
- `immortal:history:workflow:{id}:timers` — HASH, field `timer_id`, value JSON
  `{ epoch, duration_ms, fire_at_ms, fired_at_ms (null until fired), cancelled, created_at_ms,
  claim_attempts }`, serialized with `simd_json` as the metadata path is. Under the workflow prefix
  so §7.1's key set covers it, and because the sweep holds the workflow id when it reads it.

`claim_due_timers` changes from delete-on-claim ([timer.rs:13](../src/timer.rs#L13)) to
**lease-on-claim**: re-`ZADD` each claimed member at `now + IMMORTAL_TIMER_LEASE_SECS` and return it
with its score. A node that dies mid-wake loses nothing; the lease expires and the next pass claims
it. Take `now` from the store's `TIME` inside the Lua rather than from the caller.

Two store constraints, neither with a precedent in the tree: `TIME` is non-deterministic, so a
script that writes after calling it needs effects replication (default on Redis 5+,
`redis.replicate_commands()` below), and Dragonfly wants every key declared — both existing scripts
pass keys through `.key(…)` ([history_metadata.rs:342](../src/history_metadata.rs#L342),
[alerting/mod.rs:423](../src/alerting/mod.rs#L423)). Declare both keys; state the version floor
with §7's.

### 9.2 The `Sleep` RPC

Fence on epoch and `worker_instance_id` (§6), then validate the duration: `0` is `InvalidArgument`;
over `IMMORTAL_MAX_SLEEP_SECS` is `InvalidArgument`; under `IMMORTAL_MIN_SLEEP_MS` is **rounded up**
to it, with the reply's `fire_at_ms` telling the caller what it got. The minimum exists because a
sleep shorter than §5's steps 4–6 handshake comes due before the workflow is marked `Sleeping`, and
§9.3 would then skip it for a lease cycle. A stale-epoch caller gets `Elapsed`, not an error.

Then a state machine over the timer record, not a sequence of steps:

| Record | Reply | Writes |
| --- | --- | --- |
| **fired** (`fired_at_ms` set) | `Elapsed { fired_at_ms }` | none |
| **pending** | `Pending { fire_at_ms }` | none — the retry case, and it must be a no-op |
| **cancelled** | `Elapsed` | none; the workflow is being killed and the run should unwind |
| **absent** | `Pending { fire_at_ms }` | the record and the ZSET member in one Lua script, so they cannot diverge; then `TimerScheduled` |

### 9.3 The wake

Factor `resurrect`'s rehydrate-and-requeue body ([service.rs:2503-2551](../src/service.rs#L2503))
into `ImmortalService::requeue_from_history(&self, workflow_id: &str) -> anyhow::Result<()>`: load
metadata, load arg blobs, call `start_workflow_internal`. Two defects come with it, to fix rather
than inherit: `workflow_version` is hardcoded `"V1"`
([service.rs:2533](../src/service.rs#L2533)) with no metadata field to recover it from, so a non-V1
workflow wakes as V1; and `add_workflow` unconditionally LPUSHes into `workflow_index`
([history.rs:393](../src/history.rs#L393)), so a workflow that sleeps N times appears N+1 times in
the paginated listing. Also keep `resurrect`'s `Status::Running` filter
([service.rs:2484](../src/service.rs#L2484)) — it is what keeps it off sleeping workflows, and it
should be asserted if that filter is ever widened.

The sweep is a new `ImmortalService::timer_thread`, started in `main` beside the queue threads
([server.rs:185](../src/server.rs#L185)). Every `IMMORTAL_TIMER_TICK_MS` it claims up to
`IMMORTAL_TIMER_BATCH` due timers and, for each, re-reads the workflow's metadata:

- **`Sleeping`, and the record's `epoch` equals the metadata epoch** → wake it:
  `requeue_from_history`, mark `fired_at_ms`, append `TimerFired`. **Leave the member leased.**
- **any other status** → the wake already happened, or the workflow was killed or failed. `ZREM`.
  This is the **only** place a timer is deleted, which is what makes the wake durable: the member
  outlives the enqueue, so a node dying between claim and dispatch merely drops its lease. A
  duplicate claim in that window finds `Sleeping` and re-enqueues, which epoch fencing renders
  harmless.
- **`Sleeping` but the epochs differ** → a stale timer from an earlier epoch. `ZREM`.
- **metadata absent** (evicted per §7.2, or deleted) → log, alert, `ZREM`. Nothing to wake; do not
  retry.

Increment `claim_attempts` on every claim and give up after `IMMORTAL_TIMER_MAX_CLAIMS` — mark the
workflow `Failed` with a timer message, `ZREM`, alert. Without that ceiling a workflow stuck in
`Running` because its `Sleep` result never arrived is re-claimed every lease cycle forever while its
alert fires continuously.

No boot-time reconciliation is needed: the ZSET is the durable state, and an overdue member is
claimed by the first pass after start-up.

### 9.4 `Sleeping` is not an end state

`completed_workflow_inner` sets `end_time = Some(now)` before it inspects the status
([service.rs:328](../src/service.rs#L328)); the `Sleep` arm must leave it unchanged.

The notifications need more than "move them". `WorkflowCompleted` is **already** sent inside the
`Completed` arm ([service.rs:408](../src/service.rs#L408)) *as well as* unconditionally at
[service.rs:503](../src/service.rs#L503), and `WorkflowFailed` likewise at
[service.rs:433](../src/service.rs#L433). So **delete** the unconditional send at `:500-504` and add
one to the `Cancelled` ([:443](../src/service.rs#L443)) and `None`
([:460](../src/service.rs#L460)) arms, which have none. Moving the unconditional send into the arms
would double every completion notification.

Two things there are already right for sleep: the capacity release
([service.rs:483](../src/service.rs#L483)) and the `running_workflows` removal
([service.rs:348](../src/service.rs#L348)) are both unconditional.

Preserve the original `start_time` across the wake: the dispatcher builds a fresh `WorkflowHistory`
whose `start_time` is `now` ([history.rs:71](../src/history.rs#L71)) and `store` HSETs it
([history_metadata.rs:247](../src/history_metadata.rs#L247)), so every wake would otherwise reset
it. `store` must not overwrite an existing `start_time`.

### 9.5 `execute_workflow` must not resolve on a sleep

It returns on the first `Notification::WorkflowResult` for its id
([grpc.rs:749](../src/grpc.rs#L749)) and its status match ends in `_ => None`
([grpc.rs:791](../src/grpc.rs#L791)), so a sleeping workflow would hand the caller a result with no
status. Add `Notification::WorkflowSleeping(Uuid, WorkflowHistoryMetadata)` to `crate::Notification`
([lib.rs:75](../src/lib.rs#L75)), emit it on the sleep path, and add it to the `ws.rs:114` fan-out —
that match is exhaustive, so the compiler insists. Its Socket.IO event name and payload follow
`WorkflowCompleted`'s, which is why the variant mirrors its shape.

`execute_workflow` then stays blocked across the sleep: a caller that sleeps a workflow for 30 days
holds a 30-day RPC. `ExecuteWorkflow` imposes no deadline of its own, and `StartWorkflow` is the
call for workflows that sleep. §15 D2 reopens this if blocking proves worse than a sleeping status.

### 9.6 The worker re-attach loop

`register_worker` reconciles the workflows a reconnecting worker reports as running
([grpc.rs:588-606](../src/grpc.rs#L588)), branching on persisted status: `Completed` → ignore;
epoch mismatch → `kill_workflow`; **everything else → re-insert into `running_workflows` as
`KillState::Healthy`**. `Sleeping` falls into that last branch, since epochs match across a sleep —
so a worker reconnecting mid-sleep re-adopts a sleeping workflow, holds a capacity slot for the rest
of the sleep, and becomes a second claimant the sweep's status check cannot see.

Add a `Sleeping` arm: ignore it. Do not kill it — the timer is the source of truth, and §9.7's
cancel path must not be reachable from a reconnect.

### 9.7 Killing a sleeping workflow

`kill_workflow` ([service.rs:959](../src/service.rs#L959)) requires `workflow.owner` and sends
`KillWorkflow` to that worker, which logs "could not find workflow" and does nothing
([worker.rs:1735](../immortal-worker-lib/src/models/worker.rs#L1735)) — so a kill is a no-op while
the timer still fires. Add a branch at the top of `ImmortalService::kill_workflow`, before the owner
lookup, not at a call site: there are three, `DELETE /workflow/kill/{id}`
([api/v1/server.rs:198](../src/api/v1/server.rs#L198)) and the two in §9.6's loop. If the status is
`Sleeping`:

1. `ZREM` every member for the workflow, found by `HKEYS` on its timers hash — not a ZSET scan.
2. Mark each record `cancelled` and append `TimerCanceled`.
3. Write the terminal state directly. `history::Status` has no cancelled variant
   ([history.rs:39](../src/history.rs#L39)); today a kill reaches `Failed` only because the worker
   returns `Cancelled` and `completed_workflow_inner` maps it
   ([service.rs:443](../src/service.rs#L443)). Mirror that: `Failed`, `end_time` set, the same
   serialized cancellation payload as the output blob.
4. Emit `WorkflowFailed` **and** `WorkflowResult`. §9.5 keeps `execute_workflow` blocked for the
   whole sleep, so this is the only path that ever releases such a caller.

### 9.8 Sleeping workflows in the HTTP API

`Sleeping` is filterable internally (`get_all_workflow_ids`,
[history_metadata.rs:329](../src/history_metadata.rs#L329)) but `history::StatusFilter`, what the
HTTP listing takes ([history.rs:29](../src/history.rs#L29)), has only `Running | Completed |
Failed`. Add a `Sleeping` variant, and surface each sleeping workflow's `fire_at_ms` by reading its
timer record — no new metadata field, since the timer hash is the one place a fire time lives.

## 10. Worker SDK implementation

### 10.1 `ctx.sleep`

Replace the stub ([workflow.rs:76](../immortal-worker-lib/src/models/workflow.rs#L76), which takes
`ActivityOptions` and returns `Ok(())` — a breaking signature change for any caller of today's
no-op) with `pub async fn sleep(&mut self, duration: Duration) -> anyhow::Result<()>`:

- A second counter supplies the `timer_id`: add `sleep_seq: u32` to `WfContext` and initialise it at
  the single construction site ([workflow.rs:312](../immortal-worker-lib/src/models/workflow.rs#L312),
  beside `activity_seq: 0`). Separate counters mean adding an activity ahead of a sleep does not
  renumber the sleep. Cloning `WfContext` is unsupported, as the replay plan states.
- Convert with `as_millis()`, which is `u128` against a `uint64` field: saturate at the cap, which
  the server rejects anyway.
- Call through the same `wait_until_connected` and retry-on-retryable-error loop `activity()` uses
  ([workflow.rs:133-178](../immortal-worker-lib/src/models/workflow.rs#L133): 200 ms doubling to
  5 s). The call is idempotent (§9.2), so retrying a half-sent request is safe.
- **`Elapsed` → `Ok(())`**: the workflow continues.
- **`Pending` → `Err(SleepRequested { timer_id })`**, a marker error type in
  `immortal-worker-lib`. Workflow code propagates it with `?` like any other error, so the function
  unwinds and the run ends there. **A workflow that swallows `ctx.sleep`'s error — `match`, `.ok()`,
  a catch-all — runs on past the sleep in a run the server has recorded as sleeping.** Say so in the
  SDK docs beside the signature.

Two outcomes, no third: continue, or this run is over.

### 10.2 Reporting the sleep

`workflow_thread` is the only producer of `WorkflowResultV1`
([worker.rs:1008-1034](../immortal-worker-lib/src/models/worker.rs#L1008)), with two arms today:
`Ok(_) → Completed`, `Err(_) → Failed`. Add a third before the `Err` arm: downcast the error and, on
`SleepRequested { timer_id }`, emit `status: Sleep(timer_id)`. The rest of that function already
does the right thing — `enqueue_completion` onto the outbox, then `running_workflows.remove`
([worker.rs:1048](../immortal-worker-lib/src/models/worker.rs#L1048)).

This is why §6 leaves `sleep_workflow` unused: the worker holds the workflow id, the timer id and
the join handle at the moment `Sleep` returns, so routing tear-down out to the server and back would
add a frame, a decision and a failure mode — an action lost on a live stream with the task still
parked — for nothing.

Do **not** reach for `WfExitValue::Evicted`
([workflow.rs:252](../immortal-worker-lib/src/models/workflow.rs#L252)). It looks apt, and
`worker.rs:1009-1016` maps every `Ok(_)` — `Evicted` included — to `Completed`, so a sleeping
workflow would be recorded as finished.

### 10.3 In-flight activities, and no fast path

An activity still running when the function unwinds keeps running on its worker and its result
still lands in history. On replay the dedup path finds that position: completed, it serves the
output; still running, it attaches to the live run
([service.rs:1815](../src/service.rs#L1815)). Correct only with the replay plan's P0a in place.

The case worth stating is a run left `Running` by a worker that died during a 30-day sleep. The
existing arm re-inserts it into `running_activities` with a 30-second timeout pointing at that
long-gone owner ([service.rs:1830](../src/service.rs#L1830)); the watchdog times it out and the
retry path takes over, which is the intended outcome — and it works only because §7 kept the
activity's input blob alive. §14 test 11 pins it.

No in-process fast path for short sleeps: a second code path with different crash semantics for one
API, when the timer must be persisted either way. `IMMORTAL_MIN_SLEEP_MS` handles the short case
instead. Revisit only with a measured p50 (§15 D4).

## 11. Observability

- **Timeline:** `TimerScheduled` (§9.2), `TimerFired` (§9.3), `TimerCanceled` (§9.7) — all three
  already defined and unused.
- **Metrics:** a `TimerMetrics` struct in the shape of `AlertingMetrics`
  ([alerting/mod.rs:167](../src/alerting/mod.rs#L167)) — atomics plus a serializable snapshot on a
  route — because there is no metrics framework here (`src/metrics.rs` is a cpu/mem sampler).
  Fields: `workflows_sleeping`, `timers_scheduled`, `timers_fired`, `timers_cancelled`,
  `claim_attempts`, `claims_abandoned`, `oldest_overdue_ms` (a `ZRANGE … WITHSCORES LIMIT 0 1` once
  per pass).
- **Alert:** a timer overdue by more than **ten times the lease**, not the tick — ordinary lease
  recovery takes a full lease, so a tick-based threshold fires on every healthy recovery. This is
  not "one new variant": the module is single-rule by construction and needs an `AlertEventKind`
  variant ([:33](../src/alerting/mod.rs#L33)), an `AlertResource` variant plus its arm in the
  exhaustive `fingerprint()` ([:45](../src/alerting/mod.rs#L45), [:111](../src/alerting/mod.rs#L111)),
  an `AlertSource` beside `Watchdog` ([:39](../src/alerting/mod.rs#L39)), a rule-key const beside
  `ACTIVITY_TIMEOUT_RULE_KEY` ([:29](../src/alerting/mod.rs#L29)), a constructor, and rule-key
  selection in `apply_event`, which hardcodes both the rule key and `Critical`
  ([:418](../src/alerting/mod.rs#L418), [:460](../src/alerting/mod.rs#L460)). If that does not fit
  P8, ship the metrics and file the alert separately.

## 12. Failure modes

| Failure | Behaviour |
| --- | --- |
| Node dies after claiming, before the requeue | The lease expires; the next pass claims it, finds `Sleeping`, wakes it. Nothing was deleted (§9.3). |
| Node dies after the requeue, before the dispatch | Same: member still leased, status still `Sleeping`, next pass re-enqueues. |
| Two claims overlap | The second finds the status no longer `Sleeping` and reaps the member. If both requeues commit, the epoch bump makes the older run's results unusable ([service.rs:337](../src/service.rs#L337)). |
| No worker on the task queue at wake | The dispatcher requeues and retries ([service.rs:2270](../src/service.rs#L2270)); the member stays leased, so nothing is lost while the queue is unserved, and the monotonic TTL keeps the history alive through the wait. |
| Worker dies before the `Sleep` result lands | The timer is durable, so the wake happens on schedule. The status is still `Running`, so the sweep skips and re-leases until `IMMORTAL_TIMER_MAX_CLAIMS`, then fails the workflow and alerts. The worker's stream ending also marks the run orphaned ([grpc.rs:723](../src/grpc.rs#L723)), requeuing it under a new epoch; whichever lands first, the other is fenced out. |
| `Sleep` result arrives after the wake | Discarded on the epoch mismatch at [service.rs:337](../src/service.rs#L337). |
| Store unreachable during `Sleep` | The RPC fails, the SDK retries with backoff, the workflow stays loaded and running. No timer, no silent skip. |
| Sleep of `0`, or over the cap | `InvalidArgument` at the call, nothing written. Below the minimum, rounded up (§9.2). |
| History gone at wake — evicted (§7.2) or deleted | Nothing to rehydrate. Log, alert, `ZREM`. Not retried. |
| Worker reconnects mid-sleep | Ignored by §9.6's arm; the workflow stays sleeping and holds no capacity. |
| Workflow killed while sleeping | Members removed, records cancelled, status `Failed`, blocked `ExecuteWorkflow` callers released (§9.7). |
| Workflow code diverges across the wake | The replay plan's fingerprint check fails the run at the diverging position, and `resurrect` does not re-dispatch a `Failed` workflow. |

## 13. Configuration

| Variable | Default | Meaning |
| --- | --- | --- |
| `IMMORTAL_TIMER_TICK_MS` | `500` | Sweep interval. With the lease, bounds how late a wake can be. |
| `IMMORTAL_TIMER_BATCH` | `256` | Most timers claimed per pass. |
| `IMMORTAL_TIMER_LEASE_SECS` | `60` | How far forward a claimed member is re-`ZADD`ed, and so how long before another pass may retry that wake. Matches the alerting evaluator's idle constant. |
| `IMMORTAL_TIMER_MAX_CLAIMS` | `20` | Claims on one timer before the sweep gives up, fails the workflow and alerts. |
| `IMMORTAL_MIN_SLEEP_MS` | `2000` | Sleeps below this are rounded up (§9.2). Must exceed §5's steps 4–6 handshake. |
| `IMMORTAL_MAX_SLEEP_SECS` | `7_776_000` (90 d) | Longest accepted sleep (§7.1). |
| `IMMORTAL_TTL` | `259_200` (72 h) | Pre-existing ([lib.rs:61](../src/lib.rs#L61)). The floor a sleeping workflow's keys are raised above and never lowered to (§7). |

Read them as `immortal_ttl()` is read — a `OnceLock` plus `std::env::var`
([lib.rs:54-68](../src/lib.rs#L54)) — and refuse to start on an unparseable value rather than
falling back to a default. That `OnceLock` cannot be varied per test within one binary, which
constrains §14 test 9.

## 14. Testing

On the P0 harness, which owns the fixture and the two sweep hooks.

1. **Round trip.** A workflow sleeps 3 s and completes. Assert `Running` → `Sleeping` → `Running` →
   `Completed`, `end_time` unset while sleeping, and that the server's `workflow_capacity` for that
   worker returns to max during the sleep (capacity lives on `RegisteredWorker`,
   [service.rs:483](../src/service.rs#L483), not on the worker).
2. **No re-execution.** The workflow runs an activity incrementing a side-effect counter, sleeps,
   then returns its result. Assert the counter is 1 and the result survives the wake. Fails before
   the replay plan's P0a.
3. **Kill while sleeping.** Assert no member remains, the status is `Failed` with the cancellation
   payload, `end_time` is set, a blocked `ExecuteWorkflow` caller returns, and no wake happens.
4. **Server restart mid-sleep.** Drop the service and its threads through the harness's shutdown
   handles, rebuild over the same store, assert the wake still happens.
5. **Lease recovery.** Claim a timer with the hook and never reap it; assert a later pass claims it
   after the lease and the workflow wakes exactly once.
6. **Duplicate claim.** Force two claims in one lease window; assert one run and one epoch bump.
7. **Idempotent `Sleep`.** Call the RPC twice with the same `timer_id`; assert both replies are
   `Pending` with the same `fire_at_ms`, and exactly one member and one `TimerScheduled` entry.
8. **Fence and validation.** A stale-epoch `Sleep` is answered `Elapsed` and writes nothing; a
   mismatched `worker_instance_id` likewise; `duration = 0` and over-cap are `InvalidArgument` with
   nothing written.
9. **Retention.** With `IMMORTAL_TTL=259200`, schedule a 10-day sleep and assert `TTL` on every key
   in `workflow_key_set` exceeds the remaining sleep — then write workflow metadata and an activity
   result and assert it still does. The second half is what would have caught §7's defect; the first
   half alone passes while the feature is broken.
10. **Re-attach.** A worker reconnects mid-sleep reporting the workflow as running; assert it stays
    `Sleeping`, is absent from `running_workflows`, and holds no capacity.
11. **In-flight activity at wake.** An activity whose owner is killed stays `Running` across the
    sleep; assert the wake attaches, the watchdog times it out, and it retries under the same
    `activity_id` with its input still readable.

## 15. Decisions to confirm before implementation

Each names the phase it gates; D1 gates the first real phase, so settle it first.

- **D1 — `EXPIRE … GT` on the deployed store (gates P1).** §7's precondition. If the pinned
  Dragonfly lacks it, the fallback threads an explicit TTL through `refresh_ttl` and all seven call
  sites plus `timeline.rs`, deriving it from the workflow's timer record — a materially larger P1,
  and one where every call site added later is a regression risk.
- **D2 — `ExecuteWorkflow` across a sleep (gates P5).** §9.5 keeps the call blocked. The
  alternatives are returning a sleeping status, or refusing `ExecuteWorkflow` for a workflow that
  sleeps. Blocking is the least surprising and the easiest to change later.
- **D3 — `duration` on the wire (gates P2).** Milliseconds in the existing `uint64`, as §6 assumes,
  or switch the field to `common.Duration` for consistency with the activity timeouts, accepting a
  field change.
- **D4 — unconditional unload (gates P7).** §10.3 refuses an in-process fast path, with
  `IMMORTAL_MIN_SLEEP_MS` as the mitigation. Confirm, or name the measurement that would reopen it.
- **D5 — does a wake start a new "run" in the UI (gates P6)?** The epoch already bumps; §9.4 assumes
  one workflow with its original `start_time` preserved. The alternative is a runs list on workflow
  metadata, mirroring `ActivityRun` ([history.rs:190](../src/history.rs#L190)) — a metadata schema
  change.
- **D6 — tenancy (gates P3's key layout only).** `immortal:timers` is global. The scope word is
  `tenant` per [decision D3](decisions/0001-worker-plane-identity.md), but the code is unmigrated:
  `AlertEventV1.tenant` is hardcoded `"default"`, `WfContext::_namespace` is unused, and
  `history_metadata::Scope` covers task queues only. Either prefix the member with the tenant now,
  or accept that one tenant's timer backlog can delay another's within a batch until multi-tenancy
  lands.
