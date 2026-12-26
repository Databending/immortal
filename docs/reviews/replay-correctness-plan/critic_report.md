# EGM Stage 7 — Critic Review: `docs/replay-correctness-plan.md`

**Target:** `/Users/adam/Documents/databending/immortal/docs/replay-correctness-plan.md`
**Range reviewed:** FeatureRange, lines 1–119 (§1 … §6)
**Reviewers dispatched in parallel:** `egm-design` (Hostile Design Critic), `egm-structural` (Structural Layout Validator), `egm-style` (Technical Copy Editor)
**Standards:** `feature-spec-standard.md` (design, structural); persona-only (style)

Reviewer reports are collected verbatim, in the order they returned. Cross-reviewer deduplication is in `consolidated_review_report.md`, not here.

---

# Reviewer: egm-structural (Structural Layout Validator)

**Standard applied:** `/Users/adam/.claude/plugins/cache/egm/egm/0.1.0/resources/document_standards/feature-spec-standard.md`
**House corpus read:** `docs/sleep-plan.md`, `docs/mtls-plan.md`, `docs/authorization-plan.md`, `docs/auth-plan.md`, `docs/alerting-system-plan.md`, `docs/worker-protocol.md`

## Verdict

**REVISE.** No blockers. Heading hierarchy, numbering and citation form are clean and match the house pattern; the document is recognisably the same artifact as `sleep-plan.md`. It fails template compliance on three structural counts — **no Observability section**, **no Risks / Failure-modes section**, and **Configuration placed after Testing**, inverting the order every one of the five sibling plans uses — plus one in-range link-compliance defect and one invalid cross-reference into the sibling plan. The in-range scope (§1–§6) is structurally well-formed; the deviations that matter are document-level symmetry and one unlinked citation at line 55.

### Structure as extracted

```
H1  Immortal Replay Correctness Plan
    front matter: Status / Audience / Depends on / Prerequisite reading / Split from   (3–18)
    ---                                                                                (19)
H2  1. Purpose                                   (21)
H2  2. What exists today                         (31)
H2  3. Goals                                     (65)
H2  4. Non-goals for the first version            (78)
H2  5. Alternatives considered                    (93)
H2  6. The determinism contract                  (104)   <- end of review range (118)
H2  7. Activity identity is position             (120)
H3    7.1 The fence the key was doing            (138)
H3    7.2 What the id change touches             (152)
H2  8. Divergence detection                      (170)
H3    8.1 … 8.4                              (172–220)
H2  9. Replay semantics, by the status …         (235)
H2  10. Phases                                   (247)
H2  11. Testing                                  (264)
H2  12. Configuration                            (291)
H2  13. Decisions to confirm before implementation (305)
```

No skipped levels, no duplicate or out-of-sequence numbers, no H4, every H3 correctly nested under an H2. Sentence-case numbered `## N. Title` headings match the corpus. Clean.

---

## Findings

### 1. Major — Required section missing: Risks / Failure modes
**Scope:** whole document; the gap is visible from §4 (lines 78–91) and §13 (305–321), which carry risk material that has no home.

The standard's "Risks & Limits" clause and its `Risks & Mitigations` requirement demand a section that explicitly calls out failure modes and mitigations. The house realises this as a dedicated section in every sibling that has one: `sleep-plan.md` §12 "Failure modes" (13-row table), `mtls-plan.md` §16 "Failure modes" (Failure | Symptom | Diagnosis), `authorization-plan.md` §11 "Risks". The target has none. Its risk material is dispersed: false-positive sources in §8.3 (216–218), the divergence-loop property in §8.4 (230–233), the dead-owner hazard in §9's last row (245), the flag-day hazard in §13 D1 (307–309). §9 "Replay semantics, by the status of the latest run" is a table of *intended* behaviour, not of failure, so it does not substitute.

A reader cannot answer "what breaks, and what happens when it does" from any single place, which is exactly what the sibling's §12 exists to provide. Add a `## Failure modes` table before Configuration, in `sleep-plan.md` §12's two-column shape.

### 2. Major — Required section missing: Observability
**Scope:** whole document; the hole is load-bearing at §10 P0b (254–256) and §11 test 4 (280–282).

All four comparable siblings carry one: `sleep-plan.md` §11 "Observability", `mtls-plan.md` §15 "Observability", `alerting-system-plan.md` §12 "Instrumentation and self-monitoring", `auth-plan.md` §13 "Observability". The target has none, and it is not that the document has nothing to say — it refers to observability artifacts it never defines:

- §8.3 (215–216): "first a metric, a timeline entry and a log line"
- §10 P0b (255–256): "the metric plus `ActivityFingerprintMismatch` timeline entry"
- §10 P0c (257–259): "only after the metric has read zero"
- §11 test 4 (281–282): "the mismatch metric increments, and the timeline carries the entry"
- §11 test 7 (288–289): "the 'unverifiable' counter increments"

Three distinct counters (`mismatch`, `unverifiable`, and whatever P0c gates on) and one new timeline variant are asserted against by tests, gate a phase transition, and are never specified anywhere. The sibling does this correctly and symmetrically: `sleep-plan.md` §11 names the struct (`TimerMetrics`, shaped after `AlertingMetrics`), enumerates all seven fields, names the three timeline variants and the alert. The asymmetry between the two split halves is stark.

### 3. Major — Section ordering inverts the house pattern: Configuration after Testing
**Scope:** §11 Testing (264) and §12 Configuration (291).

Every sibling places Configuration before Testing, without exception:

| Document | Configuration | Testing |
| --- | --- | --- |
| `sleep-plan.md` | §13 | §14 |
| `mtls-plan.md` | §14 | §18 |
| `auth-plan.md` | §12 | §15 |
| `alerting-system-plan.md` | — | §15 |
| **target** | **§12** | **§11** |

This is not cosmetic. §12 (297–300) states that `IMMORTAL_REPLAY_STRICT` is read through a process-wide `OnceLock` and therefore "constrains test 4 and test 5 to separate test binaries or a non-cached accessor" — a constraint on tests the reader has already passed. `sleep-plan.md` carries the identical constraint at §13 (510–513) and gets it right by placing Configuration first, so the reader meets `IMMORTAL_TTL`/`OnceLock` before §14 test 9 depends on it. Swap §11 and §12.

### 4. Major — In-range link-compliance defect: unlinked proto citation
**Scope:** §2, lines 55–57.

> "The `RequestStartActivityOptionsV1.fingerprint` field (`immortal.proto:223`) is read in exactly one place — [grpc.rs:929](../src/grpc.rs#L929) …"

This is the **only** bare `file:line` code-span citation in the document (verified by sweep); the same sentence links its `.rs` citation two clauses later. Both siblings link proto citations in the house form: `sleep-plan.md` line 28 `[immortal.proto:507](../immortal-lib/proto/immortal.proto#L507)`, `mtls-plan.md` line 72 `[immortal.proto:295](../immortal-lib/proto/immortal.proto#L295)`. Render as `[immortal.proto:223](../immortal-lib/proto/immortal.proto#L223)`.

(Bare `tests/http_routes.rs` at line 266 is *not* a defect — `sleep-plan.md` line 213 writes it the same way. The proto citation is the sole outlier.)

