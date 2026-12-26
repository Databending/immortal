# EGM Stage 6 — Comprehension Review: `docs/replay-correctness-plan.md`

**Reviewer:** Comprehension Goldfish (naive reader, zero institutional knowledge)
**Target:** `/Users/adam/Documents/databending/immortal/docs/replay-correctness-plan.md` (320 lines)
**Standard applied:** `/Users/adam/.claude/plugins/cache/egm/egm/0.1.0/resources/document_standards/re-implementation-standard.md`
**Ranges:** FeatureRange = lines 1–119; DetailedRange = lines 120–320. Both read in full.
**Context consulted:** `docs/worker-protocol.md` (§5, §7.1–7.3, §8.1–8.3), `docs/sleep-plan.md` (§8, §9.1, §10.3, §11), `README.md`, `src/service.rs`, `src/grpc.rs`, `src/history.rs`, `src/history_metadata.rs`, `immortal-worker-lib/src/models/workflow.rs`, `immortal-worker-lib/src/models/worker.rs`.

---

## Verdict: **FAIL** (does not meet the Re-Implementation Standard)

The diagnosis in §1–§2 is the clearest part of the document: a reader with no prior exposure to Immortal can understand the defect, why it is a defect, and why position-only identity fixes it, in about five minutes. The alternatives table (§5) and the phase gating (§10) are genuinely good.

But the document fails the Zero-Assumption Rule in three places where the reader would have to make an independent, observable design choice: where the new fingerprint value is produced (DetailedRange D1), how a dispatcher-loop divergence becomes an RPC status on an already-queued unary call (D2), and what "the position" actually is among three competing numbers (D3). Two of its own acceptance tests (5 and 7) cannot be written from the text.

**On the two-document split specifically:** the split leaves *this* document incomplete in one direction and *both* documents incomplete in another. Line 8 says "Depends on: nothing unbuilt", but §11 reveals the entire test suite depends on a harness that does not exist and is owned by `sleep-plan.md`, while line 4 says this plan ships *before* that one. And the harness `sleep-plan.md` §8 P0 actually promises does not include the hooks §11's tests need. A reader cannot derive the true build order from either document alone, nor from both together.

---

## FeatureRange findings (lines 1–119)

### F1 — Blocker — line 8 ("Depends on: nothing unbuilt") vs §11, and line 4 vs `sleep-plan.md` §8
The front matter tells a fresh reader this plan has no unbuilt dependency and ships first. §11 (line 265) then says the tests "need a harness that does not exist yet" and that "`sleep-plan.md` §8 owns building it (its phase P0)". These cannot both be acted on. The real order is only reconstructible by opening the other document, where `sleep-plan.md` §8 P1 says "Land the replay plan's `activity_id` reshape … before it" — i.e. sleep P0 (harness) → replay P0a → sleep P1. That interleaving is the single most important fact for anyone scheduling this work and it appears in neither document. As written, §10's three "*End state: §11 tests N pass*" gates are unreachable at the moment each phase is supposed to land, and the document never says what *does* gate P0a in the meantime (manual verification? no verification?).

### F2 — Major — lines 10–12, the prerequisite pointer promises definitions that do not exist
"This document uses *epoch*, *fence*, *owner*, *fingerprint*, *outbox* and *task queue* as that document defines them." Checked: `worker-protocol.md` contains no occurrence of **fence** (any case, any inflection) and no occurrence of **owner** as a term. `epoch` (§7.1), `outbox` (§10) and `task_queue` (§3.1) are there and are well defined; the other two are not. This matters because §7.1 is titled "The fence the key was doing" and §9's fourth table row turns entirely on "the owning worker is gone" — a naive reader sent to a document that never uses either word concludes the pointer is stale and stops trusting it. `sleep-plan.md` line 15 makes the identical claim about the identical document, so the broken pointer is duplicated, not inherited from a stale revision of one plan.

