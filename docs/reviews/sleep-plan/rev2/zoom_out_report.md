# Zoom Out Review — `docs/sleep-plan.md` (Revision 2)

**Reviewer:** Skeptical Architect (Zoom Out Goldfish), EGM Stage 5
**Target:** `/Users/adam/Documents/databending/immortal/docs/sleep-plan.md` (573 lines, read in full)
**Standard:** `/Users/adam/.claude/plugins/cache/egm/egm/0.1.0/resources/document_standards/zoom-out-standard.md` (read in full)
**Verified against:** `replay-correctness-plan.md`, `README.md`, `immortal.proto`, `service.rs`, `grpc.rs`, `timer.rs`, `history.rs`, `history_metadata.rs`, `timeline.rs`, `lib.rs`, `testing.rs`, `alerting/mod.rs`, `models/workflow.rs`, `models/worker.rs`

---

## Verdict: **Request changes** — one blocker, five majors, then ship

This is a strong plan. Context sufficiency passes comfortably (§1 states the objective, §2 the goals, §3 the non-goals, §4 the rejected alternatives), root-problem focus passes (§7 identifies that the actual missing capability is *retention*, not a timer), and reuse discipline is the best I have seen in this repo's docs — I spot-checked the citations and they hold up. `CLAIM_IDLE_MS: usize = 60_000` really is at `alerting/mod.rs:24`; `timer.rs`'s two helpers really are callerless and really do compose the member in the unparseable order; `delete_history` really does miss `run_status_blob_key`; `register_worker`'s re-attach loop at `grpc.rs:588-614` really does fall through to `KillState::Healthy`. The document does not invent facts.

It does not pass as written for one reason: **the core state transition of the whole feature is specified three different ways in three different sections, and one of those readings permanently loses the timer.** That must be resolved before anyone implements P6. Everything else is scope trimming.

**Is the plan the right size for the problem?** The *content* is roughly right. The feature is a ZSET, a hash, a sweep thread, one RPC and one SDK method — maybe 400 lines of Rust — and a 573-line plan for that would be grotesque if the plan were only about timers. It isn't: §7 (retention) and the enumeration of pre-existing defects the wake trips over are the real payload, and they are correctly sized. The *presentation* carries roughly 20% fat, concentrated in §15, §13, §11's alert, and a nine-phase decomposition of a five-phase job. Named cuts below.

---

## Findings

### 1. BLOCKER — §9.3 vs §9.2 vs §12 vs §5 step 8: the sweep's behaviour on a non-`Sleeping`, non-terminal status is contradictory, and one reading loses the timer

Four places in the document specify what the sweep does when it claims a due timer and finds the workflow is `Running`:

- **§9.3, bullet 2** (lines 305-309): "**any other status** → the wake already happened, or the workflow was killed or failed. `ZREM`."
- **§9.2** (line 275): a too-short sleep comes due before the workflow is marked `Sleeping`, and "§9.3 would then **skip it for a lease cycle**."
- **§12, "Worker dies before the `Sleep` result lands"** (line 489): "The status is still `Running`, so the sweep **skips and re-leases** until `IMMORTAL_TIMER_MAX_CLAIMS`."
- **§5 step 8** (lines 135-136) and §9.3's durability argument: ZREM-on-not-`Sleeping` is the *only* deletion point, which is what makes the wake durable.

These cannot all be true. Under §9.3 as written, a workflow whose `Sleep` result is merely *late* — the store hiccuped, the outbox is backed up, the handshake lost a race — has its timer `ZREM`'d and sleeps forever with no record that a timer ever existed. Under §9.2/§12 the timer survives, but then §9.3's "only place a timer is deleted" claim collapses and §5 step 8's reaping never happens for a woken workflow still `Running`.

The structural cause is that **`Running` is ambiguous and the design has no discriminator for it.** `Running` means both "already woke, the sweep should reap" and "has not yet reported sleeping, the sweep should wait." `history::Status` also carries `Orphaned` (`history.rs:43`), which §9.3's catch-all would likewise `ZREM` — and `Orphaned` is precisely the state a workflow reaches when its worker's stream ends, i.e. the state §12 line 489 is describing.