### 5. Major — Invalid cross-reference into the sibling plan
**Scope:** §9, line 245 (and the echo at §13 D2, line 311).

> "the plan for `sleep-plan.md` §9 must state it for a wake 30 days later"

`sleep-plan.md` §9 is "Server implementation"; the long-gap, dead-owner, in-flight-activity case the target is handing over is treated in that document's **§10.3 "In-flight activities, and no fast path"** (lines 443–454) and pinned by its **§14 test 11** (544–546), not in §9 at all. A reader following this pointer lands on timer storage and the wake sweep and will not find the case. Repoint to `sleep-plan.md` §10.3 (and name it in D2 at line 311, which currently says only "defers the long-gap case to `sleep-plan.md`" with no section — the document gives section numbers everywhere else).

Every other cross-reference checks out: internal §4→§6, §4→§5, §4→§9, §7.2→§13 D1, §8.4→§11 test 5, §10→§11, §12→§7.2, §13→§4/§8.4/§9 all resolve; `sleep-plan.md` §8 / phase P0 (line 268) is correct; the `reviews/sleep-plan/consolidated_review_report.md` link (line 15) resolves to an existing file; the worker-protocol §5 / §7.1 / §7.3 / §8.2 pointers all land on the right sections.

### 6. Major — Front matter is asymmetric with the sibling it was split from
**Scope:** lines 3–18, specifically the **Split from** block (14–18).

The target carries five blocks (Status, Audience, Depends on, Prerequisite reading, Split from); `sleep-plan.md` carries four, with no counterpart to **Split from**. The split is therefore recorded in one direction only. A reader arriving at `sleep-plan.md` revision 2 cannot learn that its revision 1 §4 and §6.1 left the document — the Status line there says only "Revision 2, rewritten against [review]; revision 1 failed that review", and its **Depends on** names the replay plan as a dependency, which is a different fact. Since the caller's instruction is to judge the two front-matter blocks against each other, the asymmetry is the finding: either `sleep-plan.md` gains a reciprocal "Split to" / revision note, or the target's **Split from** block states that the sibling does not record it.

Secondary, same block:

- **Status overloaded with sequencing.** Line 3–4 puts "ships before [`sleep-plan.md`](sleep-plan.md)" in **Status**, while the sibling puts the equivalent sequencing ("That plan's P0b and P0c may land after sleep works") in **Depends on**. The target's **Depends on** (line 8) says only "nothing unbuilt" and names no sequencing at all. Related information sits in different blocks in the two documents.
- **The Status claim is coarser than §10.** "ships before `sleep-plan.md`" reads as whole-document ordering, but §10 (261) says "sleep-plan.md depends on **P0a only**. P0b and P0c can land after sleep works end to end", which `sleep-plan.md`'s **Depends on** corroborates. The front matter should say "**P0a** ships before".
- **Target has no revision marker.** The sibling's Status carries "Revision 2"; the target, split out of the same revision cycle, carries none, so its position in the review lineage is unstated.

### 7. Nit — Prerequisite reading over-claims its term list
**Scope:** lines 10–12.

> "This document uses *epoch*, *fence*, *owner*, *fingerprint*, *outbox* and *task queue* as that document defines them."

**`task queue` appears nowhere in the body** — line 12 is its only occurrence in the whole file (verified by sweep). `outbox` and `owner` each appear once (227, 310). The list looks copied from `sleep-plan.md` line 15, where *task queue* is genuinely used (e.g. its §12, line 488). Drop *task queue*.

Related wording asymmetry in the same block: the target labels worker-protocol §5 "(capacity)" where the sibling labels it "(worker capacity)"; and the target labels **§8.1 "(SDK retry)"** when that section's actual title is "Two request paths" — the section titled "Retries" is §8.3. §8.1 does contain the SDK backoff description, so the pointer is defensible, but a reader chasing retry semantics by title will land wrong. Prefer "§8.1 (the unary StartActivity path)" or add §8.3.

### 8. Nit — Code blocks use indentation where the house uses fences
**Scope:** lines 124 and 128 (§7; just outside the primary range).

The two key-format blocks are 4-space-indented, not fenced. Every code or diagram block in the corpus is fenced: `sleep-plan.md` line 94 (plain), `mtls-plan.md` 158 / 231 (rust) / 320 (toml) / 391, `alerting-system-plan.md` text and rust throughout. `worker-protocol.md` §8.2 (lines 327–330) fences *this exact artifact* — the `idempotency_key = …` formula the target is changing. Convert both to fenced blocks for consistency with the thing being quoted.

### 9. Nit — §13 D-items do not name the phase they gate
**Scope:** §13, lines 305–321.

`sleep-plan.md` §15 opens with a framing line ("Each names the phase it gates; D1 gates the first real phase, so settle it first") and tags every decision: "(gates P1)", "(gates P5)", "(gates P2)", "(gates P7)", "(gates P6)", "(gates P3's key layout only)". The target's §13 has no framing line and no gates; only D1 reveals its phase incidentally, in prose ("P0a needs a dual-read"). With three phases the mapping is cheap to state and the sibling makes it machine-checkable. Same for §10: `sleep-plan.md` §8 opens with "Each phase leaves the test suite passing, and each end state is checkable by someone else"; the target's §10 drops straight into P0a.

### 10. Nit — §2 is the only multi-part section left unsubdivided
**Scope:** §2, lines 31–63.

§2 contains two structurally distinct parts — "Three facts, which together are the defect" (33–48) and "Two further facts shape the fix" (50–63) — with no H3 boundary, in a document that subdivides freely elsewhere (§7.1–7.2, §8.1–8.4). The counterpart section in `mtls-plan.md` §2 splits into §2.1 Listeners / §2.2 Clients / §2.3 The specific holes. Either §2.1 "The defect" / §2.2 "Two facts that shape the fix", or leave as-is and accept the one flat section.

### 11. Nit — Asymmetric list weight and duplicated item in §4 / §5
**Scope:** §4, lines 78–91; §5, lines 93–101.

- §4's first three bullets are multi-sentence with inline citations and forward references; the last two (90, 91) are single clauses ("Event-sourced resume. See §5." / "Re-running a terminally failed activity on replay. §9 serves the stored failure."). Mixed bullet weight inside one list.
- "Event-sourced resume" is listed both as a non-goal (90) and as §5's first rejected alternative (97). `sleep-plan.md` keeps §3 non-goals and §4 alternatives disjoint. Pick one home; a cross-reference is enough.
- §5's option column mixes two patterns: rows 1, 2, 4 use "**Name** — gloss"; rows 3, 5, 6 are bare bold phrases with no em-dash gloss. Normalise.

---

## Explicitly checked and compliant

