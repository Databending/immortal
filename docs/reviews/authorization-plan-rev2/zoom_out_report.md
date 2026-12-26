# Zoom-Out Report — `docs/authorization-plan.md` revision 2

**Lens:** `egm-zoom-out` (Skeptical Architect) · **Standard:** `zoom-out-standard.md`, `feature-spec-standard.md`
**Target:** `docs/authorization-plan.md` (403 lines, revision 2) · **Verdict:** revise

---

## Headline

The architecture is right and revision 2 fixes the thing that mattered most — §5.1's key and §5.2's
placement are now *correct*, verified against axum rather than taken on trust. But revision 2 breaks
or newly gets wrong five things of blocker weight, two of which are the *same class* of defect
revision 1 was returned for (a fail-open hole in the route-coverage guarantee, and keys that match
nothing). The one decision singled out for sign-off rests on a premise that is false in the code.
R8 was not merely missed; it was inverted.

## R1–R8

| | Verdict |
|---|---|
| R1 | **Partial.** The axum claim and the shared-`app_router` fix are right and verified. 5 of 38 keys mis-parameterised; test-edit count wrong. |
| R2 | **Partial.** Placement verified true; HEAD, OPTIONS, 404, withdrawn claim all correct. Rule 2 opens a *new* fail-open; rule 1 ends up with no test. |
| R3 | **Mostly.** `Copy` `Verb` + `static`, `Role`/`Ord`, max-of-names, unknown-name policy, `permits`/`required_role` reconciled, `AppError::Forbidden`, real file list. Startup check covers 1 of 3 sources; "both startup checks" names one; the layer's `Identity` source unstated. |
| R4 | **Partial.** "Safe to document" deleted, gate verified in 0002 D8, third option listed, "restrict mutation not reading" stated. P3 is still a row in this plan's table with a nonexistent document's criteria and a gate written backwards; §8 has no owner. |
| R5 | **Mostly.** Merge, descope, Rollback column, criteria wording all landed — undermined by Blocker 4, Major 5, Major 6. |
| R6 | **Form, not substance.** Table/banner/register/fold-statement all exist. 5 of 8 "Live" rows contradict the plan; §12's exception cites a term from §9.5; §6 cites §14 as live while §2 supersedes it; three documents state three supersession scopes. |
| R7 | **Half.** The catalog half is genuinely fixed and verified. The granularity half was argued, and the argument is refuted by the document's own §10. |
| R8 | **Not answered — inverted.** |

**Closed outright: none.** R3 and R5 are close. R2's structural half is the one clean win.

---

## Blockers

### B1 — Five of the 38 table keys match nothing, so five routes 403 in production
**Scope:** §6 rows 34–38 (lines 236-237).

The table is the literal content of `static CLASSIFICATION` (§7:285 says so: `&[ /* §6 */ ]`), and
§5.1 establishes the key is the full template with axum's own parameter names.

- Row 33 `DELETE /queues/{task_queue}` — correct.
- Rows 34-36 write `{tq}`; the router registers `{task_queue}` (`src/api/v1/mod.rs:45, 46, 48`).
- Rows 37-38 write `{id}`/`{aid}`; the router registers `{workflow_id}` and
  `{workflow_id}/{activity_id}` (`:52`, `:56`).

Five lookups fall to rule 1 → 403 on every queue-control and cancel route. The revision-1 review
recorded as *verified correct, do not re-litigate* that "every path string and parameter name matches
character-for-character". Revision 2 abbreviated five of them, apparently for column width, in the
one artifact where character-identity is the whole mechanism. §6's "verified by diffing both
directions" is therefore unearned, and that claim is itself load-bearing for a reader who will not
re-diff.

### B2 — The payload line, the one decision flagged for sign-off, rests on a false premise
**Scope:** §6 lines 249-256; rows 6, 7, 9, 10; §13 Q1.

