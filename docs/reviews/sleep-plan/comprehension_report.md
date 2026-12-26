# EGM Stage 6 — Comprehension Review: `docs/sleep-plan.md`

**Target:** `/Users/adam/Documents/databending/immortal/docs/sleep-plan.md` (387 lines)
**Standard applied:** `/Users/adam/.claude/plugins/cache/egm/egm/0.1.0/resources/document_standards/re-implementation-standard.md`
**Persona:** Comprehension Goldfish (naive reader, zero institutional knowledge), Mode: REVIEW
**Ranges:** FeatureRange = lines 1–168 (§1–§6); DetailedRange = lines 169–387 (§7–§14)

**Context read:** the full target; the standard; the persona; and all supplied GoldfishContext files (`README.md`, `docs/worker-protocol.md`, `immortal-lib/proto/immortal.proto`, `src/service.rs`, `src/grpc.rs`, `src/timer.rs`, `src/history.rs`, `src/history_metadata.rs`, `src/timeline.rs`, `src/lib.rs`, `immortal-worker-lib/src/models/workflow.rs`, `immortal-worker-lib/src/models/worker.rs`). All cited sibling docs exist (`docs/mtls-plan.md`, `docs/authorization-plan.md`, `docs/decisions/0002-deployment-tiers.md`), as do `tests/http_routes.rs`, `src/alerting/mod.rs` and `src/ws.rs`. No required file was unreadable; this is a complete review.

---

## Verdict

**FAIL — does not meet the Re-Implementation Standard.**

The document is unusually good at *motivation*: §1, §6.1 and §6.2 explain why the half-built feature is wrong better than most plans explain anything, and §10/§11/§12 show real thought about failure and sequencing. But the Zero-Assumption Rule is broken in several places where the reader is forced to invent contract, not just syntax:

1. The epoch+owner fence that §5 and §8.2 make the foundation of correctness **cannot be implemented from the wire format the plan specifies** — `RequestSleepOptionsV1` carries no worker identity and §7 does not add one.
2. The plan's central identifier, `timer_id`, is **never mapped to a protobuf field** (the existing message has `idempotency_key`, which the document never mentions).
3. The §6.2 TTL fix is **defeated by the mechanism §6.2 itself describes**: `refresh_ttl` hardcodes `immortal_ttl()` and runs on every write, including the writes §8.2 orders *after* the extension.
4. `wake_at` is written about as if it already exists. It exists nowhere in the codebase or in any supplied doc, and the plan gives it no type, no storage location, and no API shape — while P8 requires exposing it.
5. A short sleep can come due before the workflow is marked `Sleeping`, and the sweep's skip rule has no specified behaviour for that case. Test 1 (a 2-second sleep) lands directly on it.

A competent engineer handed only this document would have to make at least five independent design decisions that change observable behaviour. Recommend returning for revision; the gaps are concentrated and fixable without restructuring.

---

## FeatureRange findings (lines 1–168)

### F1 — Blocker — §5 step 2 (lines 105–107), with §6 and §8.2
The owner half of the fence is unimplementable as specified. The plan requires that "`owner.instance_id` must be the calling worker's", but `RequestSleepOptionsV1` is:

```proto
message RequestSleepOptionsV1 {
  string workflow_id = 1;
  uint64 epoch = 2;
  string idempotency_key = 3;
  uint64 duration = 4;
}
```

There is no worker instance id, and §7's protocol table adds no field. Nothing in `worker-protocol.md` establishes an ambient per-connection identity for unary RPCs either — `RequestStartActivityOptionsV1` has no instance id for the same reason, and `completed_workflow_inner` gets one only because `WorkflowResultV1.worker_instance_id` exists (`src/service.rs:331`, `:342-346`). The reader must either add a proto field the plan says it is not adding, or silently drop the owner check and ship a weaker fence. Decide and state it.

