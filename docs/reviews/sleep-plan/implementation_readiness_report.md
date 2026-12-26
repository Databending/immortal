# EGM Stage 9 — Implementation Readiness: `docs/sleep-plan.md`

**Target:** `/Users/adam/Documents/databending/immortal/docs/sleep-plan.md`
**Range reviewed:** DetailedRange, lines 169–387 (§7 Protocol changes … §14 Decisions to confirm)
**Reviewers dispatched in parallel:** `egm-implementation-readiness` (Pragmatic Tech Lead), `egm-codebase-details` (Technical Quality Auditor), `egm-style` (Technical Copy Editor)
**Standard:** `implementation-readiness-standard.md` (readiness, codebase details); persona-only (style)

This file collects the three stage 9 reviewer reports verbatim, in the order they returned. Cross-reviewer deduplication and priority ranking are in `consolidated_review_report.md`.

---

# Reviewer: egm-style (Technical Copy Editor, implementation half)

**Context read:** persona `/Users/adam/.claude/plugins/cache/egm/egm/0.1.0/agents/style.md`; target in full; house-voice references `docs/mtls-plan.md` and `docs/worker-protocol.md`; spot-checked `immortal-lib/proto/immortal.proto` (envelope naming convention) and `src/lib.rs` / `src/history.rs` (`IMMORTAL_TTL`).

## Verdict

**Changes requested.** The prose is dry, cited, and largely free of marketing fluff — it matches the house voice of `mtls-plan.md`. The problems are not tone; they are *executability*. Two normative sentences in the implementation half can be read two ways with correctness consequences (§8.3 epoch match, §9.2 in-flight activities). Environment-variable names disagree between the body and §13. Phase end-states and several test descriptions are hedged or unverifiable, and one test as written requires a three-day wall-clock run. §8.6 attributes a change to the wrong subject. Fix the two Blockers and the env-name inconsistency and this half is implementable as written.

Count: 2 Blocker, 17 Major, 17 Nit.

---

## Blockers

### B1 — §8.3, lines 219–220: "the timer's epoch matches" has two readings

> "re-read metadata and **skip unless status is `Sleeping` and the timer's epoch matches** — that is what makes a duplicate claim harmless"

Matches *what*? The metadata epoch at claim time, or the epoch the timer was scheduled under (which the record at line 189 stores)? Because every wake bumps the epoch (§6.1 cites `src/service.rs:2229`), the two readings diverge after the first wake and the wrong one silently disables the duplicate-claim guard. This is the sentence that defines the idempotency of the sweep; it cannot be loose.

Replacement:

> "re-read metadata and skip the timer unless the metadata status is `Sleeping` **and** the timer record's `epoch` equals the metadata's current epoch. Those two conditions are what make a duplicate claim harmless."

### B2 — §9.2, lines 291–292: "attaches to or reuses them" states no rule, and "server-side" names the wrong side

> "Activities still in flight when the abort lands keep running server-side and land in history; the replay attaches to or reuses them through the same dedup path."

Two defects in one sentence. First, activities do not run "server-side" — they run on a worker; the server holds the record. Second, "attaches to or reuses" offers an implementer a choice between two materially different behaviours (await the in-flight run versus return whatever is already stored) with no rule for picking. The replay path's behaviour against an activity that is *started but not completed* is a distinct third case from "cached" and "absent" and is unspecified anywhere in §6.1 or §9.2.

Replacement:

> "An activity still in flight when the abort lands keeps running on its worker and its result still lands in history. On replay, the dedup path (§6.1) sees a position whose activity exists but has no stored output; it must await that run rather than dispatch a second one. That is correct only with §6.1 in place."

(If awaiting is not the intended behaviour, state the intended one — but state one.)

---

## Major

### M1 — §8.1/§8.3/§8.7/§11, lines 194, 203, 218, 261, 319: environment variables are spelled two ways

Body prose uses `IMMORTAL_TIMER_LEASE` (194), `IMMORTAL_MAX_SLEEP` (203, 319), `IMMORTAL_TIMER_TICK` (218, 261). §13 (lines 360–364) defines `IMMORTAL_TIMER_LEASE_SECS`, `IMMORTAL_MAX_SLEEP_SECS`, `IMMORTAL_TIMER_TICK_MS`, `IMMORTAL_SLEEP_TTL_GRACE_SECS`. A reader cannot tell whether these are the same knob or two generations of naming. Use the §13 spellings in every body reference — they carry the unit, which is the reason the suffix exists.

### M2 — §8.3, line 218: "claim up to N due timers"

`N` is never bound. §13 names it. Replace with "claim up to `IMMORTAL_TIMER_BATCH` due timers".

### M3 — §8.3, lines 224–225 vs §8.7, line 261: one alert, two thresholds, one of them hedged

> "an alert (§8.7) for members overdue by **more than a few ticks**"
> "Alert: a timer overdue by more than `IMMORTAL_TIMER_TICK * 20`"

"A few ticks" is a hedged quantity in a normative sentence that already has an exact value twenty lines later. Delete the number from §8.3 and defer: "What *is* needed is the overdue-timer alert in §8.7."

### M4 — §8.7, lines 261–262: "the only symptom" contradicts the line above it

> "a timer overdue by more than `IMMORTAL_TIMER_TICK * 20`, which is the only symptom of a wake that keeps failing."

Line 260 lists "claim-failures" as a metric — a second symptom of exactly that condition. The absolute claim is unprovable and self-contradicting.

Replacement: "...which indicates a wake that is failing repeatedly rather than a wake that is merely late."

### M5 — §8.7, line 260: metrics are named as prose nouns, not as metric series

> "Metrics: sleeping-workflow count, timers scheduled/fired/claim-failures, oldest overdue timer."

`mtls-plan.md` §15 is the house standard here and gives exact series with labels (`immortal_grpc_tls_handshake_failures_total{reason}`). This row leaves an implementer to invent four names and their types.

Replacement:

> - Metrics: `immortal_workflows_sleeping` (gauge), `immortal_timers_scheduled_total`, `immortal_timers_fired_total`, `immortal_timer_claim_failures_total` (counters), `immortal_timer_overdue_seconds_max` (gauge).

### M6 — §8.7, lines 262–263: the new alert variant is unnamed

> "The alerting system's event enum (`src/alerting/mod.rs`) gets one new variant."

`mtls-plan.md` §15 names its variants in a table (`tls_cert_expiring`, `worker_claim_mismatch`). Name this one: "...gets a `timer_overdue` variant carrying the workflow id, timer id, and overdue duration."

### M7 — §8.4, line 232: "the notification sends must move inside the terminal arms"

> "The `Sleep` arm must leave `end_time` as it was, and the notification sends must move inside the terminal arms."

"The notification sends" (which two? `WorkflowCompleted` and `WorkflowResult`, named three lines up) and "the terminal arms" (never enumerated) both require the reader to reconstruct the referent. An implementer could move only `WorkflowCompleted` and leave `WorkflowResult` unconditional, which is precisely the bug §8.5 then has to work around.

Replacement:

> "The `Sleep` arm must leave `end_time` unchanged, and **both** the `WorkflowCompleted` and `WorkflowResult` sends must move out of the unconditional tail at `src/service.rs:503` into each terminal status arm (`Completed`, `Failed`, `Killed`, `TimedOut`)."

Enumerate the real terminal statuses if they differ from that list.

### M8 — §8.6, lines 252–255: the imperative is attached to the wrong actor

> "The sleep path must add: if status is `Sleeping`, `ZREM` every timer member for the workflow, ..."

The change described is a branch in `kill_workflow` (cited at line 251), not in "the sleep path". As written, an implementer searching for "the sleep path" finds §8.2 and §9.1. Also "set the terminal status directly" names no status, and this is the one place in the plan where a status is chosen rather than observed.

Replacement:

> "`kill_workflow` must gain a branch before the owner lookup: if the metadata status is `Sleeping`, `ZREM` every timer member for the workflow, mark its timer records cancelled, append `TimerCanceled`, and set the status to `Killed` directly, without dispatching to a worker."

### M9 — §8.6, line 254: `TimerCanceled` is used here but §3 says it stays unused

Line 254 appends `TimerCanceled`; §3 (line 57) states "`TimerCanceled` stays unused in v1." Both cannot be true. The §3 non-goal is about *workflow-initiated timer cancellation*, not the event. §3 is outside my range, so the fix anchored in range is to say so explicitly at line 254: "append `TimerCanceled` (the event's only v1 producer — §3's non-goal is cancellation *from workflow code*, not the event itself)".

### M10 — §8.4, line 237 vs D5, line 381: "the second" has no stable referent

> §8.4: "Keep the earliest start, or record `first_start_time` separately (D5)."
> D5: "Does the UI want each epoch as a separate run ... or one workflow with a preserved `start_time` (§8.4)? The second is this plan's assumption."

§8.4 offers options {keep earliest start, add `first_start_time`}; D5 offers {runs list, preserved `start_time`}. "The second" therefore points at D5's second option, which corresponds to §8.4's *premise*, not its second option — so §8.4's own choice is still open while D5 claims it is settled. Pick one in §8.4 and have D5 reference it:

> §8.4: "Preserve the earliest `start_time` across the wake: `store` must not overwrite an existing `start_time` with `now`."
> D5: "...or one workflow with the preserved `start_time` of §8.4, which is this plan's assumption?"

### M11 — §8.1, line 189: the timer record mixes unit conventions and leaks a Rust type into a JSON schema

> "value JSON `{ epoch, duration_ms, fire_at, fired_at: Option, created_at }`"

`duration_ms` carries its unit; `fire_at`, `fired_at`, and `created_at` do not — and the ZSET member one line above is scored by `fire_at_ms`. An implementer cannot tell whether these are milliseconds, seconds, or RFC 3339 strings. `fired_at: Option` is Rust, not JSON; in JSON the statement is "null until fired".

Replacement: "value JSON `{ epoch, duration_ms, fire_at_ms, fired_at_ms (null until fired), created_at_ms }`."

### M12 — §13, line 362: the `Meaning` cell is not a statement

> "`IMMORTAL_TIMER_LEASE_SECS` | `60` | Claim lease before another node may retry a wake."

Reads as a noun phrase with a dangling subordinate clause; the actual semantics (how long a claimed member is pushed forward in the ZSET) are absent.

Replacement: "How far forward a claimed timer is re-`ZADD`ed, i.e. how long before another node may retry the wake."

### M13 — §7, line 175: "validates it against the pending timer" specifies no comparison