- **Heading hierarchy and numbering:** §1–§13 sequential, H2/H3 only, no skipped levels, no gaps or duplicates.
- **Heading titles:** sentence case, `## N. Title`, declarative-sentence style matching `sleep-plan.md` ("History must outlive the sleep" / "Activity identity is position").
- **"What exists today" (§2):** heading text matches `mtls-plan.md` §2 and `auth-plan.md` §2 exactly.
- **"Non-goals for the first version" (§4):** heading text matches `sleep-plan.md` §3, `mtls-plan.md` §4, `alerting-system-plan.md` §3 exactly.
- **"Alternatives considered" (§5) / "Decisions to confirm before implementation" (§13):** heading text matches the corpus exactly; the Alternatives Rule in the standard is satisfied by §5's six rejected options, each with a stated reason.
- **Front-matter mechanics:** bold-label-plus-value form and the `---` rule at line 19 both match `sleep-plan.md` (line 18) and `authorization-plan.md` (line 22).
- **Goals (§3):** numbered 1–5 with bold lead-ins, matching `sleep-plan.md` §2's numbered 1–5.
- **Tables:** §5 (95–101), §9 (240–245), §12 (293–295) are all well formed — balanced cells, `| --- |` separators matching `sleep-plan.md`'s spacing convention, no broken borders.
- **Citation links:** `[file.rs:NNN](../src/file.rs#LNNN)` throughout, including the house continuation form `[:792](../src/history_metadata.rs#L792)` at line 187, matching `sleep-plan.md` line 161. One exception, finding 4.
- **No table of contents:** correct — no sibling has one.
- **Phase→test mapping:** §10 leaves §11 test 7 unassigned to a phase, but `sleep-plan.md` §8 leaves its test 11 unassigned too, so this is house looseness rather than a deviation. Not raised as a finding.

---

# Reviewer: egm-style (Technical Copy Editor)

**House-voice references read in full:** `docs/mtls-plan.md`, `docs/sleep-plan.md`, `docs/worker-protocol.md`.

## Verdict

**Changes required — 3 Blockers, 10 Majors, 11 Nits.**

The prose is close to house voice: dense, cited, free of marketing adjectives, and mercifully short on buzzwords. There is no hyperbole to strip and no subjective praise of code. What it has instead are three defects an implementer can act wrongly on: the word **fingerprint** carries three distinct referents inside the range (and line 12 tells the reader to use a fourth, external definition), line 57 contradicts line 56 in the same bullet, and §2's advertised "three facts" structure does not survive to the end of the section. §6's contract — the one normative paragraph in the range — contains two sentences an implementer can read two ways. Fix the Blockers and the §6 Majors before this goes to implementation; the Nits are optional.

---

## Blockers

### B1 — "fingerprint" names three different values inside the range
**Scope:** lines 12, 52, 55, 57, 101 (and forward into §7–§8.1, out of range)

Within lines 1–119 the word denotes, in order:

1. **Line 12** — whatever `worker-protocol.md` defines. That document (§8.2, line 329) defines `fingerprint = blake3(payload.data).to_hex()`: the SDK's wire field, input bytes only, peer-computed.
2. **Line 52** — a generic "stable content hash of identity-relevant content", used in the negative before it is ever defined: "**`ActivityHistoryMetadata.hash` is not a fingerprint.**"
3. **Line 55** — sense 1 again, explicitly: "The `RequestStartActivityOptionsV1.fingerprint` field".
4. **Line 57** — a fourth sense, the value §8.1 will introduce and persist (`ActivityHistory::hash(activity_type, input)`): "**No fingerprint is persisted anywhere.**"

A fresh reader at line 52 has been told by line 12 to read *fingerprint* as "blake3 of the input bytes". Under that definition `ActivityHistoryMetadata.hash` **is** a fingerprint whenever no idempotency key is supplied (line 52–53 says so itself: "It holds the *idempotency key* whenever one is supplied"). The bolded claim reads as false until §8.1, sixty lines later, silently redefines the term.

**Required fix, two parts.**

(a) Strike *fingerprint* from the inherited-terminology list at line 11–12 and redefine it locally. Replace:

> `This document uses *epoch*, *fence*, *owner*, *fingerprint*, *outbox* and *task queue* as that document defines them.`

with:

> `This document uses *epoch*, *fence*, *owner* and *outbox* as that document defines them. It does **not** inherit *fingerprint*: worker-protocol.md §8.2 uses that word for the SDK's blake3(payload.data) wire field, and §8.1 below redefines it as the server-computed content hash this plan persists. The wire field is always named in full as RequestStartActivityOptionsV1.fingerprint.`

(b) Never use the bare noun for the wire field after that. Line 101's table row "**Trust the SDK's `fingerprint` for verification**" is correct in sense 1 but needs the qualifier — "**Trust `RequestStartActivityOptionsV1.fingerprint` for verification**" — and line 52's negative definition should be reworded to name the property rather than the word (see B2).

Out-of-range note for the parent: `alerting::fingerprint()` at line 158 is a *fifth* sense (alert dedup identity, `{workflow_id}:{activity_id}`). Whatever naming you settle on in §2 has to survive §7.2.

### B2 — Line 57 contradicts line 56 inside one bullet
**Scope:** lines 55–57

> `is read in exactly one place — [grpc.rs:929](...) — where it is written into an append-only ActivityScheduled timeline entry and never read back. **No fingerprint is persisted anywhere.**`

An append-only timeline entry *is* persistence. As written the bullet asserts a value is persisted and then, in bold, that it is not. The intended claim is that no fingerprint is persisted anywhere the dedup path can read it. Replace the final sentence with:

> `**No fingerprint is persisted where the dedup path can read it** — the timeline is append-only and write-only to this field.`

Also at line 55: `(immortal.proto:223)` is the only citation in the whole document rendered as bare code rather than a link. Every other reference in the range, and every proto reference in `sleep-plan.md` (e.g. line 28), is a markdown link. Make it a link.

### B3 — §2's "three facts" structure does not hold
**Scope:** lines 33–63

Line 33 promises a count: "Three facts, which together are the defect:". Line 50 then adds "Two further facts shape the fix:" — so the section contains five "facts", of which the last two are multi-claim paragraphs. The first bullet at lines 52–57 alone asserts at least five separable things (what `hash` holds; that the SDK always supplies a key; that the proto field has one reader; that the reader only writes a timeline entry; that nothing is persisted). Counting things and then not delivering counted things trains the reader to stop trusting the structure.

Three problems, three fixes:

1. **The facts are not the defect.** "Three facts, which together are the defect" is a category slip — facts about code are not a defect; the re-execution is. Use: "The defect follows from three facts:"
2. **Numbered item 2 bundles two claims** (lines 38–40): the dispatcher looks the key up *and* serves a stored result when it finds one. The second half is the property §9's whole table depends on, and it deserves to be findable. Split it, or restate as: "2. The dispatcher deduplicates by looking that key up as the `activity_id` ([service.rs:1674](...)). On a hit it serves the stored result ([service.rs:1708](...)) — that path is built and correct."
3. **Line 50's "Two further facts shape the fix"** — "shape" is a vague verb, and the items are paragraphs, not facts. Use: "Two further properties constrain the fix:" and drop any implied claim of atomicity.

---

## Majors

### M1 — Line 3: "ships before `sleep-plan.md`" is not what §10 says
> `**Status:** proposed, unimplemented. Fixes a live defect; ships before sleep-plan.md.`

