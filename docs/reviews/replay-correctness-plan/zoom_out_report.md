# Zoom Out Review — `docs/replay-correctness-plan.md`

**Reviewer:** Skeptical Architect (Zoom Out Goldfish), Mode: REVIEW
**Target:** `/Users/adam/Documents/databending/immortal/docs/replay-correctness-plan.md` (320 lines, read in full)
**Standard:** `/Users/adam/.claude/plugins/cache/egm/egm/0.1.0/resources/document_standards/zoom-out-standard.md` (read in full)
**Context read:** `docs/sleep-plan.md`, `docs/worker-protocol.md`, `README.md`, `immortal-lib/proto/immortal.proto`, `src/service.rs`, `src/grpc.rs`, `src/history.rs`, `src/history_metadata.rs`, `src/timeline.rs`, `src/lib.rs`, `src/alerting/mod.rs`, `src/logging_state.rs`, `src/worker_state.rs`, `immortal-worker-lib/src/models/workflow.rs`, `immortal-worker-lib/src/models/worker.rs`

---

## Verdict

**Request changes.** Not a redesign — the root-cause analysis is correct, the core fix is the right one, and I verified roughly twenty of its code citations against the tree without finding a material error of fact. But one finding is a Blocker (the plan specifies the divergence check in a component that structurally cannot produce the error it promises), and the document never considers the one smaller variant of its own fix that would make half the document optional.

**Is it the right size for the problem?** Partly. **P0a is right-sized and arguably under-sized** — the defect is a single format string plus one server-side guard, and the plan treats it that way. **P0b + P0c are roughly half the document (§8, §10, §12, tests 4, 5, 7, §13 D4) and exist to cover a hazard the plan creates for itself** by removing `activity_type` from the key. That is a defensible trade, but §5 never puts the smaller trade on the table, so the reader cannot tell whether the detector is necessary or elective. See B2/M1.

---

## Context sufficiency (§0 of the standard): **Pass**

§1–§2 state the objective and motivation in a way a fresh reader can act on: three facts, their interaction, the two live paths (`resurrect`, watchdog orphan requeue), and the user-visible consequence ("a second card charge"). I confirmed all three facts: `workflow.rs:88` builds `{workflow_id}:{epoch}:{activity_type}:{seq}`; `service.rs:1674-1678` uses that key as `activity_id` for the `get_opt` lookup; `service.rs:2229` computes `epoch = m.epoch + 1` on every dispatch. The defect is exactly as described.

## Root problem focus (§1): **Pass**

This fixes the cause (identity contains a value that changes on every resume), not a symptom. §5's rejection of event-sourced resume is correct and well-argued: `resurrect` (`service.rs:2463`) genuinely re-enqueues and re-runs from the top, so replay is already the execution model and the identity key is the only broken part. Alignment with README's "lightweight" goal holds — the fix removes state rather than adding infrastructure.

---

## Findings

### B1 — Blocker — §8.2 vs §8.4 (lines 196–233), and §11 test 5 (line 283): the divergence check is placed in a component that cannot return a gRPC status

§8.2 puts the comparison in "the dispatcher". §8.4 and test 5 require `StartActivity` to return `Status::failed_precondition` with a message naming both fingerprints.

The dispatcher cannot do that. It is a detached queue-draining task; its only channel back to the caller is the `oneshot<ActivityResultV1>` created in `grpc.rs:906`. On the RPC side, `grpc.rs:968-975` turns anything other than a delivered `ActivityResultV1` into `Status::internal("Activity failed")`. The dispatcher can deliver `ActivityResultV1 { status: Failed(Failure { message }) }` — that is exactly what the cached-failure arm already does at `service.rs:1793-1812` — but that surfaces to the SDK as an *activity failure*, not as `FailedPrecondition`. Test 5 as written cannot pass.

Compounding it: §7.1 puts the **epoch fence** in `grpc.rs:899` while §8.2 puts the **fingerprint compare** in the dispatcher, so the two new replay guards land in two different components with two different error channels for the same class of event.