> "`WorkflowResultV1.sleep` documented as the `timer_id` | It is a bare `string` today; the server validates it against the pending timer."

Two readings: the server checks the id exists, or checks it equals the id of the timer this workflow most recently scheduled. The second is the one that matters for fencing.

Replacement: "...; the server rejects the result unless the value equals a `timer_id` recorded in the workflow's timers hash with `fired_at` unset."

### M14 — §11, lines 315–332: phase end-states are applied inconsistently and two of them are unverifiable

P4, P6, P7 carry an "End state:"; P0, P1, P2, P3, P5, P8 do not. Of the three that exist, one is unverifiable:

> "**P6 — the wake.** ... End state: sleep works end to end."

"Works end to end" names no observable. Every phase in this section should end with a condition a reviewer can check — the §12 tests are right there and are the natural gates.

Replacements:
- P6: "End state: §12 tests 1, 4, 5 and 6 pass."
- P5: add "End state: a sleeping workflow reports `Sleeping` with `end_time` unset, emits only `WorkflowSleeping`, and a concurrent `ExecuteWorkflow` call stays blocked."
- P0–P3, P8: add one-line end states in the same form, or drop the label from P4/P6/P7 and state end-states uniformly in prose. Mixed treatment reads as unfinished.

### M15 — §11, lines 324–325: "correctly marked" is unverifiable filler

> "End state: a workflow can be put to sleep and is correctly marked `Sleeping`, but never wakes."

"Correctly" adds nothing an assertion can test. Replacement: "End state: `Sleep` writes the timer record and ZSET member and sets status `Sleeping`; nothing wakes the workflow yet."

### M16 — §12, line 354: test 10 as written cannot be executed

> "**TTL.** A 10-day sleep with a 3-day `IMMORTAL_TTL` leaves every workflow key alive past day 3."

This describes a three-day test run. The assertion that is actually available is the TTL value on each key immediately after scheduling.

Replacement:

> "**TTL.** With `IMMORTAL_TTL=259200`, schedule a 10-day sleep and assert that `TTL` on every key the workflow owns (metadata, timeline, args and output blobs, activities list, each activity's metadata, blobs and runs, the timers hash) exceeds the remaining sleep. Assert the same after one further metadata write, so a normal write cannot shorten it back to three days."

### M17 — §14 D6, lines 382–384: the scope word is already decided

> "Once the scope word is settled (`tenant` vs `namespace`), the member needs that prefix..."

`mtls-plan.md`'s void notice records decision D3 (2026-12-03): the tenancy axis is **`tenant`**, and `namespace` is reserved for the Kubernetes namespace. D6 presents a settled question as open.

Replacement: "**D6 — tenancy.** `immortal:timers` is global. Per decision D3 (2026-12-03) the scope word is `tenant`, so the ZSET member needs a `tenant` prefix or the sweep needs a per-tenant ZSET — otherwise one tenant's timer backlog delays another's wakes within a batch. Confirm which."

---

## Nits

### N1 — §8.5, lines 246–247: editorial voice

> "...gets a 30-day RPC; that is the honest answer, and `StartWorkflow` is the right call for such workflows."

"The honest answer" and "the right call" are evaluative. Replacement: "...gets a 30-day RPC. `ExecuteWorkflow` imposes no deadline of its own; callers of sleeping workflows should use `StartWorkflow`."

### N2 — lines 179 and 195: "simply"

> "an old worker simply never sends `Sleep`." → "an old worker never sends `Sleep`."
> "the lease simply expires and another node claims it." → "the lease expires and another node claims it."

### N3 — §10, line 305: hedges in a failure-mode label

> "Two nodes somehow wake the same workflow" / "if both got through, epoch fencing discards..."

"Somehow" and "if both got through" are hedges in a table whose job is to be definite.

Replacement — Failure: "Two nodes claim and wake the same timer." Behaviour: "The second `requeue_from_history` finds status `Running`, not `Sleeping`, and skips. If both requeues commit, epoch fencing discards the older run's results."

### N4 — §11, line 315: "leaves the tree green"

CI jargon. Replacement: "Each phase is independently shippable and leaves the test suite passing."

### N5 — §11, line 323: "unit tests against a real Redis" is a contradiction in terms

A test that needs a live Redis is an integration test, and §12 (line 336) says where integration tests live. Replacement: "...plus integration tests against a live Redis beside `tests/http_routes.rs`."

### N6 — §11, line 332: two unnamed deliverables

> "README todo entry ticked, worker-protocol.md updated."

`worker-protocol.md` has the specific places: §4.1 (new `sleep_workflow` action), §8.2 (the idempotency-key shape change from §6.1), §12 (remove the `Sleep` RPC gap row). Name them; "updated" is not a deliverable.

### N7 — §7, line 173: figurative justification, and the envelope relationship is left implicit

> "The SDK must be told *elapsed* vs *pending*; that distinction is the whole replay path."

"Is the whole replay path" is figurative. Also, the row names `SleepResponseVersion` in the heading and `SleepResponseV1` in the body without stating the relationship; the proto's `XxxVersion`-wraps-`XxxV1` convention is real (`immortal.proto:146–499`) but a fresh reader has to infer it.

Replacement: "The SDK branches on *elapsed* vs *pending*; without it there is no replay path. New `SleepResponseVersion` envelope wrapping `SleepResponseV1 { oneof state { Pending pending = 1; Elapsed elapsed = 2; } }`, `Pending { int64 fire_at_ms }`, `Elapsed { int64 fired_at_ms }`."

### N8 — §7, lines 174 and 176: "documented as" names no artifact

"Documented" where — a proto comment, `worker-protocol.md`, or this plan? Replacement for 174: "`RequestSleepOptionsV1.duration`: proto comment states **milliseconds**." Same form for 176.

### N9 — §8.2, lines 201–205: a six-clause arrow chain in prose, where the order is normative

> "Replace the stub with: fence (epoch + owner) → read the timer record → `Elapsed` if ... → `Pending` if ... → otherwise validate duration ..., extend TTLs, write the record, `ZADD`, set `wake_at`, append `TimerScheduled`, and reply `Pending`."

The sequence carries load (TTL extension precedes the record write; the Lua wraps two of the steps), and a single sentence hides which steps are inside the script. Convert to a numbered list of five steps and mark the two that share the Lua script.

### N10 — §8.3, line 215: wordy

> "and there is one place where "put a workflow back on its queue" is defined."

Replacement: "and "put a workflow back on its queue" has one definition."

### N11 — §8.4, line 231: "all three are wrong" makes the reader recount

Name them: "For a sleeping workflow, the `end_time` write, the `WorkflowCompleted` send, and the `WorkflowResult` send are all wrong."

### N12 — §8.5, line 244: "emit that instead" — instead of which send?

Given §8.4 changes both sends, "instead" is now underdetermined. Replacement: "...emit `WorkflowSleeping` on the sleep path in place of `WorkflowCompleted` and `WorkflowResult`, add it to the `ws.rs:114` fan-out, and leave `execute_workflow` blocked across the sleep."

### N13 — §9.1, line 273: the rationale has two readings

> "so sleeps and activities number independently and a sleep's identity does not shift when an activity is added before it."

"Added" when? Within a run (impossible — the counters are per-run) or in a later version of the workflow function (which is a determinism violation regardless, per §4)? As written the clause claims a safety property the plan elsewhere denies.

Replacement: "...so sleeps and activities number independently; adding an activity ahead of a sleep does not renumber the sleep, which keeps `timer_id` stable across the code change."

### N14 — §9.1, line 276: "+" used as a conjunction in prose

> "the same `wait_until_connected` + retry-on-retryable-RPC-error loop `activity()` already uses."

Replacement: "the same `wait_until_connected` and retry-on-retryable-error loop that `activity()` uses."

### N15 — §9.3, line 298: "Revisit with measurements" names no measurement

Replacement: "Revisit if the p50 sleep duration in production falls below the unload-plus-wake cost (D2)." Or drop the clause and let D2 carry it.

### N16 — §12, tests 2, 3, 4, 8 (lines 341–346, 352): missing assertion verb or named error, versus tests 1, 5, 7 which have both

- Test 2 (line 341): "the result survives the wake" → "assert the counter is 1 and that the workflow's returned value equals the activity's pre-sleep output."
- Test 3 (lines 343–344): "fails with the mismatch error" → name it: "fails with the §6.1 nondeterminism error, whose message names the position and both fingerprints, rather than returning the stored output."
- Test 4 (line 346): "assert the wake still happens" → "assert the workflow returns to `Running` within one `IMMORTAL_TIMER_TICK_MS` of the rebuilt sweep's first pass."
- Test 8 (line 352): passive, no assert → "Call `Sleep` with a duration over `IMMORTAL_MAX_SLEEP_SECS`; assert `InvalidArgument` and that no ZSET member or timer record is written."

### N17 — §12, test 7 (lines 350–351) and §13: two small omissions

Test 7 should also assert both responses are `Pending` with the same `fire_at_ms` — that is the half of idempotency the caller observes. And §13 omits `IMMORTAL_TTL`, which test 10 sets and §6.2 depends on; add the row so the table is the single place to read the knobs.

### N18 — §14, line 374: "widening that field from `string`"

Changing a scalar field to a message is not widening. Replacement: "(requires changing that field from a bare `string` to a message)".

### N19 — §14, line 387: "legitimately"

> "Confirm that logs legitimately expire while history does not"

Replacement: "Confirm that logs may expire while history does not, or §6.2 must cover the log keys too."

---

## What is already right (do not "fix")

Noted so a later pass does not undo it: the arrow diagram in §5 and the failure-mode and configuration tables match `mtls-plan.md`'s register exactly. §8.1's lease-on-claim rationale, §8.2's stale-epoch-returns-`Elapsed` justification, §9.1's `std::future::pending()` note, and tests 1, 5, 7 and 9 are all concrete, cited, and unhedged — they are the standard the rest of the range should be edited up to. The direct declaratives ("`Sleeping` is not an end state", "A stale-epoch caller gets `Elapsed`, not an error") are house voice, not bluntness to be softened.

---

# Reviewer: egm-implementation-readiness (Pragmatic Tech Lead)

**Standard:** `/Users/adam/.claude/plugins/cache/egm/egm/0.1.0/resources/document_standards/implementation-readiness-standard.md`
**Review completeness:** complete. Target, standard and persona all read. Every code anchor cited below was opened and verified against the plan's claims.

