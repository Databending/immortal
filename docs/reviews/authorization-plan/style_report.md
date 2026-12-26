# Style / technical writing — `docs/authorization-plan.md`

**Verdict: revise.** The prose is materially drier and the citations materially more accurate than the
predecessor's — the §4 arithmetic checks out exactly (21 distinct actions, 37 route spellings,
matching the 37 `.route()` calls), and the cited line numbers checked were exact. The faults are
concentrated and mostly deletions. Two clusters: §3's rhetorical register, and a systematic mismatch
between a certain body and an uncertain §10.

## Blockers

**B1 — The document gives three incompatible spellings of the one thing the whole mechanism keys on,
and asserts a location §10 says is open. Lines 45, 57, 123-149, 243-247.**
- §3:45 — "One `route_layer` on the `/api/v1` router"
- §10 Q2:246 — "**Where does the layer go: `route_layer` on `v1::router()` or on the `/api` nest?**"
- §3:57 — "The key is (method, axum path template)"
- §4 rows — keys written `/history/{id}`
- §10 Q1:244 — "The design rests on it being `/v1/history/{id}`"
- §10 Q2:247 — "The former keeps the table's keys free of the `/api` prefix"

So the key is `/history/{id}` in §4, `/v1/history/{id}` in §10, and "free of the `/api` prefix"
(silent on `/v1`) in Q2. An implementer cannot transcribe §4 without guessing. Replace §3:45 with:

> One `route_layer` inside `AuthLayer`, which decides from the matched path and denies anything it
> does not recognise. Whether it sits on `v1::router()` or on the `/api` nest is open (§10 Q2), and
> that choice fixes the key format below.

And make §3:57's comment normative, with §4's rows matching it verbatim:

> `/// Every route this service answers. The key is (method, the path template as `MatchedPath`
> reports it — see §10 Q1 and Q2 for the prefix).`

**B2 — §3's table states an unverified premise as settled fact, in the same document that lists it as
the first open question. Line 83 vs lines 243-245.**
Line 83: "Nothing is passed through extensions. The layer reads `MatchedPath`, which axum populates
before dispatch." That is the sole refutation of RC1 defect 1, written in the confident present
indicative. Line 243: "**Does `MatchedPath` hold the template through a `nest`?** … Verify before P1."
The refutation rests on the thing not yet verified. Hedge at the point of use, not 160 lines later:

> | `authorize` cannot reach request extensions | Nothing is passed through extensions. The layer
> reads the path from `MatchedPath` — unverified through a `nest` (§10 Q1); if it reports the concrete
> path, §4's keys change and nothing else does. |

**B3 — Three field lists for one audit record, with three different contents. Lines 189, 207-209,
232-233.**
- §7:207 — "Fields: action, method, matched path, decision, `identity.issuer`, `identity.subject`, and
  the roles the decision used."
- §6 P2:189 — "one record carrying action, route, decision, issuer and subject" (no roles, and "route"
  where §7 says "matched path")
- §9:232 — "`Identity.tenant` is recorded and **audited**, not enforced"

§9 claims a field §7's list does not contain. Make §7 the single list and point the other two at it:

> Fields: action, method, matched path, decision, `identity.issuer`, `identity.subject`,
> `identity.tenant`, and the roles the decision used. Never the token. Never `email` or
> `display_name` …

§6 P2 done-when: "A denied request emits one record carrying every §7 field, and no token, and no
`email`." §9: "Tenant enforcement. `Identity.tenant` is carried in the audit record (§7) and
conditions nothing — unchanged from `auth-plan.md` §5. No resource records a tenant to compare it
against."

