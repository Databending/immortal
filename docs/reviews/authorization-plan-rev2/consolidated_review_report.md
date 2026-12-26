# Consolidated Review Report — `docs/authorization-plan.md` revision 2

**Target:** `/Users/adam/Documents/databending/immortal/docs/authorization-plan.md` (403 lines, dated
2026-12-08, status *proposed, unimplemented*)
**Reviewed:** 2026-12-25 · **Pipeline:** EGM, nine Goldfish instances across seven rubrics
(`zoom-out`, `comprehension`, `design`, `codebase-details` ×2, `implementation-readiness` ×2,
`structural`, `style`)
**Previous review:** `docs/reviews/authorization-plan/consolidated_review_report.md` — revision 1,
*revise* on all seven rubrics, 34 blockers, 6 root causes, remedy path R1–R8.

---

## Verdict: **revise**

Unanimous across all nine instances. Not *replace*: revision 2's architecture is sound and — for the
first time in this document's history — **provably** sound. Every one of the seven load-bearing axum
claims in §5.1–§5.3 was verified true against `axum-0.8.7` source by at least three independent
instances, including the two that killed revision 1. The mechanism is right. The document that
specifies it is roughly two pages short of executable and contains three factual defects that an
implementer following it faithfully would ship.

**Revision 1's problem was that the mechanism did not work. Revision 2's problem is that the mechanism
works and the document stopped short of saying how to build it — and that the effort went into
litigating revision 1 instead.**

### The shape of the change

| | Revision 1 | Revision 2 |
|---|---|---|
| Lines | 253 | 403 |
| Mechanism correct against axum | **No** (keyed on a string axum never produces; `route_layer` guarantee false) | **Yes** (7/7 claims verified) |
| Catalog keys character-exact | **Yes** (certified by the review) | **No — 5 of 38 wrong** |
| Units READY to implement | 0 of 16 | 3–4 of ~20 |
| Cross-document references | 0 inbound | 4 inbound, all verified landed |
| Supersession | 5 of 18 sections classified | 18 of 18, four wrongly |
| Provenance passages | 6 self-narrating | 16–19 review-narrating |

---

## R1–R8 closure scorecard

**Zero of eight are fully closed.** Three are closed in substance with residue; four are partial; one
regressed.

| | Remedy | Status | What closed | What did not |
|---|---|---|---|---|
| **R1** | Settle the lookup key; specify the composition | **Answered in substance, broken in artifact** | `app_router` given as working code; both call sites named and correct; keyed on `/api/v1/...`; the axum citation is real and exact; open questions 1 and 2 closed for the right reason | **Five of 38 keys then written with abbreviated parameter names** (B1) — the exact failure mode R1 exists to prevent, at 13% of the API. The one quantified edit is miscounted (B9) |
| **R2** | Fix rule 1's three defects | **Closed on all three; reopened in a new dimension** | Placement verified non-escapable — *revision 2's real achievement*; 403-vs-405 distinguished on a verified mechanism; HEAD normalised; "added anywhere, by anyone" withdrawn; `OPTIONS` recorded | Rule 2 is **fail-open for a verb added to an already-classified path** (B5); methods outside `Verb` have no rule at all (B12); the restated boundary is itself wrong (B4) |
| **R3** | Make the artifacts compile; build the role vocabulary | **Partial — evades the central item** | `Option<Identity>` gone; `const`→`static` + `Copy` `Verb` correct and verified; `Role` with derives and `Ord`; `permits`/`required_role` reconciled; `AppError::Forbidden` named and verified; file list and module declaration site given | **`authorize` — the layer itself — has no signature, no form, no `Identity`/`MatchedPath` acquisition and no stated ordering relative to `AuthLayer`** (B8–B10). Revision 1 shipped a signature that did not compile; revision 2 deleted the signature. `Lookup`, `Action`, `&str→Role` and the `permits` body are all undeclared |
| **R4** | Make §8 a precondition with an owner and a gate | **Closed on structure; no owner; inventory wrong** | "Safe to document" deleted; the gate moved to `0002` D8 `:77-83` and **verified landed** with all three conditions; the third option listed and called cheapest; "P1 and P2 restrict mutation. They do not restrict reading" stated plainly | No owner — `ws-authz-plan.md` is cited as the decider and the plan itself marks it **Does not exist** (B24). §8's coverage arithmetic is wrong in three of four entries and omits an operator-level action served anonymously (B15); the plane also permits an anonymous **write** (B16) |
| **R5** | Redraw the phases | **Partial** | P2 merged into P1 with a correct stated reason; P4 cut; rollback column restored; sweep and role-map validation are P1 criteria; "all 85 tests pass" replaced with the stronger wording; the audit record folded into P1 | **P1's gate cannot run** (B3, B7) — one criterion contradicts §5.3 and a passing test, one row is unregistered, the sweep has no predicate, "one step below viewer" is undefined and the fixtures are unlisted. **P2's rollback is a no-op** (B8). P2's gate needs an OIDC signing fixture that does not exist. No ordering inside P1 |
| **R6** | Close the supersession | **Closed structurally; four dispositions wrong** | Complete, correct 18-row partition verified against the real headings; banner, `0002` header line, `0002` gate bullet and `http-port-prerequisites.md` §8 paragraph all landed; companion register added; the route fold explicitly abandoned with the price named | **Completeness was partly achieved by marking contested sections "Live"** (B17: §§1, 4, 5, 15 contradict the plan). §14 is both Superseded and cited as live (B18). The dead Cedar config survives (B19). Three upstream references still assert the abandoned fold (B21) |
| **R7** | Justify or cut the granularity; fix the catalog | **Answered, with the sign-off decision false** | The enum is argued rather than restated — R7's own terms met; `ReadQueueDepth` split, and the split is **verified correct in every particular** (the best work in the revision); `Unauthenticated` deleted for a correct reason; route 15 classified; `CancelQueued`/`PurgeQueue` resolved with a sound conclusion | **The payload line — §6's one decision needing sign-off — is false against the code** (B2). The `PurgeQueue` premise cites the wrong action (B14). The enum's audit justification is refuted by §10's own field list |
| **R8** | Delete the self-narration; add Goals/Alternatives/Risks | **Not closed; regressed** | Numbered §5.1–§5.5; Goals, Alternatives, Risks, Non-goals, Open questions; front matter with date/status/owner/audience; one audit-field list including `tenant`; the scope-vocabulary paragraph is exactly right | Self-narration was **replaced, not deleted**: ~16–19 review-narrating passages against 6 before, three of them quoting the reviewer's own sentences verbatim, one as a **section heading**. Passages whose referent is a document the reader does not have: 6 → 16 |