The discriminator is already in the record and unused for this: §9.1 stores `epoch` in the timer hash, and §9.3 compares it only in the `Sleeping` branches. A wake bumps the epoch, so `Running` with `record.epoch == metadata.epoch` means "has not woken yet" (wait, re-lease) and `Running` with `metadata.epoch > record.epoch` means "already woke" (reap). Rewrite §9.3's table as a four-way match on (status, epoch comparison) rather than a status match with two epoch special cases bolted on, and state the resulting reap/wait rule once, in one place, that §9.2 and §12 then cite rather than re-describe.

A second-order consequence worth noting while you are in there: if the epoch discriminates, `IMMORTAL_MIN_SLEEP_MS` (§9.2, §13) exists only to paper over the ambiguity and can be deleted. A correct state machine removes a config knob and a rounding behaviour the caller has to be told about via `fire_at_ms`.

### 2. MAJOR — §9.4/§9.5 seam: the notification that actually causes the problem §9.5 describes is never addressed

§9.5 correctly diagnoses that `execute_workflow` returns on the first `Notification::WorkflowResult` for its id (`grpc.rs:766`) and that its status match ends `_ => None` (`grpc.rs:791`), so a sleeping workflow hands the caller a result with no status. Its remedy is to add `Notification::WorkflowSleeping` and wire it into the `ws.rs` fan-out.

That remedy does not fix it. There is an **unconditional** `Notification::WorkflowResult` send at `service.rs:528-543`, after the status match, that fires for every status including `Sleep`:

```rust
// Notify workflow result
match Uuid::parse_str(&workflow_result.workflow_id) {
    Ok(uuid) => {
        if let Err(e) = self
            .notification_tx
            .send(Notification::WorkflowResult(uuid, workflow))
```

Leave that alone and `execute_workflow` still receives `WorkflowResult`, still matches the id, and still returns the statusless result — the exact bug, unchanged, with a new notification variant added beside it.

§9.4 claims the sleep path "emits only `WorkflowSleeping`" (line 328 onward) but enumerates only the `WorkflowCompleted`/`WorkflowFailed` sends at `:408`, `:433` and `:500-504`. §9.7 step 4 ("Emit `WorkflowFailed` **and** `WorkflowResult`", line 387) proves the intent — suppressing `WorkflowResult` on the sleep path is the only thing that makes the kill path "the only path that ever releases such a caller" true — but the instruction is never written down. Two sections each assume the other owns it.

This is the one place the document's otherwise excellent "name the exact site" discipline fails, and it fails on the site that matters. Add the suppression to §9.4's list explicitly.

### 3. MAJOR — §9.3 lines 314-317 and §13: cut `IMMORTAL_TIMER_MAX_CLAIMS`, `claim_attempts`, and the fail-the-workflow path

The ceiling exists to stop "a workflow stuck in `Running` because its `Sleep` result never arrived" being re-claimed forever. But §12 line 489 — the row describing exactly that scenario — already says the orphan path resolves it: "The worker's stream ending also marks the run orphaned (`grpc.rs:723`), requeuing it under a new epoch; whichever lands first, the other is fenced out." The plan therefore argues both that this condition self-heals and that it needs a dedicated ceiling, a per-record counter, a config knob, a terminal-failure path and an alert.

What it actually buys is "the alert stops firing." That is an alerting problem, solved by the alert itself having a dedup identity (which `alerting::fingerprint()` already provides) or by thresholding on `oldest_overdue_ms`, which §11 already collects.

What it costs is the thing I would push back on hardest: it gives the **timer subsystem the authority to mark a user's workflow `Failed`**. That is a new terminal-failure branch in the most crash-sensitive component in the design, triggered by a counter, for a case the design says recovers on its own. Cut `claim_attempts` from the §9.1 record, cut the knob from §13, and let an overdue timer stay overdue and visible. If it turns out a real deployment accumulates permanently-stuck timers, add the ceiling then with a measurement to size it — 20 is a guess.

### 4. MAJOR — §9.5 / §15 D2: a 30-day blocked `ExecuteWorkflow` is the wrong default, and the alternative is cheaper than the plan claims

§9.5 accepts that "a caller that sleeps a workflow for 30 days holds a 30-day RPC," justified as "the least surprising and the easiest to change later" (D2, line 556-558).

