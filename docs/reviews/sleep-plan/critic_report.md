# EGM Stage 7 — Critic Review: `docs/sleep-plan.md`

**Target:** `/Users/adam/Documents/databending/immortal/docs/sleep-plan.md`
**Range reviewed:** FeatureRange, lines 1–168 (§1 … §6.2)
**Reviewers dispatched in parallel:** `egm-design` (Hostile Design Critic), `egm-structural` (Structural Layout Validator), `egm-style` (Technical Copy Editor)
**Standards:** `feature-spec-standard.md` (design, structural); persona-only (style)

This file collects the three stage 7 reviewer reports verbatim, in the order they returned. Cross-reviewer deduplication and priority ranking are done in `consolidated_review_report.md`, not here.

---

# Reviewer: egm-style (Technical Copy Editor)

**Persona:** `/Users/adam/.claude/plugins/cache/egm/egm/0.1.0/agents/style.md` (read)
**House-voice references read:** `docs/mtls-plan.md` (lines 1–90), `docs/authorization-plan.md` (lines 1–90)

## Verdict

**Request changes.** 1 Blocker, 11 Major, 12 Nit.

The prose is mostly in house voice: dry, declarative, line-referenced, and short. It is denser and better-cited than the siblings. Two classes of defect keep it from passing: (a) a counted claim in the first line of §1 that the table under it falsifies, and (b) roughly a dozen places where a hedge, a metaphor, or an unanchored pronoun leaves an implementer with two readings of a normative statement — concentrated in §2 property 4, §3 bullet 5, §5 steps 2/3/6, and §6.2's TTL bullets. The rhetorical flourishes (`Charge the card twice`, `the real content of this plan`, the §6 heading) are the smaller problem and are cheap to cut.

## Blocker

### B1 — Line 18: the stated count contradicts the table

> "Sleep looks finished and is not. **Six pieces** of it are in the tree:"

The table at lines 22–28 has **seven** rows (`Sleep` RPC, `RequestSleepOptionsV1`, `sleep` result status, `sleep_workflow` action, `Sleeping` history status, `Timer*` timeline events, Redis ZSET helpers). A reader who counts stops trusting the document's other numbers, which is most of its value.

Replacement:

> "Sleep looks finished and is not. Seven pieces of it are in the tree:"

Or drop the quantifier so the table stays the single source of truth: "Sleep looks finished and is not. What is in the tree:"

## Major

### M1 — Lines 11–12: "adds no new surface" is falsified by §7

> "Independent of `authorization-plan.md` and `mtls-plan.md`: sleep adds no new surface, only a new frame on the existing worker stream."

§7 (line 173) changes `rpc Sleep`'s return type from `google.protobuf.Empty` to `SleepResponseVersion` and adds three new messages. "No new surface" reads two ways: *no new RPC endpoint* (true) or *no protocol change* (false). The second reading would let an implementer skip the protocol review.

Replacement:

> "Independent of `authorization-plan.md` and `mtls-plan.md`: sleep adds no new RPC and no new listener — one new worker-stream frame and a changed response type on the existing `Sleep` (§7)."

### M2 — Line 48: a normative property must not hedge

> "4. **Fire-once-ish.** At-least-once wake, with epoch fencing making a duplicate wake harmless."

"Fire-once-ish" is a hedged label in the one list in the document that states what v1 must guarantee. The body of the bullet already says the precise thing; the label contradicts it.

Replacement:

> "4. **At-least-once wake.** Duplicate wakes occur and are made harmless by epoch fencing."

### M3 — Lines 48–49: properties 4 and 5 can be read as contradictory

> "5. **Single-claim.** Exactly one server node claims a given due timer."

If exactly one node claims a timer, an implementer will ask why the wake is only at-least-once, and may conclude one of the two properties is slack to be optimised away. The reconciliation (lease expiry) is implied at line 116 but never stated here.

Replacement:

> "5. **Single-claim.** At most one node holds a given due timer's lease at a time. Lease expiry can produce a second claim; that is the source of the duplicate wake in property 4."

### M4 — Line 26: the State column mixes current state with proposed behaviour

> "| `Sleeping` history status | … | stored, filterable, never set except by §5 step 6 |"

Every other cell in this column describes the tree as it is today. This one names a step that does not exist yet, so the cell reads as "something already sets it."

Replacement:

> "stored, filterable, never set (§5 step 6 would set it)"

### M5 — Lines 31–33: "not plumbing" is contradicted by §5 and §6.2

> "What is missing is not plumbing — it is the two correctness properties that make a durable sleep different from `tokio::time::sleep`… §6 is the real content of this plan."

§5 specifies eight mechanism steps and §6.2 requires a new `History` helper; that is plumbing, and it is missing. "Plumbing" is also jargon, and "the real content of this plan" editorialises against §§2–5 and §7 — which §7 then contradicts by carrying load-bearing protocol changes. The construction tells a reader which sections to skim, incorrectly.

Replacement:

> "The missing work is not only wiring. It includes the two correctness properties that distinguish a durable sleep from `tokio::time::sleep`: **the workflow must survive being unloaded, and its completed work must not re-run when it comes back.** Today neither holds; §6 specifies both."

### M6 — Lines 64–67: §4 describes the replay key as it will be, in the present tense

> "Immortal replays by re-running the workflow function and deduplicating each activity by a position-derived key."

§6.1 (line 124) states the key is `{workflow_id}:{epoch}:{activity_type}:{seq}` — epoch-derived, not position-derived — and that this is the central defect. A fresh reader takes §4 as current behaviour and then hits a flat contradiction 60 lines later.

Replacement:

> "Immortal replays by re-running the workflow function and deduplicating each activity by a key derived from its position in the run. (Today the key also contains the epoch, which is the defect §6.1 fixes; the contract below assumes the fixed key.)"

### M7 — Lines 105–107: "ignored" contradicts the parenthetical

> "A stale run's sleep is ignored (`Ok` with `Elapsed`, so the stale run unwinds without wedging)."

Answering `Elapsed` is not ignoring the call — it makes the stale run proceed *past* the sleep. One reading is "no-op, drop it"; the other is "answer `Elapsed` so the stale run continues to its abort". Those produce different implementations. "Wedging" is also informal and names no subject.

Replacement:

> "A stale run's sleep schedules nothing and is answered `Elapsed`, so the stale run continues past the sleep and terminates instead of blocking on a timer it does not own."

### M8 — Lines 114–115: "emits **only** a sleeping notification" has no stated contrast

> "…and emits **only** a sleeping notification (§8.5)."

"Only" excludes something the reader cannot see from inside the range. Name it.

Replacement:

> "…and emits the sleeping notification and none of the terminal-completion notifications (§8.5)."

### M9 — Lines 132–133: "latent" is the wrong word for a bug that is being triggered today

