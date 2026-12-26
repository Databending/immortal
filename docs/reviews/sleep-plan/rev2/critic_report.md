# EGM Stage 7 — Critic Review: `docs/sleep-plan.md` (Revision 2)

**Target:** `/Users/adam/Documents/databending/immortal/docs/sleep-plan.md`
**Range reviewed:** FeatureRange, lines 1–137 (§1 … §5)
**Reviewers dispatched in parallel:** `egm-design` (Hostile Design Critic), `egm-structural` (Structural Layout Validator), `egm-style` (Technical Copy Editor)
**Standards:** `feature-spec-standard.md` (design, structural); persona-only (style)

Reviewer reports are collected verbatim, in the order they returned. Cross-reviewer deduplication is in `consolidated_review_report.md`, not here.

---

# Reviewer: egm-style (Technical Copy Editor)

**House-voice references read:** `docs/mtls-plan.md`, `docs/worker-protocol.md`, `docs/replay-correctness-plan.md` (full), plus the out-of-range remainder of the target for cross-reference checking only.

## Verdict

**Changes required. No blockers.**

The prose is dense, grounded and largely free of marketing fluff — every claim in range carries a `file:line`, and there is no hyperbole of the "revolutionary / flawless" kind anywhere. The defects are of two sorts:

1. **§4 is the wrong shape.** Its sibling, written at the same time, renders the identical section as a table; this document renders seven rejected alternatives as one 21-line paragraph. This is the clearest voice drift between the two and it is also a readability failure at that density. **One structural Major.**
2. **Eight sentences in §1, §2, §3 and §5 are readable two ways**, or state an absolute that the document's own later sections contradict. §5 steps 2, 4 and 8 are the costly ones: they are the summary an implementer reads first, and each compresses a conditional mechanism into an unconditional statement.

Eleven Majors, nine Nits, no Blockers.

---

## Majors

### M1 — §4 (lines 70–90): seven alternatives in one paragraph; the sibling uses a table
**Severity:** Major · **Scope:** §4 Alternatives considered, lines 70–90

The paragraph carries seven independent items with no visual boundary: replay-as-resume-model (closed, not an alternative), `tokio::time::sleep`, keyspace expiry notifications, `src/cron.rs`, Redis streams with `XAUTOCLAIM`, S3 offload, and sweep-thread-vs-`watchdog` (a placement decision inside the chosen design, also not an alternative). ~340 words, no break, average sentence length well above anything else in the document.

This is not a preference. Every comparable section in the house renders as a two-column table:
- `replay-correctness-plan.md` §5, its sibling: `| Option | Why not |`
- `mtls-plan.md` §6.2: `| Option | Why not first |`
- and this document's own §1, §6, §9.2, §12, §13 are all tables.

§4 is the only enumerable list in `sleep-plan.md` rendered as prose. **It is not readable at that density** — items 3 and 5 both hinge on a delivery-ordering property, and a reader cannot tell where one verdict ends and the next begins without re-reading.

**Replacement structure:**
- One sentence of preamble for the closed question: *"Replay as the resume model is **not** re-opened here: it is how `resurrect` already works ([service.rs:2463](...)), and the alternative is a different execution engine. Within that, for the timer itself:"*
- A `| Option | Why not |` table for the five genuine alternatives (`tokio::time::sleep`, keyspace expiry, `src/cron.rs`, `XAUTOCLAIM` stream, S3 offload).
- Move the sweep-thread decision (lines 86–90) out of §4 — it belongs in §9.3 beside `timer_thread`, or in its own trailing sentence labelled as a placement decision, not an alternative.

### M2 — §1 line 24: "all inert" is falsified by its own table
**Severity:** Major · **Scope:** §1, line 24

> "Seven pieces are in the tree, all inert:"

The State column two lines later contradicts the quantifier: the `sleep` workflow-result status is "defined, **handled** at [service.rs:355]" and `Sleeping` is "**stored**, never set". Those are partly wired, not inert. A blanket quantifier refuted by the table it introduces is the kind of claim this voice otherwise never makes.

**Replacement:** *"Seven pieces are in the tree; none is reachable from user code:"* — and let the State column carry the per-row detail.

### M3 — §1 lines 22–23: the Purpose opens with an aspiration phrased as a present-tense fact
**Severity:** Major · **Scope:** §1, lines 22–23

> "A workflow waits days or weeks — a retry tomorrow, a scheduled follow-up — without holding a worker slot, a connection or a process."

A fresh reader cannot tell whether this describes current behaviour or the goal. It is the goal; today the capability does not exist at all. Compare the sibling's §1, which states the defect in the present tense and then lands it: *"**They do not.** Every resume path re-runs every activity."* That contrast is the house pattern and this document's opening does not follow it.

**Replacement:** *"A workflow should be able to wait days or weeks — a retry tomorrow, a scheduled follow-up — without holding a worker slot, a connection or a process. Today it cannot."*

### M4 — §2 line 47: goal 5 claims an invariant the design does not provide
**Severity:** Major · **Scope:** §2 Goals, item 5, line 47

> "**Single-claim.** At most one live claim on a due timer, enforced by a lease."

The document states the opposite twice: §9.3 — *"A duplicate claim in that window finds `Sleeping` and re-enqueues, which epoch fencing renders harmless"* — and §12's *"Two claims overlap"* row. Goal 4, immediately above, already concedes duplicate wakes. As written, goal 5 reads as a hard invariant an implementer may build on; the lease makes overlap *rare*, and correctness comes from fencing, not from exclusion.

**Replacement:** *"**One claimant at a time, in the common case.** The lease keeps a second pass off a claimed timer while the claim is live; overlap after a lease expires is possible and is made harmless by goal 4."*

### M5 — §3 lines 61–62: the timing bound is a happy-path bound stated unconditionally
**Severity:** Major · **Scope:** §3 Non-goals, "Sub-second precision", lines 61–62

> "A sleep fires within `fire_at + [0, tick + lease]`, never before `fire_at`."

`tick + lease` holds only when the first claim succeeds. §9.3 re-leases an abandoned claim up to `IMMORTAL_TIMER_MAX_CLAIMS` (20, §13), so the real worst case is `tick + N·lease`. The lower bound is correct and well stated; the upper bound needs its premise. (Minor secondary point: adding a scalar to an interval is loose notation — spell the two bounds out.)

**Replacement:** *"A sleep fires no earlier than `fire_at` and, when the first claim succeeds, no later than `fire_at + tick + lease`. Each abandoned claim adds one lease (§9.3)."*

### M6 — §4 lines 74–75: "effectively does today by doing nothing" is self-contradictory
**Severity:** Major · **Scope:** §4, lines 74–75

> "keeping the workflow loaded under `tokio::time::sleep` fails goals 1 and 2 and is what `ctx.sleep` effectively does today by doing nothing."

Today's `ctx.sleep` returns `Ok(())` immediately (§1 table; §10.1 "today's no-op"). It does not hold the workflow loaded under a timer — it does not wait at all. So the sentence either means "today's behaviour is equivalent to this rejected option" (false) or "today's behaviour is this option's degenerate case" (also false). "Effectively" is the hedge doing the concealing, and it is exactly the filler word the persona strips.

**Replacement:** *"Keeping the workflow loaded under `tokio::time::sleep` fails goals 1 and 2. Today's `ctx.sleep` does not even do that: it returns `Ok(())` without waiting."*

### M7 — §4 lines 78–80: editorialising and a claim about readers rather than about the system
**Severity:** Major · **Scope:** §4, lines 78–80

> "it is the first thing a reader points at and it is the wrong tool, though a durable timer store is a plausible future home for its triggers."

Two problems. "It is the wrong tool" is a verdict already fully established by the four grounded adjectives immediately before it (*in-process, non-durable across restart, k8s-coupled, history-unaware*) — pure restatement. "The first thing a reader points at" is an unverifiable claim about people in a document that grounds every other claim in a `file:line`; the sibling and `worker-protocol.md` never address the reader as a character this way.

**Replacement:** *"`src/cron.rs` (`tokio_cron_scheduler` plus a ConfigMap watcher) is in-process, non-durable across restart, k8s-coupled and history-unaware. A durable timer store could later host its triggers."*