`BlobRef` is not a reference (`src/history.rs:1166-1175`): it carries `pub data: Option<Vec<u8>>`
and derives `Serialize`. `get_blob_ref` (`:1039-1067`) defaults `max_size` to **100 000 bytes** and,
for any blob at or under it, returns `loaded: true, data: Some(data)`. `get_opt` builds `args` and
`output` through `get_blob_ref(con, key, None, …)` (`src/history_metadata.rs:150-179`) —
**unconditionally**: the `full` parameter only gates child activities (`:185-198`).

- `GET /history/{id}` (row 7, viewer) returns the caller's workflow arguments and output inline for
  every payload under 100 KB.
- `GET /history` (row 6, viewer) is worse: `get_history` calls `get_all(..., full = false)`
  (`src/api/v1/server.rs:312-330`), which still routes through `get_opt` and returns the same inline
  payloads for up to `HISTORY_MAX_LIMIT` workflows per request.

Moving routes 9/10 to operator buys protection for payloads **over** 100 KB and nothing else.
`viewer` still means "may read workflow payloads" — the exact accident revision 2 says it is
correcting. The document's own supporting evidence (`src/api/v1/run.rs:13`) argues against the line
as drawn. §13 Q1's framing ("the alternative leaves `viewer` with metadata and counters only") is
also wrong, because routes 6 and 7 are not metadata-only.

### B3 — Rule 2 is fail-open for a verb added to an already-classified path, which is this file's house style
**Scope:** §5.3 rule 2 and "the boundary on goal 3" (lines 149-160); §1 goal 3.

"Absent" in rule 2 means *absent from `CLASSIFICATION`*, which is not *absent from the method
router*. When the two differ the handler runs with no authorization:

- `src/api/v1/mod.rs` registers the **same path under several verbs six times** — `/history/{id}` at
  `:30`/`:31`, `/crons` at `:33`/`:34`, `/crons/{id}` at `:35`/`:36`/`:38`, `/queues/{task_queue}` at
  `:43`/`:44`. Adding a verb to an existing path is the house style here. A
  `.route("/history/{id}", put(...))` appended tomorrow hits rule 2, not rule 1, and executes
  unauthorized.
- `Verb` is `Get | Post | Patch | Delete`. `PUT`, `TRACE`, `CONNECT` and an explicit `head(...)` are
  **permanently unclassifiable**, so for any path already in the table they are permanently
  fail-open. An explicit `head(...)` is worse, because §5.3 normalises HEAD to `Get` before lookup,
  so a `head`-only handler on a `Get`-classified path is reached as a permitted GET.

Goal 3 and §5.3's "cannot escape" are both false, in the fail-open direction, for the commonest kind
of addition in this file. **Fix is cheaper than the hole:** answer 405 *in the layer* from the table.
Identical behaviour for a genuinely unregistered verb, strictly safer for an unclassified one, and
it removes the need to reason about `MethodRouter`'s fallback at all. Cost: axum's `Allow` header on
those responses — worth stating and accepting.

### B4 — P1's gate does not test rule 1, and one criterion contradicts another
**Scope:** §9 P1 (line 346); §5.3 (line 155).

"An unknown path under `/api/v1` answers 403" and "an unmatched path answers 404" sit side by side.
§5.3's own closing line says an unmatched path never reaches the layer. `src/api/v1/mod.rs` has no
catch-all, so an unknown path falls to the root fallback → 404, and `unknown_route_is_not_found`
(`tests/http_routes.rs:76-90`) already asserts it. The first criterion is false as written, and
implementing it literally would break a passing test — colliding with the adjacent criterion "no
previously passing test changes behaviour".

The author means "a path registered in the router but absent from `CLASSIFICATION`". That cannot be
provoked by any request. So **rule 1 — the entire fail-closed safety argument, and the thing that
makes B1 a 403 rather than a bypass — has no test in P1.**