> "This is latent today — `resurrect` and the orphan requeue hit it too — but sleep turns it from a crash-recovery edge case into the normal path."

The same sentence says the bug is latent and that two existing code paths hit it. It is live; what is true is that it fires only on recovery paths.

Replacement:

> "The bug is live today: `resurrect` and the orphan requeue both trigger it. Sleep moves it from a crash-recovery path onto the normal path."

### M10 — Line 61 vs §6.2: "the history TTL ceiling" names the wrong limit

> "- **Sleeps longer than the history TTL ceiling** (§6.2). They are rejected, not supported."

§6.2 does not reject on the history TTL — it *extends* the TTL past it (line 163) and rejects on a separate configured cap, `IMMORTAL_MAX_SLEEP`, default 90 days (line 165). As written, a reader concludes sleeps over three days are rejected. "They are rejected, not supported" is also redundant; rejection is the statement.

Replacement:

> "- **Sleeps longer than `IMMORTAL_MAX_SLEEP`** (default 90 days, §6.2). Rejected at the call."

### M11 — Line 164: "let the normal TTL resume" admits two implementations

> "- At wake, after a successful requeue, let the normal TTL resume."

Does the wake path reset every key to `immortal_ttl()`, or does it merely stop passing the extended TTL and leave the long expiry in place until the next write? Those differ in whether a woken-then-abandoned workflow lingers for 90 days. Passive, agentless phrasing in a normative bullet.

Replacement (pick the intended one):

> "- At wake, after a successful requeue, the next history write resets every key to `immortal_ttl()`; nothing explicitly shortens the TTL."

Related, same severity, lines 159–162: "which is why this needs its own helper rather than a flag" asserts a conclusion the reader cannot derive. State the reason: "a flag on `refresh_ttl` would not help — what differs is the *set of keys* passed to it, not the TTL value, and callers build that set."

## Nit

1. **Line 3** — "The scaffolding is in the tree; the load-bearing parts are not." Scaffolding is by definition not load-bearing, so the contrast is near-tautological, and §1's table says it with evidence. Siblings keep this field bare (`authorization-plan.md:3` is "proposed, unimplemented."). Cut to: "**Status:** proposed, unimplemented. See §1 for what is already in the tree."
2. **Lines 7–8** — "One prerequisite is *inside* this plan rather than outside it" — "rather than outside it" restates "inside". Tighten: "One prerequisite is internal to this plan: §6.1 changes the activity replay key, and sleep is incorrect without it."
3. **Line 28** — "two private `async fn`s, dead code, no caller" — "dead code" and "no caller" are the same fact. Cut to "two private `async fn`s, no caller".
4. **Line 24** — "defined; handled at `src/service.rs:355`" uses a semicolon where every other State cell uses commas. Make it "defined, handled at `src/service.rs:355`".
5. **Line 30** — "So the shape of the feature was decided and the middle was never written." "The shape" and "the middle" are both metaphors for things the table names precisely. Replace: "The interfaces were defined; the code between them was not."
6. **Line 39** — "The sleeping workflow costs one Redis ZSET member and its existing history." The diagram (lines 85–86) also writes a timers hash entry, and step 3 (line 108) sets `wake_at` on metadata. Replace: "A sleeping workflow costs one ZSET member, one timer hash entry, and its existing history."
7. **Lines 43–44** — "and (for HA) the death of the node that scheduled the timer." The bare parenthetical does not say whether this is a conditional guarantee or an HA requirement. Replace: "and, in multi-node deployments, the loss of the node that scheduled the timer."
8. **Lines 59–60** — "does not reset the command space" uses "command space", a term that appears nowhere else in the document and is undefined. Replace with the observable: "does not truncate history; a slept workflow replays its whole history."
9. **Lines 65–67 and 74–76** — "the implicit contract becomes a documented one" and "fails loudly … instead of silently returning" are paired flourishes. Also "This is not enforceable in Rust" names no enforcer, and the unqualified "it is detectable" overclaims: fingerprint comparison detects divergence *at an activity position*, not a reordering that leaves fingerprints equal. Replace: "The SDK cannot enforce this at compile time, but the server can detect divergence at a replayed activity position: §6.1 fails the run on a fingerprint mismatch at the first such position, rather than returning another activity's output."
10. **Line 121 (heading)** — `## 6. The two things that make "almost done" wrong` is editorialising, scare-quotes a colloquialism, and says "two things" where the subsections name them. Siblings use descriptive headings ("What exists today", "Where this starts"). Replace: `## 6. Two defects that must be fixed first`.
11. **Line 130** — "Charge the card twice, send the email twice." carries no information the bolded sentence above it lacks. Either cut, or make it a concrete consequence: "Any non-idempotent activity — a card charge, an email send — executes twice."
12. **Assorted small cuts:**
    - Line 138: "fencing stays exactly as it is" — drop the intensifier: "fencing is unchanged"; and "only the *identity* of the activity stops moving" → "only the activity's identity becomes epoch-independent".
    - Line 143: "Never serve a mismatched cache hit." is redundant after "Different → fail the run". Cut.
    - Line 144: "Sleep timers get the same treatment by construction" → "Sleep timers need no change: `timer_id` contains no epoch."
    - Line 146: "Consequence to accept deliberately:" → "Accepted consequence:"; and "`activity_id` changes shape" → "the `activity_id` format loses its epoch segment".
    - Line 147: "See D4." — first use of "D4" inside this range, with no antecedent and no link. Give the target: "See decision D4 (§N)".
    - Line 151: "259 200 s" — the thin-space grouping appears nowhere else in these docs; use "259,200 s (72 h)".
    - Line 154: "cannot be rehydrated and cannot replay" — the second clause follows from the first. Cut to "cannot be rehydrated".
    - Line 163: `IMMORTAL_SLEEP_TTL_GRACE` is introduced with no default and no unit, unlike `IMMORTAL_MAX_SLEEP` at line 165. Add both.
    - Line 167: "A sleep the storage layer cannot guarantee" — name what is not guaranteed: "A sleep whose history the storage layer cannot be made to retain must fail at the call, not at the wake."
    - Line 119: "the elapsed timer replies `Elapsed`" — timers do not reply. "the server answers `Elapsed` for the already-fired timer".

## Notes for the orchestrator

- B1, M1, M4, M6, M10 are statements that another section of the same document falsifies. If a consistency reviewer is also reporting on this range, these will overlap; the fixes above are editorial only and do not presume which side is correct, except M10, where §6.2's mechanism is clearly the authority.
- M7 and M11 are the two findings most likely to produce divergent implementations if shipped as written. Prioritise those with the author.
- §3's non-goal list and §6.1's fix bullets are the strongest prose in the range; the four-arrow `Equal → … Different → …` construction at lines 140–143 is the model the rest of the document should match.