It is not the least surprising. §1 and §3 both frame sleep's use case as days-to-weeks. No intermediate proxy, ingress or load balancer will hold a unary gRPC call for 30 days; the caller gets a transport error and has no way to distinguish "my workflow died" from "my workflow is sleeping and perfectly healthy." That is the *most* surprising outcome, and it is the default for the primary client API across the feature's primary use case.

The plan also overstates the alternative's cost. `WorkflowResultVersion` is what `execute_workflow` already returns (`grpc.rs:752`), and `WorkflowResultV1`'s status oneof **already carries `string sleep = 8`** (`immortal.proto:171`). So "return a sleeping status" requires no proto change, no new message, and no new field — it is one arm in the `match result.status` at `grpc.rs:781-793`, in code §9.5 is already opening to add `WorkflowSleeping`. Meanwhile §9.7 step 4 exists *solely* to release the callers that the blocking choice strands, so blocking is not free either: it buys a branch in the kill path.

Promote this out of §15 and decide it in §9.5. I would decide it the other way.

### 5. MAJOR — §10.1: a silent-corruption footgun guarded only by a doc comment, with a cheap structural guard not considered

§10.1 lines 418-420 state the hazard plainly and I credit that: "**A workflow that swallows `ctx.sleep`'s error — `match`, `.ok()`, a catch-all — runs on past the sleep in a run the server has recorded as sleeping.**" The entire mitigation is "Say so in the SDK docs beside the signature."

In a durability engine, the failure mode "user code keeps executing in a run the server believes is parked" is as bad as anything in §12, and §12 does not list it. The guard against it is a sentence in rustdoc.

§4 is otherwise a thorough alternatives section and is silent here. A structural guard is available in code the plan already modifies: set a `sleep_requested: Option<timer_id>` on `WfContext` beside the `sleep_seq` counter §10.1 is already adding, and have `workflow_thread` (`worker.rs:1008-1034`, which §10.2 is already rewriting) check it on the `Ok(_)` arm as well as downcasting on `Err`. Roughly five lines, in two functions the plan already touches, and the footgun becomes "a swallowed sleep still parks the run" instead of "a swallowed sleep corrupts it." Note that §10.2 already applies exactly this kind of defensive reasoning to `WfExitValue::Evicted` (lines 438-441) — the same care is warranted one paragraph earlier.

Either adopt a guard or add a row to §4 explaining why the doc comment is enough.

### 6. MAJOR (scope) — §9.4 lines 327-333: a pre-existing duplicate-notification bug fix is bundled into a sleep plan

§9.4 is correct on the facts: `WorkflowCompleted` is sent both inside the `Completed` arm (`service.rs:408`) and unconditionally (`:500-504`), `WorkflowFailed` likewise, and the `Cancelled` (`:443`) and `None` (`:460`) arms have no notification at all. I verified all four.

But the prescription — delete the unconditional send, add sends to `Cancelled` and `None` — changes the notification stream for **every** workflow terminal status, not just sleeping ones. Socket.IO consumers that today receive a duplicate `WorkflowCompleted` will receive one; consumers that today receive nothing on cancellation will receive `WorkflowFailed`. That is a behavioural change to the public event surface, landed in P5 of a timer feature, with no test in §14 covering it and no mention in §12.

The minimal sleep-only change is one condition on the `:500-504` send. The restructuring is a real improvement and the diagnosis is worth keeping, but it belongs in its own small change with its own assertion, or §9.4 needs to say explicitly that it is fixing an unrelated pre-existing defect and add a §14 test pinning the per-status notification counts. As written a reader cannot tell which part is required for sleep.

The same observation, more weakly, applies to §9.3's two inherited `resurrect` defects (hardcoded `workflow_version: "V1"` at `service.rs:2533`, `workflow_index` duplication at `history.rs:393`) and §7.1's `workflow_key_set` factoring. Those I would keep — the wake genuinely makes both worse, and §7.1's factoring prevents a second divergent key list — but say so, so a reviewer of the eventual PR knows why a sleep feature is editing `add_workflow`.

### 7. NIT→MAJOR — §13: six new environment variables for v1

`IMMORTAL_TIMER_TICK_MS`, `IMMORTAL_TIMER_BATCH`, `IMMORTAL_TIMER_LEASE_SECS`, `IMMORTAL_TIMER_MAX_CLAIMS`, `IMMORTAL_MIN_SLEEP_MS`, `IMMORTAL_MAX_SLEEP_SECS`, each with a `OnceLock` accessor and a refuse-to-start parse. Seven accessors' worth of ceremony for a feature with no users yet.