## Verdict: **FAIL — not implementation-ready**

As the tech lead who has to hand this to an engineer: I would not. The document is an unusually good *design* document — §6.1 and §6.2 correctly identify the two real correctness bugs, the failure-mode table in §10 is honest, and the line anchors are accurate to a degree I rarely see. But it is not an execution plan yet.

It fails the standard on two counts:

1. **Zero-Decision Rule.** §14 is titled "Decisions to confirm before implementation" and contains seven unresolved decisions, at least four of which gate named phases (D1→P2, D3→P2+P7, D5→P5, D6→P3). The standard is explicit that such decisions "must be pre-determined and documented in the plan." Beyond §14, the body silently leaves at least six more design choices to the implementer (B1, B2, B5, B6, B8, M1, M2, M9).
2. **Actionable Steps / Test Plan.** Three load-bearing instructions rest on code facts that are wrong (B1, B3, B4): implemented literally, P0 fails every workflow, P2 ships a proto that cannot express P4's fence, and none of §12's ten tests can be written on the harness §12 names.

Roughly 60% of the phases are executable as written. P0, P1, P5, P6, P8 and §12 are not.

---

## Blockers

### B1 — §6.1 / P0: the fingerprint comparison has nowhere to read from; the cited fact is wrong
**Scope:** §6.1 (lines 140–143), P11/P0 (line 317), §12 test 3 (line 344) · `src/history.rs:119-173`, `src/history_metadata.rs:546,605,671-672,756,792`, `src/grpc.rs:929`, `immortal-worker-lib/src/models/workflow.rs:97,128`

The plan instructs: "Compare the request `fingerprint` against the stored `hash` at that position (`ActivityHistoryMetadata.hash`, already populated from `fingerprint` at `src/grpc.rs:929`)."

That is not what the code does. `grpc.rs:929` populates the **timeline event** `WorkflowTimelineEventV1::ActivityScheduled { hash }`, which is append-only UI data and is never read back. The persisted `ActivityHistory.hash` is populated from the **idempotency key**:

```rust
// src/history.rs:151-156
hash: if idempotency_key == "" {
    Self::hash(&activity_type, &input)
} else {
    idempotency_key
},
```

`fingerprint` is consumed at exactly one site in the whole tree (`grpc.rs:929`) and persisted nowhere. So after P0 drops the epoch from the key, `hash` equals the new epoch-free key and comparing the incoming `fingerprint` against it mismatches on **every single replay** — the plan's own instruction ("Different → fail the run with a nondeterminism error") would fail every workflow that ever resumes.

To execute P0 the implementer must design, unprompted:
- a new persisted field (name, type) on `ActivityHistory` + `ActivityHistoryMetadata`, its `HSET` arg in `ActivityHistoryMetadata::store` (`history_metadata.rs:671`), its parse in the `get_opt` reader (`history_metadata.rs:605`), and both `Into` conversions (`history_metadata.rs:756,792`; `history.rs:871`) — **or** repurpose `hash`, which breaks `ActivityHistoryMetadata::get_by_hash_opt` (`history_metadata.rs:558-572`);
- which fingerprint function is authoritative: the SDK's `blake3(options.input.data)` (`workflow.rs:97`, data only) or `ActivityHistory::hash(activity_type, input)` (`history.rs:120-137`, which also folds in type and sorted metadata). These disagree;
- the behaviour when the stored fingerprint is **absent** (every activity record written before the upgrade): serve the cache, or fail the run? D4 waves at a flag day but does not answer this.

**Guidance:** state the exact field (`ActivityHistoryMetadata.fingerprint: String`), the Redis field name, the three write/read sites, the hash input, and the absent-value policy.

### B2 — §6.1 / P0: epoch-free keys make a failed activity's failure permanent, and the plan never decides this
**Scope:** §6.1 (line 142), P0 (line 317) · `src/service.rs:1758-1813`

The dedup path serves a cached `HistoryStatus::Failed` run exactly as it serves a `Completed` one — it loads the stored failure blob and returns `Status::Failed` to the workflow without dispatching anything. Today the epoch inside the key hides this: `resurrect` and the orphan requeue bump the epoch, get a fresh key, and re-run the failed activity from scratch. Remove the epoch and the cached failure is returned instantly and forever on every subsequent replay.

That is a semantic change to retry behaviour across three paths (sleep wake, `resurrect`, orphan requeue), it is user-visible, and the plan does not mention it. "Equal → serve the cached result" is silent on status, and §12 has no test for it. The implementer has to choose whether a replay re-runs a terminally failed activity or inherits its failure — a design decision, not an implementation detail.

**Guidance:** add an explicit rule to §6.1 (e.g. "a replayed position whose latest run is `Failed` serves the cached failure; re-running a terminally failed activity requires a new workflow run") and a §12 test pinning it.

### B3 — §7 / P2: the proto as specified cannot express the fence §8.2 requires
**Scope:** §7 table (lines 171–178), §5 step 2 (lines 105–107), §8.2 (lines 201–205), P2 (line 321) · `immortal-lib/proto/immortal.proto:264-273,507-508`

`RequestSleepOptionsV1` is:

```protobuf
message RequestSleepOptionsV1 {
  string workflow_id = 1;
  uint64 epoch = 2;
  string idempotency_key = 3;
  uint64 duration = 4;
}
```

§8.2 requires the server to "fence (epoch + owner)" and §5.2 spells out "`owner.instance_id` must be the calling worker's". **The request carries no worker instance id**, and there is no interceptor supplying worker identity (compare `RequestStartActivityOptionsV1`, which also lacks one, and `WorkflowResultV1`, which carries `worker_instance_id` explicitly as field 6). §7's change table lists four changes and this is not one of them, so P2 as scoped ships a proto that P4 cannot implement against.

Second defect in the same area: §7, §8.1, §8.2, §9.1 and §12.7 all speak of `timer_id`, but the field is named `idempotency_key`. The plan never states that `timer_id` travels in `idempotency_key`, nor proposes a rename. An engineer reading §9.1's `timer_id = format!("{}:timer:{}", self.id, seq)` has no instruction about which request field to put it in.

**Guidance:** add `string worker_instance_id = 5;` (and the `timer_id` rename or an explicit mapping note) to the §7 change table, so P2 is complete.

### B4 — §12: the test plan is not executable on the harness it names
**Scope:** §12 (lines 336–354), all phases' "plus tests" clauses · `tests/http_routes.rs`, `src/testing.rs:35-103`, `tests/auth_layer.rs`, `.gitlab-ci.yml:69-77`

"Integration tests go beside `tests/http_routes.rs`, which already stands up the service" is not accurate. That file builds an **axum router only**, via `test_router(unconnected_redis_pool())` — a pool pointed at `redis://127.0.0.1:1` that is designed never to connect. It never starts the tonic `ImmortalServer`, never registers a worker, never runs a workflow function. `testing::redis_pool_from_env()` exists but **no test in the tree calls it**; the only two integration files are `http_routes.rs` and `auth_layer.rs`, both router-level.

Every one of the ten tests needs machinery that does not exist and that no phase owns: a real Redis, a listening gRPC server, a live `immortal-worker-lib` worker with registered workflow/activity types, and the `workflow_queue_thread` / `activity_queue_thread` / `timer_thread` set that only `src/server.rs:187-190` wires up today. On top of that:
- tests 4, 5 and 6 need internal hooks that are not specified at all — "drop the sweep and the service, rebuild from the same Redis", "claim a timer, never `ZREM` it", "force two claims of the same member". None of these is reachable from outside the crate as written;
- P3's "unit tests against a real Redis" gives no gating policy: skip silently when `IMMORTAL_TEST_REDIS_URL` is unset (the `redis_pool_from_env` → `Option` pattern), `#[ignore]`, or hard-fail? CI provides the service, local dev does not;
- test 1 asserts a `Running → Sleeping → Running → Completed` transition sequence with no stated observation mechanism (poll the HTTP history route? subscribe to `Notification`? read Redis directly?), and test 10 asserts "every workflow key alive past day 3" with no stated key enumeration.

**Guidance:** add a phase (P-1 or P0a) that owns the harness, naming the fixture API to build in `src/testing.rs` (e.g. `test_server_with_worker(pool) -> (ImmortalService, Worker, JoinHandles)`), the Redis gating policy, the observation mechanism, and the test hooks tests 4–6 require. Then map each of the ten tests to a phase.

### B5 — §6.2 / P1: the TTL extension is clobbered by the normal write path, and §6.2 explicitly rules out the only fix it names
**Scope:** §6.2 (lines 158–164), §8.2 ordering (lines 201–205), §9.2 (lines 290–292), P1 (lines 319–320), §12 test 10 (line 354) · `src/history.rs:990-1004`, `src/timeline.rs:15-30`, `src/history_metadata.rs:301-308,727-736,916`

`refresh_ttl` hardcodes the global TTL — there is no per-call override:

```rust
// src/history.rs:997
pipe.cmd("EXPIRE").arg(key).arg(immortal_ttl()).ignore();
```

and `WorkflowTimelineEntryVersion::append` hardcodes `expire(..., immortal_ttl())` (`timeline.rs:26-29`). Consequently the plan's own sequence undoes itself in three distinct ways:

(a) **§8.2's ordering is self-defeating.** It extends TTLs, then appends `TimerScheduled` — and that append resets the `:timeline` key straight back to 3 days.

(b) **The sleep completion resets everything.** §5 step 6 → `completed_workflow_inner` → `workflow.store()` → `refresh_ttl(wf_meta, activities_list, args, output)` (`history_metadata.rs:301-308`) fires *after* the extension, dropping the workflow's main key set back to 3 days. A 30-day sleep is then exactly as broken as §6.2 says it is today.

(c) **The worst one: in-flight activities.** §9.2 deliberately allows activities to keep running through the abort and "land in history". Each landing calls `ActivityHistoryMetadata::store` → `refresh_ttl(base, runs_list, input)` (`history_metadata.rs:727-736`), resetting that activity's keys to 3 days *during* the sleep. On wake its cached output is gone — the activity re-runs, which is precisely the double-charge P0 exists to prevent.

§6.2 anticipates the mechanism and rejects it: "`refresh_ttl` already takes an iterator; today's callers only pass the workflow-level subset, which is why this needs its own helper **rather than a flag**." The flag (a per-call TTL, or having `refresh_ttl` consult `wake_at`) is exactly what stops the other callers from clobbering. The implementer must invent the policy.