Two smaller defects in the same cell: the sweep "asserts all 38 rows" but row 15
(`GET /api/v1/auth/metrics`) is not registered, so it answers 404 for every role; and "a role one
step below" is undefined for the eleven viewer rows — presumably an identity with no recognised
role, which the document should say, and which needs fixtures §5.4's modified-files list does not
mention.

### B5 — §12's disposition misses the two variables that actually conflict, and cites a term not in §12
**Scope:** §2 row 12 (line 54).

"Live except its policy-directory and `ValidationMode` half". `ValidationMode` appears in
`auth-plan.md` exactly once, at **line 279 — inside §9.5**, which §2 already supersedes entirely. It
appears nowhere in §12.

What §12 actually contains and revision 2 leaves live: `IMMORTAL_AUTHZ_AUDIT` (`denials` | `all`,
`auth-plan.md:359`), whose `denials` default contradicts §10's "one record per decision"; and
`IMMORTAL_POLICY_BYPASS` (`:360`, `:365-368`), a break-glass that "must bypass **authorization**, not
authentication" — a live, specified, unimplemented authorization-bypass variable in a plan whose §7
has no bypass. §12's startup-refusal list (`:370-373`) still requires "the policy set fails schema
validation" and "the §9.4 `forbid` pass". Deduplicated blocker 25 reopened verbatim, in the artifact
built to close it.

---

## Majors

**M1 — Five of the eight "Live" rows contradict revision 2.** §2 rows 1, 3, 4, 5, 15, 17. The
complaint in RC5 was never that the table was short; it was that sections blessed as live contradict
the plan. Revision 2 made the table complete and left the contradictions.
- **§1 Purpose — Live** (`auth-plan.md:20-23`): "authorization asks **Cedar** whether that caller may
  perform this action on this **resource**."