**B4 — "Depends on: nothing unbuilt" is contradicted by §10 Q3 and by the state of the prerequisites.
Line 12.**
§10 Q3 requires a code change the plan does not own ("the CORS layer currently wraps the whole app
twice … which should be one layer"), and `http-port-prerequisites.md:3` reads "all items implemented
2026-12-04, **uncommitted**" — built but not landed, which is a real dependency. Replace:

> **Depends on:** no unbuilt code. Authentication is installed and tested (§1); the
> `http-port-prerequisites.md` items are implemented and uncommitted as of 2026-12-04. Two open
> questions gate P1: §10 Q1 (verify first) and §10 Q3 (one `CorsLayer`, which no document owns).

## Majors

**M1 — Self-narrating candour recurs, and at roughly 2.3× the predecessor's rate.**
The predecessor review flagged "five passages narrate the document's own candour" in 489 lines — one
per 98. This document has six in 253 — one per 42. Deleting the editorializing loses information in
**none** of the six; in two cases it loses a sentence already said once.

| Line | Passage | Loses information? | Replacement |
|---|---|---|---|
| 37 | "The reason it can be parked is worth restating, because it also shapes §4:" | No — the next sentence is the reason. | "It can be parked because the attribute space is nearly empty (decision 0002 D9), which also shapes §4:" |
| 79-80 | "This design does not have them, and it is worth being explicit about why, because the differences are the design:" | No. Also inaccurate: the design is §3's three rules, not the four deltas. | "This design does not have them:" |
| 101 | heading "### What it cannot do, stated plainly" | No. | "### What it cannot do" |
| 115 | "§8 keeps that honest." | No — and vaguer than the fact. | "§8 names the two such planes that exist today." |
| 205-206 | "one per decision, correct by construction rather than by discipline" | No — redundant with the clause before it. | "The layer is the only place a decision is made, so it is the only place a record is written: one record per decision, with no handler-side call to forget." |
| 224-225 | "…a hole that `/api` authorization does not close, and saying otherwise would be false." | No. The clause gestures at a consequence it never states. | "…a hole that `/api` authorization does not close. Tier 2 must not be documented as closed on the strength of this plan." |

**M2 — Predecessor litigation: §3's RC1 table does not earn its place; four other passages do.**
Applying the predecessor review's own test (a passage earns its keep if it warns a reader off a live
trap, not if it answers a reviewer):

*Does not earn — cut:*
- **Lines 75-86, the heading "Why this shape rather than the one that was rejected" and the four-row
  RC1 table.** Every fact in the right column is a forward-facing property of the new design that
  §3's three rules should state directly. The left column is the only thing a reader implementing P1
  cannot use. Delete both; add two sentences to the rule list and one attribution line:

  > The layer runs before the handler, so a denied `DELETE /workflow/kill/{id}` never executes, and
  > the action comes from `CLASSIFICATION` rather than from the handler — a handler cannot name the
  > wrong action because it does not name one. (This shape exists because the `AuthzPending` marker in
  > `auth-plan.md` §10 had four defects; see RC1 of the review.)

- **Lines 5-9, "none of which was ever addressed".** The supersession plus the citation carries the
  fact; "never addressed" is a judgment of a peer document that changes nothing for an implementer.
- **Line 88, "Two further consequences fall out, and both remove work the superseded plan had
  scheduled."** Keep the consequences, drop the scorekeeping: "Two further consequences follow:".

*Earns its place — keep:*
- Lines 91-94, the `get_opt` / `task_queue = "default"` fabrication. Verified at
  `src/history_metadata.rs:142`. A live trap and the single most valuable paragraph in §3.
- Lines 155-157, why the reverse startup check is impossible. Preempts a reader writing it.
- Lines 219-223, why the handshake-`auth` reasoning in §10 does not transfer. A reader implementing P5
  would otherwise re-derive the wrong conclusion.
- Line 239, "A test that walks the router. Not possible…". One line, preempts a request.

Net: §3 loses ~15 lines and gains nothing a P1 implementer needs.

**M3 — "Each phase is independently shippable and leaves the service working." Line 184. Not true of
P4 or P5 as the document itself describes them.** P4 needs P3 for any identity that is not `admin`;
P5 is "the socket plane (§8)", and §8 says the two options are "undecided", so it cannot ship at all.
Replace:

> Each phase leaves the service working and does not require the next. P1–P3 are ordered. P4 needs P3
> for an identity that is not `admin`; until a role narrows, it ships exercised only by a test that
> supplies a narrowed `Scope`. P5 is blocked on §8's undecided option and is sequenced last for that
> reason, not by preference.

**M4 — §4's "carried over" understates the edits, so a reader diffing the two tables finds
undocumented deletions. Lines 119-121.** Four edits happened, two are declared. Also: §9.2's
`socket connect` row with its `UseEventStream` action was **deleted** (no `UseEventStream` appears
anywhere in this document), and §9.2's double-action row `GET /workers, /task-queues` was split into
two. Say so:

> `auth-plan.md` §9.2's table, with four changes: the eight `queues.rs` routes it predates added; the
> resource column dropped (§3 builds no resources); the `socket connect` / `UseEventStream` row
> removed (that plane is §8, not this layer); and its one two-action row split so that every row names
> exactly one `Action`.