Line 261 says "`sleep-plan.md` depends on **P0a only**. P0b and P0c can land after sleep works end to end" and `sleep-plan.md` line 9–11 agrees. The front matter overcommits the whole plan to shipping first. This is exactly the phase-scoping `sleep-plan.md` gets right and this document loses. Replace with:

> `**Status:** proposed, unimplemented. Fixes a live defect. **P0a** ships before sleep-plan.md; P0b and P0c may land after it (§10).`

### M2 — Line 8: "**Depends on:** nothing unbuilt" is contradicted by §11
> `**Depends on:** nothing unbuilt.`

Line 265–268 says the tests "need a harness that does not exist yet" and that "`sleep-plan.md` §8 owns building it (its phase P0)". So the plan does depend on something unbuilt, and the dependency runs *back* through the document that depends on this one. The litotes also drifts from the sibling's form (`sleep-plan.md` line 9: a link plus a phase name). Replace with:

> `**Depends on:** no unbuilt code. §11's tests depend on the harness sleep-plan.md §8 (P0) builds; P0a can ship and be verified by hand before it exists.`

(If that last clause is not true, the parent should know — the circularity is then real and belongs in §13.)

### M3 — Line 10–11: the prerequisite-reading citations are wrong
> `worker-protocol.md §5 (capacity), §7.1 (epoch), §7.3 (the orphan path), §8.1 (SDK retry), §8.2 (activity dedup).`

`worker-protocol.md` §8.1 is **"Two request paths"** (line 309); retries are **§8.3** (line 360). A reader sent to §8.1 for retry behaviour finds the unary-vs-stream dispatch split instead. Separately, §8.2 is **"Idempotency key and fingerprint"** — the single most load-bearing prerequisite for this plan, and the gloss "(activity dedup)" undersells it. Replace with:

> `§5 (capacity), §7.1 (epoch), §7.3 (the orphan path), §8.2 (the idempotency key and the fingerprint field), §8.3 (SDK retry).`

### M4 — Lines 16–18: "a phase list cannot express" is an unfalsifiable justification
> `and needs a staged rollout that a timer feature's phase list cannot express.`

A phase list can contain any number of phases; nothing stops it. The real reason is in §10 P0c: the gate is a production metric reading zero over a window that includes real recoveries, which is not a code milestone. Also "a timer feature's phase list" is an indirection for "`sleep-plan.md` §8". Replace with:

> `and needs a rollout gated on a metric read in a live deployment (§10 P0c), which is not a milestone sleep-plan.md's phase list can hold.`

### M5 — Line 24: "are supposed to" hedges the normative claim
> `Activities it already completed are supposed to return their stored results instead of executing a second time. **They do not.**`

Supposed by whom? The grounded version is that the code path exists and is correct, and never fires — which is §2's finding and is far stronger. Replace with:

> `A dedup path exists to return their stored results instead of executing them again (§2). It never fires.`

(The bolded two-word sentence "**They do not.**" is fine as house voice — compare `mtls-plan.md` line 22 — but it is doing work the replacement does better.)

### M6 — Line 26 / line 46: "Every resume path" vs "two paths"
> `Every resume path re-runs every activity: a second card charge, a second email, a second outbound call.`
> … `This is live today, on two paths:`

The number is known and small. "Every" where "both" is available is a vague quantifier, and the two sentences make a reader check whether a third path was missed. Replace line 26 with:

> `Both resume paths re-run every activity (§2).`

and let line 46 enumerate them, which it already does well. If the "card charge / email / outbound call" illustration stays, it is the only unverifiable content in the range — Immortal charges no cards. Keep it only if §1 needs the consequence class spelled out; it reads as advocacy next to the rest of the document.

### M7 — Lines 28–30: two figures of speech where the precise terms already exist
> `This plan makes replay serve stored results, and makes a workflow whose code diverges across a replay fail loudly instead of silently crossing wires.`

"fail loudly" and "crossing wires" are both imprecise, and §3 goal 2 (line 70) already has the exact words: *fails with a named position instead of returning another activity's output*. Use them:

> `This plan makes replay serve stored results, and makes a workflow whose code diverges across a replay fail at the diverging position instead of returning another activity's output.`

### M8 — Line 71: "Enforcement is earned" is a slogan, and "is measured" names no measurement
> `3. **Enforcement is earned.** Detection ships in observe mode and is measured before it can fail a workflow.`

The heading states no property; the body's passive hides both the metric and the threshold, which §10 P0c does specify. Replace with:

> `3. **Enforcement is gated on a measurement.** Detection ships in observe mode; the mismatch metric must read zero in a live deployment before a mismatch can fail a workflow (§10 P0c).`

Also note the term drifts three ways across the document: "observe mode" (line 71), "Observe before enforcing" (line 206, §8.3 heading), "detection, observing" (line 254, P0b). Pick one — *observe mode* — and use it in all three.

### M9 — Line 105: the contract's subject is ambiguous, and "input"/"inputs" mean two things two lines apart
> `Replay re-runs the workflow function. For every run with the same input, a workflow function must:`
> `- issue the same activities, with the same inputs, in the same order;`

Two readings. "For every run with the same input" can be parsed as a per-run obligation ("on each such run, do X") when the contract is an across-runs equivalence ("every such run must do the same thing as every other"). Nothing in the sentence says *same as what*. Then "input" (singular, the workflow's argument) and "inputs" (plural, the activities' arguments) appear two lines apart with no distinguishing qualifier. Since `requeue_from_history` reloads the same arg blobs, the "with the same input" qualifier is also noise. Replace lines 105–106 with:

> `Replay re-runs the workflow function. Across the first run and every replay of one workflow instance, the function must:`
> `- issue the same activities, with the same activity inputs, in the same order;`

### M10 — Lines 116–118: the closing sentence is readable two ways and says the same thing twice
> `What it cannot detect is divergence that never reaches an activity — a workflow that sleeps a different number of times, or returns a different value from the same activity results, is outside this mechanism.`

Three problems. (a) "cannot detect" and "is outside this mechanism" are the same proposition; the sentence states it, illustrates it, and then restates it. (b) "returns a different value from the same activity results" — *from* reads as either "derived from" or "different from". An implementer deciding what to test cannot tell which. (c) The sleep example forward-references a feature this plan does not ship: `ctx.sleep` is a stub returning `Ok(())` (`sleep-plan.md` §10.1), and §6's own contract says nothing about sleeps. Replace with:

> `It cannot detect divergence that never reaches an activity: a replay that computes a different return value from the same activity outputs passes this check, and so — once sleep-plan.md lands — does one that issues a different number of sleeps.`

---

## Nits

