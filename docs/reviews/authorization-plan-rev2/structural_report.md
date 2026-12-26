# Structural Report — `docs/authorization-plan.md` revision 2

**Lens:** `egm-structural` (document architecture & cross-document integrity) ·
**Standard:** `feature-spec-standard.md`
**Target:** `docs/authorization-plan.md` (403 lines, revision 2) · **Verdict:** revise

Read in full: the target; `docs/reviews/authorization-plan/consolidated_review_report.md`;
`docs/auth-plan.md` (all 496 lines, all 18 sections); `docs/decisions/0001-worker-plane-identity.md`;
`docs/decisions/0002-deployment-tiers.md`; `docs/http-port-prerequisites.md` §§6–8; and for citation
checking `src/api/v1/mod.rs`, `src/api/mod.rs`, `src/server.rs:215-274`, `src/testing.rs:85-107`,
`src/api/v1/queues.rs`, `src/api/v1/run.rs`, `src/error/mod.rs`, `src/history_metadata.rs:136-147`,
`src/worker_state.rs:53-79`, `src/auth/mod.rs`, `src/auth/config.rs`, `tests/http_routes.rs`,
`immortal-lib/proto/immortal.proto`.

---

## Part 1 — Verdict on R1–R8

| | Verdict | Where |
|---|---|---|
| **R1** settle the key | **Answered in prose, broken in the artifact** | §5.1 is correct and complete; §6's table corrupts three parameter names (B1) and §5.1/§5.4 understate the edit (M7) |
| **R2** rule 1's three defects | **Answered** | §5.2 placement + §5.3 rules 1–3, HEAD normalisation, OPTIONS recorded, the "added anywhere" claim withdrawn with its real boundary |
| **R3** compile + role vocabulary | **Answered** | §5.3 `Copy` `Verb` with the drop-glue reason; §7 `Role`+`Ord`, `effective_role` = max, `None` denied, `validate_role_names`, `permits`/`required_role` reconciled; §5.4 file list, module declaration site, `AppError::Forbidden` (verified `src/error/mod.rs:44`, body exact) |
| **R4** §8 a precondition | **Partially** | "Safe to document" deleted, third option listed, gate relocated to 0002 D8, "restrict mutation, not reading" stated — but the owner is a nonexistent document with no author (M14) and the D7 bookkeeping self-contradicts (M9–M11) |
| **R5** redraw the phases | **Mostly answered** | Merge ✓, P4 cut ✓, Rollback column ✓, sweep + role-map validation ✓, gate wording ✓; P2's rollback cell is wrong (M8) and the sweep criterion is unsatisfiable (B2) |
| **R6** close the supersession | **Partially — not closed, and it is principally mine** | 18 rows present and the numbering/titles are right; banner, 0002 header and prerequisites §8 all landed; document now reachable. But four "Live" rows contradict the plan (B3–B5), two partial rows are unactionable (M1–M2), one row contradicts §6 (B6), one pointer is misdirected (M4), two upstream documents still carry voided text (M15) |
| **R7** granularity + catalog | **Answered on decisions, open on the structure** | Catalog corrections are real and verified; the enum is now argued (§6 tail); the macro alternative is still absent from §4 (M16) and one justification names the wrong action (M18) |
| **R8** prose | **Partially** | Goals/Alternatives/Risks exist, H3s numbered, one field list, front matter complete, scope sentence added, bare `§9.1` gone. Self-narration became review-narration at a higher rate (Part 4), a new `§7`→`§10` misdirection appeared (M12), no Problem Statement (M17), duplication fell from three homes to two (Part 4) |

**Closed outright: R2, R3.** Everything else is partial, and **R6 — the remedy this lens owns — is the
least closed of the eight.**

---

## Part 2 — Blockers

### B1 · The lookup keys are wrong again, in a new way
**Scope: §6, table rows 34–36 and 37–38 (lines 236–237).**

The table is the literal `CLASSIFICATION` key, and three rows do not spell the route template axum
produces:

- Row 33 writes `/queues/{task_queue}` (correct), but rows 34, 35, 36 write `{tq}`. The registrations
  are `{task_queue}` (`src/api/v1/mod.rs:45`, `:46`, `:48`).
- Row 37 writes `DELETE /queued-workflows/{id}`; the registration is `/queued-workflows/{workflow_id}`
  (`:52`).
- Row 38 writes `DELETE /queued-activities/{id}/{aid}`; the registration is
  `/queued-activities/{workflow_id}/{activity_id}` (`:56`).