**M5 — The one bold span that marks a claim rather than a term is also the one with an unattributed
passive. Lines 120-121.** "**21 actions over 37 routes, verified to be exactly the 37 `.route()`
registrations**" — verified by whom, when, against which commit? I counted both sides and the claim
holds today, which is exactly why the bold and the passive should go:

> 21 actions over 37 route spellings — one per `.route()` registration in
> [`v1::router()`](../src/api/v1/mod.rs) at `cffe301`, counted row by row, none missing and none
> invented.

**M6 — An ownerless verdict, stated twice. Lines 98-99 and 236-237.** §3: "a real defect but a
separate one, and it does not block this plan." §9: "Real, separate, and not a blocker (§3)." The same
judgment in two voices, asserted by nobody. Keep §9's non-goal, delete §3's editorial, and give the
item an owner:
- §3 ending: "…they are still authorized correctly, because the 403 never passes through them. Their
  own failure reporting is a separate item (§9)."
- §9 bullet: "Repairing the four `queues.rs` handlers that cannot return an error
  ([queues.rs:308-373](../src/api/v1/queues.rs#L308)). `AppError::Forbidden` now exists, so this is a
  signature change, not a design question — but it is unowned by any document."

**M7 — §10 Q3's remedy has no actor, no phase and no blocking status. Lines 248-251.** "which should
be one layer before this is relied on" — *should* by whose decision, *before* which milestone, and
does P2 block on it? Rewrite:

> 3. **Does a 403 carry CORS headers?** `auth-plan.md` §10 constraint 3 requires it, or the browser
>    surfaces an opaque error and the UI cannot tell it must re-authenticate. Two `CorsLayer`s
>    currently wrap the whole app (`CorsLayer::very_permissive()` then `CorsLayer::permissive()` in
>    [server.rs](../src/server.rs)). Collapsing them to one is a prerequisite for P1's 403s being
>    usable from a browser, it is not in any phase above, and no document owns it. Assign it before P1
>    lands.

**M8 — Five names for one artifact, three for one layer.** The route table is `CLASSIFICATION` (57,
70, 155, 188), "the action catalog" (§4 heading), "`auth-plan.md` §9.2's table" (119), "the route
table" (85), "the table" (245, 247). The layer is "`route_layer`" (45, 188, 246), "the layer"
(throughout), and — in the header — "the chokepoint paragraph" (5), after which the house term
*chokepoint* never reappears, though decision 0002 D9 lists "the `authorize()` chokepoint" as
engine-independent work a reader will come looking for. Declare the names once in §3 and use them
exclusively, and add one clause to §3:45: "This layer is the chokepoint decision 0002 D9 names."

**M9 — "Three plans have now asked it" is stale by one; this is the fourth. Line 200.** Decision 0001
counted three; `auth-plan.md` §17.6 and 0002's open question 3 repeat "three"; this document asks
again at §10 Q4 and still says three. A counter copied across four documents without incrementing
stops being evidence. Replace: "Four plans have now asked it, this one included (§10 Q4)."

**M10 — The repo-wide scope vocabulary: this document does not add to the inconsistency, and does not
close it either.** Census: `tenant` is the decided axis (0001 D3) and is live in code
(`src/auth/mod.rs:55`, `src/alerting/`, 24 occurrences over 7 files); `namespace` is reserved for
Kubernetes; casbin's `dom` survives only in historical docs and the deleted `model.conf` (zero
occurrences under `src/`); the axis the data actually supports is `task_queue`, via
`Scope`/`EffectiveQueues` (`src/history_metadata.rs:65-105`). This document uses `tenant` only in §9
and introduces no fourth word — correct. What it does not do is state that these are two different
axes, one named and unenforceable and one unnamed and real. Add to §9's first bullet:

> Tenant enforcement. `Identity.tenant` is carried in the audit record (§7) and conditions nothing —
> unchanged from `auth-plan.md` §5. No resource records a tenant: `WorkflowHistoryMetadata` carries
> `task_queue` and `worker_id` only. So `tenant` is the axis decision 0001 D3 named and `task_queue`
> is the axis the data supports; P4 scopes by the second, and the first stays recorded-only until a
> resource carries one.

**M11 — "already exists" overstates what is wired. Lines 109-112.** `Scope::narrow` and
`EffectiveQueues` do exist, but the only live call site passes `&Scope::All`
(`src/api/v1/server.rs:318`), so nothing produces a narrowed scope today. Rewrite the bullet's second
sentence:

> It is a data-layer filter that already exists: `Scope::narrow` returns `EffectiveQueues` and
> short-circuits an empty permitted set before Redis, rather than `unwrap_or_default()`-ing it into
> "no filter" ([history_metadata.rs:65-105](../src/history_metadata.rs#L65)). Every call site passes
> `Scope::All` today; P4 is the producing side, not the filter.

**M12 — Two documents assert different test counts from the same command, and this one carries no
date. Line 26.** Decision 0002 (dated 2026-12-04) says 83; this says 85. Both quote the same
`RUSTFLAGS` command. Rewrite: "85 tests pass at `cffe301` (2026-12-04), with `RUSTFLAGS=…`" — and note
that 0002's 83 predates it, or drop the count from one of the two.

## Nits

- **N1 — Line 108, "The layer stays the floor; it is never the ceiling."** A slogan where a sentence
  will do. → "The layer sets the minimum a route requires; a handler may require more."
- **N2 — Lines 70-73, emphasis is inconsistent inside one three-item list.** Rule 1 gets a bolded full
  sentence, rules 2 and 3 none. Either give all three a short bold label or none.
- **N3 — Line 119 is 104 characters**, the only prose line past the house ~100-column wrap.
- **N4 — Line 97, `queues.rs:308–373` uses an en dash** where every house line-range citation uses a
  hyphen. → `queues.rs:308-373`.
- **N5 — Line 23, "an unset value refuses the start"** is an odd construction; the house phrasing for
  the identical fact is "an unset value is a startup error" (0002:174). Match it.
- **N6 — Mixed orthography:** British "recognise" (46) and "behaviour-preserving" (194) against US
  "authorize/authorization" throughout. The house docs are mixed too, so cosmetic — but within one
  document, pick one.
- **N7 — §2 and §9 both hold deferrals**, and §2 holds exactly one item plus a paragraph §4 depends
  on. Consider retitling §2 "Deferred: the decision function" and moving the `WorkerOwner` paragraph
  next to §5, where `permits` lives.
- **N8 — Lines 174-177 are one 54-word sentence** carrying the whole exhaustiveness argument. Split
  it.
- **N9 — Line 30, "closing that gap is the whole of this plan"** is contradicted by P4, P5 and §8,
  which are in the plan and are not that gap. → "Closing that gap on `/api` is this plan's purpose;
  the planes outside `/api` are §8."
- **N10 — §5's "a role table" (37, 167) vs "a `match`" (174).** Two names, and 0002 D9's parked text
  calls a Rust `RoleTable` "throwaway by construction". §5's dual-surface argument answers that
  objection but never acknowledges it is answering it.
- **N11 — Not findings, recorded so they are not "fixed":** `Json<…>` uses the same `…` the house uses
  inside code spans — leave it. Em-dash density is 20 in 253 lines (0.08/line) against
  `http-port-prerequisites.md`'s 0.11/line — below house, no action. §8's `**The socket plane.**` /
  `**The gRPC worker plane.**` are term-defining lead-ins matching the house pattern, not emphasis
  inflation. Both code fences carry `rust`. Voice, tense and person are consistent throughout —
  impersonal, present indicative for design, past for shipped facts, no first or second person.

## Bold census

24 bold spans in 253 lines. **15 are legitimate labels or term definitions** matching the house
pattern: `**Status:**`, `**Supersedes**`, `**Depends on:**`, `**Startup check.**`, the five phase
cells, `**The socket plane.**`, `**The gRPC worker plane.**`, and §10's four bolded questions.
**Nine mark claims**: lines 28, 39, 70, 84, 90, 95, 109, 120-121, 198. Of those, four (70, 90, 95,
109) are bullet or rule lead-ins doing label work and are defensible; 28 and 39 are short,
load-bearing and verifiable, and the house bolds the same way — keep. The three to drop are **84**
(`**before**` — the sentence is already about ordering; the bold is a reviewer-facing jab and goes
with the table under M2), **120-121** (M5), and the imperative at **198**, which should keep its
emphasis but acquire an owner and a correct count (M9).

## One-line summary

Register, not substance: §3 argues with a review instead of instructing an implementer, and the body
speaks with a confidence §10 withdraws. The fixes are ~20 lines of deletion in §3, one normative
statement of the table's key format (B1), and three field lists collapsed into one (B3).