**Simplicity rationale.** This is a Right Placement question (standard §3) and the plan has to answer it rather than leave two incompatible statements standing. Two coherent answers exist:
- **Both checks in `grpc.rs::start_activity`.** Clean gRPC statuses, one place to read, matches §8.4 and test 5 as written. Cost: `start_activity` must read the activity record it currently does not read (it only calls `get_workflow_activity_len`, `grpc.rs:910`).
- **Both checks in the dispatcher.** Reuses the record read it already does (`get_opt`, `service.rs:1679`), but then §8.4 and test 5 must be restated in terms of a `Failed` activity result with the divergence message, not a status code.

Pick one in the document. Either is fine; the split is not.

### B2 — Major — §5 (lines 94–101) and §7 (lines 120–136): the smaller fix is never considered, and it is the one that would cut §8 in half

The minimal change that fixes §2's defect is deleting one field from the key:

    {workflow_id}:{activity_type}:{seq}

§7 instead removes `activity_type` as well, and justifies it by detectability: with the type in the key, a diverged replay "schedules a brand-new activity, orphans the old record, and reports nothing." True — but that is today's behaviour, and it is a *missing-detection* argument, not a correctness argument. Removing the type is what converts a silent cache miss into a silent **wrong result served at the wrong position**, and that new hazard is the entire reason §8, §10 P0b/P0c, §12, §13 D4 and three of seven tests exist.

The alternatives table considers content-addressed identity (no position) and trusting the SDK fingerprint, but not "keep the type, drop only the epoch". A reader cannot see the trade they are buying.

Also worth stating plainly: the fingerprint comparison is **orthogonal to the key shape**. `worker-protocol.md:350-354` documents that the same type at the same position with different inputs already collides and returns the first call's result today. So the fingerprint fixes a real pre-existing hole regardless of whether `activity_type` stays in the key. §7 presents it as a consequence of the key change, which overstates the coupling and makes P0b/P0c look mandatory when they are schedulable on their own merits.

**Remediation:** add the `{workflow_id}:{activity_type}:{seq}` row to §5 with its actual consequence ("a diverging branch cache-misses and re-executes, as today; P0b/P0c become optional rather than required"), and say in one sentence why the plan rejects it. If the answer is "because divergence detection is worth having anyway", then say so and let P0b/P0c be justified by the pre-existing input-collision hole instead of by a hazard this plan introduces.

### B3 — Major — §10 P0a (lines 249–252): "it adds no failure branch, so it cannot make recovery worse than it is" is false, and contradicts §7.1 and §9

By the plan's own P0a scope, P0a adds two new failure behaviours:
1. The epoch fence (§7.1) introduces `Status::aborted` — a new terminal error on `StartActivity` that does not exist today.
2. The now-reachable `Failed` arm (§9, row 2) makes a cached activity failure **permanent for the life of the workflow**, where today every resume gives it a fresh retry budget. The plan names this a behaviour change in §9 and then asserts in §10 that P0a has none.

**Simplicity rationale.** This is the sentence that tells a reviewer how carefully to test P0a, and it is the wrong answer. P0a is the highest-risk phase in the plan precisely because it changes two recovery behaviours and (per M2) ships without automated tests. Rewrite it to say what it actually is: "P0a changes recovery in two directions — cached failures stop retrying, and superseded epochs get refused — and both need manual verification before P0b."

### M2 — Major — §11 (lines 263–270): the test suite for a live money-moving defect is gated on a *later* document's phase

§11 states the harness does not exist and that "`sleep-plan.md` §8 owns building it (its phase P0)". I confirmed this against `sleep-plan.md:213-222` — the harness is sleep-plan's P0. Meanwhile `sleep-plan.md:9` depends on replay **P0a**, and `sleep-plan.md:223-227` (P1) requires "Land the replay plan's `activity_id` reshape... before it."

The resulting order is: replay P0a → sleep P0 (harness) → replay tests 1–7. **The plan's entire test suite, including test 1 ("this is the test that fails today"), lands after the fix it verifies, and only if a different document's phase ships.** For a plan whose premise is "a second card charge", that is backwards.

**Remediation:** either (a) move the harness into this plan as its own P0 — it is the plan with the live defect and the stronger claim on it — or (b) name the minimal verification P0a can actually ship with. (b) is cheap and I'd argue sufficient: the key change is verifiable without any gRPC harness, because the dedup path keys purely off `ActivityHistoryMetadata::get_opt(workflow_id, activity_id)`. A store-level test over `redis_pool_from_env` (`testing.rs:46`, which the plan already notes is callerless) that stores a record under `{wf}:{seq}` and asserts a second lookup at a different epoch hits, plus a unit assertion on the SDK's key format, covers the actual regression. Say which of (a)/(b) applies rather than deferring the whole suite.