- **N1 — line 12:** *task queue* is declared as inherited terminology and then never used anywhere in the document (confirmed by search). Drop it from the list.
- **N2 — lines 11–12 vs `sleep-plan.md` 15–16 (voice drift between the siblings):** this document writes "This document uses *epoch*, *fence*, … as that document defines them."; the sibling writes "*Epoch*, *fence*, … are used as that document defines them." Active vs passive, lowercase vs capitalised lead term, same sentence otherwise. These split from one document at the same time; make the boilerplate identical. (The same applies to the `**Depends on:**` form — see M2.)
- **N3 — line 59:** "It reads `workflow_epoch` only to stamp that timeline entry" — "that timeline entry" reaches back across a bullet boundary to the `ActivityScheduled` entry named in the previous bullet. Bullets get read out of order. Name it: "to stamp the `ActivityScheduled` timeline entry".
- **N4 — line 60:** "then queues the request ([grpc.rs:899-960](../src/grpc.rs#L899))" — a 61-line span cited for one action. Every other citation in the range is a line or a tight range. Narrow it to the enqueue site.
- **N5 — lines 46–48:** "Both re-run completed work." restates line 26's "Every resume path re-runs every activity" and line 3's "Fixes a live defect". Pick the §2 statement and let §1 point at it.
- **N6 — line 89:** "and §8 is how you find out." Second person; `sleep-plan.md` and `mtls-plan.md` avoid it in normative text (`worker-protocol.md` uses it, but it addresses external SDK authors). Also "A deployed change to a workflow function's activity sequence diverges on replay" — the change does not diverge; the workflow does. Rewrite: "A workflow function whose activity sequence changes between deployments diverges on replay; §8 detects it."
- **N7 — lines 117 and 89 and 116:** "§8 is that detection", "§8 is how you find out" — a section is not a detection. "§8 specifies it" / "§8 detects it". Minor, but it occurs three times in 30 lines.
- **N8 — line 98:** "`#[wf]` async functions are the project's premise." An appeal rather than a technical reason, and uncited where everything around it is cited. Either cite where the programming model is stated (README, or the macro) or cut the sentence — "Removes the contract by removing the programming model" already carries the argument.
- **N9 — line 100:** "Two identical calls in one workflow (the same activity twice with the same input, on purpose) would collapse into one." The parenthetical restates the clause it follows. Cut to: "Two deliberate identical calls in one workflow would collapse into one."
- **N10 — line 83:** "This is the non-goal most likely to bite" — unverifiable editorial judgement, and informal. Delete the clause; "§13 D3 carries the follow-up." stands alone. (The surrounding bullet is otherwise the best-argued non-goal in the section.)
- **N11 — line 112:** "not branch on wall-clock time, randomness, the environment, or anything else that can differ between the first run and the replay." "the environment" is unqualified — env vars, hostname, pid, container identity? Name the set: "the process environment (env vars, hostname, pid)". The trailing catch-all is acceptable in a contract clause, but it is the only unbounded obligation in the range and a reader will ask what else it covers.

---

## What is working (no action)

- No promotional adjectives, no buzzwords, no subjective praise or criticism of code anywhere in lines 1–119. Nothing in the range needed striking on the persona's Hyperbole, Jargon, or Subjective-Quality vectors.
- The §5 alternatives table is the strongest writing in the range: each "Why not" gives a mechanism, not an opinion. Line 101 in particular ("input bytes only, ignoring `activity_type` and `input.metadata`, and computed by the peer") is exactly the register the rest of the document should match.
- Lines 43–44 ("So the key a replay computes is never the key the first run wrote. The lookup misses, and the activity runs again.") earn their brevity; the absolute "never" is justified by fact 3.
- "blast radius" (line 16) reads as jargon in isolation but is established house vocabulary — `mtls-plan.md` line 282, and again at line 251 of this document. Leave it.
- Line 76's "only the *identity* of an activity stops moving" is figurative and precise at once. Keep.

---

## Cross-document consistency flags for the parent (outside the review range, raised because the range depends on them)

- `worker-protocol.md` §8.2 line 329 writes the wire fingerprint as `blake3(payload.data)`; this document, line 101, writes `blake3(options.input.data)`. Same value, two spellings. Whichever is the accurate field path should be used in both.
- `worker-protocol.md` §8.2 lines 353–354 explicitly warns against folding the fingerprint into the key unilaterally because Rust and TS workers would diverge. This plan's §7 changes the key (removing `activity_type`), which is the same class of protocol change from the other direction. §2's range sets up that change but never acknowledges the existing warning. Worth a sentence in §2 or §7 — out of range, so not scored here.

---

# Reviewer: egm-design (Hostile Design Critic)

**Standard:** `/Users/adam/.claude/plugins/cache/egm/egm/0.1.0/resources/document_standards/feature-spec-standard.md`
**Context read:** `docs/worker-protocol.md` §8–§9, `docs/sleep-plan.md` §5/§6/§9, `README.md`, `src/service.rs`, `src/grpc.rs`, `src/history.rs`, `src/history_metadata.rs`, `immortal-worker-lib/src/models/workflow.rs`, `immortal-worker-lib/src/models/worker.rs`. All required files were readable; this is a complete review.

## Verdict: REQUEST CHANGES

The diagnosis in §2 is correct, well-evidenced, and the `hash`/`fingerprint` archaeology is the best part of the document. The *fix* is under-specified in one dimension that makes it unsafe to implement as written: the plan defines identity as `{workflow_id}:{seq}`, but `workflow_id` is a client-supplied string with **no reuse policy enforced anywhere in the server**, and the server cannot distinguish "resume of execution A" from "a new execution reusing id A". Position-only identity therefore replaces a known double-execution defect with an unknown stale-result defect, in a system whose §1 motivation is "a second card charge". Two further blockers: the determinism contract in §6 is strictly weaker than what §8's fingerprint actually enforces, so an author who obeys §6 to the letter can still be failed in strict mode; and §6's claim that nothing can be enforced at compile time is false for the two clauses that have a one-line compile-time enforcement available.

Standard compliance: Problem Statement (§1), Goals/Non-Goals (§3, §4), Proposed Architecture (§7–§9), and Alternatives (§5) are present; the Alternatives Rule is nominally satisfied but the table omits the design axis the blocker lives on. Risks & Limits are scattered across §6, §8.3 and §13 rather than consolidated, and the one in-range risk gate (§3 goal 3, line 72) is unfalsifiable as written.

---

## Blockers

### B1 — Position-only identity has no execution scope; workflow-id reuse silently serves stale results
**Scope:** §6 line 105 ("For every run with the same input"), §5 line 100 (content-addressed row), §3 goal 1 (lines 68–69); mechanism at `src/service.rs:2557-2595` and `src/service.rs:2229`

`start_workflow_internal` accepts a caller-supplied `workflow_id` and performs **no duplicate or reuse check** — `WorkflowIdReusePolicy` is declared in the SDK (`immortal-worker-lib/src/models/workflow.rs:183-200`) and is referenced nowhere in `src/`. A grep of `src/` for `already_exists`/`AlreadyExists`/`reuse`/`duplicate` returns only alerting and completion-dedup hits. The dispatcher then computes:

```rust
Ok(wf_history) => wf_history.map(|m| m.epoch + 1).unwrap_or(0),   // service.rs:2229
```

So **starting a workflow id for the second time is byte-for-byte indistinguishable from resuming it**: same history record, epoch incremented. Today the epoch in the activity key makes that distinction for free — a deliberate re-start re-executes its activities, which is correct. After §7 it will not. Position 0 of the second execution finds the first execution's `Completed` record and is served its output, for as long as `IMMORTAL_TTL` (3 days) holds the record.