### F3 — Major — "fingerprint" names three different values, and the header asserts it names one
Within the two ranges, *fingerprint* refers to:
1. `RequestStartActivityOptionsV1.fingerprint` = `blake3(options.input.data)`, SDK-computed, timeline-only (§2 line 55, §5 line 101) — this is the one `worker-protocol.md` §8.2 defines, i.e. the one the header points at;
2. the **new** `ActivityHistoryMetadata.fingerprint` = `ActivityHistory::hash(activity_type, input)` with sorted metadata, server-computed (§8.1) — a different input domain and a different producer;
3. alert dedup identity, `fingerprint()` composing `{workflow_id}:{activity_id}` (§7.2 line 158) — unrelated again.

§8.1's heading ("The fingerprint is computed by the server") is the document's own attempt to disambiguate, but the term is never given two names. A reader implementing §8.2's comparison has to re-derive which of the three the dispatcher compares. Given that the fix's entire premise (§2) is that "a field that means two things across an upgrade is how §2's defect happened" (line 193), re-using the word for two persisted-adjacent values is self-defeating.

### F4 — Major — §2 last bullet assumes, without explaining, that two epochs can be live simultaneously
Line 62: "Today the epoch embedded in the key is the only thing keeping two live epochs of one workflow out of each other's activity records." This sentence is the sole justification for §7.1's fence, which is the largest new behaviour in P0a. But nothing in the document explains *how* two epochs come to be live — that an orphaned worker keeps executing the workflow body while the watchdog dispatches a new epoch to a different worker. `worker-protocol.md` §7.3 (cited as prerequisite) describes orphaning and re-queueing but does not say the old run continues; the only place that is stated is `sleep-plan.md` §10.3 (line 445, "An activity still running when the function unwinds keeps running on its worker"). A reader who does not accept this premise will read §7.1 as unnecessary complexity.

### F5 — Major — the load-bearing invariant of the whole fix is never stated: `seq` restarts at 0 on every dispatch
§7 replaces the key with `{workflow_id}:{seq}` and §6 builds a contract on "the same order", but neither range ever says that `seq` begins at 0 again for each dispatch of a workflow, so that "position 3" on the replay is the same position 3 the first run wrote. It is derivable only from `worker-protocol.md` §8.2 ("`seq` is a per-`WfContext` counter starting at 0") *plus* an unstated assumption that each dispatch constructs a fresh `WfContext`. For a reader with no institutional knowledge this is the invariant the fix stands on, and it is left implicit in a document that otherwise cites line numbers for everything.

### F6 — Major — §4/§6 leave open whether `ctx.sleep` consumes a position
§4 says `WfContext` "exposes `sleep` and `activity` and nothing else"; §6 says divergence that "sleeps a different number of times" is outside the mechanism. A reader therefore knows sleeps exist and are not checked — but cannot tell whether a sleep *advances the same counter* that generates activity positions. If it did, adding or removing a sleep between runs would shift every later activity's identity, which is a far more severe failure than the undetectable divergence §6 describes. (In the tree, `sleep` is a no-op that never calls `next_activity_seq` — `immortal-worker-lib/src/models/workflow.rs:76-82` — so today the answer is "no", but the document does not say so, and `sleep-plan.md` §10.1 is about to make `ctx.sleep` real.) Since this plan explicitly ships first and the sleep plan second, the rule belongs here, stated.

### F7 — Major — §6's contract has an unstated precondition and no delivery vehicle
Line 105: "For every run with the same input, a workflow function must…". The document never states that the engine re-supplies byte-identical workflow input on a resume, or from where. The contract's own precondition is assumed. Separately, §6 concedes "The SDK cannot enforce this at compile time" and line 110 declares "Cloning `WfContext` is unsupported in v1" — but no phase in §10 carries any task to document either constraint for SDK users, to deprecate the `Clone` derive, or to make cloning fail. Compare `worker-protocol.md` §8.2, which says of its two equivalent constraints that "both must be documented for SDK users". As written, a v1 user learns the contract only by reading this plan.

### F8 — Nit — forward reference at §3 goal 3
"Enforcement is earned. Detection ships in observe mode and is measured before it can fail a workflow" (line 71). "Observe mode" is not defined until §8.3/§10 and carries no forward pointer, unlike the rest of §4, which cross-references §6 and §13 D3 diligently.