---

# Reviewer: egm-structural (Structural Layout Validator)

**Standard applied:** `/Users/adam/.claude/plugins/cache/egm/egm/0.1.0/resources/document_standards/feature-spec-standard.md`
**House template corpus read in full or in part:** `mtls-plan.md`, `authorization-plan.md`, `auth-plan.md`, `alerting-system-plan.md`, `worker-protocol.md` (all under `/Users/adam/Documents/databending/immortal/docs/`)

All required inputs were readable. This is a complete review.

## Verdict

**FAIL — structural changes required before implementation.**

One Blocker (a mandatory section of the Target Standard has no heading anywhere in the document), five Major findings (enumeration mismatch, missing `Goals` section breaking Goals/Non-goals symmetry, §1/§2 inverted against the house opening order, total absence of the house source-link convention, and identifier drift between the in-range body and the canonical Configuration table), plus ten Nits.

The heading *hierarchy* itself is clean: `#` → `##` 1–14 sequential with no gaps, `###` used only as `6.1–6.2`, `8.1–8.7`, `9.1–9.3`, no skipped levels, no duplicate numbers, all fences closed, all tables well-formed with matching column counts. The failures are template-compliance and section-inventory failures, not malformed Markdown.

## Established house pattern (for reference)

Extracted from the five siblings:

| Slot | mtls-plan | auth-plan | alerting-system-plan | sleep-plan |
|---|---|---|---|---|
| §1 | Purpose | Purpose | Purpose | **Why this document exists** (inventory) |
| Existing state | §2 What exists today | §2 What exists today | — | **§1** |
| Goals | §3 Goals | §4 Goals | §2 Goals | **absent (inline list, lines 41–49)** |
| Non-goals | §4 Non-goals for the first version | §5 Non-goals for the first version | §3 Non-goals for the first version | §3 Non-goals for v1 |
| Principles | §5 Design principles | — | §4 Design principles | — (§4 is a narrower "determinism contract") |
| Alternatives | §6.2 "Alternatives considered" table | **§6 Alternatives considered** | — | **absent** |
| Observability | §15 (H2) | §13 (H2) | §12 (H2) | §8.7 (**H3**, nested under Server implementation) |
| Closing slice | §20 Recommended first slice | §18 Recommended first slice | §17 Recommended first implementation slice | absent |

Front matter: `# Immortal <X> Plan`, then `**Status:**`, `**Audience:**`, then `**Supersedes:**` / `**Depends on:**` as applicable, optionally closed by a `---` rule (`authorization-plan.md`, `worker-protocol.md`). Source references are always markdown links of the form `[server.rs:1721](../src/server.rs#L1721)`; sibling documents are linked, e.g. ``[`auth-plan.md`](auth-plan.md)``, `[alerting-system-plan.md](alerting-system-plan.md)`.

## Findings

### F1 — Blocker — No `Alternatives considered` section exists (natural slot: between §3 and §5, lines 50–78)

The Target Standard's **Alternatives Rule** is mandatory: the spec "fails this standard if it proposes a single path without proving that other viable designs were considered and rejected". There is no heading named `Alternatives considered` (or equivalent) at any level in the document, and nothing occupies that slot in the reviewed range — §3 is Non-goals, §4 is the determinism contract, §5 is the mechanism.

The house pattern supplies the exact shape to copy: `auth-plan.md` §6 is a top-level `## 6. Alternatives considered`, and `mtls-plan.md` §6.2 carries an `| Option | Why not first |` table. The scattered partial substitutes — §9.3 rejecting an in-process fast path, §14's D1/D3/D5 posing fork choices — are out of range, are not an alternatives evaluation of the design as a whole (lease-on-claim ZSET vs. Redis keyspace notifications vs. a dedicated scheduler vs. a database-backed timer table), and are not discoverable as one. Rationale: a fresh reader cannot confirm the design space was explored, which is the one thing the standard refuses to waive.

### F2 — Major — §1, line 18 vs. lines 21–28: "Six pieces" introduces a seven-row table

Line 18 reads "Six pieces of it are in the tree:" and the table that follows has seven body rows (`Sleep` RPC, `RequestSleepOptionsV1`, `sleep` workflow result status, `sleep_workflow` worker action, `Sleeping` history status, the `Timer*` timeline events, Redis timer ZSET helpers). Either the prose count or the row set is wrong. A load-bearing count in the first sentence of §1 that contradicts the evidence immediately below it undermines the inventory the whole document is built on, and a reader cannot tell which row was not meant to be there.

### F3 — Major — §2/§3 (lines 36–61): a `Non-goals` section with no matching `Goals` section

§3 is `Non-goals for v1`, but there is no `Goals` heading. The goals live as an unlabelled numbered list introduced by "Properties v1 must have:" at lines 41–49, buried inside §2 `What sleep is for`. All three plan siblings pair the two explicitly as top-level sections (`mtls-plan` §3/§4, `auth-plan` §4/§5, `alerting-system-plan` §2/§3), and the Target Standard lists "**Goals & Non-Goals**" as a single required area. The asymmetry is the finding: the negative half of the pair is promoted to a numbered section while the positive half is demoted to a list item inside a differently-named section, so the five durability properties are not addressable as `§Goals` by any downstream review, phase or test reference.

### F4 — Major — §1/§2 (lines 16–49): opening sections inverted against the house order

Every plan sibling opens with `## 1. Purpose` and places the inventory of current state second (`mtls-plan` §2 "What exists today", `auth-plan` §2 "What exists today"). This document inverts that: §1 `Why this document exists` is the existing-state inventory (the seven-row table plus the "shape was decided and the middle was never written" argument), and the purpose/problem statement is §2 `What sleep is for`. Compounding it, §1's heading is meta-documentary ("why this document exists") rather than naming its content; no sibling uses a heading about the document itself. Net effect: a reader following the house reading order hits implementation trivia (`src/timer.rs` dead code, proto line numbers) before learning what the feature is for. Recommended: §1 `Purpose`, §2 `What exists today` (current §1 body), §3 `Goals`, §4 `Non-goals for the first version`.

### F5 — Major — Range-wide (lines 10–11, 22–28, 103–167): the house source-link convention is not used anywhere