Six of the 38 keys therefore match nothing, and under §5.3 rule 1 each is a 403 with an `error`-level
audit record. The consolidated review's "Verified correct — do not re-litigate" section recorded that
revision 1's table matched **every path string and parameter name character-for-character**, naming
`{workflow_id}` and `{activity_id}` explicitly. Revision 2 fixed the prefix and broke the parameters —
the same failure class R1 exists to kill, reintroduced in the one artifact the review told it to carry
over intact. The same table also spells one parameter two ways (`{task_queue}` in rows 31–33, `{tq}`
in 34–36), so the defect is visible from inside the table.

### B2 · Route 15 is classified but never created, and P1's gate cannot pass
**Scope: §6 line 208, §5.4 lines 170–176, §9 P1 "Done when" (line 346).**

`GET /api/v1/auth/metrics` does not exist in `v1::router()`. §6 classifies it as route 15; §5.4's
Created/Modified lists do not include registering it or writing its handler (`src/api/v1/mod.rs` is
not even in the Modified list); and §9 P1's criterion is "a per-row `oneshot` sweep asserts all 38
rows, each as a permitted role and as a role one step below". An unregistered path answers **404**,
not 403 and not 200, so the sweep cannot assert row 15 either way and P1's gate is unsatisfiable as
written. Either the route is created in P1 (and §5.4 must say so) or it is removed from the table and
§2 row 13's `/auth/metrics` obligation is restated as a deferred item. Note also that the table has
**23 distinct actions** covering 38 routes, so "all 38 rows" is loose about what is being swept.

### B3 · §2 row 15 is false: live `auth-plan.md` §15 mandates tests for four mechanisms this plan deletes
**Scope: §2 row 15 (line 57).**

"Live; §9 extends it" — checked bullet by bullet (`auth-plan.md:426-442`). Five of its eight bullets
contradict revision 2:
- "**Chokepoint:** a route whose handler omits `authorize` must return 500, not 2xx" — §2 row 10 says
  the chokepoint "is replaced"; there is no `AuthzPending` marker in revision 2.
- "**Structural:** every `ROUTES` entry has an action or an explicit `Unauthenticated` marker" —
  `ROUTES` is abandoned (§5.3) and `Unauthenticated` is deleted (§6).
- "**Policy:** a (role, action, resource) matrix against the shipped policies. Plus the §9.4 tests" —
  Cedar-only; §9 is superseded entirely.
- "**Integration:** one request per §9.2 row" — §9.2 is superseded.
- The "**Harness note**" about `AppState` needing live Redis and a kubeconfig is resolved by
  `http-port-prerequisites.md` 2.1, which that document's §8 table itself records as an amendment.

A reader following row 15 writes a chokepoint test for a mechanism that does not exist. This is the
precise failure revision 1 was blocked for, reproduced in a new row.

### B4 · §2 rows 1 and 4 bless text that pre-rejects this plan's mechanism
**Scope: §2 rows 1 and 4 (lines 43, 46).**

Revision 1 was blocked because live §6 pre-rejected the mechanism. Revision 2 supersedes §6 and then
repeats the error one row up and three rows down:
- Live §1 "Purpose" (`auth-plan.md:18-23`): "*authorization asks **Cedar** whether that caller may
  perform this action on this resource*." Marked **Live**. That is the mechanism and the resource
  model §5–§7 replace.
- Live §4 "Goals" (`:55-63`), marked "Live; §1 above extends it" — **extends**, not replaces. Its
  goals include "*Express all access rules as **Cedar policy** validated against a schema, **not as
  Rust conditionals***" (revision 2 is exactly Rust conditionals), "*Make an unprotected route
  impossible to add: **structurally, not by convention***" (§5.3 abandons the fold and §11 row 2
  concedes "review discipline"), and "*Add under 100 µs of fixed cost per request, **measured**
  rather than asserted*" (no measurement anywhere in revision 2). Three of seven goals are live and
  contradicted.

### B5 · §2 row 5's claim that §5's socket-plane prohibition "is honoured" does not survive reading §5
**Scope: §2 row 5 (line 47).**

`auth-plan.md:84-88`: "*Socket.IO per-event authorization. **The upgrade is authenticated (§10)** and
connect requires a coarse `UseEventStream`, but individual subscriptions are not authorized.*" §8 of
revision 2 states the opposite in bold — the plane passes through neither `AuthLayer` nor this layer
and the three `*:subscribe` handlers are anonymous. Marking §5 "Live" leaves a live assertion that the
hole §8 calls a precondition is already closed, and leaves the dead action `UseEventStream` live by
implication (it is a row of superseded §9.2).