P1's end state ("tests that a workflow's whole key set expires together") and §12 test 10 both test only the schedule-time extension and would pass while (b) and (c) are broken.

**Guidance:** pick and document one policy — e.g. `refresh_ttl(con, keys, ttl: i64)` with every caller passing `effective_ttl(workflow)`, where `effective_ttl` reads `wake_at` — and write a §12 test that schedules a long sleep, then completes an activity and stores metadata, and asserts the TTL is still long.

### B6 — `wake_at` is used in four places and defined in none
**Scope:** §5 step 3 (line 109), §8.2 (line 203), §8.3 (line 221), P8 (line 332) · `src/history.rs:53-68`, `src/history_metadata.rs:200-282`

"sets `wake_at` on metadata" / "clear `wake_at`" / "`wake_at` in the API listing". There is no `wake_at` anywhere in the tree — I grepped. It does not exist on `WorkflowHistory` (`history.rs:53-68`) or on `WorkflowHistoryMetadata`.

Adding it is a metadata schema change requiring, at minimum: the field and type (`Option<DateTime<Utc>>`?), an `HSET` arg in `WorkflowHistoryMetadata::store` (`history_metadata.rs:238-268`, where `end_time` shows the empty-string-for-None convention), a parse line in the reader (`history_metadata.rs:~150-215`), both `Into` conversions, the behaviour for records written before the upgrade, and the API response shape P8 refers to. None of that is in the plan. Under the Zero-Decision Rule this is a schema the implementer would be designing.

**Guidance:** specify the field, type, Redis field name, None encoding, and the API field, in §8.2 and in P1 or P4.

### B7 — §14: seven unresolved decisions, four of which gate phases
**Scope:** §14 (lines 366–387), P2 (line 321), P3 (line 322), P5 (line 326), P7 (line 330)

The document is honest that these are open, which is why it cannot also be handed to an engineer:

- **D1** (`duration` as `uint64` ms vs `common.Duration`) gates P2's proto and §9.1's conversion.
- **D3** (does `sleep_workflow` carry the `timer_id`, or does the worker keep a map) gates **both** P2's proto shape *and* P7's SDK. §9.2 states the open question inline — "The timer id travels back from the server in the action, or the worker tracks the last pending timer per workflow — D3" — i.e. the phase cannot start.
- **D5** (preserve `start_time` vs add `first_start_time`) gates P5. §8.4 gives the implementer both options in one sentence: "Keep the earliest start, or record `first_start_time` separately (D5)." The second option is another metadata schema change (see B6).
- **D6** (tenancy prefix on `immortal:timers`) gates P3's key layout. Deciding it after P3 ships is a data migration on a ZSET that may hold 90-day timers.

D2, D4 and D7 are confirmations rather than designs and are less severe, though D4 ("Confirm there is no deployment that must keep in-flight workflows across the upgrade") is a release-blocking precondition for P0 that nobody is named as owning.

**Guidance:** resolve D1, D3, D5, D6 into the body before handoff; fold D2/D4/D7 into a pre-flight checklist with an owner.

### B8 — §8.3: the sweep's skip path is undefined, and "no reconciliation needed" leaves a durability hole
**Scope:** §8.3 (lines 218–225), §10 row 7 (line 310), P6 (lines 328–329) · `src/service.rs:2557-2600`

Two gaps in the one paragraph that defines the wake:

(a) **What happens to a claimed-then-skipped timer?** §8.3 says "re-read metadata and **skip unless** status is `Sleeping` and the timer's epoch matches", then describes `ZREM` only on the success path. So for a skipped timer: `ZREM` it (the timer is silently lost forever) or leave the lease to expire (it is re-claimed every 60s forever, permanently firing the §8.7 overdue alert)? Only the "history expired" row of §10 specifies `ZREM`. This is a correctness fork with no stated answer.

(b) **The gap between `ZREM` and the status flip.** §8.3 has the claimer `ZREM` "after the workflow is re-enqueued" — and "re-enqueued" means pushed onto this node's **in-memory** `workflow_queue` (`start_workflow_internal`, `service.rs:2568-2580`). The status only becomes `Running` later, when the dispatcher builds and stores a fresh `WorkflowHistory`. If the node dies in that window, the workflow is `Sleeping` in Redis with no ZSET member and nothing in memory — unrecoverable, because §8.3 explicitly argues "No boot-time reconciliation task is needed: the ZSET is the durable state." The durable state has been deleted before the durable effect was written.

**Guidance:** define the skip disposition explicitly, and either move `ZREM` after a durable status transition (write `Running`/`Waking` to metadata, then `ZREM`) or add the reconciliation pass §8.3 argues against.

---

## Major

### M1 — §9.2 / P7: the worker cannot enqueue a `Sleep` result through the path the plan points at
**Scope:** §9.2 (lines 285–288), §5 step 5 (lines 112–113), P7 (line 330) · `immortal-worker-lib/src/models/worker.rs:191,998-1049,1715-1738`, `models/workflow.rs:252-264`

"a `sleep_workflow(workflow_id)` modelled on `kill_workflow` (`worker.rs:1715`) but enqueueing `WorkflowResultV1 { status: Sleep(timer_id) }` rather than a failure." `kill_workflow` does not enqueue a `WorkflowResultV1` at all — it sends on a channel typed

```rust
// worker.rs:191
pub workflow_sender: UnboundedSender<(String, Result<WfExitValue<OwnedValue>, Error>, u64)>,
```

and `workflow_thread` (`worker.rs:998-1049`) is the only producer of `WorkflowResultV1`, with a two-arm match: `Ok(res)` → `Completed`, `Err(e)` → `Failed`. There is no third outcome. The implementer must choose between:
- adding a `WfExitValue::Sleeping(String)` variant (`workflow.rs:252-264` already has `Cancelled`/`Evicted` precedent) plus a `workflow_thread` arm; or
- widening the channel tuple; or
- calling `enqueue_completion` directly from `sleep_workflow` and bypassing the channel,

and must separately decide who removes the entry from `self.running_workflows` (the channel path does it at `worker.rs:1048`; a bypass must do it itself) and whether the worker's own capacity accounting needs touching.

**Guidance:** name the mechanism, the variant, and the `running_workflows` removal site.

### M2 — §8.1: the ZSET member encoding is self-contradictory and unparseable
**Scope:** §8.1 (lines 186–187), §8.3 (line 221), §8.6 (line 253), §12 tests 6, 7, 9 · `src/timer.rs:34-43`, `src/service.rs:2564-2567`

§8.1 says member = `{workflow_id}:{timer_id}`; §5.1/§9.1 say `timer_id` = `{workflow_id}:timer:{sleep_seq}`. Composed, a member reads `wf-abc:wf-abc:timer:0` — the workflow id appears twice. (The existing dead `schedule_timer` at `timer.rs:40` made the same composition when `timer_id` was presumably bare.)

Worse, the sweep must recover *both* `workflow_id` and `timer_id` from the member to read metadata and mark `fired_at`, and §8.6 must enumerate "every timer member for the workflow". Workflow ids are **client-supplied arbitrary strings** — `start_workflow_internal` only defaults to a UUID when absent (`service.rs:2564-2567`) — so they may contain `:` and any split rule is ambiguous. The plan specifies no encoding, no parse, and no prefix-scan rule for §8.6.

**Guidance:** fix the composition (member = `timer_id` alone, since it already embeds the workflow id) and state the parse explicitly, or make the member opaque (`{uuid}`) with the pair stored in the hash. Also state how §8.6 enumerates a workflow's members (HKEYS the per-workflow timers hash, not a ZSET scan).

### M3 — §8.5 / P5: the worker re-attach path will resurrect a sleeping workflow as running
**Scope:** §8.4 (lines 227–237), §8.5 (lines 239–247), P5 (lines 326–327) · `src/grpc.rs:588-604`, `docs/worker-protocol.md:100-105`

`register_worker`'s re-attach loop special-cases exactly one status:

```rust
// src/grpc.rs:593-603
if matches!(wf.status, HistoryStatus::Completed) {        // IGNORE
} else if running_workflow.epoch != wf.epoch {
    let _ = self.kill_workflow(&running_workflow.workflow_id).await;
} else {
    // FINAL ADD WF BACK TO RUNNING WORKFLOWS
    guard.insert(running_workflow.workflow_id, Box::new((worker_instance_id.clone(), RunningProperties { ... kill_state: KillState::Healthy, ... })));
}
```

A worker that reconnects while one of its workflows is `Sleeping` still reports it in `running_workflows` (the worker-side entry is removed on the sleep path, but a worker that *crashed* before the sleep landed, or reconnects within the same process lifetime, will not have). Epoch still matches, status is not `Completed` → the sleeping workflow is re-inserted as `Healthy` running, consuming a worker capacity slot for the duration of the sleep (defeating §2.2) and creating a second claimant that the sweep's status check cannot see. P5 never touches this path, and `docs/worker-protocol.md` §3.2's table still documents "Epoch matches, not completed ⇒ re-insert into `running_workflows`".

**Guidance:** add a `Sleeping` arm to `grpc.rs:593` (send `kill_workflow` and ignore, or ignore silently) to P5's step list, and a row to the worker-protocol table in P8.

### M4 — §8.3: a claiming node with no worker on the workflow's task queue strands the wake
**Scope:** §8.3 (lines 218–225), §2 properties 1 and 5 (lines 43–50), §10 (lines 302–312) · `src/service.rs:2256-2279,2568-2600`

`requeue_from_history` → `start_workflow_internal` pushes onto **this process's** in-memory `workflow_queue`. The dispatcher then filters workers by `w.task_queue == queue_name` and, finding none, requeues and spins (`service.rs:2270-2279`) — forever, on a node that has no worker for that queue, after the ZSET member has already been `ZREM`'d. In the HA deployment the plan explicitly targets (§2.1 "the death of the node that scheduled the timer", §2.5 "Exactly one server node claims"), the claiming node having no matching worker is the *common* case, not an edge case. §10 has no row for it.

**Guidance:** add a rule to §8.3 — reject the claim (re-`ZADD` at `now + tick`) unless `self.workers` holds a worker for the workflow's `task_queue` — and a §10 row, plus a §12 test.

### M5 — §8.7 / P8: "one new variant" materially understates the alerting change
**Scope:** §8.7 (lines 261–263), P8 (line 332) · `src/alerting/mod.rs:29,33,39,45,79-122,418,460`