Not one source reference in the reviewed range — or in the document — is a markdown link. Every one is a bare inline-code path: `src/grpc.rs:67` (line 22), `immortal.proto:268` (line 23), `src/service.rs:1674-1700` (line 128), `immortal-worker-lib/src/models/workflow.rs:88` (line 127), `src/lib.rs:61` (line 151), `src/history_metadata.rs:300-308` (line 162). The house convention, used consistently by `mtls-plan.md` (`[server.rs:1721](../src/server.rs#L1721)`), `auth-plan.md`, `authorization-plan.md` and `worker-protocol.md`, is `[file.rs:N](../path/file.rs#LN)`. Sibling-document references in the front matter (lines 10–11: `docs/worker-protocol.md`, `decisions/0002-deployment-tiers.md`, `authorization-plan.md`, `mtls-plan.md`) are likewise unlinked, where `authorization-plan.md` lines 5–7 link them. This is the single largest mechanical divergence from the template: roughly forty navigable anchors in the sibling corpus become forty dead strings here, and the document is dense enough in code citations that the loss is material.

### F6 — Major — §6.2 (lines 163–167) vs. §13 (lines 356–364): environment-variable identifiers do not match the canonical table

In range, §6.2 names `IMMORTAL_SLEEP_TTL_GRACE` (line 163) and `IMMORTAL_MAX_SLEEP` (lines 165, 309, 352). The Configuration table defines `IMMORTAL_SLEEP_TTL_GRACE_SECS` and `IMMORTAL_MAX_SLEEP_SECS`. The same drift repeats outside the range: `IMMORTAL_TIMER_LEASE` (§8.1 line 194) vs. `IMMORTAL_TIMER_LEASE_SECS`; `IMMORTAL_TIMER_TICK` (§8.3 line 219, §8.7 line 261) vs. `IMMORTAL_TIMER_TICK_MS`. Separately, §6.2 line 151 relies on `immortal_ttl()` / the TTL default of 259 200 s and §12 test 10 names `IMMORTAL_TTL`, but §13 has **no row for it** — `mtls-plan.md` §14 by contrast lists pre-existing variables (`IMMORTAL_GRPC_ADDR`, `IMMORTAL_NAMESPACE`) alongside new ones precisely so the table is the complete surface. Two defects in one: the body-to-table cross-references do not resolve by name, and the table is incomplete with respect to a variable the in-range fix depends on.

### Nits

**N1 — Front matter, lines 10–11: `**Relates to:**` is not a house label.** The sibling corpus uses `**Status:**`, `**Audience:**`, `**Supersedes:**`, `**Depends on:**` only; `mtls-plan.md` expresses the same idea as prose inside `**Status:**` ("Read with `decisions/0001-...`"). Either fold it into `**Depends on:**` or add it to the house vocabulary deliberately.

**N2 — Front matter, lines 10–11: three different path roots in one block.** `docs/worker-protocol.md` is repo-root-relative, `decisions/0002-deployment-tiers.md` is docs-relative, `authorization-plan.md` and `mtls-plan.md` are bare siblings — all four files sit relative to the same directory. Pick one base (the siblings use docs-relative).

**N3 — §3 heading, line 35: `Non-goals for v1`.** House wording is `Non-goals for the first version` (`mtls-plan` §4, `auth-plan` §5, `alerting-system-plan` §3). Likewise §5 `The mechanism, end to end` sits in the slot `alerting-system-plan` §5 names `Proposed architecture`, which is also the Target Standard's term.

**N4 — §1 table, lines 22–28: `Where` column mixes full and abbreviated paths.** Row 1 gives `immortal-lib/proto/immortal.proto:507`, rows 2–4 give `immortal.proto:268` / `:171` / `:343`. Abbreviate-after-first-use inside a reference table forces the reader back up the column.

**N5 — §1 table, lines 24 and 26: location data in the `State` column.** "defined; handled at `src/service.rs:355`" and "never set except by §5 step 6" put *where* facts in the *state* column, breaking the column contract the header declares. Row separators are also inconsistent (comma in rows 1–2 and 4, semicolon in row 3).

**N6 — §6 heading, line 121: quotation marks inside a heading.** `The two things that make "almost done" wrong` is the only heading in the corpus containing quoted text; sibling headings are plain noun phrases. It also will not survive anchor generation cleanly if a TOC is ever added.

**N7 — §6.2 line 151 vs. §13 lines 363–364: inconsistent numeric formatting.** `259 200 s` (space-grouped) against `7_776_000` and `86_400` (underscore-grouped) for the same class of value.

**N8 — §6.1 line 147, and §9.3/§14 generally: decision cross-references lack a section anchor.** "See D4." / "(D2)" / "— D3" are the only cross-references in the document not written in `§n` form; everything else is `§6.1`, `§8.5`, `§5 step 6`. Prefer `§14 D4` so the pointer is resolvable the same way as every other reference.

**N9 — §6.1 lines 125–126: an inline code span orphaned onto its own line.** `{workflow_id}:{epoch}:{activity_type}:{seq}` is set alone mid-sentence while the structurally identical key at line 137 is inline. Either both inline or both in a fenced block.

**N10 — No closing `Recommended first slice` section.** `mtls-plan` §20, `auth-plan` §18 and `alerting-system-plan` §17 all end with one; this document ends at §14 Decisions. Mitigating: the newest sibling, `authorization-plan.md`, also omits it and ends at Open questions, so there are arguably two house variants. Low confidence, flagged for the author's call.

## Context outside the review range (advisory, not part of the verdict)

Noted while judging hierarchy and symmetry; each is anchored for completeness but none is counted above.