This is not an exotic path. Stable, business-meaningful workflow ids are the whole point of accepting a client-supplied id (`order-123-process`, any client-side retry of a start RPC), and the repo already ships a cron manager that dials its own gRPC port (`src/cron.rs`, per `docs/mtls-plan.md:62`). The failure mode is the exact inverse of §1's and is worse: the first run's refund amount, or the first run's email body, returned to a second execution that believes it did the work, with no error anywhere.

§6 line 105 quietly assumes this away ("For every run with the same input") and §5's content-addressed row proves the authors reasoned about collisions *within* one workflow while never asking about collisions *across executions of one id*.

**Recommendation.** Identity needs an execution scope that is minted once at a genuine start and preserved across every resume: `{workflow_id}:{execution_id}:{seq}`, with `execution_id` stored in `WorkflowHistoryMetadata` and returned to the worker in `StartWorkflowOptionsV1` alongside `epoch`. That is the honest reading of "the identity of an activity stops moving" — the epoch moves on resume, the execution id does not, and `workflow_id` alone moves on re-start. If the project's position is instead that a workflow id may only ever have one execution, then P0a must *enforce* it (reject a start against a non-terminal or extant history record with `AlreadyExists`) and §6 must state it as a contract clause, because today nothing does. Either way this is a design decision the document has to make before implementation, not a §13 "confirm".

### B2 — §6 documents a weaker contract than §8 enforces, and omits the dominant nondeterminism sources
**Scope:** §6 lines 105–113, §4 lines 80–83

§6 forbids *branching* on wall-clock time, randomness and environment. §8's fingerprint is `ActivityHistory::hash(activity_type, input)` over the serialized input bytes (verified at `src/history.rs:120-137` — type, `p.data`, and sorted metadata; the plan's description is accurate). Byte comparison of inputs enforces something much stronger than "do not branch":

> **do not let a timestamp, a UUID, a duration, a hostname, a retry counter or any other per-run value appear anywhere inside any activity input.**

`activity(RecordEvent { at: Utc::now(), .. })` branches on nothing and is nondeterministic in the only sense §8 can see. So is `Uuid::new_v4()` in a request id — a pattern this codebase itself uses constantly. §8.3's list of expected false-positive sources (map iteration order, float formatting, serializer versions, `HashMap` inputs) **does not include timestamps or UUIDs**, which will dominate the mismatch metric by orders of magnitude and will make §3 goal 3's "metric has read zero" gate unreachable in any real deployment — not because the system is broken, but because the contract the document asks authors to satisfy is not the one the detector tests.

§4 compounds this with a false statement of the API surface: "`WfContext` exposes `sleep` and `activity` and nothing else". `WfContext` has **public fields** `client`, `args`, `id`, `epoch` and `activity_seq` (`workflow.rs:39-54`). `pub epoch: u64` is a nondeterminism source handed directly to the author, and it is the most natural thing in the world for someone to write `if ctx.epoch > 0 { /* we're resuming */ }`. §6's prohibition list does not mention it. `pub activity_seq` lets an author desynchronise positions outright, and `pub client` lets them call `start_activity` by hand with a key of their choosing.

**Recommendation.** (a) Rewrite §6's third clause as a data-flow rule, not a control-flow rule: *no value that can differ between runs may enter an activity input or influence the activity sequence*, with timestamps and UUIDs named as the headline examples and moved into §8.3's list. (b) Add `ctx.epoch` to the prohibition explicitly. (c) Make `epoch`, `activity_seq` and `client` private in P0a — it costs nothing, removes three footguns, and is a prerequisite for the contract being meaningful. (d) State what the author is supposed to do instead for the timestamp case, because today there is no answer: `ctx.now()` is deferred to §13 D3 and §4 line 83 admits it is "the non-goal most likely to bite". A contract whose most common legitimate use has no sanctioned workaround is not ready to be enforced; consider shipping the memoised `ctx.now()` *inside* this plan rather than after it.

### B3 — §1 and §3 promise "fail loudly", but the phase that the dependent plan relies on serves the cache with no verification of any kind
**Scope:** §1 lines 28–30, §3 goal 2 (lines 70–71); phasing at §10 P0a (lines 249–253, read for context)

§1 promises a diverging workflow will "fail loudly instead of silently crossing wires", and §3 goal 2 promises failure "with a named position instead of returning another activity's output". P0a — which §10 says is the **only** phase `sleep-plan.md` depends on — delivers position-only identity with explicitly **no fingerprint comparison** and no `activity_type` comparison. For the interval between P0a and P0c (unbounded; P0c is gated on a metric that B2 argues will never read zero), the system does precisely what §1 promises it will stop doing: a replay that reaches position 3 via a different branch is handed position 3's stored payload, which the SDK deserializes with `simd_json::from_slice::<T>` (`workflow.rs:160-164`). Structurally compatible types (two `String`s, two serde-tolerant structs, anything behind `#[serde(default)]`) will succeed and return another activity's output into the author's variable. That is "crossing wires", and P0a is where it is introduced. Today the bug is a double charge, which is loud; P0a's failure mode is a wrong value, which is silent.

§10's justification — "it adds no failure branch, so it cannot make recovery worse than it is" — is a non-sequitur: serving the wrong cached result is not a failure branch, and that is the problem.

Worse, the cheap half of the check is being bundled behind the expensive half's observe-then-enforce gate for no reason. `ActivityHistory` already persists `activity_type` (`src/history.rs:100`). Comparing the incoming `activity_type` against the stored record's type at a position requires **no new field, no new write site, no migration and no observation period**, because a type mismatch at a position can never be a serialization artifact — unlike the input fingerprint, it has no false positives. §7 even argues the type should leave the key precisely so a type change becomes detectable, then never schedules the detection.

**Recommendation.** Move an unconditional `activity_type` equality check into P0a and make it fatal immediately (no flag). Then P0a's claim about one-directional blast radius becomes true for the dangerous case, and `sleep-plan.md` can depend on P0a without inheriting a silent-wrong-payload window. Keep the input fingerprint on the observe-then-enforce track where it belongs. If the phase split must survive, §1 and §3 should be honest that "fail loudly" is a P0c property.

---

## Major

### M1 — §2's "the SDK always supplies one" is false; a second `StartActivity` call site exists and the epoch fence will hard-fail it
**Scope:** §2 lines 35–41 and 52–54

§2 asserts the SDK builds the key at `workflow.rs:88` and "always supplies one (`workflow.rs:127`)". There is a second, `pub`, live-compiled `StartActivity` client in the same crate: `Worker::activity` at `immortal-worker-lib/src/models/worker.rs:1376-1449`. Its key construction is commented out (lines 1381-1387, 1396-1397) and it builds `RequestStartActivityOptionsV1 { .. ..Default::default() }` — so it sends `idempotency_key: ""`, `fingerprint: ""`, and **`workflow_epoch: 0`**.

