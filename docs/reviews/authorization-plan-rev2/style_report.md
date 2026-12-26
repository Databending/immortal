# Style Report — `docs/authorization-plan.md` revision 2

**Lens:** `egm-style` (technical writing) · **Standard:** `feature-spec-standard.md`
**Target:** `docs/authorization-plan.md` (403 lines, revision 2) · **Verdict:** revise. **R8 is not
closed.**

Revision 2 fixed the *mechanical* half of R8 (numbered H3s, a Risks section, an Alternatives section, a
Goals section, front matter with date/status/owner/audience, one audit-field list in §10 with `tenant`
present, the scope-vocabulary sentence in §12) and kept the one litigation passage the last review said
to keep (the `get_opt` trap, now cited to the exact line). It did not do the thing R8 principally asked:
**the self-narrating passages were not deleted, they were replaced by review-narration.** Revision 1
narrated its own candour; revision 2 narrates its own correction history, in the reviewer's own words,
in nineteen places including a section heading.

---

## 1. The central question: does the provenance earn its place?

**No, in 12 of 19 passages; and the document has a worse problem than density — it has the wrong
addressee.** Sixteen passages name "revision 1" or the review explicitly (lines 6, 8, 9, 33, 38, 94,
100, 159, 239, 250, 306, 312, 324, 340, 350, 353, 367); two more (263, 333) are edit-log sentences
without naming it. Three of them are the reviewer's own aphorisms, lifted verbatim:

| Target line | Review line |
|---|---|
| §8 heading, L310 "a precondition, not a disclosure" | report L442: "**§8 is a precondition, not a disclosure.**" |
| L315 "That is candour used as a permission slip" | report L436: "candour functioning as a **permission slip**" |
| L336 "a counter copied without being incremented has stopped being evidence" | report L523: "a counter copied without incrementing has stopped being evidence" |

A plan that quotes its reviewer's verdicts back as its own prose is not instructing anyone; it is filing
a response. L315's "**The claim is deleted and the gate moved**" is the clearest proof: **there is no
claim in this document to delete.** The sentence is only legible to someone holding the previous draft.

### Enumerated provenance passages, with disposition