The alerting module is single-rule by construction. A timer-overdue alert needs all of:
- a variant on `AlertEventKind` (line 33, currently `ActivityTimedOut` only);
- a variant on `AlertResource` (line 45) **plus** the arm in `fingerprint()`'s exhaustive match (lines 112-118) — and a decision about what the dedup identity of an overdue timer is;
- a new rule-key constant beside `ACTIVITY_TIMEOUT_RULE_KEY` (line 29);
- a new `AlertSource` (line 39 has only `Watchdog`; the timer sweep is not the watchdog);
- a constructor in the shape of `AlertEventV1::activity_timed_out` (line 79), including the `summary` wording and `attributes` keys;
- a refactor of `apply_event`, which hardcodes **both** the rule key and the severity for every event (`.arg(ACTIVITY_TIMEOUT_RULE_KEY)` at line 460, `AlertSeverity::Critical` at line 418) — and `AlertSeverity` has only `Critical` (line 55).

Severity, rule key, source, resource shape and dedup identity are five design choices the plan leaves open.

**Guidance:** enumerate the variants, the rule key string, the severity, and the `apply_event` change in P8, or split alerting into its own phase.

### M6 — §8.7 / P8: the metrics have no mechanism, names or exposure path
**Scope:** §8.7 (line 260), P8 (line 332) · `src/metrics.rs`, `src/alerting/mod.rs:167-189`

"Metrics: sleeping-workflow count, timers scheduled/fired/claim-failures, oldest overdue timer." There is no metrics framework in this tree: `src/metrics.rs` contains only `IdentifiableMetrics` (a cpu/mem sampler payload), and the sole counter precedent is the bespoke `AlertingMetrics` / `AlertingMetricsSnapshot` atomic-struct-plus-route pattern (`alerting/mod.rs:167-189`). The plan gives no struct, no field names, no types, no owner, and no exposure endpoint — and "oldest overdue timer" is a gauge that requires a `ZRANGE ... WITHSCORES LIMIT 0 1` somewhere on a schedule that is also unspecified.

**Guidance:** specify a `TimerMetrics` struct in the `AlertingMetrics` shape with exact field names, where it lives, and which route exposes it — or cut the item from P8 and file it separately.

### M7 — §11: P4–P6 have no test vehicle before P7, and §12 is not mapped to phases
**Scope:** §11 (lines 315–332), §12 (lines 336–354)

§11 opens "Each phase is independently shippable and leaves the tree green", but P4's end state is "a workflow can be put to sleep and is correctly marked `Sleeping`" — which requires a caller of the `Sleep` RPC. The only caller arrives in P7 (§9.1). Same for P5 ("the new notification, the `execute_workflow` fix") and P6 ("End state: sleep works end to end" — end to end *with what client?*). Either reorder (SDK before the wake) or name the vehicle (a hand-written tonic client in the B4 harness).

Separately, of §12's ten tests only test 2 is tied to a phase ("This is the test that would fail today, before P0"). An engineer cannot tell which tests gate which checkpoint, and a reviewer cannot tell when a phase is done.

**Guidance:** add a test-id column to §11, or a phase column to §12.

### M8 — §11 P2: "regenerate, no behaviour change" is not achievable
**Scope:** P2 (line 321), §7 (line 173) · `immortal-lib/proto/immortal.proto:507-508`, `src/grpc.rs:67-72`

Changing `rpc Sleep`'s response from `google.protobuf.Empty` to `SleepResponseVersion` breaks the signature of the existing stub:

```rust
// src/grpc.rs:67-72
async fn sleep(&self, _request: Request<RequestSleepOptionsVersion>) -> Result<Response<()>, Status> {
    Ok(Response::new(()))
}
```

so P2 cannot be "no behaviour change" — it must decide what the still-stubbed RPC returns to keep the tree compiling and green (`Elapsed { fired_at_ms: 0 }`? `Status::unimplemented`?). The SDK side also won't compile against the new type if P7 is far away.

Two further §7 gaps: it gives `SleepResponseV1`'s shape but never the `SleepResponseVersion` wrapper's definition; and this proto is inconsistent about the wrapper's field name (`oneof version { RequestSleepOptionsV1 V1 = 1; }` at line 265 vs `oneof version { CallResultV1 v1 = 1; }` at line 161), which changes the generated Rust path the implementer writes against.

**Guidance:** state the stub's P2 return value and give the wrapper message verbatim with the field casing.

### M9 — §8.6: "set the terminal status directly" does not name a status, and no status fits
**Scope:** §8.6 (lines 251–255), §12 test 9 (line 353), P8 (line 332) · `src/history.rs:38-45`, `src/service.rs:443-458,959-1009`, `src/history_metadata.rs:329-336`, `src/lua/get_all_workflows.lua`

`history::Status` is `Running | Completed | Failed | Orphaned | Sleeping` — there is no cancelled/killed state. Today `kill_workflow` writes **no status at all** (`service.rs:959-1009`); it sends `KillWorkflow` and relies on the worker returning `Cancelled`, which `completed_workflow_inner` maps to `Failed` with a serialized cancellation payload (`service.rs:443-458`). So "set the terminal status directly" leaves open: which status, what `output` blob and message, whether `end_time` is set, which `Notification` fires, and whether `execute_workflow` callers blocked per §8.5 are released. If the answer is a new variant, the status strings at `history_metadata.rs:329-336` and `src/lua/get_all_workflows.lua` change too, which the plan does not mention.

§12 test 9 asserts only "the ZSET member is gone and the workflow never wakes" — so the test cannot pin the choice either.

**Guidance:** name the status, the output payload, the `end_time` behaviour and the notification in §8.6, and strengthen test 9 to assert them.

### M10 — §9.2 / §10: the in-flight-activity claim is unspecified for the case that matters
**Scope:** §9.2 (lines 290–292), §10 (lines 302–312) · `src/service.rs:1815-1890`

"Activities still in flight when the abort lands keep running server-side and land in history; the replay attaches to or reuses them through the same dedup path." That holds only if the run reaches `Completed` or `Failed` before the wake. If the latest run is still `Running` at wake time — the worker died during the 30-day sleep, or the activity simply never reported — the dedup path's `Running` arm takes over: not present in `running_activities`, so it falls to `else if let Some(owner) = &latest_run.owner`, which **re-inserts the activity into `running_activities` with a 30-second timeout pointing at a worker instance that has been gone for a month** (`service.rs:1830-1870`), or else requeues it indefinitely (`service.rs:1873-1890`). Combined with B5(c), the activity's input blob may also have expired, so a forced retry cannot find its arguments.

Neither §9.2 nor §10 states the intended behaviour.

**Guidance:** add a §10 row and a §8.3 rule — e.g. at wake, any activity whose latest run is `Running` with a dead owner is marked `Failed`/stale and re-run as a new run under the existing `activity_id` — and a §12 test.

---

## Nits

- **N1 — §6.1 / §4: type divergence is not detected.** The key contains `activity_type`, so a workflow that issues a *different activity type* at a replayed position produces a brand-new key and silently runs a new activity, leaving the old output orphaned. §4's promise that nondeterminism "fails loudly at the first divergence" holds only for input divergence at the same type and seq. One clarifying sentence in §6.1.
- **N2 — §13 names don't match the prose, and the read path is unspecified.** §13 lists `IMMORTAL_TIMER_TICK_MS`, `IMMORTAL_TIMER_LEASE_SECS`, `IMMORTAL_MAX_SLEEP_SECS`, `IMMORTAL_SLEEP_TTL_GRACE_SECS`; §6.2, §8.1, §8.3 and §8.7 use `IMMORTAL_TIMER_TICK`, `IMMORTAL_TIMER_LEASE`, `IMMORTAL_MAX_SLEEP`, `IMMORTAL_SLEEP_TTL_GRACE`. Also unspecified: where they are read (the house style is the `immortal_ttl()` `OnceLock` at `src/lib.rs:54-68`), behaviour on an unparseable value, whether `IMMORTAL_TIMER_BATCH` is the "up to N" of §8.3, and the fact that §8.7's threshold `IMMORTAL_TIMER_TICK * 20` is a magic number absent from §13.
- **N3 — §9.1's sleep counter needs a struct field and a constructor edit.** `next_sleep_seq` requires a `sleep_seq: u32` on `WfContext` (`workflow.rs:39-54`) initialised at its single construction site (`workflow.rs:312-320`, where `activity_seq: 0` is set). The plan mentions the counter but neither the field nor the constructor. `WfContext` also derives `Clone`, so state whether a cloned context shares or copies the counter.
- **N4 — §9.1 is a breaking SDK API change that P7 doesn't flag.** `sleep(&mut self, options: ActivityOptions)` → `sleep(&mut self, duration: Duration)` (`workflow.rs:76-82`). §7's "a mixed-version fleet keeps working" covers the wire only; user code that calls today's no-op `sleep(ActivityOptions)` stops compiling. Worth a line in P7's end state and a changelog note.
- **N5 — §6.2's key list should name the helpers.** The whole point of `extend_workflow_ttl` is exhaustiveness, so enumerate: `workflow_meta_key`, `workflow_activities_list_key`, `workflow_args_key`, `workflow_output_key`, the `{WORKFLOW_BASE_REDIS_KEY}:{id}:timeline` key, `activity_base_key`, `activity_runs_list_key`, `activity_input_key`, each run's output `BlobRef::path`, and the new `:timers` hash — plus the function signature and error type. Note also that `ActivityHistoryMetadata::store` today never refreshes a *run's output blob* (`history_metadata.rs:727-736` covers base, runs list and input only), so the new helper is the only place that key ever gets extended; say so, since it reads like an oversight otherwise.
- **N6 — two line anchors are off.** §1's table cites `src/timeline.rs:121-135` for all three timer events, but `TimerCanceled` is at `timeline.rs:148`. §7 cites `immortal.proto:271` for `duration`, which is line 272 (271 is `idempotency_key`). Everything else I spot-checked is accurate — `grpc.rs:67,749,929`; `service.rs:328,337,355,503,959,1674-1700,2229,2503-2550`; `lib.rs:61,75`; `ws.rs:114`; `history.rs:44,71`; `history_metadata.rs:300-308,334`; `workflow.rs:71,76,88`; `worker.rs:651,1715`; `alerting/mod.rs:111` — which is exactly why the two misses are worth fixing.
- **N7 — the new `immortal:history:workflow:{id}:timers` key lands in a `KEYS` scan.** `History::sync_workflow_index` does `KEYS immortal:history:workflow:*` and strips the prefix to derive workflow ids (`history.rs:327-335`), so `{id}:timers` will be read as a workflow id. Harmless today (the result is only used for a membership check before index removal) and there is existing precedent for suffixed sub-keys, but worth one sentence in §8.1 so the next reader doesn't have to re-derive that it's safe.

