# Immortal Replay Correctness Plan

**Status:** proposed, unimplemented. Fixes a live defect; ships before
[`sleep-plan.md`](sleep-plan.md).

**Audience:** maintainers of the Immortal server and the Rust worker SDK.

**Depends on:** nothing unbuilt.

**Prerequisite reading:** [`worker-protocol.md`](worker-protocol.md) §5 (capacity), §7.1 (epoch),
§7.3 (the orphan path), §8.1 (SDK retry), §8.2 (activity dedup). This document uses *epoch*,
*fence*, *owner*, *fingerprint*, *outbox* and *task queue* as that document defines them.

**Split from:** [`sleep-plan.md`](sleep-plan.md) revision 1's §4 and §6.1, on the finding of
[`reviews/sleep-plan/consolidated_review_report.md`](reviews/sleep-plan/consolidated_review_report.md)
action A1. Durable sleep needs this fix; this fix does not need sleep, has a wider blast radius,
and needs a staged rollout that a timer feature's phase list cannot express.

---

## 1. Purpose

When Immortal re-dispatches a workflow it already started, the workflow function runs again from
the top. Activities it already completed are supposed to return their stored results instead of
executing a second time. **They do not.** Every resume path re-runs every activity: a second card
charge, a second email, a second outbound call.

This plan makes replay serve stored results, and makes a workflow whose code diverges across a
replay fail loudly instead of silently crossing wires.

## 2. What exists today

Three facts, which together are the defect:

