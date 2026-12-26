# EGM Stage 8 — Intermediate Zoom Out Review: `docs/sleep-plan.md`

**Target:** `/Users/adam/Documents/databending/immortal/docs/sleep-plan.md` (lines 1–388, read in full)
**Standard:** `/Users/adam/.claude/plugins/cache/egm/egm/0.1.0/resources/document_standards/zoom-out-standard.md` (read in full)
**Persona:** `/Users/adam/.claude/plugins/cache/egm/egm/0.1.0/agents/zoom_out.md` (read in full)
**Prior reports read in full:** stage 5 `zoom_out_report.md`, stage 6 `comprehension_report.md`, stage 7 `critic_report.md`
**Mode:** REVIEW. Complete review — no required file was unreadable.

Code re-verified this pass (not taken on a prior reviewer's word): `src/history.rs:120-137` and `:152-156`, `src/history.rs:990-1004`, `immortal-worker-lib/src/models/workflow.rs:38-97,127`, `src/grpc.rs:899-965`, `src/service.rs:1674-1712`, `src/service.rs:50,98,133,268`, `src/timer.rs` (whole file), `README.md:26-41,212-223`.

---

## Verdict

**Request changes — split required before P0. One structural Blocker, four Major, four Nits.**

The feature is worth building and is worth building at roughly this size. The remedy list has **not** grown past the problem — but it has grown past *this document*. Of the eleven blockers across stages 5–7, eight live in §4/§6.1, which is not sleep: it is the correctness of replay, which `resurrect` and the orphan requeue already depend on and already get wrong today. The document's own front matter noticed this and chose wrong: *"One prerequisite is inside this plan rather than outside it."* The accumulated findings say that prerequisite is bigger than the feature, has a wider blast radius, needs its own staged rollout, and turns on a missing SDK primitive. It belongs in its own document.

Split it out and sleep's own remedy list is proportionate: about ten specification gaps, one Redis flag, and a lot of deletions. My net estimate for the revised sleep document is **roughly 50 lines shorter than today**, plus one new sibling. If a revision comes back longer, the revision went wrong.

Nothing in the accumulated findings attacks §2's premise, §3's non-goals, §5's mechanism or §10. The plan's failure mode is "absorbed its own prerequisite, then specified that prerequisite from a misread of two lines of code" — not "wrong idea".

---

## Blocker

### B1 — §4 and §6.1 must leave this document (lines 7–8, 64–76, 123–147, and P0 at 317–318)

**Simplicity rationale.** Two unrelated projects are sharing one plan, and the finding set proves it by clustering. Sort every stage-5/6/7 blocker by which project it belongs to:

| Finding | Project |
| --- | --- |
| design B1 (`hash` is not the fingerprint) | replay |
| design B3 (no epoch fence on `start_activity`) | replay |
| design B5 (no `ctx.now()`; contract unmeetable) | replay |
| design M1 (`WfContext: Clone`, fan-out seq collision) | replay |
| design M2 / zoom-out M1 (key shape, type-in-identity) | replay |
| design M3 (strict replay has no observe mode) | replay |
| comprehension F3 (Failed/Running position semantics) | replay |
| comprehension F4 (what a nondeterminism failure *does*) | replay |
| zoom-out B1 / design B2 / comprehension F2 (TTL clamped) | sleep |
| comprehension F1, F7, F8, D1–D11 | sleep |

Eight of the ten hardest findings are on the replay side, and they are not sleep-conditional: the epoch is in the activity key today (`workflow.rs:88-96`), the dedup is by `activity_id` (`src/service.rs:1674-1683`), and every resume path bumps the epoch (`src/service.rs:2229`). `resurrect` re-runs completed activities **right now**, with no sleep feature in the tree. §6.1 is a live bug fix that sleep happens to depend on, not a stage of sleep.

Three independent properties mark it as a separate deliverable:

1. **Different blast radius.** §6.1 changes behaviour for every workflow that is ever recovered. Sleep changes behaviour only for workflows that call `ctx.sleep`.
2. **Different rollout shape.** Sleep ships on/off. Strict replay cannot (design M3 is right about this, and see B1 in the next section for why it is worse than the critic says) — it needs observe → measure → enforce, which is three phases of a *different* lifecycle grafted into §11's linear one.
3. **Its own unanswered design question.** `ctx.now()` / side-effect memoisation (design B5) is a determinism-contract question. It is unanswerable inside a timer plan and it blocks the contract §4 states.

**Action:** new `docs/replay-correctness-plan.md` — current §4, §6.1, the activity-identity change, the epoch fence on `start_activity`, the fingerprint field, Failed/Running replay semantics, the `WfContext: Clone`/fan-out rule, the observe→enforce rollout, D4 and D5. `sleep-plan.md` then lists it under `**Depends on:**` as an external prerequisite and line 7 stops saying "nothing unbuilt" (which was never true anyway — design B4 caught the HA half of the same claim).

This is not deferral. The replay document should ship **first and faster** than sleep, because it fixes a bug in production behaviour. Splitting makes that possible; today the fix is hostage to a timer feature.

---

## Major

### M1 — P0 as written is not shippable, and the fix is to split it into three, not to correct one sentence (§6.1 lines 141–143; §11 P0, lines 317–318)

**Verified independently this pass.** `ActivityHistory::hash` is `idempotency_key` whenever one is supplied (`src/history.rs:152-156`), and the SDK always supplies one (`workflow.rs:88-96`, `:127`). `src/grpc.rs:929` writes `fingerprint` into a `WorkflowTimelineEventV1::ActivityScheduled` **timeline list entry**, not into activity metadata. So §6.1's comparison is `blake3_hex(input.data)` against `"{workflow_id}:{activity_type}:{seq}"` — never equal. Every replayed activity takes the "fail the run" branch. Since P0 also governs `resurrect` and the orphan requeue (line 132), **shipping P0 as written makes crash recovery unconditionally fatal, with no sleep feature in the tree to show for it.** Design B1 is correct and is the single most dangerous item in the ledger.

The P0-*first* **ordering is still correct** — nothing else can land safely ahead of it, and sleep is incorrect without it. What is wrong is P0's *content* and its all-at-once shape. Split:

- **P0a — identity only.** Drop the epoch from the key, key by **position only** (`{workflow_id}:{seq}`), add the epoch fence on `start_activity`, define replay behaviour at `Failed` and `Running` positions. **No fingerprint comparison.** This is strictly a bug fix with one-directional blast radius: today nothing is ever found on replay, after P0a things are found. It introduces no new failure branch, so it cannot make recovery worse.
- **P0b — detection in observe mode.** Add the fingerprint field, record mismatches as a metric plus a timeline event, **serve the cache anyway**.
- **P0c — enforcement.** Flip to hard failure behind a flag, only after the mismatch metric has read zero in a real deployment.

The payoff of this split is not just safety: **sleep needs P0a, not P0c.** Identity is what makes the wake correct; enforcement is a separate hardening that can land after sleep works end to end. The document currently treats detection as part of one atomic prerequisite, and that is what makes P0 look like a wall.

### M2 — four reviewers prescribe four different remedies for one defect; they compose into one change that is smaller than any two of them, and the right fingerprint function already exists in the tree

**Reuse finding nobody flagged.** `ActivityHistory::hash(activity_type, input)` at `src/history.rs:120-137` already hashes the activity type, the input bytes, **and** the input metadata with keys sorted — with the comment `// metadata must be deterministic`. The SDK's `fingerprint` is `blake3(input.data)` alone (`workflow.rs:97`) and ignores metadata entirely. The codebase already solved "compute a stable content hash for an activity", better than the field the plan proposes to compare against.

So zoom-out M1 (key by position only), design M2 (type-in-identity defeats detection), design B1 (stored `hash` is the wrong field) and design M3 (no observe mode) are one statement, not four:

> Identity is position: `{workflow_id}:{seq}`. Verification is a content fingerprint computed **server-side** with the existing `ActivityHistory::hash`, covering type + input + sorted metadata, stored in a new field distinct from `hash` (whose contract is "idempotency key, or content hash when none given"). The SDK's `fingerprint` field is not used for the comparison. Mismatch is observed before it is enforced.

One design statement, one new persisted field, one deleted dependency on an SDK-supplied value the server cannot trust. Note this also *strengthens* design M3's warning rather than resolving it: because metadata is a map, cross-process serialization order is exactly the false-positive class the critic predicted — which is why the server-computed, order-normalised hash is the only version worth enforcing, and why P0b must precede P0c. Put this in the replay document (B1), not here.

### M3 — the additions demanded by stage 7: two earn their place, four do not, and one that nobody asked for is more important than any of them

Judging the stage-7 additions against standard §2 (YAGNI, premature optimization) and §3 (altitude):

**Earn their place:**

- **`Goals` heading** (structural F3). Costs one line; the list already exists at 41–49. It makes the five properties addressable by phases and tests, which §11 and §12 both need. Accept.
- **One alternatives *paragraph*** (structural F1, design standard-compliance). Two reviewers independently found the same hole, so it is real. But the honest content is **not** a four-way evaluation: Immortal already replays — that is how `resurrect` works today — so replay-vs-continuations was decided before this document existed and this plan does not reopen it. Write six lines: replay is inherited, not chosen here; keyspace-expiry notifications are rejected because they are lossy and not durable; `src/cron.rs` (`tokio_cron_scheduler` + ConfigMap watcher, in-process, non-durable, k8s-coupled) is rejected as the timer store but is a plausible future *consumer* of one — this is my stage-5 N3, still unaddressed, and it is the first thing a fresh reader will point at. A full `| Option | Why not |` table for a design that is 60% already in the tree would be theatre, and standard §2's bar is "proving other designs were considered", not "enumerating four".

**Do not earn their place:**

- **A `Risks & Mitigations` section** (design). §10 already is the risks table. A second one beside it duplicates structure. Land its two load-bearing contents *in place* instead — see "the one nobody asked for" below and M4.
- **Admission control (`IMMORTAL_MAX_SLEEPING_WORKFLOWS`), `fire_at` jitter, a separate lower-priority wake queue, a dispatch share** (design M5 partial, M8). Four new mechanisms for a load profile with a current population of **zero**. This is the standard's §2 premature-optimization clause almost verbatim: complexity for an unproven bottleneck. §8.7 already ships `sleeping-workflow count` and `oldest overdue timer` — ship the metrics, read them, and add the knob when a number justifies it. Record the wake-storm scenario as a named follow-up, not a v1 mechanism. (The critic's underlying observation is correct; the remedy is four times too large.)
- **`ctx.now()` / `ctx.side_effect` / `ctx.random`** (design B5) — three new SDK primitives. Not in this document, and `side_effect`/`random` are speculative. But B5's *core* observation is not a feature request, it is a contradiction that must be resolved here at zero code cost: §2's lead example (trial expiry) requires reading the clock after the wake; §4 forbids it; §6.1 upgrades the violation to a hard failure. **Minimum resolution: add clock/randomness reading to §3's non-goals and rewrite §2's examples so none of them need it.** Combined with design N2 (no signals, no timer cancellation, so "trial expiry" is already the one example v1 cannot serve), the conclusion is that §2's three examples should become one. `ctx.now()` is the right follow-up and belongs in the replay document.
- **A `Recommended first slice` section** (structural N10). §11 P0a *is* the first slice. A section restating it is duplication; structural flagged its own low confidence, and the newest sibling omits it. Reject.
- **Markdown-link conversion of ~40 citations** (structural F5). Valuable and mechanical, but every line number in §4/§6.1 is about to move to another file (B1). Convert once, at the very end, in the same pass as the copy edit. Deferring is not rejecting.

