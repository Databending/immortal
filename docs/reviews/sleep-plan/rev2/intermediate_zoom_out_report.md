# EGM Stage 8 — Intermediate Zoom Out Review: `docs/sleep-plan.md` (Revision 2, second pass)

**Reviewer:** Skeptical Architect (Zoom Out Goldfish), EGM Stage 8
**Target:** `/Users/adam/Documents/databending/immortal/docs/sleep-plan.md` (573 lines, read in full)
**Standard:** `/Users/adam/.claude/plugins/cache/egm/egm/0.1.0/resources/document_standards/zoom-out-standard.md` (read in full)
**Prior reports read in full:** stage 5 zoom-out (my own earlier pass), stage 6 comprehension, stage 7 critic (design/structural/style), plus `docs/replay-correctness-plan.md` and its stage 7 critic report.
**Re-verified against code:** `src/lib.rs:55-69`, `src/timer.rs` (whole file), `src/testing.rs` (whole file), `src/server.rs:191-216`, `src/history_metadata.rs:290-312`, `src/history.rs` (`refresh_ttl` call sites), `README.md:26-41`, `README.md:212-223`.

---

## Verdict: **Revise — cut before fixing.**

The document has not been revised since three reviewers reported, and I am not going to repeat their lists. The question this stage exists to answer is whether the accumulated findings describe a feature worth building at this size, and the answer is: **yes, at roughly 60% of this size.** The mechanism (ZSET + lease-on-claim + sweep thread + replay-resume) is sound, well-defended in §4, and reuses the tree properly. What has accreted around it is a retention commitment, a project-wide test harness and an alerting rule, none of which are sleep.

The single highest-value action available is not fixing B1, B2 or B3. It is **deleting §7 and P1 from v1 by capping the max sleep inside the existing TTL.** That one change to one default dissolves or demotes one blocker, five majors and two nits across the three reports, and removes a phase, a store-capability precondition, a deployment requirement, a decision, a test and a permanent format freeze. Fixing the mechanism defects first and cutting second would waste most of the fixing. Cut first.

My stage 5 verdict was "request changes — one blocker, five majors, then ship." I am revising that *upward in scope and downward in size*: the mechanism findings from stages 6 and 7 are more serious than mine were, and the right response to several of them is deletion rather than specification.

---

## 1. The 90-day retention trade: stage 7's B5 is right, and I would go further than it does

Stage 7's design critic argues that capping v1's max sleep inside the existing 72-hour TTL deletes the whole retention phase. I verified the mechanics and the argument holds.

`immortal_ttl()` defaults to 259,200 s (`src/lib.rs:62-68`, confirmed), and `WorkflowHistoryMetadata::store` calls `refresh_ttl` on the metadata key, the activities list and the args/output blobs (`src/history_metadata.rs:301-308`, confirmed). The write that marks a workflow `Sleeping` therefore resets its TTL window at the moment the sleep begins. A sleep that ends well inside that window needs no `EXPIRE … GT`, no `workflow_key_set` refactor, no Dragonfly capability probe, no `noeviction` requirement, and no format-compatibility window.

### What the 90-day commitment buys, priced honestly

It buys exactly one thing: sleeps longer than about two days. §1's own motivating examples are "a retry tomorrow, a scheduled follow-up." The first is inside the existing TTL. No stakeholder, use case or number anywhere in the document establishes demand for a quarter.

### What it costs