| # | Line(s) | Passage | Verdict | What deleting loses |
|---|---|---|---|---|
| 1 | 6-9 | "Revision 2 answers R1–R8 of … which returned *revise* on all seven rubrics. Revision 1's mechanism was keyed on a string axum never produces; §5.1 settles it." | **Compress** to "Nothing in revision 1 was implemented, so there is no migration." | Nothing. The R1–R8 claim is a merge-request statement; the review link belongs in the companion table. |
| 2 | 33 | "Goal 3 is weaker than revision 1 claimed and §5.3 states its boundary." | **Compress** to "§5.3 states goal 3's boundary." | Nothing. |
| 3 | 38 | "Revision 1 listed sections informally and left 13 of 18 unclassified." | **Delete** | Nothing — an 18-row table is self-evidently complete. This is blocker 21 restated as a boast. |
| 4 | 94-95 | "Revision 1 keyed on `/v1/...` and listed this as an open question; it is not open." | **Delete** | Nothing. The axum citation two lines later settles the key for a reader who never saw the old key. |
| 5 | 99-101 | "…so revision 1's second open question — which placement keeps the keys free of the `/api` prefix — rested on a false premise and is withdrawn with the first." | **Compress** to "Placement does not change the string (see §5.2)." | Nothing, and the present text costs: the reader must reconstruct a question this document does not print, then work out what "the first" was. |
| 6 | 159-160 | "Revision 1 claimed 'a route added anywhere, by anyone, is dead until classified'; that was false and is withdrawn." | **Delete** | Nothing. The two sentences before it state the true boundary positively, which is all an implementer needs. |
| 7 | 162-166 | "**The route fold is abandoned.** Superseded `auth-plan.md` §10 ¶3 built the router by folding over a `ROUTES` const…" | **Keep** (trim "is the obvious future upgrade") | This is provenance against a *live sibling document*, not against a draft. `auth-plan.md` §10 ¶3 and `http-port-prerequisites.md` both still assume the fold; without this paragraph an implementer re-derives it. R6 commissioned it. Earns its place by the same test as `get_opt`. |
| 8 | 239 | "**Four changes from revision 1, three of them corrections.**" | **Delete** | Nothing. Revision 1 was never implemented, so a diff against it has no audience; bolding it makes scorekeeping the section's topic sentence. |
| 9 | 241 | "**`ReadQueueDepth` was wrong for all four of its routes, and is split.**" | **Compress**: lead with the fact — "`ReadQueuedWork` and `ReadRunningWork` are separate actions because the four routes return different things:" | Nothing. `ReadQueueDepth` appears nowhere else in this document; naming it creates a dangling identifier a reader will grep for. The payload evidence that follows is the load-bearing part and survives. |
| 10 | 249-252 | "Revision 1 gave `viewer` the blob routes under `ReadWorkflowHistory`, which made `viewer` mean 'may read workflow payloads' by accident" | **Compress**: delete the clause, keep the `run.rs:13` citation and the metadata/content line | Nothing. The sign-off reader needs to know *where the line is drawn and why*, not where it was drawn in a draft they never saw. |
| 11 | 263-266 | "**`Classification::Unauthenticated` is deleted.** … until then it is not a thing to maintain." | **Delete**, keeping one §12 non-goal line | Only the forward half ("a future unauthenticated route needs one"), which belongs in §12. The paragraph announces the deletion of a type that does not exist in this design's vocabulary (§7 declares `Verb`, `Role`, `Action`, `CLASSIFICATION` — no `Classification`). |
| 12 | 306 | "Revision 1 claimed `RoleMap` 'already maps onto these three names'; it does not." | **Delete** | Nothing — the four sentences before it demonstrate exactly this, with the failure mode spelled out. |
| 13 | 311-315 | §8 ¶1 in full: "Revision 1 named this hole, called the design undecided, scheduled it last with no gate, and three sections earlier claimed P3 was 'what makes tier 2 safe to document'. That is candour used as a permission slip… The claim is deleted and the gate moved." | **Delete** all five lines, and the heading's subtitle with them | Nothing. The gate is stated again, correctly and actionably, at L330. This paragraph is pure reply-to-reviewer and **the single worst instance in the document**. |
| 14 | 324 | "the third was omitted from revision 1 and is the cheapest" | **Compress** to "the third is the cheapest" | Nothing. |
| 15 | 333-336 | "**D7 is removed from the phase table and not rescheduled here.** … Four plans have now asked it, and a counter copied without being incremented has stopped being evidence." | **Compress** to "D7 is not a phase here. It is fact-finding about deployment manifests; it gates the tier-2 claim in 0002 D8, not this middleware." | The fourth-asking point, which is an argument addressed to the authors of 0001 D7 and belongs in that document. Nothing for P1. |
| 16 | 340-342 | "Revision 1's P4 had no decided source for an identity's scope, covered one of at least ten queue-exposing routes, and would have preceded the socket plane in violation of live `auth-plan.md` §5." | **Compress**: keep only the live constraint — "`docs/queue-scoping-plan.md` owns it; live `auth-plan.md` §5 forbids it before the socket plane lands." | The §5 prohibition must stay (it is live, binding text). The P4 post-mortem loses nothing; the companion table at L20 already says queue scoping moved out. |
| 17 | 350-351 | "P1 and P2 are merged where revision 1 split them: rule 1 is unrecoverable without the audit record, because a mis-keyed table denies all 38 routes…" | **Compress**: drop "where revision 1 split them", keep the reason | The reason **earns its place** — it is the only thing stopping an implementer descoping the audit record out of P1 under schedule pressure. |
| 18 | 353-355 | "**P1 is not behaviour-preserving**, as revision 1 claimed. Admin satisfies every action, so no allowed request changes — but `HEAD` and wrong-verb handling do change…" | **Compress**: delete "as revision 1 claimed" (see M4 — it is also grammatically broken) | The `HEAD`/wrong-verb content earns its place and must stay; the attribution is three words of noise that invert the sentence's meaning. |
| 19 | 367-369 | "Revision 1 logged rule 1 at `error` while also turning every method mismatch into a rule-1 denial, which let any authenticated caller flood the error log by spraying verbs." | **Compress** to a forward statement: "The levels are safe only because rule 2 exists: without it every method mismatch is a rule-1 denial, and any authenticated caller can flood the error log by spraying verbs." | Nothing, and the compressed form is *stronger*: it states a dependency between rule 2 and the log levels that an implementer could otherwise break by "simplifying" rule 2 away. This is the second passage after `get_opt` whose substance genuinely earns its keep. |