- **§4 Goals — "Live; §1 above extends it"** (`:58-59`): mandates "not as Rust conditionals" (§7 is a
  Rust `match`) and "structurally, not by convention" (§11's mitigation is literally "Review
  discipline"). Blessing §4 while superseding §6 for the same position is incoherent. `:63`'s
  "under 100 µs, measured rather than asserted" is also live and unaddressed.
- **§5 Non-goals — Live.** The prohibition is honoured; the bullet carrying it is not. `:83-85`:
  "The upgrade **is authenticated (§10)** and connect requires a coarse `UseEventStream`." §10 is
  superseded wholesale and §5.2 says `/socket.io` is outside the layer. Deduplicated blocker 26
  moved from §10 constraint 1 to §5. The same section's gRPC bullet (`:105-108`) is blessed live and
  never mentioned, although it carries precisely the force §8 claims for the socket plane.
- **§15 Testing — "Live; §9 extends it".** Three of seven bullets are dead: the Cedar policy matrix
  and §9.4 tests (`:434-435`), the `AuthzPending` chokepoint test (`:441`), and "every `ROUTES` entry
  has an action or an explicit `Unauthenticated` marker" (`:442`).
- **§17 — "Live, reduced — D1 is reopened by 0002 D9".** §17 has six numbered items and no "D1";
  D1 belongs to decision 0001.

**M2 — §6 cites §14 as live while §2 marks it superseded.** §6:209 vs §2 row 14. One of the two is
wrong, in the document's own disposition of itself. Separately: no `/healthz` or `/readyz` exists in
any source file; §6 states as present-tense fact that they "are root-level".

**M3 — Three documents now state three different supersession scopes.** `auth-plan.md:5-10` ("§9,
§10, §14, §16, §18 wholesale, plus §6 and the Cedar halves of §12 and §13"); §2 (that plus §2 stale
and §11 resolved, with §10 "wholesale" immediately qualified); `http-port-prerequisites.md:527`
("§9 and §16" — two sections); `0002:9` (same two). Worse,
`http-port-prerequisites.md:481-486` — in an *implemented* document — still justifies leaving the
run-route aliases alone *because* the fold makes an unprotected alias impossible by construction.
The hole is closed in practice (both spellings are rows 1-4) but the stated reason is now false, and
the new §8 paragraph was added eight lines below it without touching it.

**M4 — "Six `.uri(` values" is wrong.** §5.1:116, repeated §5.4:175. `tests/http_routes.rs` has
**ten** `.uri(` call sites carrying **eleven** `/v1/...` literals: lines 37, 64, 82, 103, 152, 175
(two, in the array `["/v1/logs", "/v1/logs/v2"]`), 211, 239, 264, 289. Three are inside `format!`.
Nearly half the real work in the unit the document calls "P1's first unit". (`tests/auth_layer.rs`
builds its own router and is unaffected — right by omission.)

**M5 — P2's rollback does not work.** §9 P2. `VAR_DISABLED_ROLES` is read **only** in the
`AuthMode::Disabled` arm (`src/auth/config.rs:95-99`). In P2 the deployment is `oidc`; setting that
variable has no effect. The real rollback also requires `IMMORTAL_AUTH_MODE=disabled`, which switches
off authentication entirely — a materially worse and differently-shaped rollback than the cell
claims. In the column R5 asked be restored.

**M6 — The startup check covers one of three role-name sources, and the role-less tier-1 case is
unhandled.** §7:302-306; §9 P1; §11 risk 3. Three places produce role-name strings and none
validates them: `IMMORTAL_AUTH_ROLE_MAP` (`src/auth/mod.rs:144-153`),
`IMMORTAL_AUTH_DISABLED_ROLES` (`src/auth/config.rs:98` via `split_roles` at `:220-222`), and
`IMMORTAL_AUTH_STATIC_TOKENS`' role segment (`:230-235`). §7 names only the first.

The second matters more, because **`IMMORTAL_AUTH_DISABLED_ROLES` defaults to empty** (`:28`, `:98`).
A tier-1 deployment that sets `IMMORTAL_AUTH_MODE=disabled` and nothing else is legal, bootable, and
reaches every route today — and 403s on all 38 after P1. §3's "Tier 1 … every caller admin … is
live" and §9's "no allowed request changes" are both true only of the configuration that *also* sets
`=admin`. §11's risk row 3 — "P2 is the first phase where any caller can hold a role below admin" —
is false twice over: `disabled` mode with `=viewer` and `static-token` mode with `t=svc:viewer`
(exercised today at `src/auth/config.rs:344-355`) both produce a sub-admin caller without any
provider. **P1 is a breaking change for currently-legal deployments, and the document says it is
not.**

**M7 — "Both startup checks" names only one.** §9 P1; §5.4:174. The document specifies exactly one
(`validate_role_names`). The nearest candidate in blessed-live text is §12's
`IMMORTAL_TLS_TERMINATED_AT_INGRESS` bind check (`auth-plan.md:74-75`, `:370-373`) — a reasonable
choice, but an implementer cannot be expected to find it by elimination.

**M8 — The `PurgeQueue` argument names the wrong action.** §6:258-261. The enumeration that yields
the cancellable ids is `GET /queues/{task_queue}` → `TaskQueueDetail` with `workflow_id` and
`activity_id` per entry (`src/api/v1/queues.rs:44-79`, `:319-335`) — row 32, **`ReadQueues`,
viewer**, not `ReadQueuedWork`. The conclusion survives; the chain stated does not. The unstated
consequence is sharper: **a viewer can enumerate every queued item's id on every queue** — which is
the fact the "it would become a boundary if queued-work enumeration were restricted" sentence turns
on, and the document has the restriction level wrong by one role.

**M9 — The 23-action enum is still ceremony, and §6's defence is refuted by §10.** §6:273-277; §10.
§6 rests its case on "a log saying `operator` denied tells an operator nothing about what was
attempted". §10's field list is `subject, issuer, tenant, kind, roles, **action**, **verb**,
**matched_path**, outcome`. The log does not say "`operator` denied" — it says `DELETE` and
`/api/v1/history/{id}`, which tells the operator more precisely what was attempted than
`DeleteWorkflowHistory` does. And `action` is a pure function of `(verb, matched_path)` *by
construction of `CLASSIFICATION`*, so the field carries zero information not already in the two
fields printed beside it. **Empirically false against the document's own §10.** The second leg ("a
stable action name is what a future per-resource rule attaches to") is YAGNI by the document's own
§5.5 and §12. The third leg — `required_role`'s exhaustive match — guards a failure mode that exists
*only because the enum exists*: a `Role` third column cannot be written without a role, strictly
stronger than an exhaustive match. If the stable name is genuinely wanted for grepping across path
renames, the cheap form is a `&'static str` fourth column, not a 23-variant enum with a
hand-maintained match.

**M10 — P3 is a relabelled blocker, not a descoped one.** §9 P3; §8; register lines 19-20. A
precondition that remains the last row of the phase table of the plan it is a precondition for has
not been descoped. Its done-criterion is "That document's criteria" — a nonexistent document's
unwritten criteria, i.e. deduplicated blocker 18 with a new pointer. The gate clause is written
backwards: the cell gates P3 *on* D8's recommendation while `0002:77-83` gates the recommendation on
P3. §8's prose has it right, so this is a wording failure in the table, which is what gets read.
Honest shape: delete the P3 row, leave §8 as a precondition with an owner, let 0002 D8 hold the gate.
Revision 2 did two of those three.

**By contrast `queue-scoping-plan.md` is genuine descoping and I would not disturb it.** §9 gives
three independent reasons, none of P1 depends on it, and §12 names who owns the residual gap. The
asymmetry is the tell: one move is argued, the other is announced.

**M11 — R8 inverted: self-narration replaced by review-narration, at 2.5× the rate.** Header ¶2;
§1:33; §2:38; §4:79-80; §5.1:94-101; §5.3:158-160, 162-166; §6:239, 249-253, 263-266; §7:306;
§8:311-315; §9:339-342, 350-351, 353-355; §10:367-369. ~15 passages in 403 lines against revision
1's six in 253.

**Earning their place** — every passage that corrects a fact a reader would otherwise re-derive
wrongly: §5.1's key (a reader *will* grep and needs to know `/v1/...` was tried and is wrong), §7's
`RoleMap` correction, rule 2's reason for existing, the `get_opt` trap, the `ReadQueueDepth`
correction.

**Not earning it** — every passage that litigates the review rather than the code: §8's opening
paragraph ("That is candour used as a permission slip…") is a quotation from a review the reader has
not read, about a document that no longer exists; §2's "left 13 of 18 unclassified"; §6's "Four
changes from revision 1, three of them corrections"; §9's "merged where revision 1 split them";
§1's "Goal 3 is weaker than revision 1 claimed". Delete all five and nothing an implementer needs is
lost.

The header is the worst of it: a plan whose second paragraph is "**Revision 2** answers R1–R8 of [a
review], which returned *revise* on all seven rubrics" is addressed to a reviewer, not to "whoever
implements P1" — the audience its own front matter names one line earlier. R1–R8 are never
enumerated in this document. **The document reads as a rebuttal that happens to contain a plan.**