---

## Root causes

### RC1 — The catalog lost the one property the previous review certified
*Blockers B1, B9, B14, B23, B24. Raised by 9 of 9.*

Revision 1's review verified that the 37-row catalog matched "every path string and parameter name
character-for-character" and told the next pass it should survive intact. Revision 2 rewrote it and
**five of 38 rows now carry abbreviated parameter names** — `{tq}` for `{task_queue}`, `{id}` for
`{workflow_id}`, `{id}/{aid}` for `{workflow_id}/{activity_id}`. Because the table *is* the literal
`CLASSIFICATION` key and `MatchedPath` returns the registered template verbatim, those five rows match
nothing and rule 1 answers **403 for everyone** on five mutation routes. Rows 31–33 in the same table
use the full `{task_queue}`, and nothing in the document says the column is abbreviated — a reader has
no signal.

Three smaller instances of the same loss of care sit beside it: the `.uri(` count was **lowered** from
the review's nine to six when the true figure is ten sites/eleven literals; a correct citation
(`queues.rs:319-335`) was replaced with an incorrect action; and `Option<WorkerOwner>` — a correction
the previous review listed explicitly — was reverted *and* lost its line citation.

**The pattern: the parts revision 2 argued hardest about got more accurate, and the parts it transcribed
got less accurate.**

### RC2 — The mechanism is specified; the middleware that implements it is not
*Blockers B8, B9, B10, B11, B12. Raised by 7 of 9.*

§5.1–§5.3 prove where the layer sits and what it must decide. They never say what it *is*. No signature,
no form (`from_fn` vs a hand-written `tower::Layer`, which is the house pattern at
`src/auth/layer.rs:49-119` and the one a reader will copy), no statement that it reads `MatchedPath`
from extensions (never named as the input anywhere in the document), no statement of where `&Identity`
comes from, and — critically — **no statement of its ordering relative to `AuthLayer`**.
`router().layer(auth).route_layer(authz)` compiles, puts authz outside authentication, finds no
`Identity` in extensions, and **403s every request on every route**. The document gives a code block for
`app_router`, whose body is three tokens, and none for `router_with_auth`, whose internal ordering is
load-bearing.

Downstream: `Lookup`, `Action`, `&str → Role` (including case policy) and the `permits` body are all
undeclared, and `validate_role_names`'s inputs are **private and unreachable** from the crate §5.4 puts
the call in — `src/auth/config.rs` is not in the modified-file list at all.

**Revision 1 died on a signature that did not compile. Revision 2 deleted the signature and put "Revision
1 claimed … that was false and is withdrawn" in its place.**

### RC3 — Rule 2 relocates the fail-open rather than removing it
*Blockers B5, B6, B12. Raised by 6 of 9.*

Rule 1 (403 on an unclassified path) buys deny-by-default. Rule 2 (pass through on a wrong verb) is
necessary for correct 405s and for §10's log levels — and it opens a hole in the same posture along the
**method** axis. Three verified consequences:

- **A verb added to an already-classified path is unprotected.** `PathRouter::route` *merges* a new
  `MethodRouter` into the existing path's already-layered endpoint, and if the row is simply forgotten,
  `lookup` returns `WrongVerb`, rule 2 calls `next`, and the handler runs with no authorization, no
  audit record and no 403. Four paths in `src/api/v1/mod.rs` already carry multiple verbs, so adding one
  is the house style. **Goal 3 is still false, now in the fail-open direction.**
- **`PUT`, `TRACE`, `CONNECT` and extension methods have no rule at all.** `Verb` cannot represent them,
  so the implementer must invent a fourth rule — and the two candidates differ observably, one of them
  contradicting P1's own "a wrong verb answers 405" criterion and reinstating revision 1's error-log
  amplifier. §10's "rule 2 removes the amplifier" is therefore unproven as written.
- **HEAD normalisation is fail-open against a future `head()` registration**, which axum resolves in
  preference to `get`. Latent today; undetectable by the per-row sweep.

The architectural fix is available and nobody has proposed it: **synthesise the 405 inside the layer
from the table** rather than delegating to axum. Same status code, no pass-through, and goal 3 becomes
true in both dimensions.

### RC4 — The one decision raised for sign-off is false, and the boundary it draws exists nowhere
*Blockers B2, B15. Raised by 7 of 9.*

§6 asks a human to sign off that `GET /history/{id}` "returns `args` as `BlobRef`s and stays viewer;
fetching the blob becomes operator". **`BlobRef` is not a reference.** It carries
`data: Option<Vec<u8>>`, derives `Serialize` with no skip, and `get_blob_ref` defaults `max_size` to
**100 000 bytes** and inlines any blob at or under it. `WorkflowHistoryMetadata::get_opt` calls it with
`max_size = None` for every argument and for the output, **not gated on the `full` flag**. So:

- **Route 7 (viewer) already returns the caller's workflow arguments and output verbatim** for every
  payload under 100 KB — the common case.
- **Route 6 (`ListWorkflows`, viewer) returns them in bulk**, up to 1 000 workflows per request.
- **The socket plane streams them anonymously** — `WorkflowCompleted` carries the whole
  `WorkflowHistoryMetadata`, so §8's "four of the *viewer-level* reads" actually includes an
  **operator-level** action.
- `ReadWorkflowPayload` at operator therefore protects only payloads **over 100 KB**.

"`viewer` means 'may read workflow payloads' by accident" — the thing revision 2 says revision 1 did —
**is still true of revision 2.** A sign-off given against this description would be given against a
false statement, and the fix is not editorial: either routes 6 and 7 become operator (gutting `viewer`),
or `get_opt` grows a metadata-only mode (code no phase schedules), or the split is withdrawn.

### RC5 — P1's gate cannot be run
*Blockers B3, B7, B10. Raised by 8 of 9.*

Eight criteria in one table cell, of which four are not mechanically checkable:

- **"An unknown path under `/api/v1` answers 403" is false**, contradicted by §5.3 two sections earlier,
  by `route_layer`'s verified 404-preserving behaviour, and by a currently passing test. Implementing it
  literally breaks that test, colliding with the adjacent criterion "no previously passing test changes
  behaviour". Rule 1 is in fact reachable *only* by registering an unclassified route on purpose — which
  means **the plan's central safety property has no test in P1 at all.**
- **Row 15's route does not exist**, so "asserts all 38 rows" is unsatisfiable; §5.4 does not create it
  and `src/api/v1/mod.rs` is not in the modified list.
- **The sweep has no stated predicate.** It cannot be 200 (an unconnected pool gives 500; two routes
  need query parameters). The workable predicates are "not 403" and "403" — say so.
- **"A role one step below" is undefined for the 11 viewer actions**, and the three verifier fixtures
  it needs are absent from §5.4 even though they are two-line siblings of the existing `admin_verifier()`.

And §11 risk 1's mitigation — "the sweep runs against the same `app_router` production uses" — is only
true of the nest. `app_router` omits both CORS layers and the socket layer, so **`OPTIONS` reaches the
layer in every test and never in production**: the exact harness/production divergence §5.1 exists to
abolish, recreated one layer up.

### RC6 — The supersession is complete in shape and wrong in four rows, with three satellites still disagreeing
*Blockers B17, B18, B19, B21. Raised by 6 of 9.*

The 18-row partition is real, verified against `auth-plan.md`'s actual headings, and R6's four
cross-document edits all landed. But completeness was partly achieved by marking contested sections
**Live**:

- **§1** still says authorization asks **Cedar** about a **resource**.
- **§4** still demands rules "not as Rust conditionals" (§7 is a Rust `match`), "structurally, not by
  convention" (§5.3 abandons it; §11 concedes "review discipline"), and latency "**measured** rather
  than asserted" (nothing measures anything).