### F9 — Nit — `#[wf]` used without definition (§5, line 98)
"`#[wf]` async functions are the project's premise" is the first and only mention of the macro in either range, with no definition and no link. A fresh reader cannot tell whether `#[wf]` is an attribute macro the project ships, a convention, or a planned thing.

### F10 — Nit — §5 (capacity) listed as prerequisite reading but never used
Line 10 directs the reader to `worker-protocol.md` §5 (capacity). Nothing in either range refers to capacity, slots or `workflow_capacity`. Reading it is wasted effort, and its presence makes the reader suspect they have missed a capacity interaction that does not exist.

---

## DetailedRange findings (lines 120–320)

### D1 — Blocker — §8.1 never says where the fingerprint value is produced, and the plumbing list cannot be followed as given
§8.1 specifies the new field on `ActivityHistoryMetadata` and enumerates four edit sites: struct field, `store`'s `HSET` arg, a parse line in `get_opt`, and "both `Into` conversions". Those two conversions are `ActivityHistory → ActivityHistoryMetadata` and back (`src/history_metadata.rs:756` and `:792`), and each simply copies `hash` across. There is **no `fingerprint` on `ActivityHistory` to copy**, and the document never says to add one. It also never names `ActivityHistory::new` (`src/history.rs:138`), which is the function that today computes `hash: if idempotency_key == "" { Self::hash(…) } else { idempotency_key }` and is the obvious production site.

A reader must independently choose between: (a) add `fingerprint` to `ActivityHistory` and set it in `new()`; (b) recompute `ActivityHistory::hash` inside the `From<&ActivityHistory>` conversion; (c) compute it at the dispatcher and set it on the metadata directly. These are not equivalent — (b) recomputes from the metadata struct's `input`, which is a `BlobRef` whose `data` is `None` until loaded (`history_metadata.rs:745-752`, `:776-786`), so (b) is quietly wrong, and nothing in the document warns the reader off it. This is exactly the "choose design patterns" failure the Zero-Assumption Rule prohibits.

### D2 — Blocker — §8.4's error contract is not reachable from where §8.2 puts the comparison
§8.2 places the fingerprint comparison in "the dispatcher" — i.e. the activity-queue consumer, which is where the dedup lookup it describes lives (`ActivityHistoryMetadata::get_opt` at `src/service.rs:1679`, with the early-return arms at `:1708` onward). §8.4 then asserts:

> the `StartActivity` call returns `Status::failed_precondition`, with a message naming the workflow id, the position, and both fingerprints

That handler answers the outstanding unary RPC through a channel created as `oneshot::channel::<ActivityResultV1>()` (`src/grpc.rs:906`), whose sender is moved into the queue tuple (`:947`, `:957`). **That channel cannot carry a `tonic::Status`.** The only failure the dispatcher can currently express to the caller is dropping the sender, which produces `Status::internal("Activity failed")` at `src/grpc.rs:972-975` — no code, no message, no fingerprints. Delivering §8.4 requires retyping the channel (e.g. `oneshot::channel::<Result<ActivityResultV1, Status>>`), updating the queue tuple type and every `tx.send` site, and that work appears nowhere in §8.4, §10 P0c or §13. §11 test 5 asserts the status *and* the message contents, so it cannot pass as specified.

The gap is easy to miss because §7.1's `Status::aborted` **is** achievable — it fires in the handler at `grpc.rs:899` before anything is queued. The document uses the same "returns a Status" phrasing for both, so a reader reasonably assumes both are equally cheap.

### D3 — Blocker — "position" is never defined, and three different numbers compete for the name
The word carries the document's whole model of identity (§7's title, §8.4's error message, §11 tests 2 and 5) and is never defined. In play:
- the SDK's `seq`, the suffix of the new key (`workflow.rs:87`);
- the server's `index`, computed at schedule time from `get_workflow_activity_len(workflow_id)` (`src/grpc.rs:910-919`) and persisted as `ActivityHistory.index`;
- whatever "the position" is in §8.4's message and in §11 test 5's assertion.

On a replay these need not agree: `index` is derived from history length, which stops growing once positions are being re-served, so the Nth activity of a replay can carry an `index` unequal to its `seq`. The document never says which number the error message reports, which number the tests assert, or whether `index` must now be derived from the key instead of from history length. §11 test 2 ("two distinct records at positions 0 and 1") is ambiguous for exactly this reason.