### M8 — §4 lines 85–86: "pinning history in memory" names a mechanism the plan does not use
**Severity:** Major · **Scope:** §4, lines 85–86

> "S3 offload instead of pinning history in memory needs S3 storage to exist first (`README.md:222`); §7.2 names the memory cost that leaves on the table."

§7 does not pin anything in memory — it raises a Redis key TTL monotonically. "Pinning history in memory" invites the reader to look for an in-process cache, at precisely the point where §7.2 is asking them to reason about *store* memory. "Leaves on the table" is an idiom carrying no information.

**Replacement:** *"S3 offload, instead of holding history in the store for the whole sleep, needs S3 storage to exist first (`README.md:222`); §7.2 states the memory cost of not having it."*

### M9 — §4 lines 86–90: the longest sentence in the document carries three claims and an unstated mechanism
**Severity:** Major · **Scope:** §4, lines 86–90

> "Finally, the sweep is a new thread rather than a stanza in `watchdog` ([service.rs:1035](...)), which would otherwise be its natural home, because a store round trip per tick there would delay activity heartbeat timeouts and call reaping, which are latency-sensitive in a way a timer firing 500 ms late is not."

- "Finally," — discourse filler, an artefact of the paragraph form; it disappears under M1's restructure.
- "which would otherwise be its natural home" — editorialising, and "rather than" already carries it.
- Two trailing `which` clauses in one sentence; the second attaches ambiguously to "call reaping" alone or to both items.
- The causal claim is asserted, not shown: *why* does co-locating delay them? Because `watchdog` is one sequential loop, so added I/O extends its period. That premise is the whole argument and it is missing.
- "500 ms" is silently `IMMORTAL_TIMER_TICK_MS`'s default (§13); say so.

**Replacement:** *"The sweep is a new thread, not a stanza in `watchdog` ([service.rs:1035](...)): `watchdog` is one sequential loop, so a store round trip per tick there extends its period and delays activity heartbeat timeouts and call reaping. Those are latency-sensitive; a timer firing one tick (500 ms, §13) late is not."*

### M10 — §5 step 2, lines 121–122: "stops waiting" means the opposite of what it sounds like
**Severity:** Major · **Scope:** §5, step 2, lines 121–122

> "A stale run is answered `Elapsed` so it stops waiting; the replay plan's `start_activity` fence is what stops it doing damage afterwards."

Per §10.1, `Elapsed` → `Ok(())` → **the workflow continues past the sleep**. "Stops waiting" reads as "the run ends"; it actually means "the run proceeds". The following clause then concedes the run must be stopped by a different mechanism — which only makes sense once you have already decoded the first clause the right way. This is the single most two-way-readable sentence in range.

"Doing damage" is also vague where the precise mechanism is one clause away.

**Replacement:** *"A stale run is answered `Elapsed`, so it continues rather than blocking on a timer it no longer owns; the replay plan's `start_activity` fence then refuses its next activity and the run unwinds."*

### M11 — §5 step 8, lines 135–136: an absolute that §9.3 contradicts
**Severity:** Major · **Scope:** §5, step 8, lines 135–136

> "A later pass sees the workflow is no longer `Sleeping` and removes the member — the only point at which a timer is deleted, so a crash cannot lose one."

§9.3 lists four `ZREM` branches (status changed, epoch mismatch, metadata absent, `MAX_CLAIMS` exhausted). "The only place a timer is deleted" is true of the *sweep* as a code location — which is what §9.3 says — but step 8 attaches the absolute to the *narrative condition* ("sees the workflow is no longer `Sleeping`"), and a reader who meets §9.3's "metadata absent → `ZREM`" branch finds step 8 falsified. The durability conclusion also needs its actual premise: deletion never precedes a recorded wake.

**Replacement:** *"A later pass sees the workflow is no longer `Sleeping` and removes the member. The sweep is the only place a timer is deleted (§9.3), and it never deletes before the wake is recorded, so a crash between claim and dispatch cannot lose a timer."*

---

## Nits

### N1 — §5 step 1, line 118: "counted per run" uses the codebase's most overloaded word
**Severity:** Nit (borderline Major) · **Scope:** §5, step 1, lines 118–119

> "derives a replay-stable `timer_id` — the workflow's sleep **sequence number**, counted per run, independent of the activity counter"

"Run" means a retry attempt in `ActivityRun` (`history.rs:190`), one dispatch of the workflow function in §9.3, and a UI concept under discussion in §15 D5. §10.1 settles it — the counter lives on `WfContext` and is initialised at its single construction site — so say that. "Derives" is also wrong: nothing is derived from anything; it is assigned.

**Replacement:** *"`ctx.sleep(d)` assigns a replay-stable `timer_id` — the sleep counter on `WfContext`, counted from zero on each execution of the workflow function, independent of the activity counter — and calls `Sleep`."*

### N2 — §5 step 4, line 125: a user obligation stated as automatic behaviour
**Severity:** Nit (borderline Major) · **Scope:** §5, step 4, line 125

> "which the workflow function propagates (§10.1)"

§10.1 flags this in bold as the one thing user code can get wrong: *"A workflow that swallows `ctx.sleep`'s error … runs on past the sleep in a run the server has recorded as sleeping."* In the end-to-end summary it reads as guaranteed. One word fixes it.

**Replacement:** *"which the workflow function must propagate (§10.1)"*

### N3 — §5 step 4, lines 126–127: "the path that already handles a workflow function returning"
**Severity:** Nit · **Scope:** §5, step 4

The function does not return — it errors, which is why §10.2 adds a third arm ahead of the `Err` arm. The capacity/slot teardown is shared; the result-status path is not. As written it suggests no worker-side change is needed.

**Replacement:** *"The function ends; the existing teardown path releases the worker's task and capacity slot. Only the result-status arm is new (§10.2)."*

### N4 — §5 step 3, lines 123–124: drops the atomicity requirement the diagram and §9.2 both state
**Severity:** Nit · **Scope:** §5, step 3

The diagram (line 99) says "HSET + ZADD (one Lua script)" and §9.2 says "in one Lua script, so they cannot diverge". Step 3 says only "write the record and the ZSET member". Add *"in one Lua script"* — it is three words and it is the property.

### N5 — §5 step 7, lines 133–134: "the elapsed timer answers `Elapsed`"
**Severity:** Nit · **Scope:** §5, step 7

Timers do not answer RPCs. **Replacement:** *"the server answers `Elapsed` for the fired timer"*.

### N6 — §5 diagram, line 108: "epoch ok"
**Severity:** Nit · **Scope:** §5 diagram

> "status==Sleeping, epoch ok"

"ok" is informal shorthand for a specific equality the prose spells out. "epoch matches" is the same width and not shorthand.

### N7 — §4 line 77 and line 83: "where" doing the work of "whereas", plus second person
**Severity:** Nit · **Scope:** §4

> "where a ZSET is state **you** can re-read after a restart" (77) and "delivers in insertion order **where** timers need due-time order" (83)

Two contrastive "where"s in one paragraph, colliding with the locative "Where" used as a table header at line 27. And "you" is the only second person in range; neither `replay-correctness-plan.md` nor `worker-protocol.md` addresses the reader directly. Use "whereas" / a semicolon, and "a ZSET is state that can be re-read after a restart".

### N8 — §1 lines 23–24 and 36: the "middle" metaphor, undefined, used twice
**Severity:** Nit · **Scope:** §1

> "whose interfaces were built and whose middle was not" (23–24) · "What this plan adds is the middle" (36)

The figure is decodable from the intervening table, so it works — but it is a figure where a noun would do, and it carries the §1 thesis. Consider *"whose interfaces exist and whose implementation does not"* / *"This plan adds that implementation, plus the one storage property…"*. Keep if you prefer the compression; flagged because it is the only undefined term of art in range.

### N9 — §3 line 57–58 and line 66: two wordy closers
**Severity:** Nit · **Scope:** §3

- *"the use cases v1 serves are those where nothing shortens the wait"* → *"v1 serves only waits that nothing can shorten."*
- *"§11's sleeping-workflow count is the number to watch before recommending the pattern"* (66) — names a metric and no threshold. §7.2 line 206–207 says almost the same thing about the same metric (*"the number that would justify one"*). Neither states a criterion. Either give one, or collapse to a single cross-reference.