Keep `IMMORTAL_MAX_SLEEP_SECS` — it is a safety cap tied to the retention argument and an operator genuinely needs to raise it. Cut the rest to `const`s in `timer.rs`:

- `MAX_CLAIMS` goes with finding 3.
- `MIN_SLEEP_MS` goes with finding 1 if the epoch discriminates.
- `TICK_MS`, `BATCH` and `LEASE_SECS` have no deployment that needs them different; §4 already justifies 60 s by matching `CLAIM_IDLE_MS`, which is itself a const (`alerting/mod.rs:24`). Follow the pattern the document chose to reuse.

That takes §13 from seven rows to two and removes the "a process-wide `OnceLock` cannot be varied per test" constraint that line 512-513 inflicts on §14 test 9.

### 8. NIT — §15: four of six decisions are already answered in the body, and two invite YAGNI

- **D1** (`EXPIRE … GT` on Dragonfly) is not a decision. It is a single command — §7 even supplies it: `EXPIRE <missing-key> 100 GT`. The entire plan's size hinges on it. Run it and delete the row; a document shouldn't gate its first real phase on an unperformed 30-second experiment.
- **D2** — see finding 4; decide it in §9.5.
- **D3** (ms in `uint64` vs `common.Duration`) — a two-minute call that does not deserve to gate P2.
- **D5** (does a wake start a new "run" in the UI) — the named alternative is "a runs list on workflow metadata, mirroring `ActivityRun`", i.e. a metadata schema change for a UI affordance, landed in the same phase that §7.1 declares the last free format break. §9.4's answer (one workflow, original `start_time` preserved) is right. Close it affirmatively rather than leaving the schema change on the table.
- **D6** (tenancy) — the document itself establishes that multi-tenancy is unimplemented, that `AlertEventV1.tenant` is hardcoded `"default"`, that `WfContext::_namespace` is unused, and that `history_metadata::Scope` covers task queues only. "Either prefix the member with the tenant now, or accept..." is a YAGNI invitation with one defensible branch. Accept it; note that §9.1's member format `{timer_id}:{workflow_id}` prefixes cleanly when tenancy arrives, which is the no-dead-end property that matters.

That leaves D4 as the only genuinely open question. A revision-2 plan carrying six open decisions reads as less settled than it is.

### 9. NIT — §8: nine phases is over-decomposed

P2 (proto), P3 (timer store) and P4 (the RPC) are one coherent unit of work whose only external observable is "the RPC schedules a timer"; splitting them produces two intermediate states whose end-state checks are "the tree builds" and "a test client can drive it." P5 and P6 similarly. The honest shape is: harness → retention → timer-and-RPC → sleeping-state-and-wake → SDK → surfaces. Five phases, each independently checkable, each a reviewable PR. P0 and P1 earn their separation; the rest do not.

### 10. NIT — §11: make the alert's escape hatch the plan

§11 lines 470-479 enumerate six touch points in `alerting/mod.rs` (`AlertEventKind`, `AlertResource` plus its arm in the exhaustive `fingerprint()`, `AlertSource`, a rule-key const, a constructor, rule-key selection in `apply_event` which hardcodes both the key and `Critical`), then concedes "If that does not fit P8, ship the metrics and file the alert separately." It will not fit P8. Ship `oldest_overdue_ms` as a metric in v1 and file the alert; the conditional hedge should be the decision.

### 11. NIT — §7: one operational consequence of `GT` is unstated

Monotonic TTL means an operator who *lowers* `IMMORTAL_TTL` sees no effect on any key already written — the old, longer expiry stands until each key is deleted. That is the correct trade and the right default, but it is a surprise worth one line in the deployment notes §7.2 already says this needs.

### 12. NIT — phase interleaving with `replay-correctness-plan.md` is derivable but never written as one sequence

This document depends on the replay plan's P0a (header, line 9). The replay plan's §11 says *this* document's P0 owns the test harness its own tests need. So the true order is: sleep P0 → replay P0a → sleep P1 → sleep P2… Both documents contain the pieces; neither states the merged sequence. §8's P1 bullet gets closest ("Land the replay plan's `activity_id` reshape... before it"). One ordered list in §8, naming where P0a slots in, removes the need for a reader to reconstruct it from two files.