Three consequences the plan does not reckon with:
- §2's factual claim about `hash` is wrong for this path: an empty key takes `ActivityHistory::new`'s content-hash branch (`history.rs:152-156`), which is exactly the content-addressed identity §5 line 100 rejects. So the tree already contains the rejected alternative on a second path.
- The §7.1 fence ("if `activity_options.workflow_epoch` is lower, refuse with `Aborted`") rejects **every** call from this path once a workflow's epoch exceeds 0, and `Worker::is_retryable_rpc_error` already returns `false` for `Aborted` (verified, `worker.rs:1359-1374` — so §7.1's "add an explicit arm if not already excluded" is already satisfied; say so and delete the uncertainty). The path becomes a permanent hard failure.
- It has no in-tree callers, but it is `pub` in a library crate, so it is public API a user can already be calling.

**Recommendation.** §2 should enumerate both call sites. P0a should delete `Worker::activity` or route it through the same key construction; silently fencing a public API into permanent `Aborted` is not an acceptable outcome of an identity change.

### M2 — §5 omits the two alternatives that bear on cost, and the rejection rationale it does give applies equally to the chosen design
**Scope:** §5 lines 96–101, with §4 lines 84–86

The table rejects "copy results forward on resume" for "N+1 round trips per wake". The chosen design pays the same N, relocated: on every resume the workflow function re-runs from the top and issues **one `StartActivity` gRPC round trip per already-completed activity**, each of which (per `src/grpc.rs:910-933`) takes the global `self.activity_queue` mutex, performs a `get_workflow_activity_len` Redis call and appends a timeline entry *before* the dedup check in the queue thread ever runs. §4 line 84-86 then forbids concurrency, so those N round trips are strictly **sequential**. A 200-activity workflow resumed after a server restart costs 200 serialized worker→server→Redis round trips before it makes any new progress, and `resurrect` sweeps the entire `Running` set at once. The document contains no latency or throughput analysis of replay at any point, and §7.1 adds a *further* Redis read per `StartActivity` under that same global lock.

Two alternatives are missing entirely:
- **Execution-scoped identity** (`{workflow_id}:{execution_id}:{seq}`) — the axis B1 lives on.
- **Push history to the worker at dispatch** — hand the resumed worker its completed-activity results with `StartWorkflow` so replay is served locally and the N round trips disappear. The SDK has a commented-out `ActivityCache` for exactly this (`workflow.rs:32-36`, `99-108`), so it was once considered; the document should record why it was dropped rather than leave the dead code as the only trace.

**Recommendation.** Add both rows. Re-price the "copy forward" rejection honestly, or drop the round-trip argument from it, since the chosen design does not beat it on that metric.

### M3 — §3 goal 4 is stated as an invariant; the proposed fence is a best-effort filter
**Scope:** §3 lines 74–75, §2 lines 58–63

Goal 4 claims "a superseded run **cannot** schedule activities against the live run's positions". §7.1 implements that as: read the metadata epoch in `start_activity`, compare, then enqueue. That is a read-then-act with no atomicity against `service.rs:2229`'s epoch bump, and — more importantly — the activity record is not written in `start_activity` at all. It is written later, in the queue thread (`service.rs:1674` onward), with no re-check. A request that passes the fence at epoch N and is queued is still written after the resume to N+1 has happened. Under load, or with a paused task queue, the gap between the check and the write is unbounded.

**Recommendation.** Either weaken goal 4 to what the mechanism provides ("narrows the window in which…"), or move the epoch comparison to where the record is actually written and make it atomic with the write — the dedup/write path is already Lua-script territory in this codebase (`src/lua/`, `src/alerting/mod.rs:431`). §2's description of `start_activity` should also note that it already performs a Redis read while holding the global `activity_queue` lock, since §7.1 proposes adding a second one there.

### M4 — The plan changes a normative cross-SDK protocol field and never amends, or even cites, the governance note that forbids it
**Scope:** header lines 10–12, §2 lines 35–37, §5 line 101

`worker-protocol.md` §8.2 is normative for every SDK: it publishes `idempotency_key = "{workflow_id}:{epoch}:{activity_type}:{seq}"`, calls it "the entire durability mechanism", and closes with "Rust and TS workers would then compute different keys for the same workflow. **Do not do it unilaterally.**" This plan lists §8.2 as prerequisite reading (line 11) and restates its key format as fact (line 36), then changes it — and nowhere in the document, including §7.2's "What the id change touches" (code consumers only) or §13's decisions list, does it mention that `worker-protocol.md` must be updated or that §8.2's warning was considered.

Partial credit where due: §5 line 101 and §8.1 explicitly decline to fold the fingerprint into the key and move verification server-side instead, which is the *specific* move §8.2 warned against, and moving the hash server-side is the correct answer to §8.2's closing note that fingerprints "are only comparable within one language". The plan has effectively resolved the warning on the merits. It just never says so. For a reader taking the "fresh engineer" test the standard sets, the result is two documents stating two different normative key formats with no indication which governs.

I confirmed there is no TypeScript worker in the repo (no `package.json` anywhere, no SDK references in `README.md`), so the fleet is Rust-only and a unilateral change is defensible on the facts. That is exactly what the document needs to say.

**Recommendation.** Add to §2 or §7.2: the SDK fleet is Rust-only today; `worker-protocol.md` §8.2 is amended by this plan (key format, and the new server-computed fingerprint); and any future SDK must adopt the new format before it is used against a server carrying pre-change records. Also note the mixed-fleet hazard concretely: a worker on the old format replaying against a new server computes a key that misses, creates a fresh record, and re-executes — the original defect, now with an orphaned record and no detection. That is the real content of §13 D1, which currently reads as a one-line "confirm" when it is a rollout design question (a rolling worker deploy is the default, and makes a flag day something you have to actively engineer).

### M5 — `hash`, `fingerprint` and `hash` will mean three different things across two structs
**Scope:** §2 lines 52–57, §5 line 101 (design set in §8.1, read for context)

§8.1 is right that repurposing `hash` is how §2's defect happened — and then lands in nearly the same place by addition:
- `ActivityHistoryMetadata.hash` = the idempotency key, or a content hash when none was given;
- `ActivityHistoryMetadata.fingerprint` (new) = the server's `ActivityHistory::hash(type, input)`;
- `WorkflowTimelineEventV1::ActivityScheduled.hash` = the *SDK's* `blake3(input.data)` (`src/grpc.rs:929`), which §5 line 101 just finished declaring untrustworthy, and which the SDK keeps sending (`workflow.rs:97, 128`).

A reader debugging a mismatch will compare a timeline `hash` against a metadata `fingerprint` and conclude the system is broken. I verified the timeline write is the only consumer of the proto `fingerprint` field, and that `get_by_hash_opt` (`src/history_metadata.rs:558`) indeed has no callers — both §2 claims check out.

**Recommendation.** Rename as part of P0b: `ActivityHistoryMetadata.hash` → `dedup_key`, the new field → `input_fingerprint`, the timeline's → `sdk_input_hash` (or stop writing it, since §5 declares it worthless and nothing reads it). Decide whether the SDK should keep computing and sending a fingerprint at all.

### M6 — The enforcement gate in §3 goal 3 is unfalsifiable, and strict mode has the wrong granularity
**Scope:** §3 line 72, §6 lines 114–118 (operationalised in §8.3/§10/§12, read for context)