Separately, the ordering constraint row 5 claims to honour — "*queue-scoped policy must not be enabled
until `ws-authz-plan.md` lands*" — is honoured only by exporting queue scoping to
`docs/queue-scoping-plan.md` (§9); neither §9 nor §12 states that the gate travels with the scope, and
the receiving document does not exist, so **the constraint is now unowned**.

### B6 · §2 row 14 and §6 line 209 contradict each other
**Scope: §2 row 14 (line 56) vs §6 lines 208-209.**

Row 14 marks §14 "**Superseded**". §6 then writes: "`/healthz` and `/readyz` from **live**
`auth-plan.md` §14 are root-level, outside this layer." One sentence of §6 depends on §14 being live;
the disposition table says it is dead. A reader cannot tell whether the two health routes are still
mandated. (§14 also carries the "Already applied on sign-off of decision 0001" paragraph — a record of
edits actually made to `model.conf`, `README.md` and `mtls-plan.md` — which a wholesale "Superseded"
voids without intending to.)

---

## Part 3 — Majors

**M1 · §2 row 12 is not precise enough to act on, and leaves two dead env vars live.** §2 row 12 (54).
"Live except its policy-directory and `ValidationMode` half, **superseded**". The string
`ValidationMode` does not appear anywhere in `auth-plan.md` §12 — it is §9.5's term (`:279`). §12's
actually-dead content is `IMMORTAL_POLICY_DIR`, `IMMORTAL_AUTHZ_AUDIT`, `IMMORTAL_POLICY_BYPASS`
(`:359-360`), the whole break-glass paragraph (`:365-368`), and two of the four startup-refusal
clauses ("the policy set fails schema validation", "the §9.4 `forbid` pass fails", `:370-372`).
Deduplicated blocker 25 named all three variables; row 12 names one of them, by a paraphrase, plus a
term from a different section. A half-superseded section is only useful if a reader can tell which
half; here they cannot, and `IMMORTAL_POLICY_BYPASS` — a break-glass for an engine that no longer
exists — remains Live.

**M2 · §2 row 13 leaves §13's audit default live, contradicting §10.** §2 row 13 (55) vs §10 (359).
Row 13: "Live for the metrics shape and audit target; superseded where it names Cedar policy ids."
§13 also reads "*`denials` (**the default**) records denials and allowed mutations; `all` adds allowed
reads*" (`auth-plan.md:386`). §10 reads "**One record per decision**". Blocker 25 flagged exactly "a
contradicting audit default"; row 13's carve-out is scoped to policy ids and does not reach it.

**M3 · §10 silently drops a field it claims to reconcile.** §10 (360–366). §10 says "Fields,
**reconciling live `auth-plan.md` §13**", then explicitly disposes of `resource` and `policy ids`.
§13's list is `subject, issuer, tenant, kind, roles, action, resource, source, policy ids, outcome`.
`source` is dropped with no mention; `verb` and `matched_path` are added with no mention. If `source`
is gone because there is one source, say so — the sentence claims completeness it does not have.

**M4 · §2 row 10's pointer is misdirected, and one live paragraph of §10 is voided without
disposition.** §2 row 10 (52). "Constraint 1 (cover `/socket.io/*`) is contradicted by **§5.2**" —
§5.2 (lines 121–140) says nothing whatever about `/socket.io`. The contradicting section is §8.
Blocker 26 named "§3 and §8". Separately, §10's "**Browser credential delivery**" paragraph
(`auth-plan.md:297-300`) — the UI sends the token as a header, the handshake `auth` payload is
unsupported, pure-WebSocket clients are unsupported — is live-relevant to §8's option 1 and is voided
by "superseded wholesale" without appearing in the row's enumeration.

**M5 · §2 row 17 "Live, reduced" names no reduction.** §2 row 17 (59). §17 has six items. Item 3
("where does the policy directory come from") is dead with Cedar. Item 1's "gates phases 3–6" points
into superseded §16. Item 6 is D7, which §8 relocates. "Reduced — D1 is reopened by 0002 D9" is also
confusing on its face: §17 contains no D1, and D1 is a decision in `0001`, not a §17 item. The row
tells a reader that §17 shrank without telling them by how much.