Also at line 59–60, "**Timer cancellation from workflow code**" is the only non-goal whose body never restates the restriction — it describes what *is* in scope instead. The other entries all restate ("a v1 sleep is unconditional", "A woken workflow replays its whole history"). Add the clause: *"Workflow code cannot cancel a timer it created."*

---

## Voice drift vs `replay-correctness-plan.md`

The caller asked specifically. Drift found, in order of weight:

1. **Alternatives rendered as prose vs as a table** (M1). The sibling's §5 and `mtls-plan.md` §6.2 both use `| Option | Why not |`. This is the real divergence and it is structural, not cosmetic.
2. **The Purpose opening** (M3). The sibling states the live defect and lands it with a bolded contradiction; this one opens with the aspiration in present tense and never explicitly says "today, none of this happens".
3. **Second person and reader-as-character** (N7, M7). The sibling has neither.
4. **Prerequisite-reading sentence voiced passively.** Line 15–16: *"*Epoch*, *fence*, … are used as that document defines them."* The sibling, line 11–12: *"This document uses *epoch*, *fence*, … as that document defines them."* Same content, active voice. Match the sibling.
5. **Counter terminology.** The sibling renames the activity counter to **position** and titles a whole section "Activity identity is position"; this document calls the timer counter a **sequence number** (§5 step 1, §9.1). Different counters, so not a conflict — but a reader crossing between the two documents meets two words for the same idea with no note. One parenthetical in §5 step 1 would close it.

Everything else is consistent: status/audience/depends-on header block, `file:line` grounding on every claim, bolded run-in lead-ins on non-goal bullets, semicolon-chained consequence sentences, phase lists with italic *End state* clauses.

---

## Not counted as findings

- Bold and italic emphasis density in range is comparable to the sibling's; in voice, no action.
- ASCII diagrams are in voice (`mtls-plan.md` §6.1, §9.3).
- §5's heading "The mechanism, end to end" is more colloquial than the sibling's plain headings, but "end to end" appears in both documents' bodies — house vocabulary, leaving it.
- The §5 diagram starting the section with no prose lead-in is unusual against §7.1 / §9.1, but the column headers are self-describing. Leaving it.

**One advisory outside the review range,** since it is the same defect class the caller asked me to hunt and the parent may want it in a later stage: line 160, *"runs on essentially every write"*, immediately followed by six exact `file:line` citations. The hedge is doing no work — either the list is exhaustive (say "runs on every write path listed below") or it is not (say "at least the following").

---

# Reviewer: egm-structural (Structural Layout Validator)

**Standard applied:** `/Users/adam/.claude/plugins/cache/egm/egm/0.1.0/resources/document_standards/feature-spec-standard.md`
**Corpus read:** `replay-correctness-plan.md`, `mtls-plan.md`, `authorization-plan.md`, `auth-plan.md`, `alerting-system-plan.md`, `worker-protocol.md` (plus `decisions/0001-worker-plane-identity.md` and `auth-authz-plan.md` for citation convention).

## Verdict

**REVISE — no blockers.** Every mandatory section of the Feature Specification Standard is present and correctly named, the heading hierarchy is sound (no skipped levels, no out-of-order numbering), and every internal and external section cross-reference I checked resolves. Three Major structural deviations remain, all of them template/symmetry rather than substance: §4 abandons the house two-column alternatives table for a single prose block, the house's §2 "What exists today" inventory is buried inside §1, and the front matter does not record the split that its own sibling records from the other side. Nine Nits follow.

## Calibration: the three earlier faults

| Earlier fault | Status |
| --- | --- |
| No Goals section | **Fixed.** §2 "Goals" (lines 39–47), five numbered items with bold lead-ins — identical shape to `replay-correctness-plan.md` §3 and the same count. |
| No Alternatives section | **Fixed as a section, not as a format.** §4 "Alternatives considered" exists (lines 70–90); see Major 1 for the formatting deviation. |
| No house markdown-link citations | **Fixed in the review range.** The §1 inventory table (lines 28–34) links every `file:line`, including the abbreviated `[:130]` continuation form the siblings use. Bare `README.md:NNN` is house-normal (`decisions/0001-worker-plane-identity.md:36,241`), so lines 24, 54, 86, 206 are compliant, not drift. Four genuine stragglers remain outside the range — Nit 4. |
| Env-var naming drift body ↔ §13 | **Fixed.** All seven variables agree between body and table: `IMMORTAL_TIMER_TICK_MS` (300/502), `IMMORTAL_TIMER_BATCH` (301/503), `IMMORTAL_TIMER_LEASE_SECS` (258/504), `IMMORTAL_TIMER_MAX_CLAIMS` (314/505), `IMMORTAL_MIN_SLEEP_MS` (272, 457/506), `IMMORTAL_MAX_SLEEP_SECS` (192/507), `IMMORTAL_TTL` (155/508). Defaults also agree across body and table (90 d / `7_776_000`, 72 h / `259_200`, 60 s lease vs §4's "60 s idle constant"). |

## Findings

### Major 1 — §4 "Alternatives considered" is prose where the house uses a table (lines 70–90)

Three of the four comparable plans render this section as a two-column table with bolded option names:

- `replay-correctness-plan.md` §5 — `| Option | Why not |`, six rows
- `auth-plan.md` §6 — `| Option | Why not first |`, five rows
- `authorization-plan.md` §4 — `| Rejected there | Why the rejection does not hold |`, five rows

§4 here is one unbroken 21-line paragraph carrying **seven** distinct rejected options: the resume model itself, `tokio::time::sleep` with the workflow held loaded, Redis keyspace expiry notifications, `src/cron.rs`/`tokio_cron_scheduler`, a Redis stream with `XAUTOCLAIM`, S3 offload instead of pinned history, and the sweep as a `watchdog` stanza. None is individually addressable, none is scannable, and the "Finally," at line 86 is the only signal that the list has an end. This is the single largest template deviation in the document and the only required section that does not match house form. Convert to `| Option | Why not |` with one row per option; the prose already contains a clean "why not" for each.

### Major 2 — the house's §2 "What exists today" inventory lives inside §1 "Purpose" (lines 24–37)

Four of six corpus documents open with Purpose and then devote §2 to a named inventory of the current tree: `replay-correctness-plan.md` §2 "What exists today", `mtls-plan.md` §2 "What exists today", `auth-plan.md` §2 "What exists today", `authorization-plan.md` §3 "Where this starts". Here that content — the seven-row "Piece | Where | State" table plus its framing (lines 24–37) — is folded into §1, which makes Purpose a 17-line section of which 11 lines are an inventory, and pushes Goals to §2.

The knock-on is the symmetry cost: the sibling pair written at the same time are now offset by one for their whole length (replay: 1 Purpose, 2 What exists today, 3 Goals, 4 Non-goals, 5 Alternatives; sleep: 1 Purpose, 2 Goals, 3 Non-goals, 4 Alternatives), and both documents cross-reference each other by section number. Promote lines 24–35 to a §2 "What exists today" and renumber, or state explicitly why this plan merges them.

### Major 3 — the front matter does not record the split that the sibling records (lines 3–11)

`replay-correctness-plan.md:14-18` carries a fourth front-matter field:

> **Split from:** [`sleep-plan.md`](sleep-plan.md) revision 1's §4 and §6.1, on the finding of … action A1.

`sleep-plan.md` has no reciprocal field. Its Status (lines 3–5) says only that revision 1 failed the review; "Depends on" (lines 9–11) names the replay plan as a prerequisite but never says that this document's own §4 and §6.1 **became** that document. A reader holding revision 1 cannot discover where two of its sections went, and the pair's front matter is asymmetric on exactly the fact that explains their relationship. Add a `**Split to:**` (or fold the disposition into Status), mirroring the `**Supersedes:**` field in `auth-plan.md:14` and the companion table in `authorization-plan.md:11-20`.

### Major 4 — stale numeric cross-reference from the sibling into this document

`replay-correctness-plan.md:245` (the last row of its §9 table) reads: *"the plan for `sleep-plan.md` §9 must state it for a wake 30 days later … Treated there, not here."* The content is in **§10.3** of this document (lines 443–454, "In-flight activities, and no fast path"), not §9 "Server implementation". The reciprocal pointers are otherwise exact — `replay-correctness-plan.md:268` correctly cites `sleep-plan.md` §8/P0, and this document's line 68 correctly cites replay §4 — so this is the one broken link in the pair. The edit belongs in the sibling, but it is a defect of the pair's cross-reference integrity and the parent should route it.

### Nit 1 — unlabelled code fence (lines 94, 116)

The sequence diagram's fence carries no language tag. The house tags ASCII diagrams `text`: `alerting-system-plan.md:65,185,198,217,273`, `logging-progress-archive-spec.md:123,169,227,437,455,561`. (`worker-protocol.md:327` is bare, so the convention is not unanimous, but `text` is the majority form and the only one used for diagrams in a plan document.) Add a `text` language tag.

Positively: I checked the diagram's column alignment character by character — the four column headers at line 95 (cols 1, 26, 53, 81) match every content row at lines 97–115, including the wrapped store-column continuation at line 100. No alignment defects.

### Nit 2 — §1 inventory table puts a citation in the wrong column (line 30)

Rows 1, 2, 4–7 put all `file:line` links in **Where** and a bare state phrase in **State**. Row 3 (`sleep` workflow-result status) splits them: `[immortal.proto:171]` in Where, `handled at [service.rs:355]` in State. Either move the second citation into Where or accept a consistent "defined here, handled there" form across the table.

### Nit 3 — H3 headings are sentences where the house uses noun phrases

`mtls-plan.md` (6.1 Topology, 6.2 Issuance, 7.1 Types, 9.4 Dual listener) and `auth-plan.md` (9.1 The entity contract, 9.2 Action catalog) use short noun phrases. This document mixes: §7.1 "Which keys, and the cap" and §9.1 "Timer storage (`src/timer.rs`, rewritten)" are house-shaped, but §7.2 "Two properties this depends on that are not the engine's to give" (line 195), §9.4 "`Sleeping` is not an end state" (line 322), §9.5 "`execute_workflow` must not resolve on a sleep" (line 344) and §10.3 "In-flight activities, and no fast path" (line 443) are assertions. They read well; they do not match the corpus, and §7.2's is long enough to wrap in a table of contents.

### Nit 4 — four `file:line` citations outside the range skip the link convention

Line 177 `src/log_ingest.rs:231`, line 173 `docker-compose.yml:3`, line 350 "the `ws.rs:114` fan-out", line 440 "`worker.rs:1009-1016` maps every `Ok(_)`". Every other source citation in the document is a markdown link to `../src/...#L...`. Line 350 is the most visible, since §9.5's three other citations in the same paragraph are linked. (`src/cron.rs` at line 78, `src/metrics.rs` at 466 and `tests/http_routes.rs` at 213 carry no line number and are fine as bare paths, matching `auth-plan.md:406`.)

### Nit 5 — P8 leaves half of `worker-protocol.md` §12 unaddressed (lines 238–240)

P8 says worker-protocol's "§12 '`Sleep` RPC is a stub' row goes". I verified `worker-protocol.md:467-480`: §12 also carries the row *"`sleep_workflow` action, `WorkflowResultV1.sleep` | Never sent, never handled."* §6 of this plan (line 146) makes `WorkflowResultV1.sleep` live while line 147 keeps `sleep_workflow` dead, so after P8 that row is half-false and nothing in the phase list touches it. Name it alongside the other three worker-protocol edits. (All four referenced worker-protocol sections — §3.2, §7.2, §12, and the prerequisite list's §5, §7.1, §7.3, §8.2, §10 at lines 13–16 — otherwise resolve correctly, and §3.2 does contain the re-attach table P8 proposes to extend.)