---

## What is already good

Worth preserving verbatim through the rewrite: §6.1 and §6.2 are correct, specific diagnoses of real bugs with accurate code anchors — the epoch-in-the-key problem and the TTL ceiling are exactly right, and the "latent today, normal path tomorrow" framing is the right argument for P0's priority. §10's failure table is the most complete part of the document. The phase decomposition's *shape* (correctness prerequisites first, proto second, storage, RPC, completion, wake, SDK, surfaces) is the right decomposition — it is the contents of each phase, not the partition, that is underspecified. And the density of file:line anchors throughout is what made this review possible to do precisely; keep it.

## What would clear the verdict

1. Resolve D1, D3, D5, D6 into the body (B7).
2. Fix the three factual errors that make phases unexecutable: the fingerprint storage (B1), the missing `worker_instance_id` in the proto (B3), and the test-harness claim (B4) — the last needs a new harness phase.
3. Specify the four missing schemas/policies: the fingerprint field (B1), `wake_at` (B6), the TTL policy that survives later writes (B5), and the sweep's skip/ZREM ordering (B8).
4. Decide the behavioural forks: cached failures on replay (B2), the `sleep_workflow` enqueue mechanism (M1), the kill-while-sleeping terminal status (M9), the re-attach arm (M3), and the no-local-worker claim (M4).
5. Map §12's tests to phases and scope M5/M6 properly or defer them out of P8.

With those, I would take this plan.

---

# Reviewer: egm-codebase-details (Technical Quality Auditor)

**Standard:** `/Users/adam/.claude/plugins/cache/egm/egm/0.1.0/resources/document_standards/implementation-readiness-standard.md`
**Files read:** target document (full), the standard, and `immortal-lib/proto/immortal.proto`, `src/timer.rs`, `src/grpc.rs`, `src/service.rs`, `src/history.rs`, `src/history_metadata.rs`, `src/timeline.rs`, `src/lib.rs`, `src/server.rs`, `src/alerting/mod.rs`, `src/ws.rs`, `src/cron.rs`, `src/log_archiver.rs`, `src/testing.rs`, `tests/http_routes.rs`, `immortal-worker-lib/src/models/workflow.rs`, `immortal-worker-lib/src/models/worker.rs`, `Cargo.toml`, `docker-compose.yml`, `README.md`. No required file was unreadable; this is a complete review.

## Verdict: FAIL

The range does not meet the Implementation Readiness Standard. The citation hit rate is high (37 of 45 checked claims are accurate to the line), and the document is unusually well grounded for a plan of this size — but five of the inaccurate claims are load-bearing, not cosmetic:

1. §6.1's fingerprint source does not exist in the code the plan cites (`grpc.rs:929` writes the *timeline* entry, not `ActivityHistoryMetadata.hash`; that field is the idempotency key). P0, §10's nondeterminism row and §12 test 3 all rest on a field that is never persisted.
2. The `Sleep` RPC cannot perform the owner fence §8.2 mandates: `RequestSleepOptionsV1` carries no worker instance id, and §7's protocol table does not add one. The same message also has no `timer_id` field, and §7 never says `idempotency_key` is the carrier.
3. §6.2's TTL extension is silently reverted by the very next step of the sleep path, because `refresh_ttl` hardcodes `immortal_ttl()` and every `store`/timeline `append` calls it.
4. §8.3's wake is not durable: `start_workflow_internal` only pushes onto an in-memory queue, so `ZREM`-after-requeue discards the timer before the workflow has actually been handed to a worker.
5. The plan never touches `register_worker`'s reconciliation loop (`src/grpc.rs:588-643`), which branches on history status and will re-adopt or kill a `Sleeping` workflow.

Separately, §12's premise about the test harness is wrong, which means the Test Plan requirement is unsatisfiable as written, and §13's variable names do not match the names §8 uses.

## Citation table