**The one nobody asked for as an addition, buried inside design M5: the `maxmemory-policy` requirement.** Under `allkeys-lru` or `allkeys-random`, Redis/Dragonfly evicts keys **regardless of TTL**. §6.2's entire durability argument therefore rests on an eviction policy the document never names: a long sleep's history can vanish under memory pressure while the ZSET member survives, producing exactly §10's "wake finds no metadata" with no misconfiguration of `IMMORTAL_TTL` at all. This is two lines in §6.2 or §13 and it is more load-bearing than any new section being proposed. Do not let it be filed under "capacity planning" and deferred with the admission-control knob. Add one worked storage estimate sentence beside it (bytes per sleeping workflow × population, against the README's `about 10MiB to run + redis db` goal at `README.md:27`) and stop there.

### M4 — the TTL blocker has a one-flag fix that deletes a dozen other findings, and the document should take it

Stage 5 (B1), stage 6 (F2) and stage 7 (B2) found the same thing from three angles: `refresh_ttl` hard-codes `immortal_ttl()` (`src/history.rs:997`, verified), runs on every write, and `WorkflowTimelineEntryV1::append` does its own `expire(..., immortal_ttl())`. Three-way independent convergence; treat as settled.

The two candidate remedies are not equal in cost, and the document should say which one it takes because **the choice determines whether several other findings exist at all**:

- **Thread a TTL through `refresh_ttl` and all six-plus call sites, resolving "what TTL does this workflow deserve" from `wake_at`.** Touches every write path, keeps `wake_at` alive as a third copy of the fire time (my stage-5 M4, comprehension F7), keeps the "clear `wake_at`" step that can fail on its own, and leaves a trap for every call site added later.
- **Make TTL writes monotonic (`EXPIRE ... GT`).** One change at one site. No write can ever shorten a pinned key, including writes from code not yet written. And it **deletes**: `extend_workflow_ttl` as a new helper, §6.2's enumeration of "every key a workflow owns" and its omission of the `:timers` HASH (comprehension F2 sub-gap), the §8.2 ordering hazard, style M11's two readings of "let the normal TTL resume", and — because nothing else consumes it — `wake_at` entirely, and with it comprehension F7 and my M4. Costs: a stated Redis ≥ 7.0 / Dragonfly floor (which comprehension D10 already demands for the Lua `TIME` dependency, so it is one requirement serving two needs) and one explicit sentence that `src/log_ingest.rs:231` is excluded deliberately, which resolves D7 in a clause instead of as a pre-implementation gate (design N4).

This is the clearest instance in the whole finding set of a simpler remedy being strictly smaller *and* dissolving other findings. Take it, and note design M4's residual concern (a woken workflow with nowhere to run loses its history in 3 days) as the one thing `GT` does not solve — the answer there is the §8.7 metric, not held TTL plus a new dispatch-confirmation mechanism.