- **§5** still says the socket upgrade "is authenticated (§10)" — false today, contradicted by §8, and
  leaning on a wholesale-superseded section — and assigns this document ownership of three gRPC actions
  that are not in the catalog.
- **§15** still names the chokepoint test, the `ROUTES` structural test, `Unauthenticated` and Cedar
  policy tests.
- **§14 is marked Superseded and then cited as "live"** to justify excluding `/healthz` and `/readyz`,
  which do not exist anywhere in the repo.
- **`IMMORTAL_AUTHZ_AUDIT`'s `denials` default survives** and contradicts §10's "one record per
  decision"; **`IMMORTAL_POLICY_BYPASS` survives** as a live, unimplemented authorization break-glass
  that explicitly refuses to coexist with the very configuration P2's rollback prescribes.
- **Three upstream references still assert the abandoned route fold**: `0002` D9's parked list and
  `http-port-prerequisites.md:481-486`'s justification for the run-route aliases, which the new §8
  paragraph eight lines below does not retract.

The companion register is the clearest symptom: it names four documents, marks **three "Does not
exist"**, and then delegates to them — §8's three options are "for `ws-authz-plan.md` to decide", P3's
done-criterion is "that document's criteria", and §12's queue scoping is owned by
`queue-scoping-plan.md`. Nothing in this document is owned by a person; the front matter says "Owner:
unassigned". **The dependency graph closes on nothing.**

### RC7 — Review-narration displaced the checking
*Blocker B23 (R8). Raised by 9 of 9.*

Revision 1 narrated its own candour in six places. Revision 2 narrates its own correction history in
sixteen to nineteen, three of them quoting the reviewer's sentences verbatim — including the §8 heading
"a precondition, not a disclosure" and "That is candour used as a permission slip". Measured honestly:
the narrow self-narration category improved (1 per 42 lines → 1 per 80); the broad provenance category
is flat (1 per 19 → 1 per 21); and **passages whose referent is a document the reader does not have rose
2.7×, from 6 to 16.**

The volume is not the real cost. Three are:

1. **It occupies the positions where specification belongs.** §5.3's "Revision 1 claimed … withdrawn"
   sits exactly where the layer's signature should be. §6 organises the catalog's rationale by *what
   changed* rather than *what is true*, so an implementer must reconstruct the current rule from a diff
   against a document they have never read.
2. **It makes revision 2's own wrong corrections hard to spot.** B4 is the proof: the paragraph that
   confidently withdraws revision 1's false boundary states a *replacement* boundary that is itself
   wrong. The retraction framing reads as settled rather than as a claim, and three separate
   corrections (B4, B11, B14) slipped through inside it.
3. **The addressee is wrong.** The front matter names the audience as "whoever implements P1"; roughly
   100 of 403 lines address the reviewer. The header even instructs the reader to go read the review
   first — a plan should be the artifact, not a diff against a draft only the reviewer has seen.

Four provenance passages genuinely earn their place and should survive revision 3: the `get_opt`
fabrication trap, §10's explanation of why the log levels depend on rule 2 existing, §7's `RoleMap`
correction, and §5.3's route-fold abandonment (which is provenance against a *live sibling document*,
not against a draft). Delete eight of the rest, compress ten.

---

## Deduplicated blockers

Severity is the pipeline's: **🔴 Blocker** = ships a wrong system, or P1 cannot be executed as written.
"Rubrics" counts the independent instances that raised the finding.