### D4 — Major — the observable outputs of P0b/P0c are unnamed
§8.2 says "Serve the stored result and count it"; §10 P0b says "the metric plus `ActivityFingerprintMismatch` timeline entry"; §11 test 4 asserts "the mismatch metric increments"; test 7 asserts "the 'unverifiable' counter increments". No metric is named, typed, or labelled; the "unverifiable" counter is a second metric that §10 P0b's end state does not even mention; no registration or emission mechanism is given, and no precedent is pointed at. `sleep-plan.md` §11 does this properly for its own work ("a `TimerMetrics` struct in the shape of `AlertingMetrics`"); this document supplies nothing equivalent. The new `ActivityFingerprintMismatch` timeline variant is likewise given no field list, no append site, and no note on whether adding a variant to `WorkflowTimelineEventV1` is compatible with the serialized formats §7.2 is about to freeze for 90 days. Under "Side Effects: … logging, and metrics", these are required.

### D5 — Major — §8.2/§9 have no rule for a record that exists with no runs
§8.2 keys on "a position that already has a record" and routes "equal → serve the stored result per §9". §9's table enumerates the *latest run's* status only. But a record can exist with zero runs — `ActivityHistory::new` initialises `runs: Vec::new()` (`src/history.rs:166`) — and the existing early-return path is gated on `activity.runs.last()` being `Some` (`src/service.rs:1710`). With the epoch out of the key this state becomes reachable on replay (scheduled, record written, never dispatched, worker lost). The document specifies neither the behaviour nor the fingerprint handling for it. Empty-state coverage is explicitly in scope for the standard.

### D6 — Major — "absent" is a load-bearing case with no representation specified
§8.2's third arm and §11 test 7 both depend on distinguishing a missing fingerprint from a present one, but the document never states the field's type (`Option<String>`? `String` defaulting to empty?), what `get_opt` yields when the Redis hash field is absent, or whether an empty string counts as absent. §8.1's "a parse line in `get_opt`, next to `let hash = …`" copies the shape of a non-optional field. Test 7's instruction, "Write an activity record without the field", has no stated mechanism. Since this arm is what keeps the upgrade from failing every straddling workflow (line 202-204), its encoding is behaviourally significant.