### Nit 6 — Configuration/Testing order differs from the sibling

`replay-correctness-plan.md`: §11 Testing → §12 Configuration → §13 Decisions. This document: §13 Configuration → §14 Testing → §15 Decisions. The corpus supports this document's order (`mtls-plan.md` 14 Config … 18 Testing; `auth-plan.md` 12 Config … 15 Testing), so the sibling is the outlier — but the pair are inconsistent with each other, and both sections carry the same `OnceLock`-per-test caveat (line 510–513 here, line 297–300 there), inviting a reader to compare them.

### Nit 7 — no "Recommended first slice" section

`mtls-plan.md` §20, `auth-plan.md` §18 and `alerting-system-plan.md` §17 all close with one. §15's preamble ("D1 gates the first real phase, so settle it first", line 550) plus P0 covers the intent, and the sibling omits it too, so this is consistent within the new pair and inconsistent with the older three. Either add the section or accept the newer pattern deliberately.

### Nit 8 — no "Files" section

`auth-plan.md` §14 and `authorization-plan.md` §5.4 enumerate touched files; here that information is distributed across §8 and the §9/§10 subsection titles. Defensible, but half the corpus centralises it, and a reviewer sizing P1 has to reconstruct the list from six subsections.

### Nit 9 — front matter omits Date and Owner (lines 3–16)

The newest sibling, `authorization-plan.md:3-4`, leads with `**Date:** 2026-12-08 (revision 2) · **Status:** … · **Owner:** unassigned — P1 needs one · **Audience:** …`. This document carries Status/Audience/Depends on/Prerequisite reading — exactly the replay plan's field set and order, so the pair is internally symmetric — but a document describing itself as "Revision 2" with no date forces the reader to the git log. Minor also: §13 lists the pre-existing `IMMORTAL_TTL` but not `IMMORTAL_TEST_REDIS_URL`, which P0 gates the whole harness on (line 219) and which is already real (`src/testing.rs:47`, `.gitlab-ci.yml:53`).

## What is structurally correct