**M6 · §6's numbering statement contradicts its own table.** §6 (206–208). "Routes 1–37 are the
`.route()` registrations in `v1::router()`" — I counted the registrations: exactly **37**
(`src/api/v1/mod.rs:16-70`), so the count is right. But in the table, **number 15 is
`GET /auth/metrics`**, the route that does not exist, and number 38 is
`DELETE /queued-activities/...`, which does. The true statement is "1–38 except 15". As written the
two sentences cannot both be true.

**M7 · The `tests/http_routes.rs` edit is understated by a factor of ~2, in two places.** §5.1 (116),
§5.4 (175). "Six `.uri(` values ... gain the `/api` prefix" and "(six URIs)". Actual: **ten** `.uri(`
call sites carrying a `/v1/` path (lines 37, 64, 82, 103, 152, 181, 211, 239, 263, 288), containing
**eleven** `/v1/` string literals (line 175 is a two-element array), plus a twelfth occurrence in the
doc comment at line 54 that will read falsely after the change. The review said "nine"; revision 2
lowered it rather than counting. This is the only place the document quantifies the critical-path
edit.

**M8 · P2's rollback does not roll anything back.** §9, P2 row (347). "Set
`IMMORTAL_AUTH_DISABLED_ROLES=admin` and tier 1 behaviour returns." `VAR_DISABLED_ROLES` is read
**only** inside the `Disabled` arm of the mode match (`src/auth/config.rs:98`); P2 runs in `oidc`
mode, where the variable is inert. The rollback is `IMMORTAL_AUTH_MODE=disabled` **plus**
`IMMORTAL_AUTH_DISABLED_ROLES=admin`. R5 asked for the Rollback column to be restored; one of its
three cells does not work.

**M9 · "D7 is removed from the phase table" is false against the phase table.** §8 (333) vs §9 P3
(348) and front matter (16). §8: "**D7 is removed from the phase table and not rescheduled here.**"
§9 P3's Done-when cell: "Gate on 0002 D8's tier-2 recommendation, **with D7**." The front-matter
register says a third thing: "**D7 is a gate on §9, not a phase of it**". Three statements, one of
which denies the other two.

**M10 · §9 P3's gate inverts the dependency §8 establishes.** §9 P3 (348). §8 says the tier-2 gate
*moves to* 0002 D8 and is conditioned on the socket plane. P3's cell reads as P3 being gated *on* D8's
recommendation. 0002 D8 (`:77-83`) has it the right way round: the recommendation waits on P2 **and**
the socket plane **and** D7. As compressed in P3 the arrow points backwards and the phase appears to
wait on the thing that waits on it.

**M11 · §8 and 0002 D8 state different gate conditions.** §8 (330) vs `0002:77-83`. §8: "conditioned
on *both* the socket plane and 0001 D7" — two conditions, emphasised with "both". D8 lists three: the
layer shipped through P2, the socket plane closed, and D7 answered. The plan omits its own P2 from the
gate it says it moved.

**M12 · A new cross-reference misdirection of exactly the class R8 asked to fix.** §6 (275). "It earns
its place as the audit record's action name (**§7**)". The audit record is **§10**; §7 is the decision
function. R8's instruction was "fix the `§7`→`§8` pointer and the bare `§9.1`" — both of those are
fixed, and a new one of identical form has been introduced in the paragraph justifying the 23-action
enum. Every other §-pointer in the document resolves; I checked all of them, plus the D-numbers into
0001 and 0002 and all nine relative markdown links (all targets exist at the stated relative paths).

**M13 · The document's two named audiences are not both served.** Front matter (4), §6 (249), §13. The
Audience line promises "whoever signs off **the role line in §6**". §6 line 249 calls it "**A payload
line** is drawn, and it is the one decision in this document needing sign-off"; §11 risk row 3 calls
it "the role line (§6)" again. Three names for one artifact. Worse, **the sign-off decision is not in
§13 "Open questions"** — §13 lists `ReadWorkflowLogs`, the one-admin-action question and CORS, none of
which is the payload line. A signer-off arriving at the document has to read §5.1–§5.5 and a 25-row
table to reach line 249, and the section that looks like the decision register does not contain the
decision. If the Audience line is meant seriously, the payload line belongs in §13 as Q0 or in a
two-line "What needs a signature" block in the front matter.