| # | Blocker | Where | Rubrics | RC |
|---|---|---|---|---|
| B1 | **Five of 38 catalog keys use abbreviated parameter names** (`{tq}`, `{id}`, `{aid}`) against the registered `{task_queue}`, `{workflow_id}`, `{activity_id}`. Five mutation routes 403 for everyone. The table is the literal `CLASSIFICATION` key and nothing says it is abbreviated | §6 rows 34–38 vs `src/api/v1/mod.rs:45-58` | **9** | RC1 |
| B2 | **The payload line's premise is false.** `BlobRef` carries `data: Option<Vec<u8>>` and `get_blob_ref` inlines anything ≤100 KB with `max_size = None`; routes 6 and 7 (both viewer) already return workflow args and output. The one decision raised for sign-off would be signed against a false description | §6 "the one decision needing sign-off"; `src/history.rs:1039-1078`, `src/history_metadata.rs:150-179`, `:411` | 7 | RC4 |
| B3 | **"An unknown path under `/api/v1` answers 403" is false** and contradicts §5.3, `route_layer`'s verified behaviour, and a passing test. Implementing it breaks that test against the adjacent criterion | §9 P1 vs §5.3; `tests/http_routes.rs:76-90` | 7 | RC5 |
| B4 | **Rule 1 — the plan's central safety property — has no test in P1.** It fires only for a registered-but-unclassified route, which nothing in the plan registers, and the per-row sweep exercises only classified rows | §9 P1 | 4 | RC5 |
| B5 | **Row 15's route does not exist**, so "the sweep asserts all 38 rows" is unsatisfiable. §5.4 does not create it and `src/api/v1/mod.rs` is not in the modified list | §9 P1 vs §5.4, §6 | 8 | RC5 |
| B6 | **The sweep has no stated predicate.** It cannot be 200 (unconnected pool → 500; routes 9/10 need `Query<BlobTarget>`); the only workable assertions are "not 403" / "403" | §9 P1 | 3 | RC5 |
| B7 | **"A role one step below" is undefined for the 11 viewer actions**, and the three verifier fixtures are absent from §5.4 although constructible in two lines each | §9 P1, §5.4 vs `src/testing.rs:86-106` | 7 | RC5 |
| B8 | **The middleware has no signature and no form.** No statement that it reads `MatchedPath`, no `Identity` acquisition, no `next` contract, no behaviour when the `Identity` extension is absent — a state the codebase already handles elsewhere | §5.3, §5.4, §7 | 6 | RC2 |
| B9 | **Layer ordering relative to `AuthLayer` is never stated.** The wrong order compiles and 403s every request on every route | §5.2, §5.4 | 5 | RC2 |
| B10 | **`router_with_auth`'s body is never written**, though its internal ordering is the load-bearing part; only `app_router`'s three-token body is given. §5.2's phrasing is also ambiguous between two placements with *different* boundaries | §5.1, §5.2 | 2 | RC2 |
| B11 | **`validate_role_names`'s inputs are private and unreachable** from `src/server.rs` (a separate crate): `RoleMap.entries`, `Settings`, `Settings::Disabled{roles}` have no accessors, and `AuthConfig::build` consumes the config. **`src/auth/config.rs` is absent from §5.4** | §7, §5.4 vs `src/auth/mod.rs:127-171`, `src/auth/config.rs:60-116` | 3 | RC2 |
| B12 | **"Both startup checks" names a deliverable the document never defines.** Exactly one is specified | §9 P1, §5.4 | 6 | RC2 |
| B13 | **Rule 2 is fail-open for a verb added to an already-classified path.** `PathRouter::route` merges into the already-layered endpoint; a forgotten row yields `WrongVerb` → `next` → handler runs unauthorized. Four paths already carry multiple verbs | §5.3 vs `path_router.rs:90-104` | 5 | RC3 |
| B14 | **`PUT`, `TRACE`, `CONNECT` and extension methods have no rule.** `Verb` cannot represent them; the implementer must invent a fourth rule, and the candidates differ observably | §5.3, §7 | 6 | RC3 |
| B15 | **§5.3's restated goal-3 boundary is itself wrong.** Under the specified placement, a route appended inside `api::router()` after the nest **is** covered. This is the paragraph that replaces revision 1's false guarantee | §5.3 vs `path_router.rs:326-333` | 3 | RC3 |
| B16 | **P2's rollback is a no-op.** `IMMORTAL_AUTH_DISABLED_ROLES` is read only in the `Disabled` arm; `oidc` never consults it. The working rollback is the tier-1 *pair*. Live `auth-plan.md:365-368` prescribes a contradictory break-glass that refuses that configuration | §9 P2 vs `src/auth/config.rs:95-99` | 8 | RC5/RC6 |
| B17 | **`validate_role_names` covers one of three unvalidated role-name sources.** `IMMORTAL_AUTH_DISABLED_ROLES` (the **tier-1 default path**) and `IMMORTAL_AUTH_STATIC_TOKENS` produce the identical 403-on-everything failure | §7, §9 P1 | 7 | RC2 |
| B18 | **Four `auth-plan.md` sections marked "Live" contradict the plan** — §1 (Cedar, resources), §4 (not-Rust-conditionals, structural, measured latency), §5 (socket upgrade "is authenticated", three uncatalogued gRPC actions), §15 (chokepoint/`ROUTES`/`Unauthenticated`/Cedar tests). Completeness was bought with mislabelling | §2 rows 1, 4, 5, 15 | 6 | RC6 |
| B19 | **§14 is marked Superseded and then cited as "live"** to justify excluding `/healthz` and `/readyz` — routes that exist nowhere in the repo, under either reading | §2 row 14 vs §6 | 4 | RC6 |
| B20 | **The dead Cedar configuration survives as live.** `IMMORTAL_AUTHZ_AUDIT`'s `denials` default contradicts §10's "one record per decision"; `IMMORTAL_POLICY_BYPASS` remains a specified, unimplemented authorization break-glass that collides with B16 | §2 rows 12, 13 | 6 | RC6 |
| B21 | **§8's coverage arithmetic is wrong in three of four entries and omits two.** `ListWorkflows` is not covered (no instance-wide subscription exists, pinned by a test); socket `ReadMetrics` is worker telemetry, a resource §6's table does not contain at all; `ReadWorkers` and the **operator-level** `ReadWorkflowPayload` are covered and unnamed | §8 vs `src/ws.rs:101-140`, `src/lib.rs:76-86` | 2 | RC4 |
| B22 | **The socket plane permits an anonymous write.** `logs:unsubscribe`/`metrics:unsubscribe` compute `job_id` from caller data and decrement the process-wide refcount, so an anonymous socket can stop another client's producer. "They do not restrict reading" tells an operator the residual risk is confidentiality-only | §8 vs `src/ws.rs:693-766` | 1 | RC4 |
| B23 | **R8 inverted: review-narration replaced self-narration**, at a flat-to-higher rate, three passages quoting the reviewer verbatim and one as a section heading — and it occupies the positions where specification belongs, while making revision 2's own wrong corrections read as settled | 19 passages; esp. §5.3, §6, §8 ¶1 | **9** | RC7 |
| B24 | **Nothing in the document is owned by anyone.** Three of four companion documents are marked "Does not exist" and then delegated to (§8's options, P3's gate, §12's queue scoping); the plan's own owner is "unassigned"; the §6 sign-off has no signatory | Front matter, companion register, §8, §9 P3, §12 | 5 | RC6 |

---

## Majors

Grouped; each verified, each actionable. Full detail in the per-rubric reports.

**Catalog and claims about the code**
- `PurgeQueue`'s demotion is **right** but cites the wrong enumerating action: the addressable ids come
  from `GET /queues/{task_queue}` (`ReadQueues`, **viewer**), not `/activity-queue`. The correction makes
  the argument stronger and breaks §6's own stated remedy.
- `owner` is `Option<WorkerOwner>` — a correction the previous review listed, reverted, with its line
  citation dropped. Copied from `0002:96-98`, which carries the same error.
- §12's "the four `queues.rs` handlers that cannot return an error" undercounts by ~3.5×: **fourteen**
  routed handlers return bare `Json`. The argument survives; the non-goal scopes the defect to a third of
  it.
- §10 silently drops `source` from live `auth-plan.md` §13's field list — the field that distinguishes
  one misconfigured client from someone probing.
- `/healthz` and `/readyz` are described in the present indicative; neither exists and no phase creates
  them, while §5.2 simultaneously states the requirement that they register after all layers.
- "Routes 1–37 are the `.route()` registrations" contradicts the table's own numbering: row 15, the
  phantom, sits inside 1–37.
- The `Cargo.lock` 0.7.9 is attributed to tonic; it arrives via `console-api`/`console-subscriber`'s
  `tonic 0.12.3`, not the tonic `immortal` uses.

**Design**
- **`Ord` on `Role` is the wrong abstraction.** The catalog has two orthogonal axes — read/write and
  payload/no-payload — collapsed onto one line. `operator ≥ viewer` is right for mutation and wrong for
  payload reads, which is why B2 is possible at all.
- **`admin` holds exactly one action, and the composition argument that demoted `PurgeQueue` may dissolve
  it too** — see Contested, below. If it does, the third role is ceremony.
- **The 23-action enum's only stated justification is the audit record, and §10's own field list refutes
  it**: `action` is a pure function of `(verb, matched_path)`, both of which are already fields. The plan
  asserts the value without meeting that objection.
- **No runtime kill switch.** `IMMORTAL_POLICY_BYPASS` is left live and unimplemented, and P1's only
  rollback is "revert one commit".
- **The gRPC plane was deleted from the document** while goal 1 remains unqualified and live
  `auth-plan.md` §5 assigns this document three gRPC actions.
- The recommended fix for RC3 — **synthesise the 405 in the layer from the table** — is not considered in
  §4 and would make goal 3 true in both dimensions.
- §4 omits the macro/codegen alternative, which is the one §5.3 explicitly calls "the obvious future
  upgrade".

**Readiness**
- **P2's gate needs an OIDC signing fixture that does not exist** — nothing in the crate signs a JWT —
  while `static-token` mode would satisfy the identical assertion today and is not considered.
- **Tier-1 deployments run with `IMMORTAL_AUTH_DISABLED_ROLES` unset by default** (empty role set), so P1
  is a breaking change for a legal, documented configuration. No phase mentions it.
- **No ordering inside P1** beyond "first unit", against a "revert one commit" rollback that implies a
  single very large commit.
- **`app_router` does not reproduce production composition** — two CORS layers, the socket layer and
  `with_state` are unaccounted for; dropping the `ServiceBuilder` silently kills engine.io.
- **Four doc comments become false on P1** (`src/auth/mod.rs:11-14`, `src/auth/layer.rs:5-12`,
  `src/api/mod.rs:19-21`, `tests/http_routes.rs:7`) and none is in the modified-file list — a real defect
  in a repo whose house style is heavy, load-bearing doc comments.
- `api::router()` is `pub` and documented as "no layer in front of it"; putting `route_layer` there makes
  that comment false and hands such callers an authz layer with no `Identity`.

**Comprehension and structure**
- **The three role names are never defined.** The only gloss (`auth-plan.md` §9.3) was superseded without
  replacement, so a reader cannot tell what `viewer` *means* — which is exactly the question §6's sign-off
  asks them to answer.
- **The authorization layer has no name** — "this layer", "the layer", "the `route_layer`", "this
  middleware" — in a document where `AuthLayer` already exists and the connection to `0002` D9's
  "`authorize()` chokepoint" a reader will grep for is never made.
- **"Tier 2" is used five times and never defined**, in a document whose §8 exists to gate a tier-2
  recommendation. Tier 1 *is* defined inline with a citation — do the same.
- **Dead vocabulary**: `Classification::Unauthenticated` and `ReadQueueDepth` are named as deletions,
  so a reader greps for types this design does not have.
- **P3's gate is written backwards**: its done-criterion is "that document's criteria" where the document
  does not exist.
- **§13 omits the question that gates the work** — who owns the plan, and who signs §6.
- §9's P1 done-column is an eight-item checklist inside one table cell, the longest line in the document;
  §2's and §4's cells carry argument that belongs in prose beneath them.
- §2 rows 1 and 4 bless text that pre-rejects the mechanism §5/§7 adopt, so a reader cannot tell which
  document wins.

---

## Contested — settle before revision 3

**Does `operator` compose up to `admin`'s one action?** (§13 Q2)

- **Yes** (design lens): `ClientStartWorkflowOptionsV1.workflow_id` is caller-supplied and
  `start_workflow_internal` applies no uniqueness check, so an operator with `RunWorkflow` can start a
  workflow under an existing id and have the worker overwrite that record's metadata hash, args and
  output blobs. Run the composition argument that demoted `PurgeQueue` to its conclusion and `admin`
  holds **zero** effective actions.
- **No** (codebase-details B): nothing composes to `DeleteWorkflowHistory` — no other route deletes
  history, and `KillWorkflow`/`PurgeQueue`/`CancelQueued` all act on live or pending work.

The readings differ on whether **overwriting** a history record is equivalent to **deleting** it. The
answer decides whether the third role survives, so it must be settled before §13 Q2 is answered — and the
same argument, applied consistently, is what forces B2's payload line to be re-drawn.

---

## Verified correct — do not re-litigate

Full ledger with file:line in `orchestrator_verification.md`. Summary:

**The entire axum foundation, verified by 3–6 independent instances each.** The `MatchedPath` citation
is real and its asserted string exact. Two levels of `nest` do not change the key — traced through
`PathRouter::nest`'s flattening, not inferred. `route_layer` on `api::router()` makes every v1 route
inescapable, and the flattening is what guarantees it. `MatchedPath` is populated for a method mismatch
because path matching precedes method dispatch. Rule 2's pass-through yields 405 because
`Endpoint::layer` reaches `MethodRouter::layer`, which wraps the 405 fallback. 404 is preserved by
construction because `route_layer` leaves all three fallbacks untouched. HEAD dispatches to `get`
without rewriting the method. `http::Method` has drop glue and a `Copy` `Verb` is what permits the
`static`. `Cargo.lock` carries two axum versions and `immortal` resolves 0.8.7 with `matched-path` on.

**§5.2's structural claim is now true where revision 1's was false and fail-open. This is revision 2's
real achievement and it should not be touched.**

**Also verified true, and worth protecting:** the catalog's counts (37 registrations, 38 rows,
23 actions, 11/11/1, each action on exactly one row) and its completeness in both directions; the
`ReadQueueDepth` split, correct in every particular — *the single best piece of work in the revision*;
`RoleMap`'s failure to validate targets, which makes `validate_role_names` genuinely necessary;
`AppError::Forbidden`'s exact body; the `get_opt` fabrication trap, now cited to the exact line; the
four bare-`Json` queue handlers with the over-wide citation **fixed**; `run.rs`'s deliberate no-logging
comment; `RunningProperties<_>` carrying no payload; the `PurgeQueue` composition reaching an identical
end state; the two CORS layers with the outer emitting `*`; `/socket.io` living outside the nest with
anonymous subscribe handlers; `auth-plan.md`'s 18 sections matching §2's 18 rows; P2's twenty-route
denial list, arithmetically exact; and **all four cross-document edits landed** — the document is no
longer orphaned, which closes revision 1's zero-inbound-reference finding.

