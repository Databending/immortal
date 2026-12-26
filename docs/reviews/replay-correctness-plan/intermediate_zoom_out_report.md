# Zoom Out Review (Pass 2) — `docs/replay-correctness-plan.md`

**Reviewer:** Skeptical Architect (Zoom Out Goldfish), Mode: REVIEW
**Target:** `/Users/adam/Documents/databending/immortal/docs/replay-correctness-plan.md` (321 lines, read in full, unchanged since pass 1)
**Standard:** `/Users/adam/.claude/plugins/cache/egm/egm/0.1.0/resources/document_standards/zoom-out-standard.md` (read in full)
**Prior reviewer output read in full:** stage 5 (my own), stage 6, stage 7; plus `docs/sleep-plan.md` and `reviews/sleep-plan/rev2/critic_report.md`
**Tree re-verified this pass:** `src/service.rs` (`start_workflow_internal` :2557-2595, dispatcher epoch :2221-2244, dedup arms :1674-1840, `resurrect` :2463-2554), `src/grpc.rs` (`start_activity` :899-980, `execute_workflow` :752-806, `start_workflow` :807-812), `src/history.rs` (:97-173), `src/history_metadata.rs` (:538-706), `src/logging_state.rs`, `src/cron.rs` (:238-277), `immortal-lib/src/lib.rs` (:108-130), `immortal-worker-lib/src/models/workflow.rs` (:28-212), `docs/worker-protocol.md` §7-§8, `README.md`

---

## Verdict

**Request changes — but a smaller plan than any of the three prior reports asks for.**

The stage-7 workflow-id finding is real and I confirmed its mechanism independently. It is **not fatal to position-only identity**, and the remedy the design critic proposes is the more expensive of the two options *and* has an unstated prerequisite identical to the cheaper one's entire content. Enforce id uniqueness in P0a; reject execution-scoped identity for v1.