1. The SDK builds each activity's identity as
   `{workflow_id}:{epoch}:{activity_type}:{seq}` and sends it as `idempotency_key`
   ([workflow.rs:88](../immortal-worker-lib/src/models/workflow.rs#L88)).
2. The dispatcher deduplicates by looking that key up as the `activity_id`
   ([service.rs:1674](../src/service.rs#L1674)), and serves a stored result when it finds one
   ([service.rs:1708](../src/service.rs#L1708)).
3. Every resume path bumps the epoch ([service.rs:2229](../src/service.rs#L2229)).

So the key a replay computes is never the key the first run wrote. The lookup misses, and the
activity runs again.

This is live today, on two paths: `resurrect` ([service.rs:2463](../src/service.rs#L2463)), which
sweeps workflows left `Running` by a server restart, and the orphan requeue in the watchdog
([service.rs:1259](../src/service.rs#L1259)). Both re-run completed work.

Two further facts shape the fix:

- **`ActivityHistoryMetadata.hash` is not a fingerprint.** It holds the *idempotency key* whenever
  one is supplied ([history.rs:152](../src/history.rs#L152)), and the SDK always supplies one
  ([workflow.rs:127](../immortal-worker-lib/src/models/workflow.rs#L127)). The
  `RequestStartActivityOptionsV1.fingerprint` field (`immortal.proto:223`) is read in exactly one
  place — [grpc.rs:929](../src/grpc.rs#L929) — where it is written into an append-only
  `ActivityScheduled` timeline entry and never read back. **No fingerprint is persisted anywhere.**
- **`start_activity` does not fence on epoch.** It reads `workflow_epoch` only to stamp that
  timeline entry ([grpc.rs:924](../src/grpc.rs#L924)) and then queues the request
  ([grpc.rs:899-960](../src/grpc.rs#L899)). The epoch check at
  [service.rs:337](../src/service.rs#L337) is on the workflow *result* path. Today the epoch
  embedded in the key is the only thing keeping two live epochs of one workflow out of each
  other's activity records.

## 3. Goals

1. **Replay serves stored results.** An activity that completed in an earlier epoch returns its
   stored output, once, without executing again.
2. **Divergence is detected, not absorbed.** A workflow function that issues different activities
   on a replay fails with a named position instead of returning another activity's output.
3. **Enforcement is earned.** Detection ships in observe mode and is measured before it can fail a
   workflow.
4. **One epoch at a time writes to a workflow's activity records.** A superseded run cannot
   schedule activities against the live run's positions.
5. **No change to the fencing of results.** `workflow_epoch` stays on `ActivityResultV1` and
   `ActivityRun`; only the *identity* of an activity stops moving.

## 4. Non-goals for the first version

- **A deterministic clock, RNG or side-effect primitive.** `WfContext` exposes `sleep` and
  `activity` and nothing else ([workflow.rs:38-98](../immortal-worker-lib/src/models/workflow.rs#L38)).
  Until it has `ctx.now()`, **a v1 workflow may not branch on wall-clock time, randomness or
  environment** (§6). This is the non-goal most likely to bite, and §13 D3 carries the follow-up.
- **Concurrent activities within one workflow run.** Activity positions are assigned by a `&mut
  self` counter ([workflow.rs:71](../immortal-worker-lib/src/models/workflow.rs#L71)) and v1
  requires them to be issued sequentially (§6).
- **Replaying a workflow whose code has changed.** There is no versioning or patch mechanism. A
  deployed change to a workflow function's activity sequence diverges on replay, and §8 is how you
  find out.
- **Event-sourced resume.** See §5.
- **Re-running a terminally failed activity on replay.** §9 serves the stored failure.

## 5. Alternatives considered

| Option | Why not |
| --- | --- |
| **Event-sourced resume** — rebuild workflow state from a log instead of re-running the function | Replay is already how this engine resumes: `resurrect` re-enqueues and the function runs from the top. Event sourcing would be a rewrite of the execution model, and it is not what is broken. The identity key is. |
| **Explicit continuations** — make the user write a state machine, so no replay and no determinism contract | Removes the contract by removing the programming model. `#[wf]` async functions are the project's premise. |
| **Keep the epoch in the key, and copy results forward on resume** | Every resume would rewrite every activity record, N+1 round trips per wake, and the copy itself would need to be idempotent. The key is the cheaper place to fix it. |
| **Content-addressed identity** — key an activity by `blake3(type, input)` alone, no position | Two identical calls in one workflow (the same activity twice with the same input, on purpose) would collapse into one. Position is what distinguishes them. |
| **Trust the SDK's `fingerprint` for verification** | It is `blake3(options.input.data)` ([workflow.rs:97](../immortal-worker-lib/src/models/workflow.rs#L97)) — input bytes only, ignoring `activity_type` and `input.metadata`, and computed by the peer. §8 uses the server's own function instead. |

## 6. The determinism contract

Replay re-runs the workflow function. For every run with the same input, a workflow function must:

- issue the same activities, with the same inputs, in the same order;
- issue them **sequentially** — `WfContext` derives `Clone`
  ([workflow.rs:38](../immortal-worker-lib/src/models/workflow.rs#L38)), and cloning it to fan out
  gives two counters at the same value and two activities claiming one position. Cloning
  `WfContext` is unsupported in v1;
- not branch on wall-clock time, randomness, the environment, or anything else that can differ
  between the first run and the replay.

The SDK cannot enforce this at compile time. The server can detect it at an activity position, and
§8 is that detection. What it cannot detect is divergence that never reaches an activity — a
workflow that sleeps a different number of times, or returns a different value from the same
activity results, is outside this mechanism.

## 7. Activity identity is position

Change the SDK's key ([workflow.rs:88](../immortal-worker-lib/src/models/workflow.rs#L88)) from

    {workflow_id}:{epoch}:{activity_type}:{seq}

to

    {workflow_id}:{seq}

Position identifies; nothing else. `activity_type` leaves the identity and moves into the
fingerprint (§8), which is what makes a type change at a position *detectable* rather than a cache
miss: with the type in the key, a replay that takes a different branch computes a key that has
never been seen, schedules a brand-new activity, orphans the old record, and reports nothing.

`workflow_epoch` stays on the request, on `ActivityResultV1` and on each `ActivityRun`
([history.rs:190](../src/history.rs#L190)). Result fencing is unchanged.

### 7.1 The fence the key was doing

With the epoch out of the key, `start_activity` must reject a superseded run's requests, or two
epochs write to one position. Add to [grpc.rs:899](../src/grpc.rs#L899), before the request is
queued: read the workflow's metadata epoch, and if `activity_options.workflow_epoch` is lower,
refuse with `Status::aborted` naming both epochs.

The refusal must be **non-retryable** on the SDK side, so the stale run unwinds instead of
retrying forever: check it against `Worker::is_retryable_rpc_error`
([worker.rs:1359](../immortal-worker-lib/src/models/worker.rs#L1359)) and add an explicit arm if
`Aborted` is not already excluded. The stale run then returns `Err` from `activity()`, the worker
reports it as `Failed`, and `completed_workflow_inner` discards that result on the epoch mismatch
it already checks ([service.rs:337](../src/service.rs#L337)).

### 7.2 What the id change touches

`activity_id` is user-visible, and this reshapes it:

- the HTTP API's activity views and the workflow listing;
- `WorkflowTimelineEventV1::ActivityScheduled.activity_id` ([timeline.rs:94](../src/timeline.rs#L94));
- alert dedup identity — `fingerprint()` composes `{workflow_id}:{activity_id}`
  ([alerting/mod.rs:111](../src/alerting/mod.rs#L111)), so alerts raised before and after the
  change do not group together.

Nothing in Redis outlives `IMMORTAL_TTL` (3 days by default,
[lib.rs:61](../src/lib.rs#L61)), so records in the old shape age out rather than needing migration
— **provided no deployment must carry in-flight workflows across the upgrade** (§13 D1). This is
also the last cheap format break the project gets: `sleep-plan.md`'s retention phase lets a
sleeping workflow's history reach 90 days, and from that day every format in `history.rs`,
`history_metadata.rs` and `timeline.rs` carries a 90-day compatibility window. Land this change
first.

## 8. Divergence detection

### 8.1 The fingerprint is computed by the server, from a function that already exists

`ActivityHistory::hash(activity_type, input)` ([history.rs:120](../src/history.rs#L120)) hashes the
activity type, the input bytes, and the input metadata **with its keys sorted** — its own comment
reads `// metadata must be deterministic`. That is the stable content hash this check needs, it is
already in the tree, and it is computed server-side rather than taken from the peer.

Persist it in a **new** field, `ActivityHistoryMetadata.fingerprint`:

- the struct field ([history_metadata.rs:539-556](../src/history_metadata.rs#L539)), beside `hash`;
- an `HSET` arg in `ActivityHistoryMetadata::store`, next to the existing `hash` arg
  ([history_metadata.rs:669](../src/history_metadata.rs#L669));
- a parse line in `get_opt`, next to `let hash = …`
  ([history_metadata.rs:605](../src/history_metadata.rs#L605));
- both `Into` conversions ([history_metadata.rs:756](../src/history_metadata.rs#L756) and
  [:792](../src/history_metadata.rs#L792)).

Leave `hash` alone. Its contract ("the idempotency key, or a content hash when none was given")
stays true, and its only identity consumer, `ActivityHistoryMetadata::get_by_hash_opt`
([history_metadata.rs:558](../src/history_metadata.rs#L558)), has **no callers anywhere in the
tree** — so nothing reads it for identity and nothing breaks. Do not repurpose it: a field that
means two things across an upgrade is how §2's defect happened.

### 8.2 Comparison, and what absence means

At a position that already has a record, the dispatcher compares the fingerprint it computes for
the incoming request against the stored one:

- **equal** → serve the stored result per §9;
- **different** → divergence at this position;
- **absent** → *unverifiable*, not divergent. Every activity written before this change has no
  stored fingerprint, and failing on absence would fail every workflow that straddles the upgrade.
  Serve the stored result and count it.

### 8.3 Observe before enforcing

Making a mismatch fatal is a behavioural change over bytes the system does not control. The
fingerprint covers the user's serialized input, and a replay runs in a **different process**, so
any input carrying a `HashMap` (or anything else whose serialization order is seeded per process)
can re-serialize to different bytes without the workflow being nondeterministic at all. Float
formatting and serializer upgrades do the same.

So detection ships in two steps (§10): first a metric, a timeline entry and a log line while the
cache is still served; then, behind `IMMORTAL_REPLAY_STRICT`, the hard failure — and only once the
mismatch metric has read zero in a real deployment. Expected false-positive sources, for whoever
reads that metric: map iteration order, float formatting, serializer version changes, and any
input built from a `HashMap`.

### 8.4 What a divergence failure does

When enforcement is on and a fingerprint differs:

- the `StartActivity` call returns `Status::failed_precondition`, with a message naming the
  workflow id, the position, and both fingerprints;
- the SDK's `activity()` returns `Err`, so the workflow function unwinds and the worker reports
  `Failed` through its outbox, carrying that message;
- the workflow's history status becomes `Failed` ([history.rs:39](../src/history.rs#L39)) with the
  message as its output blob;
- **`resurrect` must not pick it up again.** It sweeps `Status::Running` only
  ([service.rs:2484](../src/service.rs#L2484)), so a `Failed` workflow is already excluded — this
  is the property that stops a diverging workflow re-running, re-diverging and re-failing in a
  loop, and §11 test 5 pins it.

## 9. Replay semantics, by the status of the latest run

The dedup path already branches on the latest run's status, and with the epoch out of the key
those branches become reachable on every replay. State the intent:

| Latest run | On replay |
| --- | --- |
| `Completed` | Serve the stored output ([service.rs:1708](../src/service.rs#L1708)). Unchanged. |
| `Failed` | Serve the stored failure ([service.rs:1758](../src/service.rs#L1758)). **This is a behaviour change:** today the epoch in the key hides this branch, so a resumed workflow re-runs a failed activity with a fresh retry budget. After this change the failure is permanent for the life of the workflow — retries were already exhausted when the run reached `Failed`, and re-running on every resume is how one bad activity becomes unbounded work. Re-running requires a new workflow. |
| `Running` | Attach to the run in flight ([service.rs:1815](../src/service.rs#L1815)) — the existing path appends the caller's channel to the live entry. |
| `Running`, but the owning worker is gone | The existing `else` arm re-inserts the activity into `running_activities` with a 30-second timeout pointing at that owner ([service.rs:1830](../src/service.rs#L1830)). For a resume seconds later that is right. It is wrong when the owner died long ago: the watchdog then times the activity out and the retry path takes over, which is the intended outcome, but the plan for `sleep-plan.md` §9 must state it for a wake 30 days later, where the activity's input blob may itself have expired. Treated there, not here. |

## 10. Phases

- **P0a — identity.** §7 and §7.1: position-only key, the `start_activity` epoch fence, the
  non-retryable classification, and §9's table made explicit in the dedup arms. **No fingerprint
  comparison.** Blast radius is one-directional: today nothing is ever found on replay, after P0a
  things are found. It adds no failure branch, so it cannot make recovery worse than it is.
  *End state: §11 tests 1, 2, 3 and 6 pass.*
- **P0b — detection, observing.** §8.1 and §8.2: the new field, the three write/read sites, the
  comparison, and the metric plus `ActivityFingerprintMismatch` timeline entry. The cache is still
  served on a mismatch. *End state: §11 test 4 passes and the mismatch metric is readable.*
- **P0c — enforcement.** §8.3 and §8.4, behind `IMMORTAL_REPLAY_STRICT`, default off. Turn it on in
  a deployment only after the metric has read zero over a period that includes real recoveries.
  *End state: §11 test 5 passes with the flag on, and test 4 still passes with it off.*

`sleep-plan.md` depends on **P0a only**. P0b and P0c can land after sleep works end to end.

## 11. Testing

These need a harness that does not exist yet: `tests/http_routes.rs` builds only the axum router
over `unconnected_redis_pool()` ([testing.rs:35](../src/testing.rs#L35)), and nothing in the tree
starts the gRPC service or a worker. `sleep-plan.md` §8 owns building it (its phase P0); these
tests land as it becomes available. `immortal::testing::redis_pool_from_env`
([testing.rs:46](../src/testing.rs#L46)) is the existing door to a real store and currently has no
callers.

1. **Replay serves the cache.** A workflow runs an activity that increments a side-effect counter,
   then is re-dispatched at a higher epoch. Assert the counter is 1 and the workflow's result
   matches the first run's output. *This is the test that fails today.*
2. **Position identity.** A workflow calls the same activity type twice with different inputs.
   Assert two distinct records at positions 0 and 1, and that a replay serves each its own output.
3. **The epoch fence.** Drive a `StartActivity` with a `workflow_epoch` below the metadata epoch;
   assert `Aborted`, that no activity is queued, and that `is_retryable_rpc_error` returns false
   for that status.
4. **Mismatch observed, not enforced.** With `IMMORTAL_REPLAY_STRICT` off, replay a workflow whose
   activity input changed. Assert the stored output is served, the mismatch metric increments, and
   the timeline carries the entry.
5. **Mismatch enforced.** Same workflow with the flag on. Assert `FailedPrecondition`, that the
   message names the position and both fingerprints, that the workflow ends `Failed`, and that a
   subsequent `resurrect` pass does **not** re-dispatch it.
6. **Cached failure is permanent.** An activity exhausts its retries and the run ends `Failed`.
   Re-dispatch at a higher epoch; assert the stored failure is served and no new run is created.
7. **Absent fingerprint.** Write an activity record without the field, then replay. Assert the
   cache is served and the "unverifiable" counter increments, with the flag both off and on.

## 12. Configuration

| Variable | Default | Meaning |
| --- | --- | --- |
| `IMMORTAL_REPLAY_STRICT` | `false` | When true, a fingerprint mismatch at a replayed position fails the workflow (§8.4). When false, the mismatch is counted and the stored result is served. |

Read it the way `immortal_ttl()` is read — a `OnceLock` plus `std::env::var`
([lib.rs:54-68](../src/lib.rs#L54)) — and note that a process-wide `OnceLock` cannot be varied per
test inside one binary, which constrains test 4 and test 5 to separate test binaries or a
non-cached accessor.

`IMMORTAL_TTL` ([lib.rs:61](../src/lib.rs#L61), default 259,200 s) is pre-existing and governs
§7.2's "records age out" argument.

## 13. Decisions to confirm before implementation

- **D1 — the flag day.** §7.2 assumes no deployment needs to carry in-flight workflows across the
  upgrade. Confirm. If one does, P0a needs a dual-read: look up the new key, then the old
  epoch-bearing key, for one TTL window.
- **D2 — `Running` with a dead owner.** §9's last row keeps today's behaviour and defers the
  long-gap case to `sleep-plan.md`. Confirm that is the split, rather than fixing it here.
- **D3 — `ctx.now()`.** §4 makes clock-reading a non-goal, which forbids a whole class of
  legitimate workflow. The follow-up is a `ctx.now()` whose value is memoised in history at a
  position, exactly like an activity result, so a replay sees the first run's clock. Confirm it is
  a follow-up and not part of this plan.
- **D4 — does a nondeterminism failure deserve its own status?** §8.4 writes `Failed`, because
  `history::Status` has no other terminal variant ([history.rs:39](../src/history.rs#L39)). A
  distinct `Diverged` status would be greppable in the UI, at the cost of touching the status
  strings at [history_metadata.rs:329](../src/history_metadata.rs#L329) and
  `src/lua/get_all_workflows.lua`. Confirm `Failed` is enough for v1.