- **Phase P1 in full** — the `GT` flag on `refresh_ttl` and `timeline.rs`, the `workflow_key_set` factoring, the cap.
- **A store-capability precondition** (§15 D1) on DragonflyDB at an unpinned tag, which the document itself says gates the first real phase.
- **An eviction-policy correctness precondition** (§7.2). This is the cost I object to most on architectural grounds: it converts a deployment's `maxmemory-policy` into a correctness requirement for a user-facing durability primitive, with a failure mode (§12's "history gone at wake": log, alert, `ZREM`, **not retried**) that is silent, unrecoverable loss of a durable sleep, mitigated by a deployment note. Stage 7's M7(d) wants a startup check for it; I would rather not need one.
- **A permanent 90-day format freeze** across `history.rs`, `history_metadata.rs` and `timeline.rs`, taken on a pre-1.0 project whose README's first todo is "Hardden & make production ready. Includes writing tests." (`README.md:39`, confirmed) and which has **zero integration tests today**.
- **The memory commitment** against the project's *first stated goal*, "about 10MiB to run + redis db" (`README.md:27`, confirmed). Stage 7's M7 corrects §7.2's own estimate upward to ~107 keys per sleeping workflow; §7.2 counts payload bytes only.
- **The coupling that makes replay-safety unverifiable.** This is the argument stage 7 did not quite make, and it is the decisive one. *The max-sleep cap is the knob that sets how much divergence risk the feature carries, and it is currently set to 90 days while the divergence detector is set to off.* Sleep depends on replay P0a only; P0b (observe) and P0c (enforce, `IMMORTAL_REPLAY_STRICT` default off) may land later. So in the shipping configuration, a wake replays against whatever binary is deployed, nothing compares fingerprints, and the one divergence class the fingerprint can *never* cover is a changed number of sleeps (`replay-correctness-plan.md:116-118`). Those two decisions — 90 days, detection off — were made in two different documents and nobody priced them together. A cap shorter than the deploy cadence makes replay-safety an empirical property instead of a hope.

### Does the cut gut the feature?

No, and this is the test of a good cut: **it removes a phase without removing the capability.** Goals 1 and 2 (durable across worker and server restart; holds no `workflow_capacity`) are not achievable by any in-process mechanism at *any* duration. A six-hour retry today holds a worker slot and dies on restart. Everything in P2–P8 — the ZSET, the lease, the sweep, the `Sleeping` status, the re-attach arm, the kill path, §9.5, the SDK method — is unchanged by the cap. One phase and its five preconditions leave; the feature stays whole.

Nor is it a dead end. Raising the cap later is one env default plus the retention work, and the retention work is *strictly additive* (a flag on two `EXPIRE` calls and a key-set helper). Nothing in the remaining phases bakes in 72 hours. The expensive, irreversible half is deferrable at zero cost to the cheap half. That is YAGNI in its strongest form.

### Concretely

- Set `IMMORTAL_MAX_SLEEP_SECS` default to **86,400 (24 h)** and validate it at startup against `immortal_ttl()`, refusing to start if it exceeds roughly half. State the residual precisely rather than overclaiming: per-activity keys are refreshed at *their* last write, not at the sleep, so the real invariant is `pre-sleep lifetime + sleep + replay time < immortal_ttl()`. At a 24 h cap that leaves ~48 h of slack, and the pathological case — a workflow that sleeps repeatedly — is already a named non-goal (§3, "Bounded sleep loops").
- **Delete §7, §7.1, §7.2 and phase P1.** Refile retention as its own short plan, gated on: the store capability confirmed, divergence detection in enforce mode, and a test harness existing.
- **Drop §7.1's `workflow_key_set` factoring with it.** I argued in stage 5 that this should be kept because it prevents a second divergent key list; with no TTL raise there is no second list, so `delete_history`'s enumeration remains the sole one and the factoring is unnecessary. Its two named gaps (`run_status_blob_key`, the timeline key) are real pre-existing bugs in `delete_history` and should be filed as such, not carried by a sleep plan.
- **Keep §7's `EXPIRE … GT` reasoning verbatim in the retention plan.** It is still the best decision in the document and it should not be lost. Stage 7's B5 second bullet ("pin only what replay reads") is the *wrong* half of B5 and should be rejected: selective pinning is exactly the per-site patching the global invariant correctly avoids. Adopt the first half of B5, not the second.

### What the cut dissolves