**Totals: delete 8, compress 10 (4 of which keep load-bearing substance), keep 1.** Net ~25–30 lines of
deletion, and no information loss that an implementer or the §6 sign-off reader can act on.

Also still earning their place and correctly retained (do not let a revision 3 cut these): L103-107
(harness/production composition divergence — a live defect, forward-facing), L188-192 (`get_opt`
fabricating `task_queue = "default"`, now cited to `src/history_metadata.rs#L142` — verified exact),
L130 (`route_layer` preserves 404), L139-140 (`OPTIONS` never arrives), L391-392 (why no router-walking
test, now pointing at the replacement criterion).

### Rate and trend

Two honest measures, because the categories differ between reviews:

- **Narrow ("self-narrating candour", the category R8 counted):** revision 1 had 6 in 253 lines (1 per
  42). Revision 2 has about 5 — L211 ("the two are one surface, printed once"), L268 ("Consequence
  worth stating:"), L273 ("Why 23 actions and not a `Role` column alone"), L322 ("So, plainly:"),
  L383-384 ("Worth stating once, because it is easy to misread…") — in 403 lines (1 per 80). **Down, and
  genuinely improved.** The predecessor's rate was 1 per 98.
- **Broad (all provenance/litigation, which is what R8's "delete the self-narrating passages" plus the
  §3-RC1-table instruction covered together):** revision 1 had 13 in 253 (1 per 19). Revision 2 has 19
  in 403 (1 per 21). **Flat.**

So the trend in volume is flat-to-slightly-better, and **the trend in addressee is sharply worse**.
Revision 1's litigation argued with a *predecessor document* — a reader could at least mistake it for
supersession. Revision 2's argues with its own previous draft (14 passages) and with the review itself
(5 passages, 3 of them quoting it). Measured as "passages whose referent is a document the reader does
not have," revision 1 had 6 and revision 2 has 16: **2.7× up.**

### Who is the second person?

There is no second person, and that is the diagnosis, not the defence. The document never writes "you";
the front matter says the audience is "whoever implements P1, and whoever signs off the role line in
§6." Its actual addressee, in roughly 100 of 403 lines, is the reviewer. The tell is grammatical:
**edit-log sentences in the agentless passive, whose subject is a document rather than a system.**

Voice slips, in order:
- L95 "it is not open" — "open" is a property of a review's question list, not of the system.
- L101 "is withdrawn with the first" — withdrawn by whom, from what?
- L160 "that was false and is withdrawn."
- L263 "**`Classification::Unauthenticated` is deleted.**" — deleted from a file that does not exist.
- L315 "The claim is deleted and the gate moved."
- L333 "**D7 is removed from the phase table and not rescheduled here.**"
- L239 "**Four changes from revision 1, three of them corrections.**"
- L268 "**Consequence worth stating:**" and L383 "Worth stating once, because…" — these address an
  *editor* deciding what belongs in the document, not an implementer.
- L107 "P1's first unit" — "unit" is the review's implementation-readiness vocabulary ("sixteen units on
  P1's critical path"), imported without being defined here.

Where the voice is right, and should be the model for the rest: L134 "Health and readiness routes
register **after** all layers"; L146 "`HEAD` normalises to `Get` before lookup"; L302-305 "Startup must
validate the role-map targets… `validate_role_names` runs at startup and refuses the boot"; L269-271
"Either accept that, or find a second real admin boundary before P2 ships roles that callers can
actually hold."

### Where provenance belongs instead

This repo already has four homes for it, all outside the plan body, and three are already in use
correctly:

1. **A status banner on the superseded document.** `docs/auth-plan.md:3-10` now carries exactly this,
   with a forward link and a pointer to §2 — the house pattern 0001 established for `mtls-plan.md`.
   Correct and done.
2. **A per-section disposition table in the successor** — §2. Correct and done. All `auth-plan.md`
   provenance belongs here or in §5.3's fold paragraph, and nowhere else.
3. **`docs/reviews/<doc>/`** — the review record already exists and is already linked from the header.
   Every "revision 1 claimed X; it does not" sentence is *already written down there*, by the people it
   is addressed to. Restating it in the plan duplicates a durable artifact.
4. **`docs/decisions/NNNN-*.md`** for decisions that outlive the plan. §6's payload line,
   `PurgeQueue`→operator, and the three-name role vocabulary are decisions, not plan steps — §13 Q1/Q2
   say as much. A `0003-http-role-line.md` matching 0001/0002 would give the sign-off reader a single
   page to sign and would remove the justification prose from §6 entirely.

What has **no** home in this repo, and needs none: a change-log against an unimplemented draft. Git
holds it. If the author wants one for the reviewer, it belongs in the merge-request description or, at
most, a `## Appendix: changes in revision 2` after §13, where an implementer can skip it. Note the house
does have one precedent for in-body retrospective — `http-port-prerequisites.md:30` ("2.1 cost more than
this document estimated, in a way worth recording") — but it is attached to *implemented* work and
records a cost estimate, not a rebuttal.

---

## 2. Remedies answered rhetorically rather than substantively

- **R8 — not closed.** Mechanical half done. Deletion half not done; replaced in kind.
- **R4 ("give the socket plane an owner, a document name and a real gate") — half rhetorical.** The
  document name and the gate are real and well placed (L19-20, L330, L348). The *owner* is not: L324
  says the three options are "for `docs/ws-authz-plan.md` to decide", and that document does not exist
  (the plan says so itself, in bold). A non-existent file is not an owner. Combined with front matter
  "Owner: unassigned", **nobody is named anywhere in this document for anything.** Same defect at L377
  ("the role line (§6) is signed off before then, not after" — agentless passive for the one decision
  the document says needs sign-off) and L376 ("Review discipline" as a mitigation, owned by no one).
  Revision 1's M6 made this exact point about the `queues.rs` handlers; L197 and L390 still state that
  verdict twice, still ownerless.
- **R7 ("keep the enum and *argue* it") — answered, and answered to the wrong reader.** §6's final
  paragraph (L273-277) is a real argument and concedes the right thing ("If the audit record were
  dropped the enum should go with it"). But its heading is "**Why 23 actions and not a `Role` column
  alone**" — the shape of a reply to R7, not of a section an implementer navigates. Re-point it at the
  design: "The `Action` enum exists for the audit record."
- **Revision 1 nits silently ignored.** N1 (L187 "The layer is the floor, never the ceiling" — flagged
  as a slogan, plain replacement supplied, kept anyway); N5 (L70 "unset refuses the start" — house
  phrasing "an unset value is a startup error" supplied from `0002:174`, not adopted); M5 (L206-207
  "verified by diffing both directions" — the exact unattributed passive flagged last time: verified by
  whom, when, against which commit?); M6 (ownerless verdict stated twice, above); M8 (the artifact/layer
  naming census — see M3; "chokepoint" still appears once, at L52, as the name of a superseded thing,
  and is still never connected to 0002 D9's "`authorize()` chokepoint" that a reader will grep for).

---

## 3. Blockers

**B1 — The §6 table abbreviates three path parameters, and the table *is* the lookup key. Lines
236-237.**
Rows 34-36 write `/queues/{tq}/pause`, `/queues/{tq}/resume`, `/queues/{tq}/workflow-order`; the
registrations are `{task_queue}` (`src/api/v1/mod.rs:45-49`). Rows 37-38 write `{id}` and `{id}/{aid}`;
the registrations are `{workflow_id}` and `{workflow_id}/{activity_id}` (`:52-57`). The whole of
revision 1's verified-correct property was that "every path string and parameter name matches
character-for-character", and §5.1 makes the string an exact-match lookup key: a transcribed `{tq}` is a
403 on three queue-control routes in production. **This is a regression revision 2 introduced, in the one
table that must be transcribed literally.** Either print the registrations verbatim or state in §6 that
the column is illustrative — and it cannot be illustrative, because §9's P1 criterion sweeps "all 38
rows".

**B2 — §6's opening sentence contradicts its own table. Lines 206-209.**
"38 routes, 23 actions. Routes 1–37 are the `.route()` registrations in `v1::router()`, verified by
diffing both directions. Route 15 is mandated by live `auth-plan.md` §13 and classified here so it is
not 403 on arrival." There are exactly 37 `.route()` calls (verified) and 38 numbered rows, and the
unbuilt one is **row 15**, which sits *inside* "1–37". So the sentence asserts that row 15 both is and
is not a registration. Correct form: "Every row but 15 is a `.route()` registration in `v1::router()`;
row 15 is mandated by live `auth-plan.md` §13 and classified here so it is not 403 on arrival." An
implementer diffing the table against the router will otherwise find an off-by-one and not know which
side is wrong. ("verified by diffing both directions" is also the unattributed passive from M5 — name
the commit.)

**B3 — Load-bearing axum behaviours are asserted without citation, in the document whose predecessor
died of exactly that. Lines 124, 146, 151, 318.**
Revision 2 cites the one axum fact it was caught on (`matched_path.rs:280-297`, with the asserted string
quoted — exemplary, and verified) and leaves the rest bare:
- L124 "`Router::layer` wraps only what was registered before the call" — verified against
  `axum-0.8.7/src/docs/routing/route_layer.md:4-7` and `path_router.rs:326-333`, and the repo carries
  the same warning at `src/auth/layer.rs:14`. None cited.
- L146 "axum dispatches `HEAD` to a `get` handler without rewriting the method" — `get_accepts_head`,
  `method_routing.rs:1385-1390`. Not cited. **This sentence is the sole justification for the
  `HEAD`→`Get` normalisation that P1's gate tests.**
- L151 "because it wraps the method router's 405 fallback" — `method_routing.rs:990`. Not cited.
- L318 "engine.io is served at `/socket.io`, registered outside the `/api` nest" and L318-320's three
  anonymous `*:subscribe` handlers — no citation at all; the facts are at `src/server.rs:245-262` and
  `src/ws.rs:499-514/:550/:625/:714`. **§8 is the section asking an operator to accept a risk, and it
  cites nothing.**

A reader cannot re-verify any of these without redoing the review's work. The house pattern the document
itself demonstrates at L96-98 — cite the file:line *and* quote the asserted value — should be applied to
all four.

**B4 — A claim the review explicitly listed for correction is restated uncorrected, and its citation was
removed. Lines 199-202.**
"`WorkflowHistoryMetadata::owner` is a `WorkerOwner { worker_id, instance_id }`". It is
`Option<WorkerOwner>` (`src/history_metadata.rs:35`, verified; also `:814`). The review's "Claims about
the code that need correcting" names this item verbatim, and revision 2 both kept the error and dropped
the line citation revision 1 had. The paragraph is the premise for "owner-scoped rules are unexpressible
at any price, under any engine" — the broadest claim in the document — so it is the last place to be
loose. The conclusion survives the fix; only the sentence is wrong.

**B5 — Review-narration, as above (R8).** Lines 6-9, 33, 38, 94-95, 99-101, 159-160, 239, 241, 250, 263,
306, 310-315, 324, 333-336, 340-342, 350, 353, 367. The heading at L310 and the paragraph at L311-315
are the acute cases; the heading is argument in a structural position and quotes the reviewer's
sentence.

---

## 4. Majors

**M1 — "Six `.uri(` values in `tests/http_routes.rs` gain the `/api` prefix" is wrong, and it is a P1
work item. Lines 116-117, 175.** There are **ten** `.uri(` sites carrying eleven `/v1/...` strings:
`:37`, `:64`, `:82`, `:103`, `:152` (`format!`), `:175` (a two-element array consumed at `:181`),
`:211`, `:239`, `:264` (`format!`), `:289` (`format!`). Six is the count of *bare string literals only*;
the four `format!`/variable cases need the prefix just as much, and one of them carries two paths. §5.4
repeats the number ("six URIs"). The review's own figure was nine. Cite the lines rather than a count,
or say "every `/v1/...` URI in `tests/http_routes.rs`".

**M2 — §5.2's first paragraph names the wrong function for its own mechanism, and buries the inference.
Lines 123-127.** The section specifies `route_layer`; the sentence that justifies the placement is about
`Router::layer`. Both have the registered-before-the-call property, but the paragraph never says so, so
a reader cannot tell whether the caveat transfers. Then: "so a layer applied *inside* `v1::router()`
would be escaped by the likely mistake" — the mistake escapes the layer, not the other way round. This
is a sentence an implementer reads twice and may resolve backwards. Suggested: "`route_layer` (like
`layer`) applies only to routes registered before the call
(`axum-0.8.7/src/docs/routing/route_layer.md:4-7`), and `v1::router()` appends new routes at the end
(`src/api/v1/mod.rs:13-71`) — so a route appended after a `.route_layer(...)` inside `v1::router()` would
be unprotected. Wrapping the completed nest cannot be bypassed that way."

**M3 — The layer this document creates has no name; the layer that already exists has four. Lines 68,
84, 123, 140, 174, 182, 186, 194, 209, 264, 318, 335, 346, 376, 379.** Referents in play: `AuthLayer`
(the shipped authentication layer, L68/264/318) and the new authorization layer. The new one is called
"this layer" (84, 140, 182, 209, 264), "the layer" (186, 194, 318, 346, 376, 379), "the `route_layer`"
(174, 346 — naming a thing by its axum constructor), and — once, at L335 — "**this middleware**", a
fourth word introduced in the one section where the referent is most easily confused with `AuthLayer`.
§5.4 creates `src/auth/authz.rs` but names no layer type. Give it a name once in §5.2 (`AuthzLayer`,
say), use it exclusively, and add the clause revision 1's M8 asked for tying it to 0002 D9's
"`authorize()` chokepoint".

**M4 — "**P1 is not behaviour-preserving**, as revision 1 claimed" inverts under the obvious reading.
Line 353.** The appositive attaches to the negated clause, so the sentence parses as "P1 is not
behaviour-preserving, which is what revision 1 said" — the opposite of the intended "revision 1 claimed
it was." Delete the clause (it is provenance anyway); the next sentence carries the whole content.

**M5 — Bare file links where a line is needed, on claims that decide something. Lines 135-137, 178-179,
194-195, 246, 300, 303, 364.**
- L135-137 CORS: "There are two today — `very_permissive()` then `permissive()` (`src/server.rs`)".
  They are at `:243` and `:260` (verified; the order and the "outer one emits `allow-origin: *`" claim
  are both right). A reader asked to collapse two layers needs the two lines.
- L178-179 `AppError::Forbidden` "already maps to `{"type":"Forbidden","message":"Forbidden"}`
  (`src/error/mod.rs`)" — variant at `:44`, mapping at `:131-135`.
- L194-195 cites `queues.rs:308` for a claim about **four** handlers; `:308` is `get_queues` alone
  (`pause_queue` is `:337`, and `get_queue` at `:319` *does* return `Result` — the counterexample the
  review flagged in revision 1's wider range). One line for four handlers invites the same off-by-one
  back.
- L246 "`RunningProperties<_>` … carries timing, worker ids and heartbeats and **no payload**
  (`src/worker_state.rs`)" — no line, and **this is the entire evidence for `ReadRunningWork` being a
  viewer read**, one of the four changes in the section the front matter says needs sign-off.
- L300 "`RoleMap` already drops provider groups that map to nothing" — uncited
  (`src/auth/mod.rs:158-166`).
- L303 "`RoleMap` maps provider groups to arbitrary strings; nothing checks that a target is one of
  these three" — uncited (`:134-153`).
- L364 "a provider may let the end user edit them (`src/auth/mod.rs`)" — fields are at `:62-63`.

**M6 — §7's startup check silently narrows to one of the two unvalidated inputs. Lines 302-306, 346.**
The heading and the criterion both say "role-map targets". `IMMORTAL_AUTH_DISABLED_ROLES` is the second
unvalidated source (`src/auth/config.rs:98`), and the review named both. Either widen the sentence or
state that the second is out of scope and why — as written, the narrowing is invisible, and §9's P2
rollback (L347) *depends* on `IMMORTAL_AUTH_DISABLED_ROLES=admin` parsing to a real `Role`.

**M7 — "tier 2" is used five times and never defined. Lines 75, 330, 348, 379, plus §8's premise.** Tier
1 is defined inline with a citation at L71 ("0002 D8: Redis only, `disabled` mode, every caller admin") —
exactly the fix blocker 33 asked for, and it works. Tier 2 gets no equivalent, in a document whose §8
exists to gate a tier-2 recommendation. One parenthetical at first use, cited to 0002 D8.

**M8 — Routes that do not exist are described in the present indicative. Lines 208-209.** "`/healthz`
and `/readyz` from live `auth-plan.md` §14 are root-level, outside this layer (§5.3)." Neither exists
(`grep healthz|readyz src/` → 0 hits; live `auth-plan.md` §2 says so), and §5.2's bullet states the
requirement that they *register* after all layers. So the document says in one place that they must be
registered a certain way and in another that they already are. Use the future/conditional at L208 and
point at §5.2, not §5.3 (§5.2 is where the health-route constraint lives).

**M9 — Aphorism density in §6 and §8 is high enough to blunt the real claims. Lines 187, 261, 266, 315,
322, 336.** Judged individually:
- L187 "The layer is the floor, never the ceiling." — **ornamental.** The sentence before it says it
  precisely. Revision 1 was given the plain replacement and kept the slogan.
- L261 "A privilege boundary that composes away is not a boundary." — **ornamental.** The preceding
  sentence is the argument; this is its applause line. The following sentence does real work ("It would
  become one if queued-work enumeration were restricted") and should be adjacent to the evidence.
- L261 "so the honest assignment is operator" — **ornamental and misframed.** "Honest" evaluates the
  authors, not the system. Use "so operator is the correct assignment".
- L266 "it is not a thing to maintain" — **ornamental and colloquial.** The paragraph is a delete anyway.
- L315 "That is candour used as a permission slip" — **ornamental**, and it is the reviewer's phrase.
- L322 "**So, plainly:** P1 and P2 restrict mutation. They do not restrict reading." — the two short
  sentences are the best writing in §8 and are **load-bearing**; "So, plainly:" is filler that implies
  the preceding text was not plain. Delete three words, keep the rest, keep the bold.
- L336 "a counter copied without being incremented has stopped being evidence" — **ornamental**,
  borrowed, and about a sibling document's hygiene.
- Load-bearing and keep: L294 "a second declarative surface that can drift from the enum is worse than
  none"; L275 "a log saying `operator` denied tells an operator nothing about what was attempted"; L276
  "the enum is ceremony".

Six ornamental aphorisms in 403 lines is not fatal on its own, but five of the six cluster in §§6 and 8
— the two sections asking a human to accept a risk — where a reader is entitled to evidence rather than
cadence.

**M10 — §9's P1 "Done when" cell is a checklist inside a table cell. Line 346.** Eight criteria, ~90
words, semicolon-separated, in one cell of a four-column table, on the single longest line in the
document. The criteria are good and specific (this is R5 delivered); the container is wrong. Move them
to a numbered list under the table so each can be cited ("P1.3 fails") and ticked. **The clearest
tables-vs-prose inversion in the document.**

**M11 — §2's and §4's table cells carry argument that should be prose. Lines 48, 52, 55, 84-85.** L52 is
a 55-word cell holding four separate dispositions of `auth-plan.md` §10. L84 is a ~70-word cell
containing a quotation, a concession, a premise correction and a cross-reference. A disposition table
should hold verdicts and pointers; the argument belongs under it. §4 in particular is the section the
feature-spec standard makes mandatory, and compressing five rejections into table cells costs it the
citations it should carry (none of the five rows cites anything except `auth-plan.md` §9.5 and 0002 D9).

---

## 5. Nits

- **N1 — §6's justification block bolds every paragraph's first sentence. Lines 239, 241, 249, 258, 263,
  268, 273.** Seven consecutive paragraphs, each opening with a bolded full sentence. When every topic
  sentence is bold, bold marks "paragraph start". Keep it on the two that matter (249, the sign-off
  decision; 268, the one-admin-action consequence) and strip the rest.
- **N2 — Bold census: 66 spans in 403 lines (0.164/line) against revision 1's 24 in 253 (0.095/line) —
  1.7× inflation.** About 33 are legitimate label work (front matter, the `**Does not exist.**` markers,
  §2's verdicts, §4's row names, `**Created:**`/`**Modified:**`, the P1/P2/P3 cells, §13's question
  lead-ins, §12's `**Tenant enforcement.**`). The rest mark claims. Four single-word bolds inside
  sentences are the same reviewer-facing jab revision 1 was told to drop: L99 `**0.8.7**`, L134
  `**after**`, L149 `**405**`, L340 `**not**`. L246 `**no payload**` and L220 `**admin**` are defensible.
- **N3 — "verified by diffing both directions" (L206) and "which have since been shown false" (L80) are
  agentless passives on verifiable claims.** Name the commit and the actor, or drop the verb.
- **N4 — "Verb" and "Method" both name the HTTP dimension.** `Verb` is the type (L144, L287-289);
  "Method, path" is §6's column header (L213); `verb` is an audit field (L361); prose uses "verb" (L140,
  L149, L369) and "method" (L146, L150) interchangeably, including "every method mismatch" (L151, L368)
  beside "a wrong verb answers 405" (L346). Pick: `Verb` for the type, "method" for the HTTP concept.
- **N5 — "route" / "row" / "registration" are three words for one thing in one paragraph.** L206 "38
  routes… Routes 1–37 are the `.route()` registrations"; L346 "a per-row `oneshot` sweep asserts all 38
  rows"; L375 "the per-row sweep". Coherent enough to follow, but it is what makes B2 hard to see.
- **N6 — "`Classification::Unauthenticated`" (L263) is a type name with no referent in this document.**
  §7 declares `Verb`, `Role`, `Action`, `CLASSIFICATION`; there is no `Classification`.
- **N7 — §3's title "Where this starts" is uninformative.** The section is the current state of the
  system; call it that. ("The mechanism", "What it cannot do", "The catalog", "The audit record" are all
  fine. "The socket plane — a precondition, not a disclosure" is argument, per B5.)
- **N8 — L241 is the only prose line over the house ~100-column wrap (104 chars).** Revision 1 had
  exactly one too, which suggests a reflow step that misses the last edit.
- **N9 — "85 tests pass." (L72) still carries no command.** Revision 1's M12 asked for the commit and
  the `RUSTFLAGS` invocation; the commit now appears two lines earlier (L66, `cffe301`) but the count
  still stands alone, and `0002` records 83 from the same command.
- **N10 — L18 asserts `http-port-prerequisites.md` is "Implemented" while that document's own status
  line still reads "all items implemented 2026-12-04, uncommitted."** True as of `cffe301`, but a reader
  who follows the link finds a contradiction. Either fix the sibling's banner or say "implemented and
  committed in `cffe301`".
- **N11 — L308 "Replacing this function is the whole of settling 0002 D9" overstates.** Goal 4 (L30-31)
  states it accurately; the §7 version promotes "the mechanism is replaceable" into "replacing it is all
  there is", which §7's own role-vocabulary and audit-record dependencies contradict.
- **N12 — L166 "is the obvious future upgrade" — "obvious" is a subjective judgment and the item has no
  owner.** "would restore the compile-time property; it is not P1" says the same thing and promises
  less.
- **N13 — Mixed orthography persists:** "recognise/recognised" (L144, L298, L299) and "behaviour"
  (L346, L353) against "authorize/authorization" throughout. House docs are mixed, so cosmetic — but
  revision 1 was asked to pick one within a document and did not.

---

## 6. Recorded so they are not "fixed"

- **Em-dash density is 37 in 403 lines (0.092/line)**, between revision 1's 0.08 and
  `http-port-prerequisites.md`'s 0.11. Within house. No action.
- **Numbered H3s (§5.1–§5.5) are delivered and citable** — R8's structural half, done, and the document
  cites them correctly throughout.
- **§12's scope-vocabulary paragraph (L383-387) is correct and exactly what the review asked for** —
  `tenant` named-and-unenforceable, `task_queue` real-and-unnamed, `namespace` reserved for Kubernetes,
  no fourth word introduced. Keep it; delete only the "Worth stating once, because…" lead-in.
- **§10 is now one audit-field list including `tenant`** — revision 1's B3 (three disagreeing lists) is
  closed. Do not re-split it.
- **§9's P2 denial list is arithmetically correct.** "routes 1–5, 8, 9, 10, 21, 22, 27–30, 33–38"
  matches exactly the non-viewer rows of §6. Checked row by row.
- **§6's action count is right:** 23 distinct actions over 38 numbered rows; `admin` holds exactly one
  (`DeleteWorkflowHistory`), as L268 claims.
- **The `Cargo.lock` two-axum claim (L98-99) is exact** — `0.7.9` and `0.8.7` both present.
- **`src/testing.rs:105` and the `/v1` vs `/api/v1` divergence (L103-107) are exactly as described** — a
  real latent defect, correctly identified as independent of authorization.
- **Front matter contract is the right contract** ("Status: proposed, unimplemented", a named audience,
  an admitted-missing owner) and §§5–7, §9–§10 honour it. §§4, 8 and the nineteen provenance passages do
  not, which is the whole of finding B5.

---

## 7. One-line summary

Revision 1 narrated its own candour; revision 2 narrates its own correction history in its reviewer's
vocabulary, including in a section heading — so **R8 is not closed**, even though its mechanical
requirements (numbered H3s, Goals/Alternatives/Risks sections, one audit-field list, front matter) all
are. Delete eight passages, compress ten, keep one; then fix the two things revision 2 newly broke in
the one table that must be literal — three abbreviated path parameters (`{tq}`, `{id}`, `{aid}`) and the
"Routes 1–37 are the registrations" sentence that contradicts its own 38 rows — and cite the three
remaining uncited axum behaviours the way L96-98 already cites the fourth.