---

## Nits

### N1 — the §9.1 park, design B3's third response state, and my stage-5 M2 are one question, and the minimal answer deletes protocol surface rather than adding it

Design B3 wants a third `SleepResponseV1` state (`Superseded`) so a stale run stops issuing commands. But under §9.1 the SDK's handling of `Pending` and `Superseded` would be identical — park, this run is over. A state the SDK does not branch on is not a state. Two states suffice if `Elapsed` is answered **only** when the timer genuinely fired for this epoch and everything else means "this run is over, park".

That also removes the §5 step 2 prose (`"unwinds without wedging"`) that style M7 and comprehension F6 both flagged as admitting two implementations — the two reviewers disagreed about what it meant because it means two things.

And it chains with my stage-5 M2: parking forever is only safe if tear-down is guaranteed, which is comprehension D7's leak. If the worker aborts its own handle at the moment `Sleep` returns — it already holds the workflow id, the timer id and the join handle — then there is no lost-frame case, and the `sleep_workflow` frame, decision D3, §10 row 4 and the unbounded park all disappear together. `WfExitValue::Cancelled`/`Evicted` already exist unused in `workflow.rs:252-264` as the seam for "this run ended without a result". One deletion closes four findings and one protocol addition.

### N2 — reconsider a default, not the design: add a **minimum** sleep