**M12 — Deferring the macro is now worse-supported than it was in revision 1.** §5.3:162-166. "The
obvious future upgrade; it is not P1" is an assertion with no cost comparison, and revision 2
supplies the counter-evidence itself:
- Revision 1 shipped 37 hand-written keys and got the prefix wrong on all of them. Revision 2
  shipped 38 and got the parameter names wrong on five (B1). Two for two.
- Rule 1 has no test (B4), so hand-maintained drift is caught by nothing.
- Rule 2 is fail-open for added verbs (B3), and the macro is the only proposal on the table that
  closes it, because it makes the table's `(verb, path)` set *be* the router's.
- The macro deletes rule 1's entire runtime path, §6's 38-row hand-transcription, the "verified by
  diffing both directions" claim that is currently false, and the per-row sweep's reason for
  existing.

A `macro_rules!` row expanding into both the `.route()` chain and the table is on the order of
fifteen lines. The document's own evidence says it is cheaper than the thing it is deferred in favour
of. **I would make it P1** — not as a nice-to-have, but because it is the only version of this design
in which B1, B3 and B4 cannot occur.

**M13 — §13's open questions do not include the one that gates the work.** Q1 and Q2 are real and
correctly gated before P2 — though both are already stated in §6, so §13 duplicates rather than adds.
Q3 (CORS) is explicitly "not a P1 blocker", i.e. not an open question of this design; revision 2
moved it from §10 Q3 to §13 Q3 — relocation, not removal. Missing: the payload line's factual premise
(B2), the only thing in §6 that actually gates sign-off; and the identity of the second startup check
(M7).