### F2 — Blocker — §6.2 (lines 149–167)
The TTL fix contradicts the mechanism it is built on, in two ways.

- `refresh_ttl` takes **no TTL argument** — it applies `immortal_ttl()` unconditionally (`src/history.rs:990-1004`). The plan's `extend_workflow_ttl(workflow_id, ttl)` signature therefore cannot be built on it as described; the reader must invent a second primitive or change `refresh_ttl`'s signature and all callers. The plan's stated reason for a new helper ("`refresh_ttl` already takes an iterator; today's callers only pass the workflow-level subset") identifies the wrong obstacle.
- §6.2 itself says "every write refreshes that TTL". §8.2 then orders the schedule-time work as "extend TTLs, write the record, `ZADD`, set `wake_at`, append `TimerScheduled`" — so two TTL-refreshing writes (metadata store and timeline append) happen *after* the extension and knock it back to 3 days. The same thing happens later for any in-flight activity result that lands during the sleep (§9.2 explicitly allows those) or any log event. The plan needs either a "never lower an existing longer TTL" rule inside `refresh_ttl`, or an explicit ordering guarantee. As written, a 30-day sleep still dies on day 3 and test 10 would catch it only by accident of ordering.
- Minor sub-gap: §6.2's enumeration of "every key a workflow owns" omits the `...:timers` HASH that §8.1 introduces and §8.1 says must be covered.

### F3 — Major — §6.1 (lines 123–147)
Dropping the epoch from the activity key silently changes activity-failure semantics, and the plan does not say so. Per `worker-protocol.md` §8.2, a dedup hit on a run whose status is `Failed` "returns the stored failure immediately". Today the epoch in the key means a re-dispatched workflow re-runs such an activity under a fresh key; after P0 it will receive the cached permanent failure on every subsequent replay, forever. That is arguably correct (retries are exhausted) but it is a behavioural decision the reader is left to make alone, and it interacts with the 3-attempt cap in `worker-protocol.md` §8.3. §6.1 only documents the `Completed` branch ("Equal → serve the cached result"); it must also state the intended behaviour for `Failed` and `Running` positions.

### F4 — Major — §6.1 (lines 141–143) and §4 (lines 74–76)
The nondeterminism failure is specified only as "fail the run with a nondeterminism error naming the position, both fingerprints, and the workflow id". Unspecified, and all behaviourally significant: the gRPC status code returned to the blocked `StartActivity` call; how the SDK turns it into a workflow outcome; the terminal `HistoryStatus` written for the workflow; and — most important — whether that terminal state stops the orphan/`resurrect` machinery from re-dispatching the workflow, which would otherwise re-run it, re-diverge, and re-fail in a loop. §10's last row restates the detection without closing the loop.

### F5 — Major — document-wide, concentrated in §1, §2, §4, §5
The plan's core vocabulary is never defined or linked. For a fresh reader these are load-bearing and unexplained on first use: **epoch** (used ~25 times, never defined; it is the resurrection counter, `worker-protocol.md` §7.1), **fence / epoch fencing** (lines 48, 83, 105), **owner / `instance_id`** (line 106), **`workflow_capacity`** (line 45; `worker-protocol.md` §5), **fingerprint** (line 141; §8.2 there), **`resurrect`** and **the orphan path / `KillState::Orphaned`** (lines 132, 307; §7.3 there), **outbox** (line 113; §10 there), **`ActivityRun`** (line 380), **task-queue/dispatcher** generally. All of these *are* reachable, but only via `worker-protocol.md`, which appears once as a bare filename in the front matter described as "the action/result frames this extends" — not as a prerequisite, and with no section anchors. Fix cheaply: change the front matter to "Read `docs/worker-protocol.md` §5, §7.1, §7.3, §8.2 and §10 first", or add a six-line glossary. The reference to `decisions/0002-deployment-tiers.md` has the same problem with no payoff — the reader cannot tell what it contributes.