### D7 — Major — §7.1's fence is specified for one branch only
"read the workflow's metadata epoch, and if `activity_options.workflow_epoch` is lower, refuse with `Status::aborted` naming both epochs." Unspecified: equal (presumably proceed, but say so); *higher* than the stored epoch (reachable if the metadata read is stale or the workflow's metadata is missing); no metadata record at all; and a store read failure. The last is not hypothetical — this adds a Redis read to the hot path of every activity schedule, and the surrounding code's convention for read failure in the queue consumer is requeue-and-break (`src/service.rs:1687-1702`), which is not available in the gRPC handler. The document also does not acknowledge the added per-activity round trip as a cost, despite §5 rejecting an alternative on exactly that ground ("N+1 round trips per wake").

### D8 — Major — §9's deferral points at the wrong section of the other plan
§9's last row: "the plan for `sleep-plan.md` §9 must state it for a wake 30 days later". `sleep-plan.md` §9 is "Server implementation" and says nothing about a dead owner on a long gap. The case is actually treated in that document's **§10.3** (lines 450-454, "a run left `Running` by a worker that died during a 30-day sleep"), pinned by its §14 test 11. A reader following the pointer finds nothing and concludes the case is unowned — the worst outcome for a deliberately split pair of plans, because the deferral target is the only place the case is resolved. §13 D2 repeats the deferral without correcting the reference.

### D9 — Major — the prerequisite document will contradict the implementation, and no phase updates it
This plan changes the wire-visible `idempotency_key` format. `worker-protocol.md` §8.2 — which line 11 sends the reader to read first — documents the old format as the protocol, states "the server never compares [the fingerprint]", and explicitly warns:

> the natural fix is folding the fingerprint into the key — but that is a **protocol change**, and Rust and TS workers would then compute different keys for the same workflow. Do not do it unilaterally.

Nothing in §7, §10 or §13 schedules an update to that document, and nothing addresses whether non-Rust workers exist or how they are coordinated. (`README.md` names no other SDK, so the answer may well be "none" — but the document has to say it, because its own prerequisite reading tells the implementer this change is forbidden unilaterally.) `sleep-plan.md` §8 P8 handles this correctly for its own protocol changes, listing the exact `worker-protocol.md` edits; the contrast makes the omission look like an oversight rather than a decision.

### D10 — Major — §10 P0a's "adds no failure branch" claim contradicts P0a's own contents
"Blast radius is one-directional: today nothing is ever found on replay, after P0a things are found. It adds no failure branch, so it cannot make recovery worse than it is." But P0a as enumerated in the same bullet includes §7.1's new `Status::aborted` refusal (a new failure branch on the activity path) and "§9's table made explicit in the dedup arms", which includes §9's `Failed` row — a change the document itself labels "**This is a behaviour change**" and which makes a previously-retried activity permanently failed for the life of the workflow. A reader who has just read §9 will see the P0a claim as false and lose confidence in the phase gating, which is the mechanism the whole rollout rests on.

### D11 — Major — §11's tests presuppose harness capabilities the owning plan does not promise
§11 defers harness construction to `sleep-plan.md` §8 P0. That phase promises an `ImmortalServer` fixture over `redis_pool_from_env()` with a registered worker and shutdown handles, and "the two hooks §14 needs: run one sweep pass synchronously, and claim a timer without reaping it" — both timer-specific. The tests here need, additionally: a way to force a re-dispatch at a higher epoch (tests 1, 2, 6); a way to run a `resurrect` pass on demand (test 5); a raw `StartActivity` client that can set an arbitrary `workflow_epoch` and a way to assert nothing was queued (test 3); and readable metric and timeline surfaces (tests 4, 7). Note that `resurrect` runs once, 60 s after server start (`worker-protocol.md` §7.3), and the watchdog requeue needs a 10-second orphan window — so none of these is reachable without an explicit hook. Neither document, separately or together, assigns that work. **This is the clearest answer to whether the split leaves either document incomplete: it leaves both incomplete, in the seam.**

### D12 — Minor — §12 leaves a design choice open inside the Configuration section
"Read it the way `immortal_ttl()` is read — a `OnceLock` plus `std::env::var` — and note that a process-wide `OnceLock` cannot be varied per test inside one binary, which constrains test 4 and test 5 to separate test binaries or a non-cached accessor." Spotting the constraint is good; leaving the resolution as "or" is not. The choice determines how tests 4, 5 and 7 are structured and whether a non-cached accessor adds a per-call `env::var` to the activity hot path. Pick one.

### D13 — Minor — the P0c rollout gate is unactionable as written
§8.3: enforcement ships "only once the mismatch metric has read zero in a real deployment". §10 P0c: "after the metric has read zero over a period that includes real recoveries". Neither quantifies the period, the traffic volume, or who signs off, and "real recoveries" is not defined (a `resurrect` sweep? a watchdog requeue? how many?). For the acceptance criterion of a behaviour-changing flag, this is the one place a number is required.

### D14 — Minor — §7.2's blast-radius list reads as exhaustive but omits blob key paths
"What the id change touches" lists HTTP views, the timeline event, and alert dedup. It omits that `activity_id` is embedded in stored blob paths — `activity_input_key(&workflow_id, &activity_id)` at `src/history_metadata.rs:777` and the output equivalent — so input/output blob keys change shape too. Benign under the TTL argument in the same section, but a reader auditing the surface from this list will not know to check it, and §13 D1's proposed dual-read would have to cover blobs as well as metadata.

### D15 — Nit — §8.1's "no callers anywhere in the tree" is an unverifiable premise for the reader
The safety argument for leaving `hash` alone rests on `get_by_hash_opt` having no callers. That is checkable, and I have no reason to doubt it, but the document gives the reader no way to confirm it short of grepping — and it is the sole justification for not touching `hash`. One sentence naming the grep, or noting that the function should be deleted or marked, would close it.

---

## Could a naive reader re-implement this from the document alone?

**P0a: nearly.** §7, §7.1 and §9 are specific enough to implement, with two stops: what "position" means for the `index` field (D3), and the unspecified branches of the epoch fence (D7). The invariant that makes it correct (F5) has to be fetched from `worker-protocol.md` §8.2.

**P0b: no.** The reader cannot tell where the fingerprint is produced (D1), what the metric is called (D4), what the timeline variant contains (D4), how "absent" is encoded (D6), or what happens to a record with no runs (D5).

**P0c: no.** §8.4's central contract is unreachable from the comparison site the document chose (D2), and the test that pins it cannot be written.

**Terms that would stop me:** *fence* and *owner* (F2 — promised by a pointer that does not contain them); *fingerprint* (F3 — three values, one name); *position* (D3 — never defined, three candidate numbers); *observe mode* (F8 — used before definition); *the mismatch metric* / *the "unverifiable" counter* (D4 — named as if they exist).

**Implicit assumptions that would stop me:** that `seq` restarts at 0 per dispatch (F5); that an orphaned worker keeps executing while a new epoch is dispatched (F4); that the workflow's input is re-supplied byte-identically on resume (F7); that `ctx.sleep` does not consume a position (F6); that the `StartActivity` response channel can carry an error (D2).

**On the split:** the two plans reference each other in five places and three of those references are wrong or incomplete — line 8's "nothing unbuilt" against §11 (F1), §9's pointer to `sleep-plan.md` §9 when the content is in §10.3 (D8), and §11's reliance on a harness whose promised hooks do not cover these tests (D11). The split itself is well-motivated (lines 14-18 argue it convincingly), but the seam is not maintained: neither document states the interleaved build order, and `worker-protocol.md`, which both name as prerequisite reading, is left documenting the format this plan replaces with an explicit instruction not to replace it (D9).

---

## Required before this can pass

1. Name the fingerprint production site and the struct it lives on (D1).
2. Specify the channel/type change that makes §8.4's status reachable, or move the comparison into `start_activity` where a `Status` can be returned (D2).
3. Define "position" and state which number the error message and tests use (D3).
4. Name the metrics and specify the timeline variant's fields and append site (D4).
5. Specify the no-runs and absent-field cases concretely (D5, D6).
6. Complete the fence's branch table including read failure (D7).
7. Fix the three cross-document references and state the interleaved order with `sleep-plan.md` explicitly in the front matter (F1, D8, D11).
8. Add a phase task updating `worker-protocol.md` §8.2, and state the position on non-Rust workers (D9).
9. Rename one of the two "fingerprint"s, and fix the prerequisite line to stop promising definitions of *fence* and *owner* (F2, F3).
10. State that `seq` restarts per dispatch and whether `ctx.sleep` consumes a position (F5, F6).

---

## Parent's verification note

**D9 confirmed, and understated.** `docs/worker-protocol.md` §8.2 presents `idempotency_key = "{workflow_id}:{epoch}:{activity_type}:{seq}"` as the protocol, says of its two derived constraints that "both must be documented for SDK users", and closes constraint 2 with: *"the natural fix is folding the fingerprint into the key — but that is a **protocol change**, and Rust and TS workers would then compute different keys for the same workflow. Do not do it unilaterally."* The replay plan makes that change and schedules no update to that document, while the sleep plan schedules one for its own protocol changes in P8. The same section also answers F5 and F6 directly ("`seq` is a per-`WfContext` counter starting at 0, incremented on every `activity()` call"), which supports the reviewer's point that both invariants are reachable only from the prerequisite document and not stated where the fix lives.

**F2 confirmed.** `grep -icE "fenc|owner" docs/worker-protocol.md` returns 0; `epoch`, `outbox` and task queue all occur. Both plan documents carry the same over-claiming prerequisite line.

Noted in passing while verifying: `worker-protocol.md` §8.2's own citation for the dedup path is `service.rs:1495-1638`, where the code is now at `:1674-1712`. That document has drifted and its update — already scoped in sleep-plan P8 — should cover the key format, this citation, and the stale `server.rs:235` pointer for the `Sleep` stub.