On size: the **change** has not outgrown the defect — the forced work is one SDK format string, two server guards, one free comparison and one protocol-doc amendment. The **document** has outgrown it. Roughly half of it (§8's persisted fingerprint, §12, three of seven tests, D4, and the Observability/Failure-modes sections stage 7 wants added) serves the narrower half of divergence detection, which after this pass should be demoted to elective and shrunk, not specified further. Three reviewers are currently pulling the document toward being ~40% longer. Two of their demands are right and cheap; most of the rest evaporate if §8's new persisted field is cut.

Context sufficiency (standard §0): **pass**, unchanged. Root problem focus (§1): **pass**, unchanged — with one correction to my own pass-1 reasoning, below.

---

## 1. The workflow-id reuse finding: not fatal, and the cheap answer is the right one

### What I verified

Confirmed, independently of the parent's note:

- Dedup is keyed **solely** on `(workflow_id, activity_id)` — `ActivityHistoryMetadata::get_opt(&mut con, &activity_options.workflow_id, &activity_id)` at `src/service.rs:1679`, where `activity_id` is the SDK's `idempotency_key` (`:1677`). Nothing else participates. Under `{workflow_id}:{seq}`, a second execution of one id hits the first execution's records.
- `WorkflowIdReusePolicy` exists only in `immortal-worker-lib/src/models/workflow.rs:184-200`, reachable only through `WorkflowOptions.id_reuse_policy` (`:205`), which is referenced once more as `default_options` (`:27`) and **never read anywhere**. There is no wire field: `ClientStartWorkflowOptionsV1` has no reuse-policy member. It is dead SDK surface, not a half-wired feature.
- `start_workflow_internal` (`:2557`) accepts the client-supplied id and enqueues. No existence check anywhere on the path.
- The dispatcher computes `epoch = m.epoch + 1` unconditionally (`:2229`).

**So the hazard is real: after P0a, re-starting an id within `IMMORTAL_TTL` silently serves the prior execution's outputs at every position.** That is the inverse of §1's defect and it is silent where the original is loud. It must be closed in P0a. On that the design critic is right and the plan is wrong.

### The decisive fact the design critic missed

**Execution-scoped identity does not solve this more cheaply. It may not solve it at all, because it requires the exact primitive that uniqueness enforcement *is*.**

`resurrect` resumes a workflow by calling `start_workflow_internal` with a hand-rebuilt `ClientStartWorkflowOptionsVersion` carrying the same `workflow_id` (`src/service.rs:2522-2545`). `sleep-plan.md` §9.3's `requeue_from_history` is specified to do the same. A client start and a resume therefore arrive at the identical function with byte-identical option shapes. The server has **no way to tell them apart today**.

Now try to mint `execution_id` "once at a genuine start and preserve it across every resume". The dispatcher's only available rule is: *if metadata exists, inherit its `execution_id`; else mint one.* A deliberate re-start has existing metadata, so it inherits the first execution's `execution_id` — and the bug reproduces, byte for byte. The remedy only works once you can distinguish start from resume, which is the same new primitive that "reject a duplicate start" needs and nothing else.

Once that primitive exists (one `StartKind { Client, Resume }` parameter on `start_workflow_internal`; the three client callers — `grpc.rs:758`, `grpc.rs:812`, `src/api/v1/run.rs:38` — pass `Client`, `resurrect` and the future `requeue_from_history` pass `Resume`), compare the marginal cost:

| | On top of `StartKind` |
| --- | --- |
| **Reject duplicate** | One `WorkflowHistoryMetadata::get_opt` in the `Client` branch, one `Status::already_exists`. No proto change, no SDK change, no key change, no new persisted field, no new user-visible identifier, no migration question. |
| **Execution scope** | All of the above *plus* a new metadata field, a new `StartWorkflowOptionsV1` proto field (regenerate + another `worker-protocol.md` amendment), a new `WfContext` field, a third segment in the activity key (so §7.2's blast-radius list and `alerting::fingerprint()` churn further), an answer for "what is the execution id of a pre-upgrade record", and a new concept in the HTTP views. |

### Incidence, which re-prices the severity

The design critic argues "stable, business-meaningful workflow ids are the whole point of accepting a client-supplied id… the repo already ships a cron manager". Checked, and that overstates it:

- `src/cron.rs:245-258` calls `start_workflow_v1(v1.input, &v1.workflow_type, &v1.task_queue)` — it **discards** `v1.workflow_id`.
- `immortal-lib/src/lib.rs:108-130`, the shipped client helper, has no `workflow_id` parameter at all; it sends `..Default::default()`, so the server mints a UUID (`service.rs:2567`).
- `execute_workflow` does `Uuid::parse_str` on the returned id (`grpc.rs:756`), so a non-UUID client-supplied id **errors on that path anyway** (after enqueueing — a separate small defect worth one line somewhere).

The only ways to set a stable id today are a hand-built `StartWorkflow` gRPC message or the HTTP `POST /run` route. So the guard costs essentially nothing to adopt — **no shipped caller can trip it** — and no present demand justifies the expensive remedy. That is the YAGNI reading and it is decisive here.

### What belongs in P0a

**Blocker — §6, §7, §10 P0a.** Add to P0a: `StartKind` on `start_workflow_internal`, and in the `Client` branch reject with `AlreadyExists` when a `WorkflowHistoryMetadata` record exists for that id. State the resulting contract in §6 and in the `worker-protocol.md` amendment: **a workflow id identifies one execution for as long as its history exists.** Note three things the plan must not leave implicit:

1. The guard must reject on *any* existing record, not only non-terminal ones. Rejecting only `Running` leaves the hazard fully open — a `Completed` workflow's records are exactly what would be served stale.
2. Placement: pre-enqueue in `start_workflow_internal`, not at the dispatcher's existing metadata read (`:2224`). The dispatch-time variant is free but fires after `StartWorkflow` already returned `Ok(workflow_id)`, so the caller never learns. One store read per workflow start is the right price for a visible error.
3. This is a **user-visible API break**: a caller that re-starts an id today and expects re-execution now gets `AlreadyExists`. State it. It is strictly louder than either failure mode it replaces.

**Reject execution-scoped identity for v1**, and say so in §5 as a row, with the trigger that would buy it: a stated demand to reuse a business id *within the retention window*. Record the real cost honestly — the id is burned for `IMMORTAL_TTL` (3 days), and **for 90 days once `sleep-plan.md` P1 lands**. That makes the decision schedule-sensitive, which §13 must say: this decision gates P0a, and if the answer is ever revisited it must be revisited **before sleep P1**, because after that the key-format break the plan calls "the last cheap one" is no longer cheap.

---

## 2. Is this still worth making at this size?

**Yes for the change. No for the document.** Separating the two is the whole answer.

Forced work, after this pass — every item compelled by the defect or by closing a hazard the fix opens:

| Item | Size |
| --- | --- |
| SDK key format (`workflow.rs:88`) | one format string |
| `start_activity` epoch fence (§7.1) | ~20 lines; non-retryable classification already satisfied (`worker.rs:1359`, `_ => false`) |
| Workflow-id uniqueness guard (§1 above) | one enum param, one existence check, one status |
| `activity_type` equality in the dedup path (§3 below) | one comparison, zero reads, zero new fields |
| `worker-protocol.md` §8.2 amendment | one doc section |
| Accepting §9's `Failed`-row semantics | no code; a decision |

That is a small, well-targeted change. It is **not** over-engineered and it is squarely on the root cause.

Elective remainder, which is roughly half the document: §8.1's persisted field and plumbing list, §8.2's absent arm, §8.3, §8.4, §12's flag, §10 P0b/P0c, tests 4/5/7, D4, plus the Observability and Failure-modes sections stage 7 asks to add and the metric/timeline/field specifications stage 6 requires. All of it serves exactly one divergence class: **same activity type at the same position with a different input**. After the free `activity_type` check lands, that is the narrow residue, and it is the only class with a nonzero false-positive rate.

**Recommendation:** keep §8 in the document, cut it to about half a page, and demote it to a non-gating follow-up phase. Do **not** split it into a third document — the seam defects catalogued in §5 below are the price of the last split, and a second split would multiply them for a section nothing depends on. `sleep-plan.md` already depends on P0a only, so the demotion costs that plan nothing.

---

## 3. The `activity_type` check: the design critic is right, and it is cheaper than he claims

**Verified.** `activity_type` is stored unconditionally in the activity hash (`history_metadata.rs:669-670`), parsed unconditionally (`:591`), and is a field on the struct the dedup path *already holds* — `existing: Option<ActivityHistoryMetadata>` from the `get_opt` at `service.rs:1679`. Comparing `activity_options.activity_type` against `existing.activity_type` immediately before the status match at `:1708` costs **zero extra reads, zero new fields, zero write sites, zero migration, and has no false-positive mode** — unlike the input fingerprint, a type string cannot be re-serialized differently by a different process. And because the field was always written, there is no "absent" population to carve out.

**Major — §8, §10 P0a (lines 170-233, 249-253).** Bundling this behind P0b/P0c's observe-then-enforce gate is unjustified, and §7 (lines 130-133) argues for its own detectability while never scheduling the detection. Move an unconditional `activity_type` equality check into P0a and make it fatal immediately, no flag. This closes the silent-wrong-payload window the design critic identifies in B3, and it makes P0a's "blast radius is one-directional" claim true for the dangerous case rather than false.

**On the error channel — take the cheap option, and stop deferring the choice.** My pass-1 B1 said "pick one" between the handler and the dispatcher. Having now re-read `grpc.rs:899-980`, the choice is not symmetric and the document should take the cheap side: the dispatcher's cached-failure arm (`service.rs:1793-1812`) already delivers `ActivityResultV1 { status: Failed(Failure { message }) }` over the oneshot, and the SDK's `activity()` already turns that into an immediate `Err` with no retry (`workflow.rs:151-153`). That is exactly the unwinding §8.4 wants, and "a named position" is satisfied by the message. Retyping the oneshot to `Result<ActivityResultV1, Status>` and touching every `tx.send` site buys only a status code. **Specify divergence as a `Failed` activity result whose message names the position; drop `Status::failed_precondition` from §8.4 and from test 5.** The epoch fence stays a real `Status::aborted` in the handler, because it must refuse *before* anything is enqueued — and the document should say that is why the two guards differ, rather than leaving the asymmetry unexplained.

---

## 4. Where the reviewers pull in opposite directions, and who wins

**(a) Design critic's expansion vs. the standard's YAGNI clause.** Stage 7's recommendations, adopted wholesale, roughly double the plan: `ctx.now()` pulled in-scope, per-workflow-type strict mode, a workflow-input fingerprint checked at dispatch, three field renames, `Worker::activity` deleted. Adjudication:

- **Accept, free:** rewriting §6's third clause as a data-flow rule ("no value that can differ between runs may enter an activity input") with timestamps and UUIDs named. It is strictly more accurate than the control-flow wording and costs one paragraph. Adding `ctx.epoch` to the prohibition likewise.
- **Accept, one line:** deleting `#[derive(Clone)]` from `WfContext` (`workflow.rs:38`). §6 line 114 says "The SDK cannot enforce this at compile time"; for the fan-out clause that is false, because `activity` takes `&mut self` so cloning is the only fan-out route. Replacing a documented contract clause with a compile error is a net *reduction* in surface. Make `epoch`/`activity_seq`/`client` private in the same edit — the plan's own contract is meaningless while `pub activity_seq` lets an author desynchronise positions.
- **Reject, YAGNI:** `ctx.now()` in scope (§4 and D3 are right that it is a follow-up; pulling a new memoised primitive into a bug fix is exactly the scope creep the standard forbids), per-workflow-type strictness (needs a registration-time config surface that does not exist, for a flag that should be temporary), and the workflow-input fingerprint (a second detector for a storage failure nobody has observed).
- **Defer:** the three-way `hash`/`fingerprint`/`hash` rename. Real confusion, but it is P0b-or-later surface, and if the new persisted field is cut (below) two of the three names never come into existence.
- **Reject on the facts:** deleting `Worker::activity`. It has no in-tree callers; the plan should state in one sentence that requests carrying no `idempotency_key` are not replay traffic and bypass the fence. Deleting public API is a bigger change than the sentence.

**(b) Stage 6 + stage 7-structural want more document; the standard wants less.** Stage 6 requires the metric named, the timeline variant's fields enumerated, the "absent" encoding specified, the fence's branch table completed, "position" defined. Stage 7-structural requires an Observability section and a Failure-modes table. Taken together that is ~60 added lines, almost all of it describing P0b/P0c.

Resolution: **cutting §8.1's new persisted field in favour of recomputing the fingerprint from stored input removes more reviewer findings than any other single edit.** It eliminates stage 6's D1 (production site), D6 (absent encoding) and test 7; my pass-1 M4(a) and M4(b); §8.2's third arm; one of the three "hash"es in M6/F3; and D15. The recompute is available: `activity_type` and the input `BlobRef` both come back from the `get_opt` the dedup path already makes, and `ActivityHistory::hash` (`history.rs:120-137`) is the function. The cost is one blob load per verified position, the same class of operation the `Completed` arm already performs at `service.rs:1715`.

The demands that survive and should be met:

- **Define "position" once** (stage 6 D3, design N1). It is the SDK's `activity_seq`, not `ActivityHistory.index`, which `grpc.rs:910` derives from history length and which therefore disagrees on replay. This is one sentence and it is load-bearing for three tests.
- **Name the counters, reusing the existing pattern** (my pass-1 M5, stage 6 D4, structural 2). `src/logging_state.rs` is the precedent and I re-verified it: a `static LOGGING_METRICS: LoggingMetrics` of atomics (`:18-40`), a `#[derive(Serialize)]` snapshot (`:42-58`), `logging_metrics_snapshot()` (`:60`), served on an existing route; the file header even explains why it lives in the library. Two counters on that pattern, one sentence. That satisfies the Observability demand without a new section.
- **Complete the fence's branch table** (stage 6 D7) — equal, higher, metadata absent, read failure. Four rows. This is P0a and must be unambiguous.

Everything else stage 6 and stage 7-structural ask for is P0b/P0c specification that should not be written until P0b is actually scheduled. **A dedicated Failure-modes table I would decline**: §9 plus the four fence branches plus §8.3's false-positive list cover it, and for a plan this size a thirteen-row table copied from a sibling is symmetry for its own sake.

**(c) Stage 7-structural's "Configuration before Testing" vs. cutting §12.** If §8 is demoted, `IMMORTAL_REPLAY_STRICT` goes with it and §12 shrinks to a cross-reference to `IMMORTAL_TTL`. The ordering complaint, the `OnceLock`-per-test constraint (stage 6 D12, my N2), and the whole flag-lifecycle question (my N3) all disappear from the critical path. Cheapest resolution wins.

**(d) `sleep-plan.md` critic B4 vs. this plan's phase split.** The sleep critic argues sleep's declared dependency on P0a alone is insufficient because §12's divergence row credits P0b/P0c. That pulls toward raising sleep's dependency to P0b. **It should not win.** The right fix is in the sleep plan — correct its §12 row and its goal 3 — plus the `activity_type` check landing in P0a, which gives sleep a real divergence guard for the loud class at zero cost. Raising the dependency would put a production-metric rollout gate in front of a timer feature, which is precisely what the split existed to prevent.

---

## 5. Did the split create a new class of defect? Yes — and the split was still correct

A new class, yes: **every blocker now in the seam is a reference-or-ownership defect, not a design defect.** Six of them, all independently confirmed across the two documents:

1. Harness ownership inverted: this plan's entire test suite, including test 1 ("the test that fails today"), is gated on `sleep-plan.md` §8 P0 (line 268), while line 4 says this plan ships first.
2. §9's deferral points at `sleep-plan.md` §9 (line 245, echoed in D2 line 311); the content is in that document's §10.3.
3. `sleep-plan.md` §12's last row credits "the replay plan's fingerprint check" — work that plan explicitly does not depend on and that ships default-off.
4. `worker-protocol.md` §8.2's amendment is scheduled in sleep P8 (line 238) but nowhere here, although this is the plan that makes the breaking change — against a section whose own text says "Do not do it unilaterally."
5. The "last free format break" argument is load-bearing for the build order and is stated in both documents, in neither as a single owned fact.
6. Front matter records the split in one direction only.

None of these existed before the split and none is a design error. **The split was correct**, and two facts settle it: `sleep-plan.md` depends on **P0a only** (its line 9), and P0c's gate is a production metric reading zero, which no timer plan's phase list can hold. The replay fix also has consumers — `resurrect` (`service.rs:2463`) and the watchdog orphan requeue — with nothing to do with sleep.

**Remedy, cheapest form (Major):** one **Build order** block in this document's front matter, stated once and referenced from `sleep-plan.md` rather than restated — `sleep P0 (harness) → replay P0a → sleep P1 → … → replay P0b/P0c, ungated`. Add the `worker-protocol.md` §8.2 amendment to P0a's scope. Fix the §9/D2 pointer to §10.3. And on the harness specifically, do **not** move it into this plan: P0a's actual regression is verifiable without any gRPC harness — a store-level test over `immortal::testing::redis_pool_from_env` (`testing.rs:46`, still callerless) that writes a record under `{wf}:{seq}` and asserts a second lookup at a higher epoch hits, plus a unit assertion on the SDK's key format. Say that in §11 and let tests 1/2/6 land with sleep P0. Moving the harness would put a fixture-building phase in front of a live money-moving bug fix, which is the same inversion from the other side.

---

## 6. Corrections to my own stage-5 report

Two, both material, offered so the parent does not carry forward my errors:

- **My B2's remediation was wrong on the facts.** I wrote that the input fingerprint "fixes a real pre-existing hole regardless of whether `activity_type` stays in the key", citing `worker-protocol.md:350-354`. Re-checked: with the epoch in the key, same-type-same-position-different-input is **unreachable** on the workflow path — within one run `seq` increments, and across runs the epoch differs. Constraint 2 is a property of the key's shape, not a live hole. So §8 cannot be justified by a pre-existing defect; it exists to cover a hazard this plan creates. That strengthens, not weakens, the case for demoting §8 to elective — and it also means the §5 row I asked for ("keep the type, drop only the epoch") is now less interesting than the two rows §5 actually needs: **reject duplicate starts** and **execution-scoped identity**.
- **My B1's "either is fine; the split is not" was too even-handed.** See §3 above: the dispatcher-side `Failed`-result option is strictly cheaper and has an in-tree precedent. The document should take it, not merely choose.

I stand by B3 (P0a's "adds no failure branch" is false and now more so), M2, M3, M5, N1 and N5.

---

## 7. New findings this pass

**Blocker — §6, §7, §10 P0a.** No workflow-id uniqueness invariant. Position-only identity requires one and the server enforces none; the dedup lookup at `service.rs:1679` is keyed on `(workflow_id, activity_id)` alone. Remedy in §1 above. *Simplicity rationale:* the plan removes the one field (epoch) that incidentally supplied execution scope, without stating the invariant it is now relying on. The cheap guard restores the invariant with one parameter and one read; the expensive remedy adds a wire field, an SDK field and a third key segment for a capability nothing in the tree requests.

**Major — §8, §10 P0a.** The `activity_type` comparison is free and wrongly gated. See §3. *Simplicity rationale:* the cheapest, false-positive-free half of the promised detection is deferred behind the expensive half's rollout gate, leaving P0a — the phase a dependent plan builds on — with a silent wrong-payload window that P0a itself creates.

**Major — §8.4, §11 test 5.** The error contract should be a `Failed` activity result with a position-naming message, not `Status::failed_precondition`. The oneshot at `grpc.rs:906` carries `ActivityResultV1`; the cached-failure arm already does exactly this and the SDK already unwinds on it. *Simplicity rationale:* the specified contract requires retyping a channel and every send site to gain a status code over a mechanism already in the tree.

**Major — §3 goal 4.** "One epoch at a time writes to a workflow's activity records… **cannot** schedule" is an invariant the fence does not provide. The fence is a pre-queue check (`grpc.rs:899`); the record is written later in the dispatcher (`service.rs:1674` onward) with no re-check, and the gap is unbounded under a paused queue. Weaken the wording to what the mechanism gives. *Simplicity rationale:* I am **not** asking for the Lua-atomic write the design critic's M3 proposes — that is real complexity for an unmeasured race. Fixing the sentence is free; fixing the mechanism is not, and nothing yet shows it needs fixing.

**Major — front matter / §11 / P0a scope.** The build-order and `worker-protocol.md` seam defects. See §5.

**Nit — §9.** The table restates `worker-protocol.md` §8.2's dedup table (lines 339-343) with two rows changed in meaning. State the **delta** and cite the spec, rather than maintaining a second copy of it in a document that is about to amend that spec anyway.

**Nit — §2, last bullet.** "Today the epoch embedded in the key is the only thing keeping two live epochs of one workflow out of each other's activity records" is the sole justification for the largest new behaviour in P0a, and it is also — unstated — the only thing keeping two *executions* of one id apart. One clause there would have surfaced the Blocker above.

---

## 8. What to cut

1. **§8.1's new persisted `fingerprint` field and its four-site plumbing list (lines 179-193).** Recompute from the stored `activity_type` and input blob instead. This is the single highest-leverage cut in the document: it also deletes §8.2's "absent" arm (lines 202-204), §11 test 7, stage 6's D1/D6, my pass-1 M4(a)/(b), and two of the three colliding "hash" names.
2. **§12 in its entirety, from P0a.** With §8 demoted, `IMMORTAL_REPLAY_STRICT` goes with it, taking the `OnceLock`-per-test paragraph (lines 297-300), structural finding 3 (section ordering), stage 6 D12 and my N2/N3 with it. Keep one line pointing at `IMMORTAL_TTL` for §7.2's ageing-out argument.
3. **`Status::failed_precondition` from §8.4 and test 5.** Replaced by the message-carrying `Failed` result.
4. **§4's "This is the non-goal most likely to bite" and §13 D4.** The first is editorialising; the second ("does divergence deserve its own status") is a UI-greppability question that cannot be answered before anyone has seen a divergence. `Failed` is enough; delete the decision rather than carry it.
5. **Do not add** a Failure-modes table or an Observability section as separate sections. Two counters named in one sentence on the `logging_state.rs` pattern, and the four fence branches named in §7.1, cover what those sections would carry at this size.

## 9. What to add

1. The uniqueness guard and its contract, in P0a (§1 above), with the API break stated and the 3-day/90-day id-burn cost named.
2. Two rows in §5: **reject duplicate starts** and **execution-scoped identity**, the second rejected with the trigger that would buy it.
3. The unconditional `activity_type` check in P0a.
4. A definition of *position* ≡ the SDK's `activity_seq`, distinguished from `ActivityHistory.index` (`grpc.rs:910`).
5. The fence's four branches, and one sentence that requests carrying no `idempotency_key` are not replay traffic.
6. A **Build order** block in the front matter; the `worker-protocol.md` §8.2 amendment in P0a's scope; the §9/D2 pointer corrected to `sleep-plan.md` §10.3; §11 restated so P0a ships with store-level verification it owns.
7. §6's third clause rewritten as a data-flow rule, with timestamps, UUIDs and `ctx.epoch` named; and `#[derive(Clone)]` plus the three `pub` `WfContext` fields removed in P0a, which converts contract prose into a compile error.
8. A corrected §10 P0a blast-radius sentence: P0a changes recovery in three directions — cached failures stop retrying, superseded epochs are refused, and duplicate starts are rejected.
9. One new §13 decision, gating P0a: **uniqueness vs. execution scope**, with the note that its rejection branch must be settled before `sleep-plan.md` P1, after which the key-format break this plan calls "the last cheap one" is no longer cheap.

---

**Verdict: Request changes.** The fix is right, right-sized and on the root cause. One Blocker (the missing uniqueness invariant) must be closed in P0a with the cheap guard, not with execution-scoped identity. One Major (the free `activity_type` check) must move into P0a. The rest of the work is subtraction: demote §8, cut the persisted field, cut §12, and fix the seam with one build-order block rather than by moving a harness or raising a dependency. After those edits the document is shorter than it is today and the plan is materially safer.