- **Hierarchy:** one H1, fifteen sequentially numbered H2s, H3s only under §7 (7.1–7.2), §9 (9.1–9.8) and §10 (10.1–10.3), each sequential with no gaps and no skipped level.
- **Standard coverage:** Problem Statement → §1; Goals & Non-Goals → §2/§3; Proposed Architecture → §5, §6, §9, §10; Alternatives Considered → §4; Risks & Mitigations → §3, §7.2 (eviction, memory), §12 (fourteen-row failure-mode table), §15. The Alternatives Rule and Risks & Limits are both satisfied in substance.
- **Cross-references:** I resolved every `§n` in the file against its target. All internal ones are valid, including the load-bearing "§5's steps 4–6" (lines 275, 506) against the numbered list at 118–136, "§15 D1/D2/D4" (173, 356, 458), "§14 test 9/11" (227, 454, 513) and "§12's 'history gone at wake' row" (199 → 493). External ones into `worker-protocol.md` (§5, §7.1, §7.2, §7.3, §8.2, §10, §3.2, §12) and `replay-correctness-plan.md` §4/P0a all resolve, as does `decisions/0001-worker-plane-identity.md` D3 (line 569 → that file's line 136).
- **Tables:** nine tables, all with matching column counts, `| --- |` delimiters in the newer siblings' spaced form, and closing pipes. No broken borders.
- **Lists:** consistent `-` bullets with bold lead-ins in §3, §7.2, §9.1, §9.3, §10.1, §11, §15; numbered lists only where sequence is meaningful (§2, §5, §9.7, §14). Matches the corpus exactly.
- **Front matter:** field order (Status, Audience, Depends on, Prerequisite reading) and the `---` rule before §1 are identical to the sibling's.

---

# Reviewer: egm-design (Hostile Design Critic)

**Standard:** `/Users/adam/.claude/plugins/cache/egm/egm/0.1.0/resources/document_standards/feature-spec-standard.md`
**Context read:** `docs/replay-correctness-plan.md`, `README.md`, `immortal-lib/proto/immortal.proto`, `src/service.rs`, `src/grpc.rs`, `src/timer.rs`, `src/history.rs`, `src/history_metadata.rs`, `src/lib.rs`, `src/cron.rs`, `src/timeline.rs`, `src/alerting/mod.rs`, `src/log_archiver.rs`.

## Verdict

**FAIL — changes required before implementation.**

The in-range text is better evidenced than most specs: nearly every assertion carries a file:line citation and I was able to confirm the great majority of them (`grpc.rs:67` stub returns `Ok(())`, `history.rs:44` `Sleeping`, `immortal.proto:268` `RequestSleepOptionsV1` with four fields, `service.rs:355` sleep arm, `service.rs:328` `end_time`, `service.rs:348/483` unconditional removal and capacity release, `timeline.rs:123/130/148` the three unused timer events, `timer.rs` two callerless `async fn`s, `README.md:27/220/221/222`, `cron.rs` ConfigMap + `tokio_cron_scheduler`). That is the floor, not the bar.

It fails on five counts, each of which is load-bearing for the mechanism described in §5:

1. §5 step 6's central claim about notifications is **false against the code**, and §9.4 does not fix it — `execute_workflow` resolves mid-sleep.
2. The SDK's marker-error protocol (§5 step 4) has **no server-side guard**; a workflow that swallows the error silently skips its sleep and the server accepts the result.
3. §5 step 2 answers a stale run `Elapsed`, which makes it **continue past the sleep**, not stop.
4. The stated dependency (P0a only, lines 9–11) does not include the divergence detection that the plan's own mitigations rely on — and a 90-day sleep makes "workflow code changed across the wake" the *normal* case, which §1–§5 never tells the reader.
5. The Alternatives Rule is not satisfied: §4 never evaluates the one option that dominates on cost — a v1 whose max sleep fits inside the existing 72 h TTL.

---

## Blockers

### B1 — "emits only `WorkflowSleeping`" is false; `execute_workflow` resolves mid-sleep
**Severity:** Blocker
**Scope:** §5 step 6, lines 129–131 (evidence in `src/service.rs:528-536`, `src/grpc.rs:763-805`, §9.4 at lines 327–334)

Step 6 states: "`completed_workflow_inner` sets `Sleeping`, leaves `end_time` unset, **emits only `WorkflowSleeping`** (§9.4)." It does not. `completed_workflow_inner` sends `Notification::WorkflowResult` **unconditionally after the status match**:

```rust
// src/service.rs:527-536
// Notify workflow result
match Uuid::parse_str(&workflow_result.workflow_id) {
    Ok(uuid) => {
        if let Err(e) = self
            .notification_tx
            .send(Notification::WorkflowResult(uuid, workflow))
```

There is no early return in the `Sleep` arm (`service.rs:355-358` sets `workflow_output = None` and falls through), so a sleep fires `WorkflowResult`. §9.4 enumerates exactly which sends to move and delete — `:408`, `:433`, `:503` — and **never mentions `:528`**. Consequences, all on the shipping path:

- `execute_workflow` returns on the first `WorkflowResult` for its id (`grpc.rs:766-799`) and its status match ends `_ => None` (`grpc.rs:791`), so the caller receives a `WorkflowResultV1` with no status the instant the workflow sleeps. This is precisely the defect §9.5 claims to prevent, and §9.5's remedy (adding a `WorkflowSleeping` variant) does not prevent it — the offending send is a *different* notification.
- The `ws.rs:114` Socket.IO fan-out matches `Notification::WorkflowResult` (`ws.rs:116`), so every UI subscriber gets a workflow-result event mid-sleep.

**Recommendation:** §9.4 must add a fourth instruction — gate or relocate the `WorkflowResult` send at `service.rs:528-536` so it does not fire for `Status::Sleep` — and §5 step 6 must stop asserting a property the design does not yet produce. §14 test 1 should additionally assert that no `WorkflowResult` notification is observed during the sleep window.

### B2 — a swallowed `SleepRequested` silently skips the sleep, and the only mitigation is a doc comment
**Severity:** Blocker
**Scope:** §5 step 4, lines 125–127 (and §2 goal 3, line 43; §10.1 lines 416–420)

Step 4 makes the whole mechanism depend on user code propagating a marker error. §10.1 names the hazard honestly ("A workflow that swallows `ctx.sleep`'s error … runs on past the sleep in a run the server has recorded as sleeping") and then mitigates it with **"Say so in the SDK docs beside the signature."** Trace what actually happens when a `match`, a `.ok()`, a `tokio::select!` arm, or a user-level retry loop eats it:

1. The server has already written `Sleeping` and scheduled the ZSET member.
2. The run keeps executing and eventually reports `Completed` **at the same epoch** — the epoch is not bumped until the wake dispatch (`service.rs:2229`, reached only when a worker is chosen).
3. `completed_workflow_inner`'s guards pass: `workflow_result.epoch != workflow.epoch` is false (`service.rs:337`) and the owner matches (`service.rs:342`). The `Completed` arm overwrites `Sleeping`.
4. The sweep later claims the member, finds "any other status", and `ZREM`s it (§9.3).

Net: the sleep becomes a silent no-op, the workflow reports success, and nothing in the timeline, metrics or alerts records that a 30-day wait was skipped. The in-range text (§5 step 4, §2 goal 3 "Replay-safe") gives a reader no reason to suspect this.

A cheap server-side guard exists and the plan should mandate it rather than rely on documentation: in `completed_workflow_inner`, beside the existing epoch check at `service.rs:337`, reject a `Completed`/`Failed`/`Cancelled` result when the persisted status is already `Sleeping` **and** the result's epoch has not advanced. That is one branch next to a check the plan already cites, it converts a silent correctness failure into a loud one, and it is symmetrical with §6's existing rule that the server rejects a `Sleep` result naming a timer that does not exist.

**Recommendation:** add that guard to §9.4, state it in §5 step 4 ("the server refuses a terminal result for a workflow it has recorded as sleeping at the same epoch"), add it to §12's table, and add a test: a workflow that deliberately swallows `SleepRequested` must fail loudly, not complete.

### B3 — answering a stale run `Elapsed` makes it continue, not stop
**Severity:** Blocker
**Scope:** §5 step 2, lines 120–122 (and §9.2 line 275, §10.1 line 415)

Step 2: "A stale run is answered `Elapsed` **so it stops waiting**; the replay plan's `start_activity` fence is what stops it doing damage afterwards."

`Elapsed` does not stop anything. §10.1 maps `Elapsed → Ok(())`: "the workflow continues." So the reply chosen for a fenced-out run is the one that tells it to **execute the rest of the workflow body**. The containment argument then leans entirely on P0a's `start_activity` epoch fence — which only contains damage that flows *through an activity*. A stale run whose remaining body does anything else (a direct HTTP call, a log write, a `println!`, a metric, a file write, a database write a user made outside an activity, or simply returning a value) runs to completion unimpeded. The replay-correctness plan is explicit that determinism/side-effect discipline is a *contract*, not an enforcement (`replay-correctness-plan.md` §6), and `ctx` exposes nothing but `sleep` and `activity` — so user code reaching outside an activity is common, not exotic.

This also interacts with B2: a stale run that gets `Elapsed`, continues, and reports `Completed` is caught by the epoch check at `service.rs:337` — but only because the epoch advanced. In the duplicate-wake window described by §2 goal 4 and §12 row 3, the ordering is not guaranteed to produce that.

**Recommendation:** give a fenced-out run a distinct, terminal, **non-retryable** reply — `Status::aborted` naming both epochs, matching `replay-correctness-plan.md` §7.1's treatment of the same situation on `start_activity`, and classified non-retryable in `Worker::is_retryable_rpc_error` (`worker.rs:1359`). The stale run then unwinds instead of running on. Reserve `Elapsed` for its real meaning: "this timer, at this position, already fired for the live run." Fix the prose in §5 step 2 either way — "answered `Elapsed` so it stops waiting" is the opposite of what the reply does.

### B4 — the declared dependency (P0a only) does not include the mitigation the design relies on, and §1–§5 never warns that a 90-day sleep cannot survive a deploy
**Severity:** Blocker
**Scope:** lines 9–11 (Depends on), §2 goal 3 (lines 43–44), §3 non-goals (lines 49–68)

Lines 9–11 pin the dependency precisely: "**P0a**. … That plan's P0b and P0c may land after sleep works." P0a is identity + the `start_activity` fence and explicitly contains **"No fingerprint comparison"** (`replay-correctness-plan.md` P0a, line 249-252). But §12's divergence row ("Workflow code diverges across the wake | The replay plan's fingerprint check fails the run at the diverging position") describes P0b/P0c — and P0c ships behind `IMMORTAL_REPLAY_STRICT`, **default off**, to be enabled only after a mismatch metric reads zero in production. So in the configuration this plan ships, code divergence across a wake is **neither detected nor failed**; the dedup path serves stored outputs at positions the new code may mean something entirely different by.

That would be a Major if divergence were an edge case. At a 90-day sleep cap it is the base case: essentially no deployment goes 90 days without redeploying a workflow binary. A reader of §1–§5 — which is where the feature's promise is made — is told goal 3 is "Replay-safe" and is given a non-goals list that omits the single most important one. `replay-correctness-plan.md` §4 carries "**Replaying a workflow whose code has changed**" as a non-goal; `sleep-plan.md` §3 does not, even though sleep is what makes it bite.

Worse, `replay-correctness-plan.md` §6 states the limit the sleep plan inherits: "What it cannot detect is divergence that never reaches an activity — **a workflow that sleeps a different number of times** … is outside this mechanism." Sleep positions are the one thing the fingerprint mechanism can never cover, and sleep is the feature being specced.

**Recommendation:** (a) add to §3: "Replaying a workflow whose code has changed. A sleep longer than your deploy cadence replays against a different binary, and in the shipping configuration nothing detects it." (b) Either raise the dependency to include P0b (observe mode) so a wake-divergence metric exists from day one, or state in §2 goal 3 that replay-safety across a wake is unverified until P0b. (c) Reconcile §12's divergence row with the declared dependency — as written, it credits a mitigation that is not in scope.

### B5 — the Alternatives Rule is not satisfied: the cheapest option is never evaluated
**Severity:** Blocker
**Scope:** §4, lines 70–90

§4 does real work on the *timer substrate*: `tokio::time::sleep`, keyspace expiry notifications, `cron.rs`, Redis streams + `XAUTOCLAIM`, a watchdog stanza. Those rejections are specific and I verified their premises. But the architecturally expensive decision in this plan is not the substrate — it is **the 90-day retention commitment**, and §4 considers exactly one alternative to it: S3 offload, rejected on availability ("needs S3 storage to exist first"). Two cheaper, in-scope options are never mentioned:

- **Cap v1's max sleep inside the existing TTL.** `IMMORTAL_TTL` defaults to 259,200 s (`lib.rs:62-68`, verified). A v1 whose `IMMORTAL_MAX_SLEEP_SECS` is, say, 24–48 h needs **no** P1 at all: no `EXPIRE … GT`, no Dragonfly version precondition (D1, which the plan itself says gates the first real phase), no `noeviction` deployment requirement, no `workflow_key_set` refactor, and — crucially — **no permanent 90-day format-compatibility window**. The plan states the magnitude of what it is spending: P1 "**closes the project's last free format break** … from here a sleeping workflow's history can be 90 days old, so every format in `history.rs`, `history_metadata.rs` and `timeline.rs` carries a 90-day compatibility window." That is a permanent tax on an untested, pre-1.0 project (`README.md:39` "Hardden & make production ready. Includes writing tests."), and it is being paid up-front for a duration capability nothing in §1 establishes a demand for. §1's motivating examples are "a retry tomorrow, a scheduled follow-up" — *days*, not a quarter.
- **Pin only what replay reads.** §7.1 pins the *whole* `workflow_key_set`. Replay needs metadata (type, queue, epoch, start_time), the arg blobs, and the activity records/outputs. The timeline is append-only observability and is never read back by the wake path. A design that raises the TTL on the replay-critical subset and lets the timeline age out is materially cheaper and is not considered — yet §7 already demonstrates the selective-TTL idea is available, since it deliberately excludes `log_ingest.rs:231` from the `GT` change.

**Recommendation:** add both to §4 with explicit rejection rationale, or adopt the first and defer the retention phase. If 90 days is genuinely required, §1 must say by whom and for what — right now the longest need §1 names is "days or weeks."

---

## Majors

### M1 — the stated lateness bound is false
**Severity:** Major
**Scope:** §3, line 61 ("A sleep fires within `fire_at + [0, tick + lease]`, never before `fire_at`")

"Never before `fire_at`" holds (`ZRANGEBYSCORE … '-inf' now`). The upper bound does not. It ignores:
- `IMMORTAL_TIMER_BATCH` = 256 per 500 ms tick (§13) — a hard ceiling of ~512 wakes/s *before* any per-wake work, and each wake does a metadata read plus arg-blob loads plus an enqueue, serially in the sweep loop. 100k coincident wakes (trivially produced: a batch of workflows started together, all sleeping the same duration) drain over minutes at best.
- §12's own "No worker on the task queue at wake" row, which keeps the member leased across an arbitrarily long worker outage — unbounded lateness by construction.
- Server downtime, which §9.3 explicitly accommodates ("an overdue member is claimed by the first pass after start-up").

A bound stated this crisply in a *non-goals* section reads as a guarantee. **Recommendation:** replace with a throughput statement (wakes/s at `IMMORTAL_TIMER_BATCH`/`TICK_MS`) plus "lateness is unbounded while no worker serves the task queue or the server is down", and move `oldest_overdue_ms` (§11) from nice-to-have to the thing the bound is actually expressed in.

### M2 — goals 4 and 5 contradict each other
**Severity:** Major
**Scope:** §2 goals 4 and 5, lines 45–47

Goal 4: "**At-least-once wake.** Duplicate wakes are possible." Goal 5: "**Single-claim.** At most one live claim on a due timer, enforced by a lease." A time-based lease cannot give "at most one live claim"; it gives at most one claim *per lease window*. Any wake whose dispatch outlives `IMMORTAL_TIMER_LEASE_SECS` (60 s — and §12's no-worker row makes that routine) is concurrent with the next claim. The sweep's status check is also not mutual exclusion: §9.3 reads metadata, then calls `requeue_from_history`, and only marks `fired_at_ms` *afterwards* — a TOCTOU window with nothing written to claim it.

**Recommendation:** reword goal 5 as "at most one claim per lease window" and state plainly that correctness under concurrent claims rests entirely on the dispatch-time epoch bump (`service.rs:2221-2244`) plus P0a's `start_activity` fence — i.e. on B4's dependency, not on the lease.

### M3 — `IMMORTAL_TIMER_MAX_CLAIMS` turns a 20-minute worker outage into a failed workflow
**Severity:** Major
**Scope:** §2 goal 1, line 40 ("**Durable.** The wake survives worker restart and server restart"); mechanism at §5 steps 7–8

§9.3 increments `claim_attempts` on **every** claim and, at `IMMORTAL_TIMER_MAX_CLAIMS` (20, §13), marks the workflow `Failed` and `ZREM`s. With a 60 s lease that is a 20-minute ceiling. The ceiling's stated purpose is to stop a workflow stuck in `Running` from re-alerting forever — but the counter cannot distinguish that case from "`Sleeping`, epoch matches, re-enqueued correctly, but no worker has capacity for this `workflow_type`". §12's no-worker row claims "nothing is lost while the queue is unserved"; §9.3's ceiling says otherwise after 20 cycles. A rolling deploy, a scaled-to-zero worker pool, or a renamed `workflow_type` therefore destroys sleeping workflows that were healthy. Goal 1's "survives worker restart" is true only for restarts under 20 minutes, and §1–§5 states it unqualified.

**Recommendation:** count only claims that found a *wakeable* state and failed to progress, or split the counter: no-worker is backpressure, not a stuck timer. Either way, state the bound next to goal 1.

### M4 — head-of-line blocking: one unwakeable workflow stalls all workflow dispatch
**Severity:** Major
**Scope:** §5 step 7, lines 132–134 ("re-enqueues from history")

`requeue_from_history` → `start_workflow_internal` pushes onto the in-process `workflow_queue` (`service.rs:2568-2574`). The drain loop, when no worker matches the workflow's type/queue/capacity, pushes the item back onto the **front** and `break`s out of the drain entirely:

```rust
// src/service.rs:2270-2281
if available_workers.is_empty() {
    // requeue and stop draining this tick
    { ... queues.entry(queue_name.clone()).or_insert_with(VecDeque::new)
            .push_front(Box::new((workflow_id, client_opts, sender))); }
    requeued = true;
    break;
}
```

So a single woken workflow whose `workflow_type` is no longer registered by any live worker — the exact outcome of a 90-day sleep across a refactor, and the exact outcome of §9.3's hardcoded-`"V1"` defect it promises to fix — parks at the head of the queue and blocks dispatch for every other workflow on that pass, every pass. Meanwhile the sweep re-enqueues it each lease cycle, growing the queue, until M3's ceiling fires. This is the one failure mode where sleep's blast radius extends to workflows that never slept, and it appears in neither §5 nor §12.

**Recommendation:** add it to §12, and have the sweep check that the `workflow_type` is registered on some live worker before enqueueing (or have `requeue_from_history` enqueue to the back, not rely on `start_workflow_internal`'s default path).

### M5 — "single-node by construction" is an assertion, not an enforcement, and sleep is what makes two nodes look safe
**Severity:** Major
**Scope:** §3 first non-goal, lines 50–55

The evidence for single-node is correct and I verified the shape of it (in-process queue, in-memory worker registry, in-process activity result channels). The problem is what sleep *adds*: `immortal:timers` is the first piece of **shared durable state that drives dispatch**. The deployment is Kubernetes (`cron.rs` talks to the ConfigMap API via `kube`), where two replicas is the default posture, and nothing in the design refuses to start a second server against the same store. Two nodes each run `timer_thread`; the lease makes *claiming* safe, but each node then enqueues into **its own in-process queue** and dispatches to **its own registered workers**, each bumping the epoch, each fencing the other's run out mid-flight. §3's reasoning — "§9.1's lease is justified by single-node crash recovery alone, not by clustering" — explains why the lease is there but does nothing to prevent the misdeployment the lease makes plausible.

**Recommendation:** require a store-held singleton lease (a `SET immortal:engine:owner <instance> NX EX n` renewed by the sweep) that makes a second server refuse to run its timer thread and log loudly, or at minimum make "two replicas corrupts sleeping workflows" an explicit deployment-notes item alongside §7.2's eviction-policy requirement. An unenforced invariant in a k8s deployment is an incident.

### M6 — there is no way to wake, shorten, or reschedule a sleeping workflow; the only operator action is destruction
**Severity:** Major
**Scope:** §3 (lines 56–60), §2

§3 rules out signals ("so a v1 sleep is unconditional") and timer cancellation from workflow code, and is honest that "Wake in 30 days unless the user upgrades first" cannot be expressed. What it does not say is that **no operator path exists either**. §9.8 adds a read-only `Sleeping` filter and surfaces `fire_at_ms`; §9.7 adds kill, which writes `Failed` and the cancellation payload. So if you deploy a workflow with a wrong duration — `30d` where you meant `30m`, or 90 days where the business need changed — your only remedy across the entire fleet is to kill each affected workflow and lose it. At a 90-day cap, the window in which you are stuck with a bad decision is a quarter.

**Recommendation:** either add a minimal operator force-wake (`POST /workflow/{id}/wake` → set the member's score to `now`; the existing claim path does the rest, and it is a one-line `ZADD` on machinery §9.1 already builds), or state the absence as an explicit non-goal so a reader does not assume it.

### M7 — the goals commit to unbounded store growth with no admission control, and the cost estimate understates it
**Severity:** Major
**Scope:** §1 lines 36–38, §2 (no resource goal), §3 (no bound on concurrent sleeping workflows). Downstream evidence at §7.2 lines 203–207.

Nothing in §2 or §3 caps the number of simultaneously sleeping workflows, and §7.2 confirms "No admission control in v1." The estimate it does give counts **payload bytes only**: "~1 KiB payloads and 20 activities … tens to low hundreds of KiB, so 100,000 sleeping workflows is multiple GiB." Per the key layout in `README.md:200-210` and §7.1's enumeration, each workflow is roughly: status blob, metadata hash, timeline key, activities list, args blob, output blob, timers hash, plus **per activity** a metadata hash, input, output, args and runs — call it ~5 keys × 20 activities + ~7 ≈ **107 keys per sleeping workflow**. At 100k sleepers that is ~10.7 **million** keys, every one of them carrying a TTL and therefore an entry in the expire dictionary as well as the main dict. On Redis that is on the order of 1–2 GiB of pure per-key overhead *before* a single payload byte; Dragonfly's accounting differs but is not free. §7.2's "multiple GiB" is the payload figure alone and is optimistic by a factor that matters against `README.md:27`'s "about 10MiB to run + redis db".

Combine with §7.2's eviction constraint — under `allkeys-*` the history can vanish while the ZSET member survives (§12's "History gone at wake" row: log, alert, `ZREM`, **not retried**) — and the design's behaviour under its own memory pressure is *silent, unrecoverable loss of durable sleeps*. That is the failure mode a user of a durable-sleep feature would least expect and the one the design least protects against: the mitigation is a deployment note.

**Recommendation:** (a) add a goal or non-goal in §2/§3 that names the scale ceiling, (b) add `IMMORTAL_MAX_SLEEPING_WORKFLOWS` as admission control that rejects new sleeps with `ResourceExhausted` at the call — §7.1 already establishes the principle ("A sleep whose history the store cannot be made to retain must fail at the call, not at the wake"); the memory version of that argument is identical and is not drawn, (c) correct §7.2's estimate to include key count and expire-dict overhead, (d) promote the `noeviction` requirement from a deployment note to a **startup check** (`CONFIG GET maxmemory-policy`, refuse to accept sleeps under `allkeys-*`) — you are already adding a store-capability probe for `EXPIRE … GT` in D1, so the mechanism exists.

### M8 — goal 2 "Capacity-free" is a misleading headline
**Severity:** Major
**Scope:** §2 goal 2, line 42

"A sleeping workflow holds no `workflow_capacity` and no task on any worker" is true and verified (`service.rs:348`, `service.rs:483-488` are both unconditional). But "Capacity-free" as the *name* of the goal tells a §1–§5 reader the workflow is free. It is not. It holds: its entire key set for up to 90 days (§7), a ZSET member, an additional `workflow_index` entry on **every** wake (§9.3's second inherited defect — a workflow that sleeps N times appears N+1 times in the paginated listing), a timers-hash field per sleep position that is never deleted, and — per §9.5 — potentially a blocked 30-day gRPC call plus a broadcast receiver.

**Recommendation:** rename to "Worker-capacity-free" and add one sentence enumerating what *is* held. Specs are read by the summary line.

### M9 — §5's diagram omits the client entirely, concealing a 30-day held RPC that can hang forever
**Severity:** Major
**Scope:** §5 diagram, lines 94–116 (columns: workflow code | worker SDK | server | store)

There is no client lane. A fresh reader of §1–§5 concludes the caller is detached at the sleep. §9.5 — out of range, and the only place this appears — decides the opposite: "a caller that sleeps a workflow for 30 days holds a 30-day RPC." Two things make that decision worse than §9.5 or D2 acknowledges:

1. `execute_workflow` waits on a `tokio::sync::broadcast` receiver (`grpc.rs:754` `resubscribe()`) over a channel created with **capacity 100** (`service.rs:259`), which carries *every* workflow and activity notification in the process. Its loop swallows lag: `Err(_) => {}` (`grpc.rs:803`). A lagged receiver skips the messages it missed — and if its own `WorkflowResult` is among them, the call **blocks forever**. Over 30 days under any load, lag is certain, not possible.
2. D2 concludes "Blocking is the least surprising and the easiest to change later." On this evidence it is the most surprising: the caller does not get a timeout, it gets a hang whose cause is invisible.

**Recommendation:** add the client lane to §5's diagram so the reader sees the held call, and resolve D2 toward *not* blocking (return a sleeping status) — or, if blocking stays, require `execute_workflow` to handle `RecvError::Lagged` by re-reading the workflow's persisted status instead of ignoring it. Note that B1 means today's code resolves that call *immediately* with a null status, so the shipping behaviour matches neither §9.5 nor D2.

### M10 — the pre-sleep run's logs are gone at 72 h while its history lives 90 days
**Severity:** Major
**Scope:** §3 non-goals (lines 49–68); consequence stated at §7 lines 177–179

§7 makes a deliberate, well-reasoned exclusion: `log_ingest.rs:231` keeps plain `EXPIRE`, so "Logs may expire while history does not." The operational consequence is never surfaced where a reader looks for limits: when a 30-day sleep wakes and the workflow later fails, the logs for everything it did *before* the sleep are gone. You will be debugging a 90-day-old history against a 72-hour log window. For a feature whose entire premise is long-lived workflows, that is a first-class limitation, not an implementation footnote.

**Recommendation:** add to §3: "Pre-sleep logs. A woken workflow's logs from before the sleep have expired (§7); only history survives."

### M11 — sleep positions have no divergence detection, and a changed duration is silently ignored
**Severity:** Major
**Scope:** §5 step 1, lines 118–119; §2 goal 3

Step 1 calls the `timer_id` "replay-stable" and defines it as "the workflow's sleep **sequence number**, counted per run." Per-run counting is stable only if every run issues the same sleeps in the same order — and that is the one divergence class the dependency *cannot* catch: `replay-correctness-plan.md` §6 states it outright ("a workflow that sleeps a different number of times … is outside this mechanism"). Two concrete, silent failures:

- **Count change.** Code goes from `sleep(1h); …; sleep(30d)` to `sleep(30d)`. On the wake, sleep position 0 finds the *fired* 1 h record → `Elapsed` → `Ok(())` → the 30-day wait is skipped entirely and the workflow proceeds. No error, no timeline entry, no metric.
- **Duration change.** §9.2's state machine keys on record presence and ignores the requested `duration` whenever a record exists. The record stores `duration_ms` but nothing compares it. So `duration` on the wire is advisory after the first call — which §5 and §6 never say, and which a reader who sees `duration` in the request message will not guess.

**Recommendation:** (a) state in §5 step 1 that the requested duration is ignored once a record exists at that position; (b) have §9.2 compare the stored `duration_ms` against the request and emit a divergence metric/timeline entry on mismatch — the record already carries the field, so this is free detection for the one class the fingerprint mechanism will never cover; (c) add "undetected divergence at a sleep position" to §3's non-goals.

---

## Nits

### N1 — citation drift in §4
**Severity:** Nit · **Scope:** §4, lines 81–84

`alerting/mod.rs:300` and `log_archiver.rs:300` are cited for `XAUTOCLAIM`. The actual calls are at `src/alerting/mod.rs:324` (`.xautoclaim_options(`) and `src/log_archiver.rs:423`. Two different files cited at the same line number is a copy-paste tell; in a document whose authority rests on its citations being checkable, fix it.

### N2 — §4 is a nineteen-line paragraph doing a table's job
**Severity:** Nit · **Scope:** §4, lines 70–90

Six distinct rejected alternatives are packed into continuous prose with no structure. `replay-correctness-plan.md` §5 does exactly this job as an `| Option | Why not |` table and is far easier to audit — which matters, because the Alternatives Rule is the clause this document has to be *checked* against (see B5). Convert.

### N3 — §5 step 8's "the only point at which a timer is deleted" contradicts §9.3
**Severity:** Nit · **Scope:** §5 step 8, lines 135–136

"A later pass sees the workflow is no longer `Sleeping` and removes the member — **the only point at which a timer is deleted**, so a crash cannot lose one." §9.3 lists three `ZREM` sites: non-`Sleeping` status, `Sleeping` with an epoch mismatch, and metadata absent (plus a fourth via §9.3's `MAX_CLAIMS` path and a fifth via §9.7's kill). I traced the epoch-mismatch case and it appears safe — metadata epoch and status advance together at dispatch (`WorkflowHistory::new` sets `Running`, `history.rs:86`), so `Sleeping` + stale record epoch really does mean a superseded timer — but the "only point" phrasing is false as written and the safety argument it carries deserves to be stated properly rather than by overclaim. Reword to "the only point at which a timer is deleted while the workflow may still need waking," and state the epoch-and-status-advance-together invariant that makes the mismatch case safe, so a future change to dispatch cannot quietly break it.

---

## What a reader of §1–§5 will assume and cannot have

1. That a sleeping workflow is detached from its caller. It is not — §9.5 holds the RPC for the whole sleep, and B1/M9 mean that call today resolves immediately with a null status or hangs forever.
2. That a 90-day sleep survives a deploy. It does not, and in the shipping configuration nothing detects the divergence (B4).
3. That `ctx.sleep` is safe to call from ordinary Rust. It is safe only if its error reaches the top of the workflow function; swallow it anywhere and the sleep silently vanishes with the server's blessing (B2).
4. That the sleep duration you pass is the duration you get. After the first call at a position it is ignored, and a changed duration is never reported (M11).
5. That a sleeping workflow can be woken early, or its timer adjusted. Neither is possible by any interface; the only operator action is kill-to-`Failed` (M6).
6. That "fires within `fire_at + [0, tick + lease]`" is a bound. It is not (M1).
7. That a durable sleep is durable under memory pressure. Under the default eviction policy of most Redis deployments the history evaporates and the wake is abandoned without retry (M7).
8. That the engine refusing to be multi-node means it cannot be *run* multi-node. Nothing stops it, and sleep is the feature that makes two replicas look reasonable (M5).

---

## Standard compliance summary

| Standard clause | Result |
| --- | --- |
| Problem Statement | **Pass.** §1 is concrete, cited, and honest about what exists (seven inert pieces, all verified). |
| Goals & Non-Goals | **Fail.** Goals 4 and 5 contradict (M2); goal 1 is unqualified against a 20-minute ceiling (M3); goal 2's headline overclaims (M8); §3 omits the three non-goals that matter most — code change across a wake (B4), sleep-position divergence (M11), no operator force-wake (M6) — and states a false bound (M1). |
| Proposed Architecture | **Fail.** The data flow in §5 is clear and mostly accurate, but step 6 asserts behaviour the code and §9.4 do not produce (B1), step 2 inverts the meaning of its own reply (B3), step 8 overclaims (N3), and the diagram omits an actor that holds a 30-day call (M9). |
| Alternatives Considered | **Fail.** Substrate alternatives are well argued; the expensive decision — 90-day retention and the permanent format freeze it buys — is defended against one unavailable option and no in-scope ones (B5). |
| Risks & Mitigations | **Partial.** §12 is unusually good and §7.2 names two risks most specs would hide. But three mitigations are credited to work that is out of scope (B4), one headline risk's entire mitigation is a doc comment (B2), and dispatch-level blast radius (M4), misdeployment (M5) and store-memory admission control (M7) are absent. |

**Gate recommendation:** return to the author. B1, B2 and B3 are mechanism defects in the reviewed range and must be fixed in the document before P2 begins; B4 and B5 are scope decisions that should be settled alongside D1 (which the plan itself says to settle first) because B5 may remove P1 entirely.

---

## Parent's verification note

Two of this report's new findings were re-checked against the tree and both hold:

- **B2 confirmed.** `completed_workflow_inner` guards only on epoch mismatch (`src/service.rs:337`) and owner (`:342`); it never reads the *persisted* status before applying the result's status. So a run that swallowed `SleepRequested`, continued, and reported `Completed` at the unchanged epoch passes both guards and its `Completed` arm overwrites `Sleeping`. The silent-skip trace is real, and the proposed guard sits one branch away from a check the plan already cites.
- **M9 confirmed.** `broadcast::channel(100)` at `src/service.rs:259` is the notification channel for every workflow and activity event in the process, and `execute_workflow`'s receive loop ends in `Err(_) => {}` at `src/grpc.rs:803`, which swallows `RecvError::Lagged`. A caller whose own `WorkflowResult` falls in a lagged window waits forever.
- **B1 confirmed** independently by the stage 5 reviewer and by the parent before either report was written: the second unconditional send is `Notification::WorkflowResult` at `src/service.rs:527-543`, which §9.4 does not name.