- **Observability demoted a level.** §8.7 `Observability` (line 257) is an H3 under §8 `Server implementation`, while `mtls-plan` §15, `auth-plan` §13 and `alerting-system-plan` §12 all make it a top-level H2. Its content (metrics, a new `AlertEvent` variant, timeline events) is cross-cutting, not server-internal, and §11 P8 references it as a shippable phase — it reads as a mis-levelled section.
- **A full proto definition inside a table cell.** §7, line 173 packs `SleepResponseV1 { oneof state { ... } }`, `Pending { int64 fire_at_ms }` and `Elapsed { int64 fired_at_ms }` into a two-column `| Change | Why |` cell. Siblings put proposed type definitions in fenced language-tagged blocks (`mtls-plan` §7.1, §9.1, §9.2). Likewise the proposed signature at §9.1 line 270 runs inline in prose and overruns the document's ~100-column wrap.
- **Only one code fence in a 388-line design document** (the §5 diagram, lines 80–101, correctly untagged in line with `mtls-plan`'s diagram at lines 158–162). Every sibling of this size carries several language-tagged blocks; the absence is why N9 and the two items above arise.
- **§12 Testing, line 354 names `IMMORTAL_TTL`**, which §13 does not define — the second half of F6.

## What a passing revision looks like

1. Add `## Alternatives considered` with a `| Option | Why not |` table in the house shape (F1).
2. Fix the "Six pieces" count or the table (F2).
3. Promote the lines 41–49 properties to `## Goals`, and reorder the opening to Purpose → What exists today → Goals → Non-goals for the first version (F3, F4, N3).
4. Convert every source and sibling-document reference to the `[file.rs:N](../path#LN)` form, with one path base in the front matter (F5, N1, N2).
5. Reconcile every env-var mention with §13 and add the missing `IMMORTAL_TTL` row (F6).
6. Sweep the nits; promote §8.7 to an H2 and lift the §7 proto definition out of the table cell if the author accepts the advisory items.

---

# Reviewer: egm-design (Hostile Design Critic)

**Standard:** `/Users/adam/.claude/plugins/cache/egm/egm/0.1.0/resources/document_standards/feature-spec-standard.md`
**Mode:** REVIEW. All cited standards and context files were read in full or in the relevant part.

## Verdict

**FAIL — request changes.** Do not start P0.

The document is unusually honest about *where* the feature is unfinished, and §5's end-to-end mechanism is the clearest thing in the repo's `docs/`. But the review range fails the standard on two counts and fails on substance on a third:

1. **The Alternatives Rule is not satisfied anywhere in range.** §1–§6 propose exactly one design — unload-and-replay over a global Redis ZSET with TTL pinning — and never show that another viable design was considered and rejected. The only alternative evaluated in the whole document (§9.3/D2, the in-process fast path) is out of range and is a micro-optimisation of the chosen design, not an alternative to it.
2. **§6.1's central mechanism is built on a misread of the code and, as written, would fail every wake.** `ActivityHistoryMetadata.hash` does not contain the fingerprint.
3. **§6.2's fix does not hold against the write path it shares with the rest of the system**, and the two fixes in §6 interact with §5's "let the stale run unwind" choice to create a *new* double-execution hole that is worse than the one §6.1 closes.

Severity counts: 5 Blockers, 8 Majors, 4 Nits.

## Blockers

### B1 — §6.1 (lines 141–143): the stored `hash` is the idempotency key, not the fingerprint. As specified, every wake fails the workflow.

The plan says: "Compare the request `fingerprint` against the stored `hash` at that position (`ActivityHistoryMetadata.hash`, already populated from `fingerprint` at `src/grpc.rs:929`)."

Both halves of that parenthesis are wrong.

- `src/grpc.rs:929` writes `hash: Some(activity_options.fingerprint.clone())` into a **`WorkflowTimelineEventV1::ActivityScheduled` timeline entry** (`WorkflowTimelineEntryV1::new(...).append(&mut con)`, `src/grpc.rs:922-933`) — an append-only LIST, not the activity metadata hash.
- `ActivityHistoryMetadata.hash` / `ActivityHistory.hash` is populated in `ActivityHistory::new` (`src/history.rs:151-156`):

  ```rust
  hash: if idempotency_key == "" {
      Self::hash(&activity_type, &input)
  } else {
      idempotency_key
  },
  ```

  The SDK always sends a non-empty `idempotency_key` (`immortal-worker-lib/src/models/workflow.rs:88-96`, `:127`), so in practice **`hash` holds the idempotency key string**, never the fingerprint.

Consequence if §6.1 is implemented as written: the comparison is `blake3_hex(input.data)` vs `"{workflow_id}:{activity_type}:{seq}"`. It never matches. Every replayed activity therefore takes the "Different → fail the run with a nondeterminism error" branch. Sleep is 100% broken on wake, and because P0 ships first and also covers `resurrect` and the orphan requeue (line 132), **crash recovery becomes unconditionally fatal before sleep even exists.**

Recommendation: state explicitly that a new field is required (`ActivityHistoryMetadata.fingerprint`, HSET beside `hash` at `src/history_metadata.rs:671-672`, read at `:605`), or that `hash`'s semantics change from "idempotency key or content hash" to "content hash" — in which case say what happens to the `idempotency_key == ""` branch, to `get_by_hash_opt` (`src/history_metadata.rs:558-569`, currently callerless), and to records written by the previous binary. A fingerprint check is also only meaningful if the fingerprint covers what `ActivityHistory::hash` covers; `blake3(input.data)` in the SDK ignores `input.metadata`, while `ActivityHistory::hash` deliberately sorts and hashes metadata ("metadata must be deterministic", `src/history.rs:127-133`). Pick one definition.

### B2 — §6.2 (lines 158–164): the TTL extension is overwritten by the very next write, including writes the plan itself orders after it.

`refresh_ttl` takes **no TTL parameter**: `pipe.cmd("EXPIRE").arg(key).arg(immortal_ttl())` (`src/history.rs:990-997`). It is called on essentially every workflow and activity write (`src/history.rs:426`, `:514`, `:694`, `:805`, `src/history_metadata.rs:301`, `:718`), and `WorkflowTimelineEntryV1::append` does its own `expire(..., immortal_ttl())` (`src/timeline.rs:26-29`). `EXPIRE` overwrites; it does not take a maximum.

So:

- The plan's own stated ordering (§8.2, line 203: "extend TTLs, write the record, `ZADD`, set `wake_at`, append `TimerScheduled`") resets the keys it just extended back to 3 days inside the same RPC. Reordering hides the defect rather than fixing it, because:
- §9.2 (line 291) guarantees late writes: "Activities still in flight when the abort lands keep running server-side and land in history." Each of those completions calls `refresh_ttl` and `ActivityHistoryMetadata::store`, clamping the workflow's keys back to `immortal_ttl()`. A 30-day sleep whose last activity completes one second after the `Sleep` call has 3-day history again, silently.
- §6.2's stated justification for a new helper is also the wrong one. The obstacle is not that "today's callers only pass the workflow-level subset"; it is that `refresh_ttl` cannot express a TTL at all. The signature `extend_workflow_ttl(workflow_id, ttl)` cannot be built on it as described.

Recommendation: the fix is not an additive helper. Either (a) thread a TTL through `refresh_ttl` and all six call sites plus `timeline.rs`, with the server resolving "what TTL does this workflow currently deserve" from `wake_at` on metadata, or (b) make every TTL write monotonic (`EXPIRE ... GT`, Redis ≥ 7.0 / Dragonfly) so no write can shorten a pinned key. (b) is one Lua/flag change and is robust against call sites added later; (a) is a refactor that a future contributor will regress. Say which, and state that `src/log_ingest.rs:231` is deliberately excluded (see N4/D7).

### B3 — §6.1 + §5 step 2 (lines 105–107, 138–140): removing the epoch from the activity identity while keeping stale runs alive re-opens double execution through a new door.

The plan asserts (lines 138–140): "Keep `workflow_epoch` on `ActivityResultV1` and `ActivityRun` — fencing stays exactly as it is; only the *identity* of the activity stops moving." That assertion is false as applied to the activity *start* path.

`start_activity` (`src/grpc.rs:899-960`) performs **no epoch fence**. It reads `activity_options.workflow_epoch` only to stamp a timeline entry (`:924`) and then pushes the request onto the queue. The epoch check at `src/service.rs:337` is on the **workflow result** path, not on activity scheduling. Today the epoch embedded in `idempotency_key` is what keeps two concurrent epochs of the same workflow from writing to the same activity record. §6.1 deletes that separation and adds no replacement fence.

Now combine with §5 step 2 and §8.2's deliberate choice: a stale-epoch `Sleep` caller is answered `Elapsed`, "so the stale run unwinds without wedging" (line 106). Per §9.1, `Elapsed → Ok(())`, **the workflow function continues past the sleep**. A stale run therefore keeps executing post-sleep code and issuing `StartActivity` calls for positions `seq+1, seq+2, …` — under keys that are now *identical* to the live run's. The live replay then serves the stale run's record as its cache hit, or both runs attach to the same in-flight activity (`src/service.rs:1815-1871`) and the stale run's output becomes the live run's answer. "Charge the card twice" is replaced by "charge the card once, on behalf of a run the server already declared dead, and give the live run its result."

Recommendation: do not call `Elapsed` on a stale epoch an "unwind". Add a third `SleepResponseV1` state (`Superseded`) whose SDK handling is `future::pending()` or an abort — the stale run must stop issuing commands, not resume them. Independently, §6.1 must add the fence it removes: `start_activity` should reject (or quietly drop) requests whose `workflow_epoch` is below the metadata epoch. Without that fence, §6.1 is not safe to ship as P0.

### B4 — §2 properties 1 and 5 (lines 43–49) versus line 7: the HA properties depend on a tier that does not exist, and the lease design silently loses workflows if someone builds it.

Line 7 claims "Depends on: nothing unbuilt." Lines 43–49 then claim durability across "the death of the node that scheduled the timer" and "Exactly one server node claims a given due timer," and §5 step 7 says "A sweep on **every node**."

HA (clustering) is an unticked README todo (`README.md:220`), and the server is single-node *by construction*, not merely untested: the workflow queue is an in-process `Mutex<HashMap<String, VecDeque<…>>>` (`src/service.rs:2191-2244`), the worker registry is `self.workers: RwLock<…>` in memory (`:2256-2259`), activity results travel over in-process `oneshot` channels, and `running_workflows`/`running_activities` are in-memory maps. Decision 0002 does not introduce clustering either.

This is not just unearned complexity. It is a concrete data-loss path the moment two nodes run: the sweep claims a due timer, calls `requeue_from_history` → `start_workflow_internal`, which pushes onto **that node's in-memory queue**, and then `ZREM`s the lease (§8.1, "The claimer `ZREM`s only after the workflow is re-enqueued"). If the claiming node has no connected worker for that task queue — the normal case in a sharded fleet — the workflow sits in a node-local queue with its durable timer already deleted. No lease to expire, no retry, no alert (§8.7 watches *overdue* members, and the member is gone). §10's "Node dies after claiming a timer, before requeue" row does not cover "node survives and requeues into a queue nobody serves."

Recommendation: pick one. Either (a) delete the HA language from §2 and §5, state single-node as a v1 constraint, and keep lease-on-claim purely as crash-restart recovery on one node — which it is genuinely good for; or (b) keep the HA claim and then specify that the lease is released on **dispatch to a worker**, not on enqueue, and that enqueue is to a shared (Redis) queue rather than an in-process one. (b) is a much larger project than this document and should not hide inside it. Either way, line 7 must stop saying "nothing unbuilt."

### B5 — §2 line 37 versus §4 lines 70–72: the determinism contract forbids the motivating use cases, and the SDK offers no primitive to comply with it.

§2's examples are "a trial expiry, a retry-tomorrow, a scheduled follow-up." §4 then forbids branching on "wall-clock time, randomness, environment." A trial-expiry workflow's natural body is `ctx.sleep(trial_len).await?; if Utc::now() > trial_end { … }` — and after a 30-day sleep that branch *must* flip; flipping is the entire point of the feature.

Immortal gives the workflow author no way to satisfy the contract: `WfContext` exposes exactly two methods, `sleep` and `activity` (`immortal-worker-lib/src/models/workflow.rs:76`, `:83`). There is no `ctx.now()`, no deterministic RNG, no side-effect/memoised-value primitive, no `ctx.uuid()`. The prior-art systems this one cites (Temporal) ship those primitives *because* the contract is otherwise unmeetable, and the plan's own §6.1 upgrades a violation from "subtle" to "hard failure." So §4 states a rule that users cannot follow and §6.1 punishes them for not following it.

Recommendation: either add a `ctx.now()` (and ideally `ctx.side_effect`/`ctx.random`) backed by a value memoised in history at a seq position — which is a small amount of work on top of the machinery §6.1 already builds and is the difference between "sleep exists" and "sleep is usable" — or state in §3 as an explicit non-goal that v1 workflows may not read the clock, and rewrite §2's examples so none of them need to. The current pairing of §2 and §4 is a contradiction a fresh implementer will discover at P7 and cannot fix there.

## Majors

### M1 — §4 (lines 64–76) and §6.1: concurrent activity fan-out is unaddressed, and `WfContext: Clone` invites it.

`next_activity_seq` is `&mut self` over a plain `u32` field (`workflow.rs:45-46`, `:71-75`), and `WfContext` derives `Clone` (`:38-39`). An author who clones the context to run two activities concurrently gets two counters starting at the same value and therefore two colliding identities. Today the epoch keeps the collision inside one run; §6.1 makes the collision span runs and converts it into a hard nondeterminism failure on every wake. Even without cloning, any future fan-out API makes seq assignment order a scheduling artefact.

§4's contract says "the same activities in the same order" without saying what "order" means under concurrency, and §6.1 doesn't mention it. State plainly that v1 activities are strictly sequential, and either remove `Clone` from `WfContext` or document that cloning it is unsupported. Otherwise P0 is a silent breaking change for any existing workflow that fans out.

### M2 — §4 lines 74–76: the claimed detection property does not hold for the most common form of divergence.

"§6.1 makes a fingerprint mismatch at a replayed position a hard failure, so nondeterminism fails loudly at the first divergence instead of silently returning another activity's output."

The key is `{workflow_id}:{activity_type}:{seq}` — `activity_type` is part of the *identity*. So the divergence that actually happens in practice (a different branch is taken on replay, so a different activity type appears at position `seq`) produces a **cache miss**, not a mismatch: the server happily schedules a brand-new activity, the old record is orphaned, and nothing is detected. The fingerprint check only catches the narrow case "same type, same position, different input." Reordering two different activity types across a sleep also silently double-executes both.

Either key by position only (`{workflow_id}:{seq}`) and treat an `activity_type` change at a position as the same hard failure as a fingerprint change — which is what makes the "fails loudly at the first divergence" claim true — or weaken the claim in §4 to what the design actually detects.

### M3 — §6.1 (lines 141–143): making fingerprint mismatch a hard, unconditional failure is an unhedged behavioural change over bytes the system does not control.

The fingerprint is `blake3(input.data)` where `data` is whatever the user's serializer produced (`workflow.rs:97`). Across a 30-day sleep the replay runs in a **different process**, so any input containing a `HashMap` (or any other iteration-order-dependent structure) re-serializes to different bytes with high probability under Rust's per-process SipHash seed. That is not nondeterministic business logic; it is a serialization artefact — and §6.1 responds by failing a workflow that has been alive for a month.

There is no warn-only mode, no metric to measure the mismatch rate before enforcement, no per-workflow opt-out, and no rollout order in which enforcement lands after observation. For a change that is P0 and also governs `resurrect`, that is a large uncontrolled blast radius.

Recommendation: ship the comparison in observe-mode first (metric + timeline event + log, serve the cache), enforce in a later phase behind `IMMORTAL_REPLAY_STRICT`, and state the expected false-positive sources (map ordering, float formatting, serializer version) in §6.1 so the operator can read the metric.

### M4 — §6.2 line 164: "let the normal TTL resume" creates a 3-day loss window on a woken workflow that has nowhere to run.

A 30-day sleep can easily wake into a deployment where the task queue was renamed, scaled to zero, or retired. The wake requeues, `refresh_ttl` snaps every key back to `immortal_ttl()` (3 days), and the workflow sits in a queue with no worker. On day 3 its args and activity outputs expire and the workflow is unrecoverable — the exact failure §6.2 exists to prevent, reintroduced at the one moment the system is most likely to be misconfigured. §10's "History expired anyway" row attributes this only to "TTL misconfigured downward mid-sleep"; this path needs no misconfiguration.

Recommendation: hold the extended TTL until the workflow is confirmed **dispatched to a worker** (not merely enqueued), and alert on "woken workflow undispatched for > N ticks" rather than only on overdue ZSET members.

### M5 — §2 line 39 and §6.2: the stated cost of a sleeping workflow is wrong by orders of magnitude, and the plan carries no storage budget.

"The sleeping workflow costs one Redis ZSET member and its existing history."

What it actually costs, after §6.2, is **the entire key set of the workflow pinned in RAM for up to 90 days**: metadata hash, timeline list, args blobs, output blob, activities list, and per activity a metadata hash plus `args`/`input`/`output`/`runs` blobs (enumerated at `README.md:180-210` and in §6.2 itself), plus the new per-workflow timers HASH from §8.1. A 20-activity workflow with 1 KiB payloads is tens to low hundreds of KiB. 100 000 sleeping workflows is multiple GiB of Dragonfly memory held for a quarter — against a README whose headline goal is "about 10MiB to run + redis db" (`README.md:27`) and whose S3 offload is an unticked todo (`README.md:222`).

Nothing in range bounds this: no bytes-per-sleeping-workflow estimate, no cap on the number of concurrently sleeping workflows (global or per-tenant — D6 addresses only wake *fairness*), no interaction with Redis/Dragonfly `maxmemory-policy`. That last one is load-bearing: **under `allkeys-lru`/`allkeys-random`, keys are evicted regardless of TTL**, so §6.2's entire durability argument silently depends on an eviction policy the document never names. If the deployment is not `noeviction` (or `volatile-*` with headroom), a long sleep's history can vanish on memory pressure while the timer survives.

Recommendation: add a storage-cost paragraph with a worked estimate, a documented `maxmemory-policy` requirement, and an admission control knob (`IMMORTAL_MAX_SLEEPING_WORKFLOWS`, rejecting `Sleep` with `ResourceExhausted` past it). This is the feature's dominant infrastructure cost and the one the standard most clearly asks for.

### M6 — §6.2 lines 163–167 and §3 line 61: the 90-day cap converts history from a 3-day cache into a 90-day durable store, with migration obligations the plan does not accept.

Once a sleeping workflow can legitimately be 90 days old, every on-disk/in-Redis format in `history.rs`, `history_metadata.rs` and `timeline.rs` acquires a 90-day backward-compatibility window. The plan's own D4 (line 376) reasons the opposite way — "Nothing in Redis survives the TTL window, so a flag day is cheap" — which is true today and false the day P1 ships. §6.1's `activity_id` reshape is therefore the *last* cheap flag day this project gets, and the document should say so rather than leave the contradiction between §6.2 and D4 for a reader to notice.

Recommendation: state the compatibility window as an accepted consequence in §6.2, require a `version` field check on sleeping-workflow metadata at wake time, and make §11's P0/P1 ordering explicit about the fact that P1 closes the flag-day window permanently.

### M7 — §3 lines 55–56: the stated accuracy bound is not what the mechanism in §5 delivers.

"a sleep fires at `fire_at + [0, tick]`, not before `fire_at`."

Two mechanisms in §5/§6 break that bound:

- **A handshake race on short sleeps.** The status only becomes `Sleeping` at §5 step 6, after the worker's outbox round-trips a `WorkflowResultV1`. §8.3 requires the sweep to "skip unless status is `Sleeping`". With a 500 ms tick and a 1-second sleep (which D2 confirms is unloaded unconditionally), the sweep will routinely claim a timer whose workflow is still `Running`, skip it, and re-lease it for `IMMORTAL_TIMER_LEASE` = 60 s. A 1-second sleep therefore takes ~61 seconds. The real bound is `fire_at + [0, tick + handshake]` and in the race `fire_at + [0, lease + tick]`.
- **Saturation.** See M8.

Recommendation: fix the bound in §3 to `fire_at + [0, tick + lease]`, or make the skip path release the lease immediately (re-`ZADD` at `now + tick`, not `now + lease`) so a skipped-but-healthy timer is retried on the next tick. Note that a skip caused by a permanently lost `sleep_workflow` action (§10 row 4) then becomes an unbounded 60-second livelock with no escalation; give it a claim-attempt counter and a terminal failure.

### M8 — §2 line 44 and §5 step 7: an unbounded sleeper population feeding a bounded wake pipeline has no admission control, no jitter, and no queue isolation.

"Capacity-free" means the number of sleeping workflows is unbounded while wake throughput is hard-bounded by `IMMORTAL_TIMER_BATCH` per tick per node *and* by the serial cost of `requeue_from_history` (metadata read + N arg-blob reads + `start_workflow_internal` per timer) *and* ultimately by worker `workflow_capacity`. Correlated wake times are the normal case for this feature, not the exception: "30 days after signup" for a launch-day cohort, or any `src/cron.rs`-driven fan-out, all land in the same second.

Nothing in the design spreads them: no jitter on `fire_at`, no rate limit on requeue, and critically **no queue isolation** — woken workflows are pushed onto the same in-memory `workflow_queue` as interactive `StartWorkflow` calls (`src/service.rs:2191`), so a wake storm starves foreground dispatch. The §8.7 alert ("overdue by more than `IMMORTAL_TIMER_TICK * 20`" = 10 s) will fire continuously under a healthy-but-saturated wake storm, and line 225's claim that overdue members are "the only symptom of a wake that keeps failing" mis-attributes saturation as failure.

Recommendation: add optional jitter to `fire_at`, a separate lower-priority queue (or a dispatch share) for woken workflows, and make the overdue alert distinguish "claims failing" from "wake backlog" by also exporting claim-attempt counts per member.

## Nits

### N1 — lines 10–12: "sleep adds no new surface" is a security assertion, and it is false.

`Sleep` is a new mutating RPC on the worker plane (port 10000), which decision 0002 records as having "only mTLS", outside `AuthLayer`, and flags as "the highest-leverage unanswered question: anything reaching 10000 performs the same mutations tier 2 and 3 authorize on 3001" (`docs/decisions/0002-deployment-tiers.md:73-76`, `:210-212`). The new surface is not nothing: it writes state with a **90-day lifetime** and pins unbounded memory (M5), which is a materially different abuse profile from every existing RPC on that port, all of which write 3-day state. The epoch+owner fence stops a caller from sleeping an arbitrary third-party workflow, which is good and should be stated as the mitigation — but the line should read "no new *authorization* surface, and one new resource-exhaustion vector; see the cap in §6.2 and M5's admission control" rather than "no new surface."

### N2 — §3 lines 57–58 and §2: v1 sleep cannot serve the use case §2 leads with.

"Trial expiry" almost always means "wake in 30 days *unless the user upgrades first*." With no signals and no timer cancellation, v1 can only express unconditional waits, and a 90-day timer cannot be shortened. The non-goals are individually well-justified; what's missing is one sentence in §2 saying which of its three examples v1 actually serves (retry-tomorrow: yes; scheduled follow-up: yes; trial expiry: only if nothing can end the trial early), so a reader doesn't adopt it for the wrong thing.

### N3 — §6.1 line 133 / replay of a non-terminal failure: what does the cache serve for an activity whose last run failed with retries remaining?

The dedup path serves `latest_run.status` and has a `HistoryStatus::Failed` arm that returns the stored failure to the workflow (`src/service.rs:1758-1813`). "Last run failed, retry policy has attempts left" is not a terminal state, and after a wake the in-memory retry schedule is gone. §6.1 should say whether replay serves the failure (changing activity retry semantics across a sleep) or re-runs, and §12's test list should cover it.

### N4 — D7 (line 386) is a §6.2 question, not a decision: `log_ingest.rs` also EXPIREs at `immortal_ttl()`.

`src/log_ingest.rs:231` applies `immortal_ttl()` to log stream keys. It is the one `refresh_ttl`-adjacent site §6.2 does *not* enumerate, which is correct if logs may expire — but B2's fix (whichever form it takes) has to exclude it deliberately rather than by omission, otherwise the first contributor to "complete" the TTL work will pin 90 days of log streams too. Resolve D7 inside §6.2 instead of deferring it.

## Standard compliance, lines 1–168

| Requirement | Status |
| --- | --- |
| Problem Statement | **Partial.** §2 states the user problem well; no scale, no expected sleeping-workflow population, no success metric. |
| Goals & Non-Goals | **Pass.** §2 properties and §3 non-goals are specific and well-reasoned; the strongest part of the range. |
| Proposed Architecture | **Pass with defects.** §5's diagram plus numbered steps is readable by a fresh engineer; the defects are in B3/M7, not in the exposition. |
| **Alternatives Considered** | **FAIL — the Alternatives Rule.** Nothing in range. Not considered anywhere: event-sourced resume instead of function replay; explicit continuation/state-machine steps (no determinism contract needed); Redis keyspace-expiry notifications or a Redis Stream with delayed delivery instead of a sweep over a global ZSET; reusing the existing `tokio_cron_scheduler` + Kubernetes machinery in `src/cron.rs`; offloading sleeping history to S3 (`README.md:222`) instead of pinning it in RAM for 90 days; a per-tenant/sharded ZSET from day one (D6 defers this rather than evaluating it). The replay model is the single highest-consequence choice in the document — it is what forces §4's contract, §6.1, and §6.2 — and it arrives as a given. At minimum, §4 needs a paragraph proving replay was chosen over continuations for documented reasons, and §8.1 needs one for the ZSET-plus-sweep over expiry notifications. |
| **Risks & Mitigations** | **FAIL in range.** §6 is framed as "two things that make almost-done wrong" — fixes, not risks. In range there is no scalability limit (M5, M8), no security consideration (N1), no eviction-policy dependency (M5), and no statement of the blast radius of making replay strict (M3). §10 exists out of range and is good as far as it goes, but it covers node/worker failures, not capacity, memory or rollout. |

## What would move this to a pass

1. Correct B1 — name the field the fingerprint actually has to live in, and the write path that puts it there.
2. Make B2's fix monotonic (`EXPIRE ... GT`) or thread a TTL through every call site; either way, prove no later write can shorten a pinned key.
3. Close B3 — either fence `start_activity` on epoch, or stop telling stale runs `Elapsed`. Preferably both.
4. Resolve B4 — delete the HA claims or specify shared enqueue and release-on-dispatch. Fix line 7.
5. Resolve B5 — add `ctx.now()`/side-effect memoisation, or declare clock-reading a non-goal and rewrite §2's examples.
6. Add an Alternatives section (replay vs continuations; ZSET sweep vs expiry notifications; RAM pinning vs S3 offload) and a Risks section covering storage economics, eviction policy, wake-storm admission control, and the strict-replay rollout.

Files whose contents are load-bearing for the above: `src/history.rs` (lines 120-173, 984-1004), `src/history_metadata.rs` (lines 299-311, 546-680), `src/grpc.rs` (lines 899-960), `src/service.rs` (lines 327-357, 1672-1896, 2218-2259, 2470-2555), `src/timeline.rs` (lines 20-30), `src/timer.rs` (whole file, 44 lines), `immortal-worker-lib/src/models/workflow.rs` (lines 38-96), `docs/decisions/0002-deployment-tiers.md` (lines 73-76, 203-212), `README.md` (lines 27, 177-222).

Note for the orchestrator: B2 overlaps findings already recorded in `zoom_out_report.md` (B1) and `comprehension_report.md`; I reached it independently and have kept it because it is load-bearing for §6.2, but it can be consolidated rather than double-counted. B1, B3, B4, B5, M1, M2, M5, M7 and M8 are, as far as I can tell, new in this stage.