### M3 — Major — §7 and §10 P0a: `worker-protocol.md` §8.2 is normative and this plan silently invalidates it

`worker-protocol.md:325-358` is the spec for "anyone implementing a worker in another language" (its line 8). It documents `idempotency_key = "{workflow_id}:{epoch}:{activity_type}:{seq}"` as a code block, documents the dedup table, documents the two constraints that fall out, and ends constraint 2 with: *"that is a **protocol change**, and Rust and TS workers would then compute different keys for the same workflow. Do not do it unilaterally."*

This plan makes exactly that protocol change and never mentions the document outside its prerequisite-reading list. `sleep-plan.md` P8 (line 238) explicitly carries a `worker-protocol.md` update as scope; this plan has no equivalent step, so on landing the normative SDK spec will contradict the implementation at the one place that matters most.

**Remediation:** add `worker-protocol.md` §8.2 (key format, dedup table, both constraints, the fingerprint note at :356-358) to P0a's scope. While there, state the skew property, which is reassuring and currently unstated: an old SDK against a new server sends epoch-bearing keys that simply never dedup — i.e. today's bug, not corruption — so mixed-version rollout degrades safely. §13 D1 discusses in-flight *workflows* but not in-flight *SDK versions*, which is the more likely real deployment.

### M4 — Major — §8.1 (lines 172–193): the new persisted field may not be needed at all, and its site list is incomplete

Two problems, one section.

**(a) Is a new field needed?** The server can recompute a stored record's fingerprint from what is already persisted: `activity_type` (HSET field, `history_metadata.rs:591`) and the input payload (`get_blob(con, &activity_input_key(...))`, `history.rs:847`, with metadata in the `input_metadata` HSET field at `:625`). Feeding those back through `ActivityHistory::hash` yields the same value with **no new field, no three write/read sites, no `Into` edits, no "absent → unverifiable" branch (§8.2), and no test 7**. The cost is one blob read per replayed position — the same class of operation the Completed arm already performs via `blob_ref.to_payload` at `service.rs:1715`.

I am not certain recompute is the better choice (the stored field avoids a hot-path read and survives blob expiry), but the plan should spend one line rejecting it. As written it adds persistent schema for something derivable from persistent schema, which is the standard's §4 reuse test.

**(b) If the field stays, the list is wrong.** §8.1 enumerates four sites, all in `history_metadata.rs`. Both `Into` conversions copy from `ActivityHistory`, so the field must also exist on `ActivityHistory` (`history.rs:99-117`) and be set in `ActivityHistory::new` (`history.rs:138-173`) — and there is a **third** copy site the list misses: `history.rs:871` (`hash: activity_metadata.hash`) in the metadata→history load path. A plan this concrete that stops one site short of complete is worse than one that stays abstract, because the implementer trusts the list.

### M5 — Major — §8.3, §10 P0b/P0c, §12: the metric that gates enforcement has no named home and no read surface

§10 P0c's gate is "only once the mismatch metric has read zero in a real deployment". Nothing in the plan says where that metric lives or how an operator reads it. As written the gate is unexecutable.

**Reuse opportunity (standard §4):** the codebase has exactly one established counter pattern — `src/logging_state.rs`: a `static LOGGING_METRICS: LoggingMetrics` of `AtomicU64`s (`:30-40`), a `#[derive(Serialize)]` snapshot struct (`:43-58`), `logging_metrics_snapshot()` (`:60`), exported from `lib.rs:46` and served by `GET /logging/metrics`. The file's own header comment explains why it lives in the library rather than the binary. Name it: "two counters (`replay_fingerprint_mismatch`, `replay_fingerprint_absent`) added to the `logging_state.rs` pattern and exposed on the existing metrics route." That is a three-line decision that turns an unexecutable gate into a checkable one, and it costs no new infrastructure.

### M6 — Major — §8.1 and §2: the plan leaves three differently-computed values called "hash"/"fingerprint", after warning against exactly that