| Prior finding | Effect of the cap |
| --- | --- |
| Stage 7 B5 (Alternatives Rule unsatisfied) | Discharged by adopting it |
| Stage 7 B4 (code change across a wake undetected) | Demoted from base case to edge case; still needs the §3 non-goal line |
| Stage 7 M6 (no operator force-wake) | Demoted to a one-line non-goal; do not build the endpoint |
| Stage 7 M7 (store growth, admission control, `noeviction` startup check) | Collapses to the exposure every *running* workflow already carries; cut `IMMORTAL_MAX_SLEEPING_WORKFLOWS` and the startup probe |
| Stage 7 M10 (pre-sleep logs gone at 72 h while history lives 90 days) | Dissolves; logs and history expire together again |
| Comprehension B1 (the TTL value is never specified) | Nothing to specify |
| Comprehension M10 ("the auth work" is an unlinked referent gating a phase) | The phase it gates is gone |
| Stage 5 finding 11 (lowering `IMMORTAL_TTL` silently has no effect) | No `GT`, no surprise |
| §15 D1 (Dragonfly capability probe) | Gone |
| §14 test 9 second half + the `OnceLock`-per-test constraint (§13:510-513) | Gone |

One blocker, five majors, two nits, a decision, a phase, a precondition, a test and a deployment requirement — removed by changing one default.

---

## 2. Where the reviewers pull in opposite directions, and who wins

Ten genuine conflicts. Resolutions are mine to defend; several go against my own stage 5 positions.

**C1 — The claim ceiling. Stage 5 finding 3 (delete it) vs stage 7 M3 (it fails healthy workflows after 20 minutes; split the counter) vs comprehension B2 (under §9.3 as written it is unreachable code).** All three are hostile; they differ on remedy. **Delete wins.** M3's fix adds a second counter to make a guard safe whose stated purpose ("the alert stops firing") is an alerting concern already solved by `alerting::fingerprint()` dedup or by thresholding on `oldest_overdue_ms`, which §11 collects. Paying twice for a guard against a condition §12 says self-heals, in exchange for giving the timer subsystem authority to mark a user's workflow `Failed`, is the worst trade in the document. Cut `claim_attempts`, `IMMORTAL_TIMER_MAX_CLAIMS` and the terminal-failure branch.

**C2 — Knob count. Stage 5 finding 7 (cut five env vars to `const`s) vs stage 7 M1/M3/M7 (add a throughput statement, a split counter, admission control, a startup policy probe).** **Stage 5 wins**, and note how the Q1 cut arbitrates it: M7's admission control and policy probe are *consequences of the 90-day decision*, not independent requirements. At a 24 h cap a sleeping workflow's memory and eviction exposure is identical to a running workflow's, which the engine already tolerates. `TICK_MS`, `BATCH` and `LEASE_SECS` become `const`s in `timer.rs`, matching `CLAIM_IDLE_MS` (`alerting/mod.rs:24`) which §4 already chose to reuse. Keep `IMMORTAL_MAX_SLEEP_SECS` alone — it is now a safety cap tied to `immortal_ttl()` and an operator genuinely needs it.

**C3 — The held `ExecuteWorkflow`. Stage 5 finding 4 + stage 7 M9 (do not block) vs §9.5/D2 (block).** No inter-reviewer conflict; both oppose the document. **Do not block.** `WorkflowResultV1`'s status oneof already carries `string sleep = 8` (`immortal.proto:171`), so returning a sleeping status needs no proto change — one arm in the match at `grpc.rs:781-793`, in code §9.5 is already opening. The parent's verification of M9 settles it: `broadcast::channel(100)` at `service.rs:259` carries every workflow and activity event in the process and `execute_workflow`'s loop ends in `Err(_) => {}` (`grpc.rs:803`), so a caller whose own `WorkflowResult` falls in a lagged window waits *forever*. "Blocking is the least surprising" is false against that evidence at any sleep duration. Decide it in §9.5; delete D2. Either fix the `Lagged` arm or state the hang as a known defect of the existing call.

**C4 — Notification restructuring. Stage 5 finding 6 (out of scope; do the minimal change or say it is a separate fix) vs stage 7 B1 + stage 5 finding 2 + comprehension (the `WorkflowResult` send must be gated).** Apparent conflict, clean resolution: **these separate.** Gating the unconditional `Notification::WorkflowResult` send at `service.rs:527-543` on the `Sleep` arm is *required* for sleep and is one condition. Deleting the unconditional `WorkflowCompleted` send at `:500-504` and adding sends to the `Cancelled` and `None` arms is a pre-existing duplicate-notification bug fix that changes the public Socket.IO surface for every terminal status and is *not* required. Keep the first, cut the second from this plan, file it with its own test.