---

## What the plan gets right, and should not be talked out of

- **§7's `EXPIRE … GT`.** This is the best decision in the document. The obvious fix — a `wake_at` field, an `extend_workflow_ttl` helper, and an audit of seven `refresh_ttl` call sites plus `timeline.rs` — is exactly the kind of per-site patching that rots. One global monotonicity invariant that also constrains code not yet written is the structural fix, and §7 says so in those words. The single deliberate exclusion (`log_ingest.rs:231`) being named in the document rather than left to be "completed" by the next contributor is the right instinct.
- **Reuse.** `resurrect`'s body factored rather than copied, `AlertingMetrics`' shape, the alerting evaluator's claim-and-lease shape *including* its 60 s constant, `delete_history`'s key enumeration factored rather than duplicated (with its two gaps named so they are not inherited), `activity()`'s existing retry loop, the `OnceLock` config idiom, `simd_json`. I searched for alternatives — `src/history.rs:1083-1131` has the full key-helper family, `alerting/mod.rs:24` has the idle constant, `testing.rs:46` has the callerless env pool — and in every case the plan found the existing thing. Nothing here reinvents a wheel.
- **§4's rejection of the obvious wrong answers**, particularly keyspace expiry notifications (at-most-once, stated correctly) and `src/cron.rs` ("it is the first thing a reader points at and it is the wrong tool"). Pre-empting the reviewer's first suggestion is what an alternatives section is for.
- **§3's non-goals**, especially "Signals, and so cancellable waits" stating outright that "Wake in 30 days unless the user upgrades first" **cannot** be expressed. That is the single most important sentence for anyone deciding whether to adopt v1, and most plans bury it.
- **§7.2.** Naming the eviction-policy dependency (`allkeys-lru` evicts regardless of TTL) and quantifying the memory cost against the README's own "about 10MiB to run + redis db" goal is the plan arguing against itself in public. Keep it.
- **P0, the test harness.** A project whose README lists "Hardden & make production ready. Includes writing tests" as todo item one, where `redis_pool_from_env` has sat callerless, should not land a durability feature without it. Making it P0 of the plan that needs it, and letting the replay plan's tests land against it, is correct.
- **§14 test 9's second half.** "The second half is what would have caught §7's defect; the first half alone passes while the feature is broken" — a test justified by the bug it would have caught, with the naive version explicitly rejected.

---

## Summary of recommended cuts

| Cut | Where | Why |
| --- | --- | --- |
| `IMMORTAL_TIMER_MAX_CLAIMS`, `claim_attempts`, timer-initiated `Failed` | §9.1, §9.3, §12, §13 | Guards a condition §12 says the orphan path resolves; gives the timer authority to fail user workflows |
| `IMMORTAL_MIN_SLEEP_MS` and duration rounding | §9.2, §13 | Disappears once §9.3's `Running` ambiguity is resolved by epoch |
| `TICK_MS`, `BATCH`, `LEASE_SECS` as env vars | §13 | `const`s, matching `CLAIM_IDLE_MS` which the plan already reuses |
| The `alerting/mod.rs` overdue-timer alert | §11 | Six touch points; ship `oldest_overdue_ms` as a metric and file it |
| §15 D1, D3, D5, D6 | §15 | D1 is an experiment, the rest are answered in the body; D5 and D6 invite schema changes and premature tenancy |
| Four of nine phases | §8 | P2/P3/P4 are one unit; P5/P6 likewise |
| §9.4's notification restructuring, or its silence about being a separate fix | §9.4 | Changes the public event surface for every terminal status, in a sleep plan, untested |

Resolve finding 1, close finding 2's seam, and this is ready. Findings 3-7 are the difference between a plan that is right-sized and one that is 20% padding; findings 8-12 are polish.

---

## Parent's verification note

The parent re-checked finding 2 against the tree before accepting it. Confirmed: `completed_workflow_inner` contains **two** unconditional sends after the status match — `Notification::WorkflowCompleted` at `src/service.rs:501-504` (which §9.4 names) and `Notification::WorkflowResult` at `src/service.rs:527-543` (which it does not). The second is the one `execute_workflow` keys off, so the finding stands as written.