§8.1 closes with "a field that means two things across an upgrade is how §2's defect happened" — and then leaves the system with:
- `ActivityHistoryMetadata.hash` = the idempotency key, i.e. now `{workflow_id}:{seq}` (position, not a hash);
- `ActivityHistoryMetadata.fingerprint` = server-computed `blake3(type + input + sorted metadata)`;
- `WorkflowTimelineEventV1::ActivityScheduled.hash` = the **SDK's** `blake3(input.data)` only (`workflow.rs:97` → `grpc.rs:929`), which the plan's own §5 rejects as unfit for comparison and which `worker-protocol.md:356-358` notes is not comparable across languages.

After this plan, the value an operator sees in the timeline labelled `hash` is the one value the server deliberately does not trust, sitting next to a stored `fingerprint` it cannot be compared with. That is the next incident's debugging trap.

**Remediation:** one line in P0b — have `ActivityScheduled.hash` carry the server-computed fingerprint (it is computed in the same request path), and record in §13 that `RequestStartActivityOptionsV1.fingerprint` (`immortal.proto:223`) becomes dead and is deprecated rather than quietly retained.

### N1 — Nit — §7.1 (lines 141–150) and §2: the fence's blind spot, and "the SDK always supplies one"

`Worker::activity` (`worker.rs:1376-1399`) is a second public caller of `StartActivity` that sends `..Default::default()` — **no `idempotency_key` and no `workflow_epoch`**. It has no callers in the tree today, so this is latent, not live, but it bears on two claims:
- §2's "the SDK always supplies one ([workflow.rs:127])" is true only of the workflow path.
- The §7.1 fence rejects any request whose `workflow_epoch` is *lower* than metadata. Epoch 0 is lower than every post-resume epoch, so the first user who calls this path after a resume gets `Aborted` forever.

One sentence in §7.1 settles it: requests carrying no idempotency key are not workflow-replay traffic and either bypass the fence or are refused outright.

### N2 — Nit — §12 (lines 296–300): the `OnceLock` constraint is self-inflicted

The plan notes a process-wide `OnceLock` "cannot be varied per test inside one binary, which constrains test 4 and test 5 to separate test binaries or a non-cached accessor" — and then leaves the choice open. There is a third option that avoids both: read the flag once at service construction and hold it on `ImmortalService`/`AppState` (which already carries boot-time config such as `pub_key`). The service is constructed per test, so the constraint disappears, and request-time behaviour stops depending on process-global state. Also the right layer under standard §3.

### N3 — Nit — §12 and §10 P0c: `IMMORTAL_REPLAY_STRICT` has no exit

A flag introduced for a transition needs a removal criterion or it becomes permanent configuration surface, and the codebase then carries both branches of the behaviour forever. State it: "once the mismatch metric has read zero across deployments for one release, the flag's default flips and the flag is deleted" — or say explicitly that it is a permanent operator control and why.

### N4 — Nit — §7.1: the fence costs a third store round trip per activity schedule

`start_activity` already does `get_workflow_activity_len` (`grpc.rs:910`) plus a timeline append (`:922-933`) before queueing; the fence adds a metadata read. For a single-node engine with a ~10MiB footprint goal this is acceptable and I am not asking for an optimization — but note that the dispatcher already has the dispatched epoch in scope when it populates `running_workflows` (`service.rs:2221`, `:2311`), and `RunningProperties<WorkflowStatus>` does **not** currently carry it (unlike `ActivityProperties.workflow_epoch`, `worker_state.rs:78`). If the read ever shows up as hot, that is the cheaper fence — with the caveat that the map is empty after a restart, so a store fallback is still needed. Worth a parenthesis, not a phase.

### N5 — Nit — §13 D4 and minor citation drift

- D4 says "`history::Status` has no other terminal variant ([history.rs:39])". The enum is `Running | Completed | Failed | Orphaned | Sleeping` (`history.rs:38-45`) — `Orphaned` exists and is arguably terminal. The conclusion (use `Failed` for v1) still stands; the premise needs a word change.
- §12/§7.2 cite `lib.rs:61` for `IMMORTAL_TTL`'s default; the static is at `:55` and the `259_200` default at `:67`. §8.1 cites `history_metadata.rs:669` for the `hash` HSET arg, which is at `:671`. Trivial, but this document's value rests on its citations being exact.