Design M7 is right that a 1-second sleep can take ~61 seconds (the sweep claims before the status flips to `Sleeping`, skips, and re-leases for 60 s). I still agree with §9.3's refusal of an in-process fast path on YAGNI grounds — two code paths with different crash semantics for one API. But the answer is not "restate the bound in §3" either. §13 has `IMMORTAL_MAX_SLEEP_SECS` and **no minimum**; reject or round up sleeps below a small multiple of the tick. Same shape as the existing cap, one validation, and it removes the race from the design instead of documenting it. Pair with validating `duration = 0` (comprehension F8) and with releasing the lease at `now + tick` on a benign skip rather than `now + lease`.

### N3 — P1 closes the project's last free format break, and §11 has this backwards

Design M6 is the most underrated finding in the set. Today D4's reasoning holds — "nothing in Redis survives the TTL window, so a flag day is cheap". **The day P1 ships, a sleeping workflow's history can be 90 days old, so every format in `history.rs`, `history_metadata.rs` and `timeline.rs` acquires a 90-day backward-compatibility window.** P0's `activity_id` reshape is the last free format break this project gets, and P1 is the gate that closes it. One line in §11 saying so. Worth flagging to the parent: there is auth work in flight on this branch (`docs/authorization-plan.md`, commit `cffe301`); any format change it wants should be checked against P1's gate before P1 lands.

### N4 — sequencing: do the copy pass last, not next

The copy editor's 24 cuts are mostly right and individually cheap, but several rewrite sentences that B1 and M3 are about to delete — style M5 ("not plumbing"), M6 (§4's tense), M9 ("latent"), M10 (the TTL ceiling), and most of nit 9 and 12 all sit in §4/§6.1 or in §2's examples. Polishing them now wastes the pass. Order: split (B1) → P0 split (M1) → TTL flag (M4) → deletions (below) → additions (M3) → structural renames → copy edit + link conversion in one final pass.

---

## The cut list, explicitly

Deletions carry the same weight as the additions and are easier to lose sight of, so stated plainly:

1. **§4 and §6.1** → new `docs/replay-correctness-plan.md`, together with D4 and D5. (~40 lines out)
2. **The entire HA frame** — property 1's parenthetical, property 5, "a sweep on every node" (line 116), the clock-skew justification at 196–198, §10 rows 1–2's multi-node framing, and **D6**. Replace with one sentence: single-node is a v1 constraint; lease-on-claim is justified by crash-restart recovery on one node alone (today's `ZREM`-on-claim loses a timer permanently). Verified single-node by construction: `workflow_queue` is `Arc<Mutex<HashMap<…>>>` (`src/service.rs:133`, `:268`), `workers` is an in-memory `RwLock` map (`:50`), HA is unticked at `README.md:220`. This deletion is also the whole answer to design B4's data-loss path — you cannot lose a workflow into a node-local queue in a design that has one node. Do not instead *specify* shared enqueue and release-on-dispatch; that is a different project and must not hide in here.
3. **`wake_at`** — three copies of one fact, an undeclared new persisted field, flagged by two reviewers, and with `EXPIRE GT` (M4) it has no remaining consumer at all.
4. **The `sleep_workflow` round trip, D3, and §10 row 4** (N1).
5. **Two of §2's three examples** (M3, design N2) — keep the one v1 actually serves.
6. **D7 as a decision** — becomes a clause in §6.2.
7. **Altitude drops:** §9.1's `let seq = …` / `format!` / `std::future::pending()` statements, §8.2's sequenced control flow, and the full proto definition packed into §7's table cell. Replace with the signature plus "two outcomes", the state machine (absent / pending / fired) plus the atomicity requirement, and a fenced block respectively.
8. **Reject** the four additions named in M3 (Risks section, admission control, jitter, separate wake queue, first-slice section) and **defer** the link conversion.

**Net:** roughly 80–100 lines out, roughly 35 in, plus one new sibling document. A revision that comes back longer than 388 lines has mis-weighted stage 7's additions.

---

## Standard compliance, this pass

| Clause | Status |
| --- | --- |
| §0 Context sufficiency | **Pass.** §1 and §2 still establish what and why from the document alone. Comprehension's glossary gap (F5) is real but is a prerequisite-pointer fix, not insufficiency. |
| §1 Root problem focus | **Pass with the B1 caveat.** The plan correctly identifies that the missing part of sleep is correctness, not plumbing. Its error is keeping the correctness fix inside. Project alignment: sleep is an explicit `README.md:221` todo; the 90-day RAM pin is in tension with `README.md:27` and needs the storage sentence (M3). |
| §2 Simplicity & extensibility | **Fail, mostly through stage 7's remedies rather than the document.** Admission control, jitter, a separate wake queue and a third response state are speculative or redundant. Architectural dead-end risk is real but is N3's flag-day gate, not the design. |
| §3 Anti-weeds | **Marginal.** Two altitude drops (cut list 7) plus the §7 table cell. Otherwise altitude holds well. |
| §4 Leverage existing | **Fail — one new finding.** `ActivityHistory::hash` already computes the stable content fingerprint the plan proposes to build a comparison around (M2). `src/cron.rs` still unmentioned (stage-5 N3). `watchdog` still unaddressed as the existing periodic loop (stage-5 N2). `WfExitValue::Cancelled`/`Evicted` still unnamed as the existing "run ended without a result" seam (N1). |

## Answers to the four questions, directly

1. **Still worth building at this size?** Yes. The remedy list is proportionate once §6.1 leaves. **Split** §4/§6.1 into `replay-correctness-plan.md` (it should ship first and faster — it is a live bug). **Cut** the HA frame, `wake_at`, D6, D7-as-decision, the `sleep_workflow` round trip with D3, and two of §2's examples. **Defer** admission control, jitter, queue isolation and `ctx.now()` to named follow-ups. Nothing needs to be abandoned.
2. **Where reviewers pull opposite ways?** Five places, resolved in M3 (additions vs cuts — two accepted, four rejected, one deferred, plus the `maxmemory-policy` line nobody proposed as an addition), M2 (four remedies for the key/fingerprint defect compose into one smaller change), M4 (`EXPIRE GT` vs threading a TTL — and the choice decides whether `wake_at` exists), N1 (`Superseded` state vs deleting the round trip), and N4 (copy pass must come last, not next). Note also structural F4 vs the document's best decision: **reject the opening reorder, accept the heading rename.** §1's inventory-first opening is the single best structural choice here and two reviewers praised it independently; the house template was written for greenfield plans and this is a finish-the-half-built-thing plan. Rename "Why this document exists" to name its content; do not demote it below a Purpose section.
3. **Is §11 still right, and is P0-first still correct?** The decomposition's shape and dependency order are still right. P0-first is still correct — nothing can safely precede it. But **P0's content is wrong and P0 must become P0a/P0b/P0c** (M1), because P0 as written makes crash recovery fatal, and because sleep needs P0a only; enforcement (P0c) can land after sleep works. Add the one-line note that **P1 closes the project's last free format break** (N3). Restate P2–P6 end-states as "exercisable by a test client, not by user code" and **do not** move P7 earlier.
4. **Reconsider the whole design?** No. Replay is inherited from the existing engine (`resurrect` → `start_workflow_internal` → re-run from the top); the alternatives would be a rewrite of the execution model to add a timer. State it as inherited rather than leaving it unexamined. Two narrower reconsiderations: the **document boundary** (B1), and the **unconditional-unload default** — not via an in-process fast path (§9.3's reasoning stands) but via a **minimum sleep**, which removes design M7's pathological short-sleep race from the design instead of documenting it (N2).