**C5 — What a fenced run is told. Stage 7 B3 (`Status::aborted`, non-retryable) vs §9.2/§5 step 2 (`Elapsed`) vs the replay critic's N4 (the two plans fence on different comparisons with different replies).** **B3 wins**, and it is also a cross-document consistency fix. Answering a fenced-out run `Elapsed` tells it to execute the rest of the workflow body; containment then rests entirely on P0a's `start_activity` fence, which only contains damage flowing *through an activity*, and `WfContext` exposes nothing but `sleep` and `activity`, so user code reaching outside an activity is the common case. One fence rule, one reply, stated once in the plan that owns the fence (replay) and cited by the other.

**C6 — Global TTL monotonicity vs selective pinning. Stage 5 (the `GT` invariant is the best decision in the document) vs stage 7 B5 second bullet (pin only what replay reads).** Mine to resolve since the praise was mine. **Stage 5 wins on the merits, and the Q1 cut moots it.** If retention ships at all it should ship as the global invariant. Do not adopt both halves of B5.

**C7 — Detail quantity. Comprehension wants the TTL formula, the Lua scripts, `sleep_seq` increment semantics, `fire_at_ms` derivation; zoom-out says the document carries 20% fat and nine phases for a five-phase job.** The structural tension of the whole round, and it deserves a direct answer: **comprehension wins on contracts, zoom-out wins on quantity.** B1 (the TTL value), B2 (the sweep's `Running` branch) and B4 (where `Running` is written and when the epoch becomes visible) are *contracts* that determine whether the design is correct — B4 especially, since it is a fact about code that already exists and that the plan is silent on. Specify them. B3's "write the Lua out" is the one place I push back: a plan does not need the script body; it needs to resolve the key-declaration problem for a batched claim across up to 256 workflow hashes (a genuine design constraint) and to delete the dangling "below" that points at a listing the document never contains. Adopt B3's constraint half, reject its listing half. And note again: the Q1 cut deletes B1 outright.

**C8 — Multi-node. Stage 7 M5 (require a store-held singleton lease so a second replica refuses to run its timer thread) vs §3's "single-node by construction" and YAGNI.** **Diagnosis right, remedy oversized.** M5 is correct that `immortal:timers` is the first shared durable state that *drives dispatch*, and correct that a k8s deployment defaults to two replicas. But a renewed singleton lease is leader election added to a plan whose §3 says HA is a separate todo, and the server is already unsafe with two replicas today (in-process queue, in-memory registry, in-process result channels) — sleep does not create the hazard, it makes the misdeployment look plausible. Take M5's own "at minimum": a deployment-notes item plus a loud startup log. Do not build the lease.

**C9 — Operator force-wake. Stage 7 M6 vs YAGNI.** At 90 days M6 is compelling; at 24 h it is a convenience. **Dissolved by the cut** — record it as a non-goal, do not build the endpoint.

**C10 — Guarding the swallowed sleep. Stage 7 B2 (server-side: refuse a terminal result over a persisted `Sleeping` at an unadvanced epoch) vs stage 5 finding 5 (SDK-side: `sleep_requested` on `WfContext`, checked in `workflow_thread`).** Two guards for one footgun; building both is over-engineering. **B2 wins, and I withdraw my own remedy.** The parent verified the hole: `completed_workflow_inner` guards only on epoch (`service.rs:337`) and owner (`:342`) and never reads the persisted status, so a run that swallowed `SleepRequested` and reported `Completed` at an unchanged epoch passes both guards and overwrites `Sleeping`. B2's guard is one branch beside a check the plan already cites, cannot be bypassed by user code, and — importantly — is *generally* valuable beyond sleep, which is an argument for where it belongs (see Q4). The SDK guard is free defence in depth later.

---

## 3. The phase plan, and where P0 belongs

### The phase list

Nine phases for this job remains over-decomposed, and the Q1 cut makes the right shape obvious:

- **P0** — the harness (but see below: this should not be a sleep phase at all)
- **P1** — proto + timer store + `Sleep` RPC (old P2+P3+P4; their only external observable is "the RPC schedules a timer", and the intermediate end states are "the tree builds" and "a test client can drive it")
- **P2** — the sleeping state + the wake (old P5+P6)
- **P3** — the SDK (old P7)
- **P4** — surfaces, `README.md:221`, `worker-protocol.md` (old P8)

Retention leaves v1 entirely. That also removes **the hardest ordering constraint in the pair**: old P1's "Land the replay plan's `activity_id` reshape, and any format change the auth work wants, before it," where "the auth work" is an unlinked referent with four candidate documents in `docs/` (comprehension M10) and the constraint is irreversible by the document's own argument. Worth stating plainly to the parent: **the 90-day commitment is what couples sleep to the auth work and to the replay plan's format change. Cut it and three workstreams decouple.**

### P0 is correctly prioritised and incorrectly owned

The harness is in the plan that ships *second*. Replay P0a ships first; replay's §11 says sleep's P0 owns the harness its tests need; replay's front matter says "Depends on: nothing unbuilt," which its own critic's M2 correctly calls false. The true order is sleep-P0 → replay-P0a → sleep-P1 → … — a harness phase from document B sandwiched before document A's only shipping phase, stated in neither front matter.

That is a defect of the split, not of either plan, and the fix is ownership, not sequencing. **Lift the fixture out of the sleep plan.** I verified the scope: `src/testing.rs` builds only an axum router over `unconnected_redis_pool()`; `redis_pool_from_env` (`:46`) is genuinely callerless; and the spawns at `src/server.rs:203-206` (`workflow_queue_thread`, `activity_queue_thread`, `call_queue_thread`, `watchdog`) return nothing, so making the service droppable means changing **production code**, not test code. A fixture that starts the gRPC service plus the queue threads plus the watchdog over a real store, registers a real worker with named workflow and activity types, and returns shutdown handles is the project's missing integration-test harness — the thing `README.md:39` has as todo item one. It is not a sleep deliverable.

Recommendation: the fixture becomes its own short plan (or replay's P0-zero, since replay ships first), depended on by sleep §8 and replay §11. The two sweep-specific hooks ("run one sweep pass synchronously", "claim a timer without reaping it") stay in the sleep plan, where they belong.

One sizing observation the parent should weigh: as written, P0 is the **largest unestimated item in the document** and occupies one bullet, while §15's six already-answered decisions occupy twenty lines. For a project with zero integration tests, P0 is plausibly as much work as P2 through P8 combined. A plan whose emphasis is inverted like that will be mis-scheduled.

---

## 4. Does anything suggest the design should be reconsidered rather than patched?

Yes — one thing, and it is not sleep.

Line up the mechanism findings:

- Stage 7 B1 / stage 5 finding 2: the notification §9.5's whole argument turns on is a *different* notification than the one §9.4 names.
- Stage 7 B2 (parent-verified): `completed_workflow_inner` applies a result's status without ever consulting the persisted status.
- Stage 7 B3: the reply chosen for a fenced-out run tells it to continue.
- Stage 7 M9 (parent-verified): `execute_workflow` waits on a 100-slot broadcast with lag swallowed.
- Comprehension B4: nobody can say where the status returns to `Running` or when the epoch bump becomes visible.
- Comprehension B2 / stage 5 finding 1: the sweep's `Running` branch is specified three incompatible ways, because `Running` means both "already woke, reap" and "has not reported sleeping yet, wait".
- Replay critic B1 (parent-verified): `workflow_id` has no reuse policy anywhere in `src/`, so "resume" and "re-start" are the same transition.

These are not seven unrelated bugs. Six of the seven are one defect: **the workflow's persisted lifecycle is not a state machine, and nothing in the engine treats it as one.** `completed_workflow_inner` writes `end_time` before it inspects the status; it applies a terminal status over `Sleeping` without checking; `register_worker` re-adopts anything that is not `Completed`; `resurrect` filters on `Running` by convention; the transition points for `Running` and the epoch are undocumented; and a client-supplied id collapses start and resume.

Sleep is the first feature to add a **non-terminal, non-running** status, so it is the first feature that forces the question. Every patch the reviewers propose — gate this send, add that arm, check the status before applying a result, discriminate `Running` by epoch — is a local repair to one edge of a transition table that is nowhere written down. That is the standard's "workarounds vs structural fixes" clause, and §7 earns credit for applying exactly this reasoning to TTLs while nobody applied it to status.

**The reconsideration is not of sleep's mechanism — it is of its precondition.** Write the workflow status transition table: the variants of `history::Status`, which transitions are legal, who writes each and at what point, how the epoch moves relative to each, and what happens to an illegal transition. This is cheap — five variants, and all the transitions already exist in code; nobody has written them down — and it is the natural single home for stage 7 B2's guard, stage 5 finding 1's `(status, epoch)` discriminator, comprehension B4, §9.6's re-attach arm, `resurrect`'s `Running` filter, and the replay critic's B1.

**Where it goes:** not the sleep plan, and arguably not the replay plan. `docs/worker-protocol.md` is the normative document, already defines *epoch*, and already owns the orphan path and capacity. Adding one section there also fixes the defect both plan headers share — they each claim worker-protocol defines *fence* and *owner*, and it defines neither (comprehension M5, parent-verified: grep returns 0).

Two smaller items in the "reconsider, do not patch" bucket:

- **The `duration` field is advisory after the first call at a position** (stage 7 M11) and the document never says so. A reader who sees `duration` in `RequestSleepOptionsV1` will not guess it. Say it in §5 step 1 — *and* take M11(b), which is free: the record already stores `duration_ms`, so comparing it against the request yields detection for the one divergence class the fingerprint mechanism can never cover. Free detection for the plan's largest blind spot is worth one comparison.
- **Positional sleep identity is the right design** and should not be reopened. It matches the activity-position model the sibling plan establishes; consistency matters more than the alternatives, none of which are available in Rust without macro support. Keep it, state its limit.

---

## 5. Did the split create a new class of defect? Was it still correct?

### The seam inventory

1. **Dependency inversion.** Replay declares "nothing unbuilt" while its tests depend on sleep's P0; sleep depends on replay's P0a; neither front matter states the merged order. (Stage 5 finding 12, replay critic M2, replay structural 6.)
2. **A mitigation credited across the seam that is out of scope on the other side.** §12's divergence row credits the fingerprint check, which is replay P0b/P0c; the declared dependency is P0a only and P0c ships default-off. (Comprehension M6, stage 7 B4.)
3. **A deferral handed to a section that does not discharge it.** Replay §9's last row and D2 defer the long-gap dead-owner case to "`sleep-plan.md` §9"; it is actually discharged, well, in §10.3, with no back-reference. (Comprehension M15, replay structural 5, sleep structural Major 4.)
4. **A shared contract over-claimed identically in both headers.** *fence* and *owner* are claimed as worker-protocol terms; worker-protocol defines neither. Replay additionally claims *task queue*, which it never uses. (Comprehension M5, replay structural 7.)
5. **Divergent fence semantics.** Replay fences lower-than with `Aborted`, non-retryable; sleep fences equality and answers `Elapsed`. Two rules for one concept, each defensible alone, neither stated as *the* rule. (Replay critic N4, stage 7 B3.)
6. **Front-matter asymmetry.** Replay records "Split from"; sleep records no "Split to", so a reader holding revision 1 cannot find where §4 and §6.1 went. (Sleep structural Major 3.)
7. **The format-freeze schedule is asserted from both sides and owned by neither.** Replay §7.2 says "last cheap format break, land this first"; sleep P1 says the same from the other side and adds an unlinked "the auth work". The project's one irreversible ordering constraint is stated twice and scheduled nowhere. (Comprehension M10.)
8. **Observability asymmetry.** Sleep specifies `TimerMetrics` field by field; replay asserts three counters and a timeline variant against tests and a *phase gate* and specifies none. (Replay structural 2.)

### Is it a new class?

Partly. Items 3, 4, 6 and 8 are ordinary cross-reference hygiene — cheap, annoying, not a class. Items 1, 2, 5 and 7 are the real one: **the split put a correctness argument's premise in one document and its conclusion in the other, with no mechanism that fails when the premise does not ship.** Sleep's §12 says divergence is handled; the handling is a default-off flag in another document's third phase. Sleep's fence is safe because the sibling's fence stops the stale run; the sibling's fence has different semantics and a different reply. Sleep's P1 is safe to land after the format break; the format break is scheduled in neither. Each reads as discharged inside one file and is undischarged across the pair.

A pattern worth naming for future reviews: **the seam defects cluster precisely where each document is crediting the other's work** — "the replay plan's fingerprint check fails the run", "the replay plan's `start_activity` fence is what stops it doing damage", "`sleep-plan.md` §9 must state it". A document is least skeptical about a claim it attributes to a sibling. Every cross-document claim of the form "X is handled there" should name the *phase* and its *default configuration*, not just the document.

### Was the split still correct? Yes.

I want to be unambiguous, because the inventory above could be misread as "merge them back." The split's stated reason still holds and is sound: the replay fix is live today independent of sleep, has a wider blast radius, and needs a rollout gated on a production metric reading zero — which, as the replay critic's M4 observes, is not a code milestone and cannot be expressed as a phase. Merging would put a default-off strict-mode flag and a 90-day format commitment into one phase list, which is what revision 1 failed for. And the split demonstrably worked: revision 2 of the sleep plan is a far better document than revision 1, and the replay plan is a coherent artifact in its own right.

What the split needs is not reversal but **a third artifact for the contracts neither plan owns.** Three things live in the seam and should be lifted out of both:

- **(a) The shared status/fence contract** → `docs/worker-protocol.md`: the status transition table from Q4, the single epoch-fence rule, what "fenced" means, and what reply a fenced caller gets. This also makes the two headers' claim about *fence* and *owner* true.
- **(b) The integration-test harness** → its own plan, or replay's P0-zero since replay ships first. Per Q3.
- **(c) The format-freeze schedule** → one ordered list naming every format change that must land before retention, with the auth document named by path. With retention out of v1 this stops being urgent, which is a further argument for the Q1 cut.

Lift those three and each plan's dependency on the other reduces to a single phase reference, and seam items 1, 2, 5 and 7 all dissolve. That repair is cheaper than merging and strictly better.

---

## What to cut

| Cut | Where | Why |
| --- | --- | --- |
| **§7, §7.1, §7.2 and phase P1 in full** | §7, §8 | Cap sleeps inside `immortal_ttl()`; deletes a phase, a store precondition, an eviction requirement, a format freeze and a decision. Refile as its own plan. |
| `workflow_key_set` factoring | §7.1 | No second key list exists once the TTL raise is gone. File `delete_history`'s two gaps separately. |
| `claim_attempts`, `IMMORTAL_TIMER_MAX_CLAIMS`, the timer-initiated `Failed` | §9.1, §9.3, §12, §13 | Guards a condition §12 says self-heals; gives the timer subsystem authority to fail user workflows. |
| `IMMORTAL_MIN_SLEEP_MS` and duration rounding | §9.2, §13 | Exists only to paper over the `Running` ambiguity; disappears when the sweep discriminates on epoch. |
| `TICK_MS`, `BATCH`, `LEASE_SECS` as env vars | §13 | `const`s in `timer.rs`, matching `CLAIM_IDLE_MS` which §4 already reuses. §13 goes from seven rows to two. |
| The `alerting/mod.rs` overdue-timer alert | §11 | Six touch points in a single-rule module; ship `oldest_overdue_ms` as a metric and file the alert. Make §11's own escape hatch the plan. |
| The notification *restructuring* (keep only the `WorkflowResult` gate) | §9.4 | Changes the public Socket.IO surface for every terminal status; not required for sleep. |
| The P0 harness, as a sleep deliverable | §8 | Project infrastructure both plans need; owned by the plan that ships second. |
| `IMMORTAL_MAX_SLEEPING_WORKFLOWS`, the `maxmemory-policy` startup probe, the singleton lease, the force-wake endpoint | proposed in stage 7 M5/M6/M7 | All are consequences of the 90-day cap or of an HA posture §3 scopes out. Do not add them. |
| §15 D1, D2, D3, D5, D6 | §15 | D1's phase is gone; D2 is decided in §9.5; D3 is a two-minute call; D5 is answered by §9.4; D6 invites premature tenancy with one defensible branch. Leaves D4. |
| Four of nine phases | §8 | P1/P2/P3 (proto, store, RPC) are one unit; P4/P5 (state, wake) likewise. |

## What to add

1. **Gate the `Notification::WorkflowResult` send at `src/service.rs:527-543` on the `Sleep` arm.** One condition, required, currently named nowhere. Assert in §14 test 1 that no `WorkflowResult` is observed during the sleep window. (Stage 7 B1 / stage 5 finding 2.)
2. **The server-side guard:** `completed_workflow_inner` refuses a terminal result when the persisted status is `Sleeping` and the result's epoch has not advanced. One branch beside the check at `service.rs:337`. Add the failure mode to §12 and a test that a workflow deliberately swallowing `SleepRequested` fails loudly. (Stage 7 B2, parent-verified.)
3. **One authoritative sweep state machine**, a four-way match on (status, epoch comparison), stated once, with §9.2, §12 and §5 step 8 citing it rather than re-describing it. (Stage 5 finding 1 / comprehension B2.)
4. **State where `Running` is written and when the epoch bump becomes visible** — enqueue or dispatch — and reconcile §12's "No worker on the task queue at wake" row with the answer. This is a fact about existing code and the sweep cannot be written without it. (Comprehension B4.)
5. **One fence rule shared with the sibling, and a fenced run must unwind, not continue.** `Status::aborted` naming both epochs, classified non-retryable, matching `replay-correctness-plan.md` §7.1. Reserve `Elapsed` for "this timer already fired for the live run". (Stage 7 B3 / replay N4.)
6. **Return a sleeping status from `ExecuteWorkflow`** rather than holding the call; `WorkflowResultV1.sleep` already exists. Fix or document the `RecvError::Lagged` swallow at `grpc.rs:803`. (Stage 5 finding 4 / stage 7 M9.)
7. **State that `duration` is advisory once a record exists at a position**, and compare the stored `duration_ms` against the request to emit a divergence signal. Free detection for the plan's one uncoverable blind spot. (Stage 7 M11.)
8. **Three non-goals:** replaying a workflow whose code changed across the wake (with the shipping detection configuration named); undetected divergence at a sleep position; no operator force-wake or reschedule. (Stage 7 B4, M6, M11.)
9. **A `Split to:` front-matter field**, and one merged ordered sequence naming where replay P0a and the harness slot in. (Sleep structural Major 3, stage 5 finding 12.)
10. **A status transition table in `docs/worker-protocol.md`**, cited by both plans — the structural fix behind items 2, 3, 4 and the sibling's B1. (Q4.)

---

## What the plan still gets right and must not lose

§4's rejection of keyspace-expiry notifications and `src/cron.rs`; `resurrect`'s body factored rather than copied; the `AlertingMetrics` shape; the claim-and-lease shape reused from the alerting evaluator *including* its 60 s constant; the `OnceLock` config idiom; `simd_json`. I re-checked for reinvention and found none — every new component in this plan has a named in-tree precedent, which is the best reuse discipline in this repo's docs. §3's honesty that "Wake in 30 days unless the user upgrades first" **cannot** be expressed is still the single most important sentence for anyone deciding whether to adopt v1. §7.2 argues against its own feature in public; that reasoning should survive verbatim into the retention plan. And §14 test 9's second half — a test justified by the bug it would have caught — is a pattern the rest of the suite should copy, even though that particular test leaves v1 with its phase.

**Gate recommendation:** return to the author with the cut as the first instruction, not the fixes. Decide the cap, delete P1 and lift the harness; then fix items 1-7 against the smaller surface. Re-review the result rather than the current text — roughly a third of the accumulated findings have no target once the cut lands, and attempting them all against revision 2 as written will produce a larger document than the one that failed revision 1.