---

## What I verified and found sound (no action needed)

- `get_by_hash_opt` (`history_metadata.rs:558`) genuinely has **no callers anywhere in the tree** — grep confirms only the definition. §8.1's "nothing reads it for identity" is correct, and the choice not to repurpose `hash` is the right one.
- `ActivityHistory::hash` (`history.rs:120-137`) is exactly as described: type + input bytes + metadata with keys sorted, comment `// metadata must be deterministic`. Reusing it instead of the SDK's `blake3(input.data)` is the correct reuse call and satisfies standard §4.
- `Worker::is_retryable_rpc_error` (`worker.rs:1359-1374`) already returns false for `Aborted` via its `_ => false` arm, so §7.1's "add an explicit arm if `Aborted` is not already excluded" resolves to no work. The hedge is correctly phrased; no change needed. (Separately, `is_terminal_outbox_error` at `:1344` already lists `FailedPrecondition`, which does not conflict with §8.4 since divergence arrives on the `StartActivity` call, not the outbox.)
- §8.4's claim that `resurrect` cannot re-pick a `Failed` workflow holds: `service.rs:2484` passes `Some(HistoryStatus::Running)`. Pinning it with test 5 is right.
- §7.2's blast-radius list is accurate, including the one most people would miss: `alerting/mod.rs:111-118` composes `{workflow_id}:{activity_id}` into the alert dedup fingerprint, so alert grouping does break across the change.
- §9's table reflects the real dedup arms (`service.rs:1708/1758/1815/1830`), and deferring the long-gap dead-owner case to `sleep-plan.md` is the correct split — that case only becomes acute at 30-day wakes.
- The determinism contract in §6 earns its place: `WfContext` does derive `Clone` (`workflow.rs:38`) and `next_activity_seq` is a plain `&mut self` counter (`:71-75`), so "cloning gives two activities claiming one position" is a real, checkable hazard, and the non-goals in §4 are honest rather than decorative.
- §8.3's false-positive list (map order, float formatting, serializer upgrades) is the right reason to ship observe-then-enforce, and is corroborated by `worker-protocol.md:356-358`.

---

## What should be cut or deferred

1. **§8.1's site-by-site enumeration** (lines 179–188) — either complete it (it is missing `ActivityHistory`, `ActivityHistory::new`, and `history.rs:871`) or cut it to "a new persisted field beside `hash`, propagated through both conversions and the loader". Half an enumeration is the worst of both.
2. **Test 7 and §8.2's "absent" branch** — delete both if M4(a) lands and the fingerprint is recomputed from stored input rather than persisted. They exist only to serve the new field's migration gap.
3. **§12's `OnceLock` paragraph** (lines 296–300) — replaced by N2's one-line placement decision.
4. **Nothing else.** §13 D1–D4 are genuine open decisions, not padding; §4's non-goals and §5's table are the load-bearing parts of the document and should stay as they are. I specifically do **not** recommend cutting the divergence detector — but per B2 it should be justified by the pre-existing input-collision hole that `worker-protocol.md:350-354` documents, not by a hazard this plan introduces, and on that footing it can be scheduled independently of P0a.

---

## Parent's verification note

The parent re-checked this report's three most consequential claims against the tree:

- **B1 confirmed.** `start_activity`'s only channel from the dispatcher is `rx.await` on the oneshot, and any failure there becomes `Status::internal("Activity failed")` (`src/grpc.rs:968-975`). A dispatcher-side comparison cannot produce `FailedPrecondition`, so §8.2, §8.4 and test 5 are mutually incompatible as written.
- **M4(b) confirmed.** `ActivityHistory` carries `hash: String` at `src/history.rs:101`, and the metadata→history loader copies it at `src/history.rs:871`. Neither site appears in §8.1's list, which names only `history_metadata.rs` sites.
- **N5 confirmed in part.** The `hash` HSET arg is at `src/history_metadata.rs:671`, not `:669` as §8.1 cites. The `lib.rs:61` citation points at the `immortal_ttl()` function rather than the static (`:55`) or the default value (`:67`), which is defensible but less precise than the rest of the document.