**§12's two-scope-words paragraph is exactly what was asked for.** §10 is now one audit-field list
including `tenant`, closing revision 1's three-disagreeing-lists blocker. Do not re-split it.

---

## Remedy path for revision 3

Ordered by what unblocks the most. **R1′–R4′ are the blocking set; R5′–R8′ close the rest.**

**R1′ — Write the middleware.** Give it a name, a form, a full signature, and the exact
`router_with_auth` expression with `.route_layer(...)` **before** `.layer(auth)` plus one sentence on why
the order is load-bearing. State that the input is `MatchedPath` from request extensions, and what
happens when `Identity` is absent. Declare `Lookup`, `Action` (fieldless, `Copy`), `&str → Role` with a
case policy, and the `permits` body. Add a `Method → Verb` function with an explicit arm for every
non-`Verb` method. *(Closes B8–B12, B14; unblocks half the unit table.)*

**R2′ — Re-derive the 38 keys from `src/api/v1/mod.rs:16-70` by copy, not by hand.** Restore
`{task_queue}`, `{workflow_id}`, `{activity_id}`. State in §6 that the column is verbatim. Add a
done-criterion that each path's classified verb-set equals its registered verb-set. *(Closes B1 and the
B13 merge hole.)*

**R3′ — Re-decide the payload line against `src/history.rs:1039-1067`.** Routes 6 and 7 return payload
content today; `ReadWorkflowPayload` as drawn protects only blobs over 100 KB. Pick one of: promote
routes 6 and 7, thread `max_size` so the metadata routes stop inlining, or withdraw the split. Then make
§8 consistent with the answer. *(Closes B2, B21; informs the Contested question.)*