### F6 — Major — §5 step 2 (lines 105–107), interacting with §9.1 (lines 279–281)
"A stale run's sleep is ignored (`Ok` with `Elapsed`, so the stale run unwinds without wedging)" is hand-waving about something consequential. `Elapsed` does not unwind anything: it makes the stale run *continue executing the workflow body past the sleep*, concurrently with the live replay, and — after §6.1 removes the epoch — both runs now compute **identical** activity keys. The plan never says what stops the stale run, how long it lives, or why two concurrent bodies sharing one key space is safe (it is roughly safe via attach/cached-return, but that argument is the reader's to construct). This also directly contradicts §9.1's stated rationale for parking on `Pending`: "Returning instead would let the workflow function continue past the sleep on a run the server is about to abort" — i.e. the exact thing §8.2 deliberately causes for stale callers. One of the two needs a sentence explaining the asymmetry.

### F7 — Major — §5 step 3 (line 109), §8.3 (line 221), §11 P8 (line 332)
`wake_at` is used as though it were an existing metadata field. It does not exist: no occurrence anywhere under `/Users/adam/Documents/databending/immortal/src`, nothing in `WorkflowHistoryMetadata` (`src/history_metadata.rs`), nothing in README's Redis key map. The plan never introduces it, never gives its type or units (RFC3339 like `start_time`/`end_time`, or epoch ms like the ZSET score?), never names its HASH field, never says whether it is cleared or left stale on kill (§8.6 does not mention it), and §11 P8 then requires it "in the API listing" with no field name or format. Also absent from §7, which is otherwise the place where new surface is declared.

### F8 — Major — §5 steps 3–6 (lines 108–119), with §8.3 (lines 218–221) and §12 test 1
There is an unaddressed race at the front of the sleep. The timer is scheduled and the ZSET member written during the `Sleep` RPC (step 3), but the status only becomes `Sleeping` once the aborted run's `WorkflowResultV1` traverses the worker outbox and the server's deliberate 1-second pre-processing delay (`worker-protocol.md` §7.2). For any sleep shorter than that window the sweep will claim a due timer whose workflow is still `Running` and, per §8.3, "skip" it. What "skip" means is never defined: `ZREM` it (timer lost, workflow sleeps forever), leave the lease to expire (wake is 60 s late — the §13 lease default), or re-`ZADD` sooner? The plan also sets a maximum sleep but no minimum and no validation of `duration = 0`. §10 has no row for this. Test 1 uses a 2-second sleep and sits squarely in the window.

### F9 — Nit — §1 (line 18)
"Six pieces of it are in the tree" followed by a seven-row table.

### F10 — Nit — §2 (lines 39–40)
"The sleeping workflow costs one Redis ZSET member and its existing history" is contradicted by §8.1, which adds a per-workflow `...:timers` HASH, and by §6.2, which makes the sleeping workflow's *entire* key set non-expiring for up to 90 days. The cost claim in the motivation section understates what the design section commits to.

### F11 — Nit — §5 diagram (lines 80–101)
Several glyphs in the diagram are never decoded: `wf:timer:seq` (vs the authoritative `{workflow_id}:timer:{sleep_seq}` two lines later), `fence(epoch, owner)`, the bare "abort handle" line, and `HGET timers hash` (whose key name appears only in §8.1, 85 lines later). The diagram is the first concrete thing a reader meets; it should either use the real names or be annotated.

---

## DetailedRange findings (lines 169–387)

### D1 — Blocker — §7 (lines 169–179)
The protocol section does not say where `timer_id` travels. `timer_id` is the identity of the whole feature (derived in §5 step 1, read in §8.2, validated in §7 row 3, parked on in §9.1), yet the table documents only `duration`'s units, `WorkflowResultV1.sleep`, and `sleep_workflow`. The existing request message's third field is `idempotency_key`, which the document never mentions once — the reader must guess that `timer_id` goes there (plausible, matching `RequestStartActivityOptionsV1.idempotency_key`) rather than in a new field. Related omissions in the same table: the new messages are given without field numbers for `SleepResponseV1`'s members, and without the `SleepResponseVersion { oneof version { SleepResponseV1 V1 = 1; } }` envelope that every other message in this proto uses and that `worker-protocol.md` §1 declares mandatory; and "no existing message changes shape" is true of messages but not of the `Sleep` RPC signature itself, which is a breaking service-level change (harmless only because `worker-protocol.md` §12 says nothing calls it — worth saying here).

### D2 — Blocker — §8.1 (lines 183–198)
The timer record is the new durable schema and it is underspecified against the standard's "Data: schemas, serialization" requirement.
- `{ epoch, duration_ms, fire_at, fired_at: Option, created_at }` gives units for exactly one field. Is `fire_at` ms-epoch (matching the ZSET score) or RFC3339 (matching `start_time` in the metadata HASH)? `created_at`? `fired_at: Option` is Rust type syntax inside a JSON description; the on-the-wire encoding of absence (missing key? `null`?) is not stated, nor is the serializer (`simd_json`/`serde_json` are both in use in this codebase).
- There is **no `cancelled` field**, but §8.6 requires "mark the timer records cancelled". Two sections disagree about the schema.
- The ZSET member is `{workflow_id}:{timer_id}` while `timer_id` is itself `{workflow_id}:timer:{seq}`, so members are `wf:wf:timer:0` — the workflow id appears twice, which the plan does not notice. More seriously, the sweep must recover `workflow_id` **and** `timer_id` from a claimed member string, and with colons on both sides of the join there is no stated parse rule. The existing `schedule_timer` helper (`src/timer.rs:40`) assumes an opaque `timer_id`; the plan changes that assumption without re-specifying the split.

### D3 — Major — §8.3 (lines 218–221) with §10 row 2 (line 305)
Duplicate-wake safety is asserted but not constructed. "Skip unless status is `Sleeping` and the timer's epoch matches — that is what makes a duplicate claim harmless" is a read, and the requeue is a separate write; the plan never says the pair is atomic. Two nodes can both observe `Sleeping` if a lease expires during a slow requeue, or if the lease logic and `IMMORTAL_TIMER_BATCH` let the same member be claimed twice. §10 row 2 then assumes "Second requeue finds status `Running`, not `Sleeping`, and skips", which only holds if the status flip is committed before the first requeue returns. Either specify a CAS (natural inside the same Lua as the claim) or state that the lease is the only mutual exclusion and epoch fencing is the backstop.

### D4 — Major — §8.7 (lines 261–263) vs §8.1 (line 193) and §13
The overdue alert threshold and the lease default are mutually inconsistent. `IMMORTAL_TIMER_TICK * 20` = **10 seconds**, while the documented recovery path for a dead claimer (§8.1, §10 row 1, test 5) takes a **60-second** lease to expire. Every ordinary lease recovery therefore fires the alert that §8.3 says is "the only symptom of a wake that keeps failing" — making it meaningless. The threshold should presumably be a multiple of the lease, not of the tick; a reader cannot tell which number is the mistake.

### D5 — Major — §8.4 (lines 227–237)
Two problems in the surgery description.
- It says "the notification sends must move inside the terminal arms" but never says that **capacity release must not** — that requirement lives only in §5 step 6. A reader implementing §8.4 on its own (which §11 P5 instructs) can easily move the increment at `src/service.rs:508` into the terminal arms and leak one `workflow_capacity` slot per sleep, which `worker-protocol.md` §5 point 2 identifies as the exact failure mode capacity accounting is most prone to.
- It leaves a design choice open inside an implementation section: "Keep the earliest start, or record `first_start_time` separately (D5)". The standard forbids making the reader choose. §14 D5 says the plan's assumption is the preserved-`start_time` option; §8.4 should simply specify that and drop the alternative.

### D6 — Major — §9.2 (lines 283–292), §11 P8 (line 332)
Nothing says the worker must stop claiming a sleeping workflow at re-registration. `worker-protocol.md` §3.2 states the re-attach rule: for a claimed workflow whose epoch matches and which is not `Completed`, the server re-inserts it into `running_workflows` **owned by that worker**. There is no `Sleeping` branch in that table. So a worker that sleeps a workflow, then reconnects before the wake, re-claims a sleeping workflow and re-acquires ownership — after which the sweep's status/epoch check and the §8.6 kill path are both looking at state nobody expects. The plan's `sleep_workflow` handler must be specified to remove the workflow from the re-attach claim set, and the server's re-attach reconciliation needs an explicit `Sleeping` row. "worker-protocol.md updated" in P8 does not say what to update.

### D7 — Major — §9.1 (lines 267–281)
- `Pending` → `std::future::pending()` makes the workflow task unreclaimable if the `sleep_workflow` action never arrives. §10's row for a lost action reasons only about server-side state ("the orphan path or the wake's epoch bump supersedes it") — neither of those touches a task parked on `pending()` inside a still-connected worker. The plan needs either a timeout on the park or an explicit statement that the task leaks until the process restarts.
- `duration` conversion is unspecified: `Duration::as_millis()` is `u128`, the field is `uint64`, and there is no stated behaviour for saturation, for `Duration::ZERO`, or for a duration below `IMMORTAL_TIMER_TICK_MS`. §13 caps the maximum and says nothing about a minimum (see F8).
- "the same `wait_until_connected` + retry-on-retryable-RPC-error loop `activity()` already uses" delegates the entire retry contract (200 ms doubling to 5 s, per `worker-protocol.md` §8.1) to code the reader may not have. Inline the parameters or cite the section.

### D8 — Major — §7 row 3 (line 175) with §8.2
"the server validates it against the pending timer" states that a check exists and never says what the check does on failure: reject the `CompletedWorkflow` call, ignore the result, or mark `Sleeping` anyway? This is on the completion path that `completed_workflow_inner` handles today with silent early returns for epoch/owner mismatches (`src/service.rs:337-346`), so "ignore silently" is a plausible-but-unstated default with a real consequence — a workflow that is neither running nor sleeping.

### D9 — Major — §8.6 (lines 249–255)
The kill-while-sleeping path stops short of the observable outcome: "set the terminal status directly" does not say *which* status (`Cancelled`? `Failed` with the `workflow {id} cancelled` message that `worker-protocol.md` §7.2 describes?), whether `end_time` is set, or which notification is emitted. That last one matters more than it looks: §8.5 deliberately keeps `execute_workflow` blocked for the entire sleep, so kill-while-sleeping is the only way such a caller is ever released. If the kill path does not emit a `Notification::WorkflowResult`, an `ExecuteWorkflow` caller hangs until its own deadline on a workflow that is already terminal.

### D10 — Major — §8.1 (lines 196–197)
"Take `now` from Redis `TIME` inside the Lua" carries an unstated dependency and version floor. `TIME` is non-deterministic, and a script that writes (the lease re-`ZADD`) after calling it requires effects replication — available by default only from Redis 5, and needing `redis.replicate_commands()` before any write on older servers. The plan states no minimum Redis version, and neither does the README (which lists only "Redis server" under Prerequisites). The standard requires dependencies to be explicit. Also missing: the claim script's return contract (members only, or members with scores — the §8.7 "oldest overdue timer" metric implies scores are needed) and how `IMMORTAL_TIMER_BATCH` interacts with members already under lease.

### D11 — Major — §11 (lines 313–332)
The phase end-states contradict the phase order. P4's end state is "a workflow can be put to sleep and is correctly marked `Sleeping`" and P6's is "sleep works end to end" — but nothing calls the `Sleep` RPC until **P7** replaces `WfContext::sleep`, which today returns `Ok(())` without calling anything (`immortal-worker-lib/src/models/workflow.rs:76-82`). As ordered, P4–P6 are unverifiable except by hand-rolled RPC calls, and the §12 integration tests that would prove them (tests 1, 2, 4, 5, 6) cannot be written until P7. Either move P7 before P4 or restate the end-states as "server-side only, exercised by a test client".

### D12 — Nit — §13 (lines 356–364) vs §6.2, §8.1, §8.3, §8.7
The prose and the table use different names for the same variables: `IMMORTAL_MAX_SLEEP` / `IMMORTAL_MAX_SLEEP_SECS`, `IMMORTAL_TIMER_LEASE` / `_SECS`, `IMMORTAL_TIMER_TICK` / `_MS`, `IMMORTAL_SLEEP_TTL_GRACE` / `_SECS`. Since §8.7's alert threshold is written as arithmetic on one of these names, the ambiguity is not purely cosmetic. Also absent from the table: `IMMORTAL_TTL` itself, which §6.2 and test 10 both depend on, and the fact that `immortal_ttl()` caches in a process-wide `OnceLock` (`src/lib.rs:54-68`) — so it cannot be varied per test within one binary, which constrains test 10.

### D13 — Nit — §8.5 (lines 243–247), §11 P8 (line 332)
The new notification's *external* contract is missing. "add it to the `ws.rs:114` fan-out" is a line number, not a schema: no Socket.IO event name, no payload shape, no statement of whether REST clients see anything. Same for "`wake_at` in the API listing" — no field name, no format. These are exactly the external contracts the standard says must be explicit, and a line reference is unusable to a reader who does not have the file open.

### D14 — Nit — §12 (lines 335–354)
Two tests are not executable as written. Test 10 ("a 10-day sleep with a 3-day `IMMORTAL_TTL` leaves every workflow key alive past day 3") can only be an assertion on Redis `TTL` values, not on elapsed time — say so, since the whole point of F2 is that the naive version of this test passes while the feature is broken. Test 5 requires the 60-second lease to be overridable, which §13 does not promise.

### D15 — Nit — §14 (lines 366–387)
Several "decisions to confirm" gate phases that §11 schedules unconditionally: D6 (tenancy prefix) determines the ZSET key design in P3, D7 (log retention) determines §6.2's key set in P1, and D1 (`duration` units) determines the proto in P2. The document does not say which decisions block which phases, so a reader could implement P1–P3 and then have to redo them. One sentence per decision naming its blocking phase would close this.

---

## What works well (for the parent's calibration)

- §1's inventory table with file:line anchors is the single most useful thing in the document; every anchor I checked was accurate (`proto:268`, `proto:343`, `src/service.rs:355-356`, `src/history.rs:44`, `src/history_metadata.rs:334`, `src/timeline.rs`, `src/timer.rs`'s two uncalled `async fn`s, `workflow.rs:76` and `:88`, `src/lib.rs:61`, `src/lib.rs:75`, `src/service.rs:2463` `resurrect`, `:2557` `start_workflow_internal`, `src/grpc.rs:67`).
- §6.1's diagnosis is correct and verifiable from the code: the idempotency key does contain the epoch (`workflow.rs:88-96`), the dedup does key on it (`src/service.rs:1674-1712`), and the `fingerprint` field exists and is unused for comparison — matching `worker-protocol.md` §8.2's own warning. Naming the user-visible consequence (`activity_id` shape, D4) rather than hiding it is the right call.
- §3 (non-goals) and §10 (failure table) remove a lot of guesswork, and §9.3's refusal of a fast path with a stated reason is exactly the kind of decision a fresh reader needs to see justified rather than discovered.
- §4 is a genuinely useful contribution: it turns an implicit determinism contract into a stated one, and ties it to a detection mechanism rather than leaving it as advice.