| # | § / line | Citation as written | Actual code | Result |
| --- | --- | --- | --- | --- |
| 1 | §7 L174 | `immortal.proto:271` = `RequestSleepOptionsV1.duration`, a bare `uint64` | Line 271 is `string idempotency_key = 3;`. `uint64 duration = 4;` is line **272** | **FAIL** (off by one) |
| 2 | §7 L173 | `rpc Sleep` returns `google.protobuf.Empty` | proto:507-508 | PASS |
| 3 | §7 L175 | `WorkflowResultV1.sleep` is a bare `string` | proto:171 `string sleep = 8;` | PASS |
| 4 | §7 L176 | `sleep_workflow` is a bare `string`, same shape as `kill_workflow` | proto:337 and 343 | PASS |
| 5 | §8.1 L187 | `immortal:timers` ZSET, member `{workflow_id}:{timer_id}`, score `fire_at_ms`, "Exists already" | `timer.rs:27, 40, 41` | PASS |
| 6 | §8.1 L193 | `claim_due_timers` is delete-on-claim | `timer.rs:13-15` (`ZREM` per member inside Lua) | PASS |
| 7 | §8.1 L196 | `now` comes from the caller today | `timer.rs:5` (`ARGV[1]`), `:22`, `:28` | PASS |
| 8 | §8.1 L188 | `immortal:history:workflow:{id}:timers` is "under the workflow's key prefix" | `history.rs:226-228` | PASS (but contradicts §6.2's key list — see F7) |
| 9 | §1 L28 | `src/timer.rs` = "two private `async fn`s, dead code, no caller" | Confirmed; no references outside `timer.rs` | PASS |
| 10 | §8.2 L199 | `src/grpc.rs:67` is the `Sleep` stub returning `Ok(())` | `grpc.rs:67-72` | PASS |
| 11 | §8.3 L212 | `src/service.rs:2503-2550` is `resurrect`'s rehydrate-and-requeue body | `service.rs:2503-2551` | PASS |
| 12 | §8.3 L214 | `start_workflow_internal` is the requeue call | `service.rs:2557-2589` — **enqueues in memory only**, no persistence | PASS (but see F4) |
| 13 | §8.3 L217 | new thread "started from `main` beside `watchdog` and the queue threads" | `server.rs:186-190` | PASS |
| 14 | §8.4 L229 | `src/service.rs:328` sets `end_time = Some(now)` before inspecting status | `service.rs:328` exactly | PASS |
| 15 | §8.4 L230 | `WorkflowCompleted` sent unconditionally at `src/service.rs:503` | `service.rs:500-504` | PASS (incomplete — see F8) |
| 16 | §8.4 L230 | "followed by `WorkflowResult`" | `service.rs:528-536` | PASS |
| 17 | §8.4 L236 | dispatcher builds `WorkflowHistory::new` (`src/history.rs:71`) with `start_time = now`, `store` HSETs it | `history.rs:71`, `:89`; `service.rs:2336-2352`; `history_metadata.rs:247-248` | PASS |
| 18 | §8.5 L241 | `execute_workflow` at `src/grpc.rs:749` returns on first `Notification::WorkflowResult` for its id | `grpc.rs:749`, match at 766 | PASS |
| 19 | §8.5 L242 | its status match ends in `_ => None` | `grpc.rs:791` | PASS |
| 20 | §8.5 L243 | `crate::Notification` at `src/lib.rs:75` | `lib.rs:75` exactly; proposed variant shape matches existing arms | PASS |
| 21 | §8.5 L244 | `ws.rs:114` fan-out | `ws.rs:112-125`; exhaustive match, so a new variant is a compile error | PASS |
| 22 | §8.6 L251 | `kill_workflow` at `src/service.rs:959` requires `workflow.owner`, sends `KillWorkflow` | `service.rs:959`, owner guard 964, send 991-1002 | PASS |
| 23 | §8.6 L252 | kill is a no-op for a sleeping workflow | Worker-side logs `COULD NOT FIND WORKFLOW` and does nothing (`worker.rs:1735-1737`) | PASS (incomplete — F5, F6) |
| 24 | §8.7 L259 | `TimerScheduled`/`TimerFired`/`TimerCanceled` "all three already defined" | `timeline.rs:123-128`, `130-132`, `148-151` | PASS |
| 25 | §1 L27 | those events at `src/timeline.rs:121-135` | 121-135 covers only two; `TimerCanceled` is at **148-151** | **FAIL** |
| 26 | §8.7 L262 | "the event enum gets one new variant" | Needs `AlertEventKind` + `AlertResource` + a rule key + a `fingerprint()` arm + rule-key selection in `apply_event` | **FAIL** (understated) |
| 27 | §9.1 L270 | `workflow.rs:76` sleep stub takes `ActivityOptions`, returns `Ok(())` | `workflow.rs:76-82` | PASS |
| 28 | §9.1 L274 | `activity_seq` counter at `workflow.rs:71` | `next_activity_seq` 71-75; field at 46 | PASS |
| 29 | §9.1 L276 | reuse `activity()`'s `wait_until_connected` + retryable-RPC retry loop | `workflow.rs:57-70`, `133-178` | PASS |
| 30 | §9.2 L285 | `worker.rs:651` is the `KillWorkflow` arm | `worker.rs:650-654` | PASS |
| 31 | §9.2 L286 | `worker.rs:1715` `kill_workflow` to model on | `worker.rs:1715-1738` | PASS (see F3) |
| 32 | §9.2 L287 | "enqueueing `WorkflowResultV1 { status: Sleep(timer_id) }`" modelled on it | That channel carries `Result<WfExitValue, Error>`; `workflow_thread` maps `Ok→Completed`/`Err→Failed` only | **FAIL** (mechanism does not exist) |
| 33 | §10 L305 | "Second requeue finds status `Running`, not `Sleeping`, and skips" | Status flips to `Running` only at `add_workflow` (`service.rs:2350`); `start_workflow_internal` writes nothing | **FAIL** |
| 34 | §10 L306 | late `Sleep` result discarded on epoch mismatch at `src/service.rs:337` | exact | PASS |
| 35 | §10 L307 | lost `sleep_workflow` resolved by the orphan path | `Orphaned` is set only when a worker's stream ends (`grpc.rs:723-735`) | **FAIL** |
| 36 | §12 L336 | "Integration tests go beside `tests/http_routes.rs`, which already stands up the service" | That file builds only the axum router over `unconnected_redis_pool()` | **FAIL** |
| 37 | §14 D4 L377 | `activity_id` is user-visible in alert fingerprints (`alerting/mod.rs:111`) | `fingerprint()` 111-122 composes `{workflow_id}:{activity_id}` | PASS |
| 38 | §14 D5 L380 | "mirroring `ActivityRun`" | `history.rs:190-200` | PASS |
| 39 | §14 D6 L382 | `immortal:timers` is global | `timer.rs:27` | PASS |
| 40 | §14 D7 L385 | logs/archives expire separately from history | `history.rs:288`; `log_archiver.rs:102-104` | PASS |
| 41 | §6.2 L162 | `src/history_metadata.rs:300-308` = today's workflow-level `refresh_ttl` call | The call is `301-308`; 300 is its comment | PASS (trivially off) |
| 42 | §6.2 L151 | `immortal_ttl()` defaults to 259 200 s at `src/lib.rs:61` | `lib.rs:61-68` | PASS |
| 43 | §6.2 L160 | "`refresh_ttl` already takes an iterator" | `history.rs:990-1004` — iterator of keys, **no ttl parameter** | PASS but misleading (F2) |
| 44 | §6.1 L126 | activity key format at `workflow.rs:88` | builds `{id}:{epoch}:{activity_type}:{seq}` into `idempotency_key` | PASS |
| 45 | §6.1 L128 | dispatcher dedups by that key as `activity_id` at `service.rs:1674-1700` | exact | PASS |
| 46 | §6.1 L129 | every resume bumps the epoch, `service.rs:2229` | exact | PASS |
| 47 | §6.1 L141 | `ActivityHistoryMetadata.hash` "already populated from `fingerprint` at `src/grpc.rs:929`" | `grpc.rs:929` sets the **timeline** event's hash. The metadata `hash` is the idempotency key (`history.rs:152-156`), always set by the SDK (`workflow.rs:127`). `fingerprint` is never persisted | **FAIL** (load-bearing) |

## Findings

### F1 — Blocker — §6.1 (L141) / §10 (L311) / §12 item 3 / §14 D4: the fingerprint the plan compares against is not stored
`ActivityHistoryMetadata.hash` is **the idempotency key**, not the input fingerprint. `ActivityHistory::new` (`src/history.rs:152-156`) sets `hash: if idempotency_key == "" { Self::hash(&activity_type, &input) } else { idempotency_key }`, and `WfContext::activity` always populates `idempotency_key` (`workflow.rs:127`). The `fingerprint` field (`immortal.proto:223`, set at `workflow.rs:128`) is read on the server in exactly one place — `src/grpc.rs:929` — where it goes into the *timeline* `ActivityScheduled` event, a write-only LPUSH. Nothing persists it on the activity record.

Consequences: P0's comparison cannot be implemented as described; §10's nondeterminism row and §12 test 3 are unimplementable; D4 understates the change. The plan must specify a new persisted field (`ActivityHistoryMetadata.fingerprint`, HSET around `history_metadata.rs:671-672`, parse around `:605`), plus the migration story for activities already in Redis without it.

Relevant reuse note: after §6.1 drops the epoch, `hash` becomes `{workflow_id}:{activity_type}:{seq}`. The only consumer of hash-as-identity, `ActivityHistoryMetadata::get_by_hash_opt` (`history_metadata.rs:558-569`), has **no callers** anywhere in the tree, so repurposing `hash` is cheap — but the plan should say so rather than leaving the implementer to discover it.

### F2 — Blocker — §6.2 (L158-164) and §8.2 (L203): the TTL extension is erased by the next write, and `refresh_ttl` cannot express a custom TTL
Two distinct problems the plan's framing hides:

- `refresh_ttl` (`src/history.rs:990-1004`) takes an iterator of keys and **no TTL**: every key is `EXPIRE`d to `immortal_ttl()`. Blobs are the same (`set_blob_raw`, `history.rs:977`), as is timeline append (`timeline.rs:25-30`). So `extend_workflow_ttl(workflow_id, ttl)` requires either a signature change to `refresh_ttl` (and every call site) or a new primitive. §6.2's sentence implies the only gap is the key set. The implementer is left to choose the API — a Zero-Decision Rule violation.
- More serious: **the extension is immediately clobbered**. `WorkflowHistoryMetadata::store` ends with `refresh_ttl(…)` at `history_metadata.rs:301-308`. §8.2's ordering is "extend TTLs, write the record, ZADD, set `wake_at`, append `TimerScheduled`" — the `TimerScheduled` append alone re-`EXPIRE`s the timeline key to 3 days, and the very next step of the sleep path, `completed_workflow_inner`'s `workflow.store(&mut con, false)` (`src/service.rs:505`), re-`EXPIRE`s metadata + args + output + activities list to 3 days. Any late activity completion during the sleep does the same. A 30-day sleep over a 3-day TTL therefore still loses its history.

### F3 — Blocker — §8.2 (L201) / §5 step 2: the `Sleep` request cannot be fenced on owner, and carries no `timer_id`
`RequestSleepOptionsV1` is `{ workflow_id = 1, epoch = 2, idempotency_key = 3, duration = 4 }` (`immortal.proto:268-273`). Therefore "`owner.instance_id` must be the calling worker's" is not implementable: there is no worker/instance identifier on the message, and a unary RPC carries no worker identity. §7's table does not add this field and claims "no existing message changes shape" — true only if the owner fence is dropped. And the `timer_id` the SDK derives has no field to travel in; presumably `idempotency_key`, but the plan never says so.

Note the server-side half of the owner fence *is* viable: `owner` is refreshed on every dispatch (`history_metadata.rs:451-462` → `store` at `:275-279`, called from `add_workflow` at `history.rs:397-400`). The missing piece is purely the request field.

### F4 — Blocker — §8.3 (L220-221): `ZREM` after `requeue_from_history` drops a durable timer for an in-memory promise
`start_workflow_internal` (`src/service.rs:2557-2589`) only pushes onto the in-process `workflow_queue` and notifies; it writes nothing to Redis. The dispatcher may then find no eligible worker and leave the item in that in-memory queue indefinitely (`service.rs:2270-2281`). If the node restarts at that point, the queue entry is lost, the ZSET member has already been `ZREM`'d, and the workflow is stranded in `Sleeping` forever — Property 1 ("Durable") fails on the ordinary "no worker with capacity right now" path.

The plan must define the claim/commit boundary: keep the lease and only `ZREM` once the dispatcher has persisted the new epoch (`add_workflow`), or make `requeue_from_history` write status/epoch durably before returning.

### F5 — Blocker — §8.4/§8.5/§8.6: `register_worker`'s reconciliation is never mentioned and mishandles `Sleeping`
`src/grpc.rs:588-643` iterates the workflows a reconnecting worker reports as running and branches on persisted status: `Completed` → ignore; epoch mismatch → `kill_workflow`; **everything else** → re-insert into `self.running_workflows` as `KillState::Healthy`; metadata absent → `kill_workflow`. `Sleeping` falls into the "re-adopt as running" branch (epochs match across a sleep, since the bump happens only at wake). A worker that reconnects mid-sleep therefore silently re-adopts a sleeping workflow into the server's running map, contradicting Property 2 (capacity-free) and defeating §8.3's claim-safety reasoning.

This status check is the single place in the tree that enumerates "is this workflow still live", and the plan never cites it.

### F6 — Blocker — §8.6 (L253-255) × §8.5: killing a sleeping workflow has no defined terminal state and strands `execute_workflow`
`ImmortalService::kill_workflow` (`service.rs:959-1009`) **never writes a status**. The status only becomes `Failed` because the worker returns `Err(cancelled_err)` through `completed_workflow_inner`. "Set the terminal status directly" therefore requires the plan to name the status, the `end_time`, the output blob and the notifications; `crate::history::Status` has no `Cancelled` variant (`history.rs:39-45`). And §8.5 makes `execute_workflow` block across the sleep waiting for `Notification::WorkflowResult`; the kill path bypasses `completed_workflow_inner` (`service.rs:528-536`), so the client's RPC hangs forever.

Also, `kill_workflow` is reachable from three places — `src/api/v1/server.rs:192-198` (`DELETE /workflow/kill/{id}`) and `grpc.rs:597`/`:640` — so the change must be stated inside `ImmortalService::kill_workflow`, not at one call site. The `grpc.rs` callers are the F5 reconciliation loop, which would then **cancel sleeping workflows on a worker reconnect**. That must be prevented explicitly.

### F7 — Major — §6.2 (L158-162): the "every key a workflow owns" list is incomplete, and `delete_history` already enumerates the right set
The authoritative enumeration already exists: `History::delete_history` (`src/history.rs:262-316`). Factor *that* into a shared `workflow_key_set(con, workflow_id) -> Vec<String>` used by both, instead of specifying a new list. §6.2's list is missing four keys `delete_history` knows about, plus one `delete_history` itself misses:

- `workflow_status_blob_key` — `…:{id}:status` (`history.rs:1095-1097`, deleted at `:286`) — not in the plan's list.
- `activity_args_key` — `…:activity:{id}:args` (`history.rs:1107-1109`, deleted at `:309`) — not in the plan's list.
- `run_output_blob_key` and `run_base_key` per run (`history.rs:1123-1133`, deleted at `:303-304`) — the plan says only "runs".
- `run_status_blob_key` (`history.rs:1127-1129`) — missed by **both** the plan and `delete_history`, so a naive extraction inherits the bug.
- `activity_runs_list_key` (`history.rs:1119-1121`) — implied, not named.
- The timeline list (`timeline.rs:21`) is in the plan's list but **not** in `delete_history` — worth noting when factoring.
- The timers HASH §8.1 introduces is *not* in §6.2's list, though §8.1 justifies its key name by claiming §6.2 covers it. Internal contradiction.

The plan also does not say how enumeration happens (`delete_history` does an `LRANGE` on the activities list, then an `LRANGE` per activity — N+1 round trips), nor which module hosts the helper.

### F8 — Major — §8.4 (L230-233): "the notification sends must move inside the terminal arms" would create duplicates
`WorkflowCompleted` is **already** sent inside the `Completed` arm (`service.rs:408-415`) in addition to the unconditional send at `:500-504`; `WorkflowFailed` is already sent inside the `Failed` arm (`:433-440`); the `Cancelled` arm (`:443-458`) and the `None` arm (`:460-479`) send nothing. The correct instruction is: *delete* the unconditional send at 500-504, and add a send to the `Cancelled`/`None` arms — not "move it inside the terminal arms", which as written yields two `WorkflowCompleted` notifications per completion.

Two things §8.4 can also drop as already-done: capacity release (`service.rs:483-495`) and `running_workflows` removal (`:348-351`) are already unconditional, i.e. already correct for the `Sleep` arm. Only `end_time` and the notification sends need to change. §5 step 6 reads as though all four are new work.

### F9 — Major — §9.2 (L285-288): the worker has no channel that can carry a `Sleep` result
`Worker::workflow_sender` is `UnboundedSender<(String, Result<WfExitValue<OwnedValue>, Error>, u64)>` (`worker.rs:191`, receiver `:987`), and `workflow_thread` maps `Ok → Completed` / `Err → Failed` (`:1008-1034`). A `Sleep(timer_id)` status cannot be expressed. The implementer must choose between widening the channel tuple or calling `enqueue_completion(...)` directly (`worker.rs:123-145`). Option (b) is smaller and all fields are on `&mut self`, but the plan must say which.

Related reuse: `WfExitValue` (`workflow.rs:252-264`) already has `Cancelled` and `Evicted` variants with "this run was unloaded" semantics. They are currently flattened to `Completed` by `worker.rs:1009-1016` — a pre-existing defect, and incidentally the strongest justification for §9.1's `std::future::pending()` choice. Worth one sentence so an implementer does not "helpfully" return `WfExitValue::Evicted` from `ctx.sleep` and silently mark the workflow Completed.

### F10 — Major — §8.7 (L262-263): "one new variant" is five changes, and the alert pipeline hardcodes the activity rule
`src/alerting/mod.rs` is single-purpose today: `AlertEventKind` has one variant (`:33-35`); `AlertResource` has one, `Activity { … }` (`:45-51`), matched exhaustively in `fingerprint()` (`:111-122`); `fingerprint()` hardcodes `ACTIVITY_TIMEOUT_RULE_KEY` (`:29`, used `:119`); `apply_event` writes that rule key for *every* event (`:460`) and hardcodes `Critical`/`Firing` (`:418-419`); `tenant` is hardcoded `"default"` (`:94`) — relevant to D6. An overdue-timer alert is workflow-scoped, so P8 needs a new kind, a new resource variant, a new rule-key const, a new constructor, a new `fingerprint()` arm, and rule-key selection in `apply_event`.

### F11 — Major — §12 (L336): the stated test harness does not exist
`tests/http_routes.rs` mounts only the axum `/api` router over `unconnected_redis_pool()` (`src/testing.rs:35-43`, `69-80`, `95-106`); every test asserts routing/validation behaviour with no store. Nothing in the tree starts a tonic server, registers a worker, or runs a workflow. Tests 1–6 and 9 all require an end-to-end harness that appears in no phase. Test 4 additionally needs the service to be constructible and droppable per-test; the `*_thread` spawns (`server.rs:186-190`) have no shutdown handle, so the tasks outlive the "drop".

The reuse the plan should cite instead: `immortal::testing::redis_pool_from_env()` (`src/testing.rs:46-50`, reads `IMMORTAL_TEST_REDIS_URL`) is the existing door to a real store. Note the store in `docker-compose.yml` is **DragonflyDB**, not Redis — see F12.

### F12 — Major — §8.1 (L196-197) and §8.2 (L204): Redis-side `TIME` in Lua and multi-key atomic scripts are asserted without reference to the actual store
`docker-compose.yml` runs `docker.dragonflydb.io/dragonflydb/dragonfly`, and the `redis` crate is `0.30` with the `script` feature (`Cargo.toml:43`). The plan mandates taking `now` from `TIME` inside the Lua and writing the timers HASH and the global ZSET in one script. Both are store-behaviour assumptions: `TIME` is non-deterministic inside scripts, and Dragonfly's Lua execution requires declared keys and constrains cross-key atomicity. There is **no existing use of `TIME` anywhere in the tree**, while both existing Lua scripts (`history_metadata.rs:342-366`, `alerting/mod.rs:423-470`) declare all keys through `.key(...)`. State the minimum store version/flags assumed, or P3's acceptance criteria are untestable.

### F13 — Major — §5 step 3 / §8.2 / §8.3 / §11 P8: `wake_at` does not exist and the plan never specifies adding it
`wake_at` appears four times in the range and **zero times in the codebase**. Adding it needs a field on `WorkflowHistoryMetadata` (`history_metadata.rs:32-45`), an HSET in `store` (`:237-280`), a parse in `get_opt` (`:123-215`), and — for P8 — propagation through `WorkflowHistory` (`history.rs:54-68`), `WorkflowHistorySummary` (`history.rs:1202-1215`) and the HTTP response types.

Adjacent gap: `history::StatusFilter` (`history.rs:29-36`) has only `Running | Completed | Failed` and is what `History::get_workflow_history` uses (`:607`, `:646-648`). §1 calls `Sleeping` "filterable", which is true only of the internal `Status` path in `get_all_workflow_ids` (`history_metadata.rs:329-336`). If P8 means to make sleeping workflows discoverable over HTTP, `StatusFilter` needs a `Sleeping` variant too.

### F14 — Major — §8.3 (L212-215): sharing `resurrect`'s body propagates two defects and one data loss
- `workflow_version: "V1".to_string()` is hardcoded (`service.rs:2533`; same at `grpc.rs:618`), so a non-V1 workflow wakes as V1. `WorkflowHistoryMetadata` has no `workflow_version` field at all, so the version cannot be recovered — a real limitation the plan should name.
- `add_workflow` **unconditionally** LPUSHes the workflow id into `…:workflow_index` (`history.rs:393-395`). Every wake adds a duplicate index entry, so a workflow that sleeps N times appears N+1 times in the paginated listing. `resurrect` already has this bug; sleep makes it routine.
- `resurrect` receives metadata from `get_all` and does not load it; `requeue_from_history` adds a `get_opt`, so `resurrect` will do a redundant read. State the signature precisely (`&self` vs `Arc<Self>`; `anyhow::Result<()>` vs `Result<String, Status>`).

Positive confirmation: `resurrect` filters on `Some(HistoryStatus::Running)` (`service.rs:2484`), so it will not pick up sleeping workflows. Correct today and worth asserting in the plan so a future change does not break it.

### F15 — Major — §10 (L305, L307): two of the eight failure-mode rows describe mechanisms that do not fire
- "Second requeue finds status `Running`, not `Sleeping`, and skips" — the status does not change at requeue time; the `Sleeping → Running` transition happens later in the dispatcher via `add_workflow` (`service.rs:2350`). Between the first claim and that moment a second claimer still sees `Sleeping`. The 60 s lease is the *only* real protection, which makes §10's stated defence wrong.
- "`sleep_workflow` action lost … the orphan path or the wake's epoch bump supersedes it" — `Orphaned` is set only when a worker's stream ends (`grpc.rs:723-735`); a dropped action on a live stream never produces it, and the watchdog has no workflow-level timeout. Nor does the epoch bump happen: with the action lost the worker never sends the `Sleep` result, the status stays `Running`, and §8.3's sweep then **skips the timer because the status is not `Sleeping`** — forever, while the SDK sits in `std::future::pending()`. §8.2 also does not say what happens if the `worker.tx.send` of `sleep_workflow` returns `Err`.

### F16 — Nit — §13 vs §8: configuration names do not match between sections
§8 uses `IMMORTAL_TIMER_LEASE`, `IMMORTAL_TIMER_TICK`, `IMMORTAL_MAX_SLEEP`, `IMMORTAL_SLEEP_TTL_GRACE`; §13 adds `_SECS`/`_MS`. §13 also does not say where they are read: the codebase has three conventions — a `OnceLock` + `std::env::var` accessor (`immortal_ttl`, `src/lib.rs:54-68`), hardcoded consts inside the thread (`watchdog`'s `const TICK_MS: u64 = 100;`, `service.rs:1037`), and a parsed config struct (`auth/config.rs:205`). No new crates are needed for any of it.

### F17 — Nit — §8.1 (L193-197): an existing lease/claim primitive goes unmentioned
The tree already implements single-claim-with-lease over Redis twice, via consumer groups and `XAUTOCLAIM`: `src/alerting/mod.rs:3, 16, 24, 300-400` (`CLAIM_IDLE_MS = 60_000` — the same 60 s the plan picks) and `src/log_archiver.rs:300`, with `run_shard_forever` at `:387` as the exact "sweep thread, forever" pattern the timer thread wants. A ZSET is the right structure for due-time ordering, so the plan's choice is defensible — but say so in one line, and reuse the existing idle/claim constants and loop shape. Likewise `src/cron.rs` should be explicitly rejected for the sweep rather than ignored.

### F18 — Nit — §14 D6: the tenancy question already has partial answers in the code
D6 asks for "the scope word" to be settled. The code has three: `AlertEventV1.tenant` (`alerting/mod.rs:72`, hardcoded `"default"` at `:94`, part of every alert fingerprint at `:119`), `WfContext::_namespace` (`workflow.rs:40`, unused), and `history_metadata::Scope` for task-queue scoping. D6 should cite these so the decision is made against the existing vocabulary.

### F19 — Nit — §12 item 1: the capacity assertion needs a server-side observation
"assert that the worker's capacity returns to max while it sleeps" — capacity lives on the server's `RegisteredWorker.workflow_capacity` (`service.rs:483-495`, `adjust_capacity` at `:931-947`), not on the worker, and is only observable through the server's worker listing. Note F5's reconciliation path can re-adopt a sleeping workflow without re-decrementing capacity, so this assertion and that path interact.

## What the range gets right (worth preserving)

- 37 of 45 checked citations are accurate to the line, several to the exact statement. This is far above the norm for a plan of this density.
- §8.4's `start_time` observation is correct and non-obvious: `WorkflowHistory::new` → `add_workflow` → `store` really does HSET a fresh `start_time` on every dispatch, so every wake would reset it.
- §8.5's diagnosis is exactly right, and the proposed `Notification::WorkflowSleeping(Uuid, WorkflowHistoryMetadata)` matches the existing variant shape so `ws.rs:112-125`'s exhaustive match forces the fan-out update at compile time. (Two latent `unwrap`s at `grpc.rs:778` and `:780` make *not* resolving on a sleep the safer choice as well.)
- §9.1's `std::future::pending()` rationale is validated by `worker.rs:1008-1016`, where every `Ok(_)` exit — including `WfExitValue::Evicted` — becomes `Completed`.
- §6.1's "latent today — `resurrect` and the orphan requeue hit it too" is correct.