"Enforcement is earned… measured before it can fail a workflow" is the right instinct, but nothing in the document names the metric, its labels (per workflow type? per activity type? per position?), the observation window, a minimum volume of real recoveries, or who signs off. "The metric has read zero in a real deployment" is satisfiable by a deployment that had no recoveries at all. And `IMMORTAL_REPLAY_STRICT` is a single process-wide `OnceLock` boolean, so a single workflow type with a `HashMap` or a timestamp in an activity input blocks enforcement for every workflow in the deployment — and flipping it on turns a newly deployed, never-observed workflow into a production failure on its first resume.

**Recommendation.** Define the metric with a `workflow_type` label at minimum, define the gate quantitatively (e.g. ≥N observed replays across ≥M distinct workflow types with zero mismatches over K days), and make strictness per-workflow-type (registration-time opt-in) rather than per-process. A global kill-switch is a fine addition; it is not a sufficient granularity.

### M7 — §6's "same input" precondition is not guaranteed by the system
**Scope:** §6 line 105

The contract is predicated on "every run with the same input", but nothing fingerprints or pins the *workflow* input. Resume re-dispatches from history (`requeue_from_history`), under `IMMORTAL_TTL`; §9's last row already concedes that "the activity's input blob may itself have expired" for long gaps, and `sleep-plan.md`'s retention phase stretches that to 90 days. If a workflow input is ever re-encoded, truncated, or partially expired, every downstream position diverges at once — and in strict mode a single workflow produces a cascade of `FailedPrecondition`s whose root cause is storage, not the author's code.

**Recommendation.** State the precondition as a system obligation, not an assumption: either persist a workflow-input fingerprint and check it once at dispatch (one comparison, cheap, and it localises the blame correctly), or document explicitly that workflow-input durability is out of scope and that its violation presents as mass per-position divergence.

---

## Nits

- **N1 — "position" is overloaded.** `src/grpc.rs:910-919` computes `activity_index` as `get_workflow_activity_len(workflow_id)` — the count of activities in history at schedule time — and stores it as `ActivityHistory.index` (`history.rs:110`). That is not the SDK's `seq`, and the two can disagree on a replay that creates a new record mid-sequence. §3 goal 2 and §6 speak of "a named position" as one concept; §11 test 2's "records at positions 0 and 1" conflates them. Define *position ≡ the SDK's `activity_seq`* once, in §6, and say which integer the §8.4 error message carries.
- **N2 — the counter the contract rests on wraps.** `next_activity_seq` uses `wrapping_add` (`workflow.rs:71-75`). A u32 wrap is unreachable in practice, but §6 should state the bound rather than leave the one primitive that defines identity silently wrapping.
- **N3 — replay doubles the timeline.** The `ActivityScheduled` entry at `src/grpc.rs:922-933` is appended before any dedup occurs, so every cache hit on every resume appends another entry. §2 lines 56-63 describe that write without noting it, and §7.2 lists the timeline as touched only for the id reshape. Under `sleep-plan.md`'s repeated-wake model this grows per resume.
- **N4 — fence comparison differs across the two plans.** This plan fences on *lower-than* (§7.1); `sleep-plan.md` §9.2 fences `Sleep` on *equality* and answers a stale caller `Elapsed` rather than an error. Both are defensible; the pair should be stated as one rule, since §6's contract is what both rest on.
- **N5 — §1 asserts a live defect without evidence of incidence.** The code trace is convincing, but "this is live today" (line 46) is supported only by code reading — no observed occurrence, no count of `resurrect`/orphan-requeue firings, no affected-workflow estimate. One sentence of operational evidence, or an honest "inferred from code, not yet observed in production", would strengthen the case for accepting the blast radius §7.2 asks for.

---

## What a workflow author can no longer safely write

The document asks for this implicitly in §4 and §6 but never lists it. Under the plan as written, all of the following become unsafe, and the first five are currently harmless:

1. `ctx.activity(RecordEvent { at: Utc::now(), .. })` — any timestamp, duration-since, or UUID anywhere inside an activity input. Not forbidden by §6's text; fails under §8's byte comparison.
2. Any activity input built from a `HashMap`, or containing a float whose formatting is not pinned. §8.3 names these; §6 does not.
3. `if ctx.epoch > 0 { … }` — the recovery-aware branch the public `pub epoch` field invites. Not in §6's prohibition list.
4. Any branch on `std::env`, hostname, feature flag, config reload, or a second service's current state — including a config value that changed between the first run and the resume, which no one will think of as nondeterminism.
5. `let mut c2 = ctx.clone(); tokio::join!(ctx.activity(a), c2.activity(b))` — and note this is the *only* way to fan out at all, because `activity` takes `&mut self`, so the borrow checker already forbids concurrency without the clone. §6 line 114's "The SDK cannot enforce this at compile time" is wrong here: deleting `#[derive(Clone)]` from `WfContext` (`workflow.rs:38`) makes the sole violation route a compile error, at zero cost, in P0a.
6. Retrying a failed activity by resuming the workflow — §9's `Failed` row makes a cached failure permanent for the life of the workflow. This is a correct and well-argued change, but it is a user-visible capability removal that §4's non-goals list mentions only as "§9 serves the stored failure" (line 91). It deserves a sentence in §6 or §1.
7. Deploying any edit to a workflow function's activity sequence while instances of it are resumable — §4 line 87-89 concedes there is no versioning, so for one `IMMORTAL_TTL` window (90 days once `sleep-plan.md` lands) every deploy is a potential divergence event. In strict mode that is a deploy that fails in-flight workflows. There is no in-range statement of a safe deploy procedure, and this is the risk most likely to produce the first production incident after P0c.

The honest framing, which the document should adopt: **this plan converts a class of author mistakes from "harmless because nothing was ever cached" into "wrong results (P0a) or workflow failure (P0c)", while the SDK still offers no sanctioned way to do the most common legitimate thing in that class.** That trade is probably right — Temporal makes the same one — but it should be stated as the cost it is, and `ctx.now()` (§13 D3) should be reconsidered as in-scope rather than a follow-up.

---

## Parent's verification note

Both of this report's most consequential claims were re-checked against the tree and both hold:

- **B1 confirmed, and it is the most serious finding of this review round.** `grep -rniE "WorkflowIdReusePolicy|already_exists|AlreadyExists|reject_duplicate|id_reuse" src/` returns **nothing**: the policy is declared in the SDK (`immortal-worker-lib/src/models/workflow.rs:184`, used as a field at `:205`) and enforced nowhere in the server. With `start_workflow_internal` accepting a client-supplied id and the dispatcher computing `epoch = existing + 1` (`src/service.rs:2229`), a deliberate re-start of a workflow id is indistinguishable from a resume, so under position-only identity the second execution's position 0 is served the first execution's stored output. The epoch in today's key is what prevents this, and the plan removes it without replacing the execution scope.
- **M1 confirmed.** `Worker::activity` (`immortal-worker-lib/src/models/worker.rs:1376`) is a second `pub` `StartActivity` caller whose key construction is commented out and which builds its request with `..Default::default()` — sending an empty `idempotency_key`, an empty `fingerprint`, and `workflow_epoch: 0`. §2's "the SDK always supplies one" is false for that path, and §7.1's lower-than fence would reject it permanently once a workflow's epoch exceeds 0.