On the coherence of a three-role hierarchy with one admin action: the document is right to flag it
and right not to invent a second boundary. But §6's own "two effective roles plus a nominal third"
plus B2 (viewer reads payloads) plus M8 (viewer enumerates queue ids) means the real picture after P1
is closer to **one effective boundary**: may-mutate versus may-read-everything. Worth having, and the
plan should say it in those words, the way §8 already says "P1 and P2 restrict mutation. They do not
restrict reading."

---

## Nits

1. §6:206-208. "Routes 1–37 are the `.route()` registrations … Route 15 is mandated by live
   `auth-plan.md` §13." 15 ≤ 37; the registrations are rows 1-14 and 16-38.
2. §10. Live §13's record lists `source`; §10 omits it and explains the omission of `resource` and
   `policy ids` but not of `source`.
3. §8:318. `history-notifications` (`src/ws.rs:617`) and the two `*:unsubscribe` handlers (`:604`,
   `:693`, `:748`) are also anonymous; `logs:unsubscribe` in particular lets any client stop
   another's producer, which live `auth-plan.md:92` already records.
4. §5.4/§7. The layer's source of `Identity` is never stated. `AuthLayer` inserts it at
   `src/auth/layer.rs:109` and `FromRequestParts for Identity` already answers `AppError::Forbidden`
   on absence (`:123-133`). Cite both and say it reuses them — this is the reuse the Zoom-Out
   Standard §4 asks for, and the code already has it.
5. §5.2. "`route_layer` on `api::router()`, inside `router_with_auth`" is ambiguous between wrapping
   the value `api::router()` returns (correct) and editing `api::router()`'s body, which would break
   the "no layer in front of it" contract that function's doc comment at `src/api/mod.rs:8-9`
   promises its test callers.
6. §5.2 and §8 duplicate in-source documentation that already exists and is not cited:
   `src/api/mod.rs:19-21` states the socket-plane hole, and `src/auth/layer.rs:14` carries the
   `Router::layer` warning verbatim.

---

## Standing judgment against the Zoom-Out Standard

- **§0 context sufficiency — passes.** A fresh reader can determine the objective, though they must
  wade through the revision-1 litigation to do it.
- **§1 root-problem focus — passes on the mechanism, fails on the payload line**, which patches a
  symptom (blob routes) while the root leak (routes 6 and 7) stays open.
- **§2 simplicity — fails** on the 23-action enum, whose stated justification is refuted by the
  document's own audit record.
- **§3 anti-weeds — mostly passes.** The altitude is appropriate and the one place it drops into code
  (§7's signatures) earns it.
- **§4 leverage-existing — passes** on `AppError::Forbidden`, the `Scope` filter and the `app_router`
  seam; **fails** in two small places (the unstated reuse of the `Identity` extension; the duplicated
  in-source warnings).

Revision 2 is a better document than revision 1 and fixes the thing that would have caused an outage.
It is not finished. Five blockers, and three of them — the mis-keyed rows, the fail-open on added
verbs, and the untested rule 1 — are the same three failure *classes* that returned revision 1,
surviving in new locations because the document fixed the instances it was shown rather than the
shapes it was shown.