**R4′ — Rewrite P1's done-column as a numbered list of concrete requests.** Name the route and expected
status for the HEAD case and the wrong-verb case; delete or correct "unknown path → 403"; give rule 1 a
real test (register one unclassified route behind a cfg, or test `lookup` directly); say what row 15
asserts or drop it from the sweep; define "one step below viewer"; state the predicate as `!= 403`; list
the three verifier fixtures and add them to §5.4. *(Closes B3–B7.)*

**R5′ — Fix the two rollbacks and the startup checks.** P2's rollback is the tier-1 *pair*. Move
`validate_role_names` into `AuthConfig::from_lookup`, extend it to `IMMORTAL_AUTH_DISABLED_ROLES` and
`IMMORTAL_AUTH_STATIC_TOKENS`, add `src/auth/config.rs` to §5.4, and either name the second startup check
or delete the word "both". Note that tier 1's default empty role set makes P1 a breaking change.
*(Closes B16, B17; majors.)*

**R6′ — Close rule 2's method dimension.** Either adopt the synthesised-405 design (recommended: goal 3
becomes true in both dimensions) or state the residual fail-open explicitly in §5.3 and §11, including
the `head()` condition, and add the verb-set done-criterion from R2′. Correct §5.3's boundary paragraph
— as written it is wrong. *(Closes B13, B15.)*