**M14 · The companion register launders two obligations rather than discharging them.** Front matter
(19–20). `docs/ws-authz-plan.md` — "**Does not exist.** Owns the socket plane (§8). A precondition,
not a follow-up." `docs/queue-scoping-plan.md` — "**Does not exist.** Owns identity-derived queue
scoping, moved out of this plan (§9)." Neither has an author, and this document's own Owner is
"unassigned". The register is an improvement on revision 1 (the reader at least learns the documents
are absent), but **the dependency graph now closes on nothing**: 0002 D8's tier-2 gate waits on "the
socket plane is closed (that plan's §8)" → §8 waits on `ws-authz-plan.md` → nobody. Naming a document
is not assigning work. The plan should say who writes each, or state plainly that the tier-2
recommendation is blocked on unassigned work. The same hole swallows `auth-plan.md` §5's queue-scoping
prohibition (B5).

**M15 · Two upstream documents still carry text this plan voids, and the register calls them
companions.** `0002:100-101`, `http-port-prerequisites.md:481-486`.
- 0002 D9's parked note lists "*the `Action` catalog, **the route fold**, the `authorize()`
  chokepoint, the audit record*" as the engine-independent work. Revision 2 abandons the fold (§5.3)
  and replaces the chokepoint (§2 row 10). RC5 flagged this exact sentence; no amendment landed and §2
  does not dispose of it.
- `http-port-prerequisites.md` §6 still justifies leaving the four run-route aliases alone *because*
  "`auth-plan.md` §10 builds the router by folding `const ROUTES`, where a route cannot exist without
  a classification, so an alias cannot be left unprotected by construction". With the fold gone, that
  justification is void. The outcome is fine — §6 rows 1–4 classify all four aliases — but the stale
  reasoning now points at a guarantee §5.3 explicitly disclaims, and the new §8 paragraph
  (`:527-539`) does not retract it.

Also: 0001 D1 still reads "The engine question is closed" (`:32`) while the register asserts "D1
reopened by 0002 D9"; `http-port-prerequisites.md:532` says the same thing, so the plan is consistent
with one companion and not the other.

**M16 · §4 omits the one alternative the review called structurally superior.** §4 (77–88). Five rows,
all of them rebuttals of `auth-plan.md` §6's five rows. The macro co-location that makes drift a
syntax error — raised as RC6's "structural fix the plan declares impossible", and which §5.3 itself
calls "the obvious future upgrade" (165) — appears nowhere in §4. The feature-spec standard's
Alternatives Rule asks for proof that *other viable designs* were considered and rejected for
documented reasons; §4 as built proves only that the predecessor's rejections of *this* design were
wrong. An alternatives section that inherits its row set from the document it supersedes, and omits
the alternative the author concedes is better, is present but not substantive on the one option that
matters.

**M17 · No Problem Statement, and the section it delegates to is self-contradicting.** §3, and §2 rows
1 and 3. The standard requires the business or user problem. §3 "Where this starts" is a
state-of-the-world section ("Authentication shipped in `cffe301`... 85 tests pass"), not a problem
statement. The threat model lives in live `auth-plan.md` §3 (row 3, correctly Live), but §1 Purpose of
the same document — also marked Live (B4) — describes a different mechanism, so a fresh reader sent
upstream for motivation reads the superseded design as current. One paragraph at the top of §3 stating
the problem in this plan's own terms (authenticated callers currently reach every destructive route)
would close it; the material is already in §3 line 74 and needs only to be framed as the problem
rather than the status.

**M18 · The `PurgeQueue` demotion names the wrong action.** §6 (258–261). "an operator holding
`CancelQueued` and **`ReadQueuedWork`** can cancel every queued item individually". `ReadQueuedWork`
covers `/workflow-queue` and `/activity-queue` (global listings). The per-queue ids a
purge-by-iteration needs come from `GET /queues/{task_queue}` → `ReadQueues` → **viewer**
(`TaskQueueDetail.workflows/.activities` carry `workflow_id` and `activity_id`,
`src/api/v1/queues.rs:44-79`). The conclusion survives and is in fact stronger than stated, but the
sentence is the stated reason for demoting a privilege boundary that §13 Q2 asks a reader to accept,
and it cites the wrong enumeration source.

**M19 · `app_router` does not reproduce production composition, so "compose identically" overstates.**
§5.1 (103–116). The snippet is `Router::new().nest("/api", router_with_auth(auth))`. Production at
`src/server.rs:255-268` additionally applies `CorsLayer::very_permissive()`, a `ServiceBuilder` with
`CorsLayer::permissive()` and the SocketIo layer, and `.with_state(...)`. None of those affects
`MatchedPath`, so the key argument holds — but the document's own premise is "**The harness and
production must compose identically, or the key is untestable**", and after P1 they still will not.
Either narrow the sentence to the path prefix (which is all the mechanism keys on) or say what
`app_router` does and does not include; as written §5.2's CORS bullets describe layers no test can
reach.

**M20 · P1's sweep criterion is undefined for roughly half the table.** §9 P1 (346). "each as a
permitted role and as **a role one step below**". There is no role below `viewer`, and 18 of the 23
table rows are viewer rows. Under §7 the thing below `viewer` is `effective_role() == None`, which is
denied for every action — that is a legitimate fixture, but the criterion does not say so, and "one
step below" reads as a `Role` value. Name the three fixtures (admin, operator, viewer) plus the
no-recognised-role case.

---

## Part 4 — The provenance question (R8), judged

**Severity: Major. Scope: front matter ¶2; §1 line 33; §2 line 38; §5.1 lines 94–101; §5.3 lines
158–160; §6 lines 239, 250, 263–266; §7 line 306; §8 lines 311–315, 324, 333–336; §9 lines 340–342,
350, 353–355; §10 lines 367–369.**

R8 asked for self-narrating passages to be deleted. They were — and replaced. Revision 1 carried six
self-narrating passages in 253 lines (~2.4 per 100). Revision 2 carries **fourteen passages containing
seventeen explicit references to "revision 1" or "revision 2"** across 403 lines (~3.5 per 100). The
genre changed from self-praise to review-narration; the density went up by about half. **The document
now argues with its own review in its body.**

I applied the deletion test to each. Three earn their place:

- **§5.1's withdrawal of the two open questions.** A reader who saw the earlier draft, or 0002, needs
  to know those questions are closed rather than unmentioned. Keep — but it can be one clause, not two
  sentences plus a parenthetical about `Cargo.lock`.
- **§5.3's "the route fold is abandoned."** This is supersession, not provenance: live text and 0002
  D9 both mandate the fold (M15). Required.
- **§7's "`RoleMap` claimed ... it does not."** A correction about *code*, which an implementer will
  otherwise re-derive. Keep — though it reads better without the attribution: "nothing checks that a
  target is one of these three" already says it.

Eleven do not survive the test. Deleting them loses nothing an implementer needs:

- Front matter ¶2 ("which returned *revise* on all seven rubrics") — a reader implementing P1 does not
  need the rubric count. The first sentence can stop at the review link.
- §1 line 33 "Goal 3 is weaker than revision 1 claimed" — §5.3 states the boundary; the comparative is
  noise.
- §2 line 38 "Revision 1 listed sections informally and left 13 of 18 unclassified" — the table is its
  own evidence.
- §6 line 239 "**Four changes from revision 1, three of them corrections**" — a header that counts
  edits rather than naming content, and it governs six paragraphs, not four.
- §6's `Classification::Unauthenticated` paragraph (263–266) is the clearest case: it deletes a
  variant that was never in the code, from a table it was never in, in a document nobody implemented.
  A reader who never saw revision 1 learns only that something they never heard of is gone. Delete
  entirely; §12 can carry "no unauthenticated routes under `/api/v1`" in one bullet if the invariant
  is worth stating.
- §8 ¶1 (311–315) — "*That is candour used as a permission slip*" — is the review's sentence, quoted
  back. §8's job is to state the hole, the consequence and the gate; the first four lines litigate a
  draft nobody will read.
- §8 line 324 "the third was omitted from revision 1 and is the cheapest" — "and is the cheapest" is
  the whole content.
- §8 lines 335–336 "a counter copied without being incremented has stopped being evidence" — a remark
  about document hygiene inside a deployment gate.
- §9 lines 340–342, 350, 353–355 and §10's 367–369 — four more. §9's "P1 and P2 are merged where
  revision 1 split them" matters only as the *reason* (rule 1 is unrecoverable without the record),
  which the same sentence already gives; the clause before the colon is deletable.

**Would a reader who never saw revision 1 be helped, confused, or delayed?** Delayed, mostly, and in
three places confused: §8 ¶1 describes a claim ("P3 was what makes tier 2 safe to document") that does
not exist in the document being read, so the reader hunts for it; §9's "as revision 1 claimed" does the
same for "behaviour-preserving"; §6's `Unauthenticated` paragraph describes an enum variant that
appears nowhere in §7's code block. A plan should be readable without its predecessor open beside it,
and in those three places it is not.

**Is there a correct home for provenance that is not the body of a plan?** Yes, and this repo already
uses it twice. `auth-plan.md` carries its disposition in a banner above §1, not in its sections. `0001`
carries "Edits applied on sign-off" and "Held, not applied" as closing sections. The pattern here is
one closing section — "§14 What changed from revision 1" — holding the fourteen passages as a numbered
list keyed to R1–R8, leaving the body to instruct. That also makes the next review's job mechanical
instead of archaeological, and it costs the body roughly 25 lines.

### Two more structure findings in the same family

- **§8 is two documents stapled together. Major. §8 (310–336).** After the provenance paragraph, §8
  holds: the factual hole (good, and the plan's own headline qualification), the three options, the
  tier-2 gate relocation, and the D7 disposal. The **three options belong in `ws-authz-plan.md`** — §8
  itself says they are "for `docs/ws-authz-plan.md` to decide", so the document enumerates choices it
  has just disclaimed the right to make. Given §9 P3 defers the whole plane, §8's defensible residue
  is about eight lines: the hole, "P1 and P2 restrict mutation, not reading", the pointer to 0002 D8's
  gate, and the owner. Everything else is either the other document's or a decision log's.
- **§6's prose tail is 39 lines and two of its six paragraphs are in the wrong home. Major. §6
  (239–277).** The `ReadQueueDepth` split, the payload line and the `PurgeQueue` demotion are
  decisions with consequences and belong where they are (the payload line is the document's one
  sign-off item, M13). The `Unauthenticated` paragraph should be deleted. "**Why 23 actions and not a
  `Role` column alone**" is an alternatives argument answering R7's "keep the enum and *argue* it" — it
  belongs in §4, where a reader looking for design trade-offs will find it, not appended to a catalog.
  And "**Consequence worth stating: `admin` now holds exactly one action**" is duplicated
  verbatim-in-substance at §13 Q2.
- **Duplication fell from three homes to two, not one. Nit. §5.5, §12, §13.** §12 now *points* at §5.5
  twice instead of restating it — a real improvement, and R8's triplication complaint is half closed.
  But all three of §13's open questions are restatements: Q1 of §6's "soft spot" paragraph, Q2 of §6's
  "Consequence worth stating", Q3 of §5.2's CORS bullet. If §13 is the register a decision-maker reads,
  the §6/§5.2 copies should shrink to pointers, not the reverse.

---

## Part 5 — Load-bearing claims checkable structurally

**Verified correct:**
- 37 `.route()` registrations in `v1::router()` (`src/api/v1/mod.rs:16-70`) — the count behind "38
  routes" is right.
- 23 distinct actions in §6's Action column — counted, exactly 23.
- §9 P2's denial list "1–5, 8, 9, 10, 21, 22, 27–30, 33–38" matches §6's operator/admin rows
  **exactly**, in both directions. This one is clean.
- Route 15 is genuinely mandated by `auth-plan.md` §13 (`:378`, `GET /api/v1/auth/metrics`) — §2 row
  13 and §6 agree on this, correctly.
- `admin` holds exactly one action in §6's table (`DeleteWorkflowHistory`, row 8). True as printed.
- `AppError::Forbidden` exists at `src/error/mod.rs:44` and maps to
  `{"type":"Forbidden","message":"Forbidden"}` at `:131-135`. Exact.
- `get_opt` fabricates `task_queue = "default"` at **exactly** `src/history_metadata.rs:142`. Exact.
- The four bare-`Json` handlers are exactly `get_queues` (`queues.rs:308`), `pause_queue` (`:337`),
  `resume_queue` (`:349`), `purge_queue` (`:361`); `get_queue` and `reorder_queue_workflows` do return
  `Result`, so the handler set named in §5.5 is right and the over-wide range the review flagged is
  fixed.
- `run.rs` lines 12–16 do carry the "deliberately not logged at any level" rationale; the `:13` anchor
  lands inside it.
- `ClientStartWorkflowOptionsV1` at `immortal.proto:195` with `input` at `:198`;
  `RequestStartActivityOptionsV1` at `:210` with `activity_input` at `:213`. Both exact.
- `RunningProperties<T>` carries no payload — `start`, `timeout`, `kill_state`, heartbeat/duration,
  worker ids, and `additional_properties: T` where T is `CallProperties`/`ActivityProperties`, neither
  of which carries input (`src/worker_state.rs:53-79`). §6's "and **no payload**" is correct, so
  `ReadRunningWork` as viewer is sound.
- §12's two-scope-words paragraph matches the review's "Note on scope vocabulary" precisely: `tenant`
  named and unenforceable, `task_queue` real and unnamed in identity, `namespace` reserved for
  Kubernetes, no fourth word added. Closed.
- `auth-plan.md` has exactly 18 numbered sections and every number/title in §2's table matches the
  real headings (rows 5 and 17 abbreviate "Non-goals for the first version" and "Decisions to confirm
  before implementation"; harmless).
- Cross-document edits all landed: `auth-plan.md:3-10` banner (and its supersession set — §9, §10,
  §14, §16, §18 wholesale plus §6 and the Cedar halves of §12/§13 — agrees with §2's table, except
  that it does not mention §17's reduction); `0002:9-10` "Decides for" now names
  `docs/authorization-plan.md`; `0002:77-83` gate bullet; `http-port-prerequisites.md:527-539`. **The
  document is reachable**: four inbound links from three non-review documents, against revision 1's
  zero.

**Flagged, not checkable from the repo:** `axum-0.8.7/src/extract/matched_path.rs:280-297` and the
test name `can_extract_nested_matched_path_in_middleware_on_nested_router` — axum is not vendored
here. Other rubrics verified it independently; note only that it is the sole source citation in the
document that is not a relative markdown link a reader can click (as is
`immortal-lib/proto/immortal.proto:195` in §6), against a house style the rest of the document follows.

---

## Part 6 — Nits

1. **Register path roots are inconsistent.** Rows 1–4 use bare docs-relative names; rows 5–6 use
   `docs/ws-authz-plan.md`, `docs/queue-scoping-plan.md`. All six sit in the same directory.
   (Correctly *not* linked, since those two do not exist — that part is right.)
2. **"tier 2" is never defined inline.** §3 parenthesises tier 1 ("0002 D8: Redis only, `disabled`
   mode, every caller admin") — which closes deduplicated blocker 33, including its wrong D9 pointer —
   but tier 2 appears five times undefined. One parenthetical at §3 line 75 would match.
3. **The register says `http-port-prerequisites.md` is "Implemented"; that document's own status line
   says "all items implemented 2026-12-04, **uncommitted**"** (`:3`). `cffe301` is committed, so the
   stale line is upstream's, but a reader checking the dependency finds the two documents disagreeing.
4. **D7's counter.** §8 says "Four plans have now asked it" (correct). `0001:222` still says "Three
   plans" and `auth-plan.md:478` still says "Three separate plans". Not this document's edit to make,
   but the register claims these as companions.
5. **`IMMORTAL_AUTH_ROLE_MAP` target validation** is P1-critical here (§7, §9 P1) and is listed as
   "**Tier 3** work that does not exist" in `0002:204-206`. Someone reading 0002 to plan tier work
   will not know it moved.
6. **Heading hierarchy, formatting and tables are clean.** H1 → H2 §1–§13 with no gaps or skips, H3s
   numbered 5.1–5.5 and therefore citable (R8 closed on this point), all seven tables well-formed with
   matching column counts, both fenced code blocks closed and language-tagged, bullets consistent. The
   empty first header cell in §9's phase table matches 0002 D8's house pattern. No formatting defects
   found.

---

## Bottom line

Revision 2 is a substantially better document than revision 1 and closes R2 and R3 cleanly. **R6 — the
remedy this lens owns — is not closed.** The table is complete in row count and correct in numbering,
but completeness was achieved partly by marking contested sections "Live": §1, §4, §5 and §15 all
carry text that contradicts this plan, two partial dispositions (§12, §13) do not let a reader tell
which half is dead, one row contradicts §6 about §14, and two companion documents still carry text
this plan voids. **R8 is half closed**: the required sections exist and are mostly substantive, the
H3s are numbered, the field lists collapsed — but self-narration was replaced by review-narration at a
higher rate, and a new §-pointer misdirection appeared in the paragraph doing it.

The most dangerous single finding is **B1**: the one artifact the review certified as character-exact
was edited and is now wrong in six of its 38 keys, in a fail-closed mechanism. **B2** means P1's gate
cannot pass as written. Both are small edits. The supersession rows are small edits too — but there
are six of them, and until they land the rest of the document is not checkable, which is exactly what
R6 said.