**R7′ — Finish the supersession honestly.** Re-mark §§1, 4, 5, 15 as partially superseded with the
specific clauses named; resolve §14 one way; dispose of `IMMORTAL_AUTHZ_AUDIT` and
`IMMORTAL_POLICY_BYPASS`; restore `source` to §10; and make the three remaining upstream edits
(`0002:100-101`, `http-port-prerequisites.md:481-486`, and the "§9 and §16" scope line in two documents).
Put a name in "Owner" and a name against the §6 sign-off, or say in §13 who decides. *(Closes B18–B20,
B24.)*

**R8′ — Delete the provenance.** Keep four passages (the `get_opt` trap, §10's rule-2 dependency, §7's
`RoleMap` correction, §5.3's route-fold abandonment). Delete eight. Compress ten. Move everything else
to a `## Appendix: changes from revision 1`, one line per change, no argument — or to the merge-request
description, where it belongs. Define `viewer`/`operator`/`admin` and "tier 2". Name the layer. Remove
`Classification::Unauthenticated` and `ReadQueueDepth` from the running text. Split P1's done-column out
of the table cell. **The body must be readable by someone who has never heard of revision 1 — which, per
the document's own stated audience, is exactly who will implement it.** *(Closes B23; majors.)*

---

## Reports

| File | Verdict |
|---|---|
| `zoom_out_report.md` | revise — 5 blockers, 13 majors, 6 nits |
| `comprehension_report.md` | revise — 6 blockers, 8 majors, 2 nits |
| `design_report.md` | revise — 8 blockers, 11 majors, 7 nits |
| `codebase_details_report.md` | revise — 7 blockers, 8 majors, 7 nits (two instances merged) |
| `implementation_readiness_report.md` | revise — 9 blockers, 6 majors (two instances merged; 3–4 of ~20 units READY) |
| `structural_report.md` | revise — 6 blockers, 20 majors, 6 nits |
| `style_report.md` | revise — 5 blockers, 11 majors, 13 nits; **R8 not closed** |
| `orchestrator_verification.md` | 28 claims verified true, 24 verified false, 2 contested |
