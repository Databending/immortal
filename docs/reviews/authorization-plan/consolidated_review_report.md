# Consolidated EGM Review — `docs/authorization-plan.md`

**Date:** 2026-12-04 · **Target:** `docs/authorization-plan.md` (253 lines) at `cffe301`
**Rubrics run:** zoom-out, comprehension, design, codebase-details, implementation-readiness,
structural, style — seven zero-context Goldfish reviewers, plus orchestrator verification of every
load-bearing external claim (`orchestrator_verification.md`).
**Binding context:** `docs/decisions/0001-worker-plane-identity.md` (D7 open),
`docs/decisions/0002-deployment-tiers.md` (D9 **parked by decision** — no finding re-litigates the
parking), `docs/http-port-prerequisites.md` (implemented), and
`docs/reviews/auth-plan/consolidated_review_report.md` (the predecessor's failed review).

---

## Verdict

**Revise, do not replace.** All seven rubrics independently returned *revise*.

This document is the best of the four authorization plans this project has produced. Its central
architectural move is **correct and vindicated**: deciding before dispatch, from the matched route,
with no resource entity and no handler cooperation, is the right answer to the predecessor's RC1, and
it genuinely dissolves three of RC1's four defects. Its factual accuracy about *data* is again
unusually high — §2's premise, the `get_opt` trap, the `Scope`/`EffectiveQueues` claim, the
`queues.rs` range, the `/socket.io` claim, the 37-route count and the 85-test count are all exactly
right, several to the character. §4's catalog is **verified exactly complete**: 37 `.route()`
registrations, 37 method+path pairs, 21 distinct actions, no gaps and no phantom rows, with every path
string and parameter name matching character-for-character. §5's role assignment covers all 21 actions
with none unassigned and none duplicated. Those are properties most such tables fail, and they should
survive the revision intact.

The failures are concentrated in **one place and one class**: the plan is wrong about the three axum
behaviours its mechanism rests on, and it is wrong in the direction that matters. Specifically:

> **The plan's central data structure is keyed on a string that axum never produces, and the string
> axum does produce differs between the test harness and production. Because the design is
> fail-closed, the consequence of shipping P1 as written is a 403 on all 37 routes in production while
> all 85 tests pass.**

That is not a keying typo. It is the one failure mode the plan's own safety argument ("forgetting to
classify costs availability, not safety") is built to tolerate, scaled to the entire API, and made
invisible to the only gate P1 has. Alongside it, `route_layer` does not deliver the structural
guarantee §3 rule 1 claims — a route appended after the layer is **fail-open** — and it converts every
405 and every `HEAD` into a 403 plus an attacker-reachable `error`-level audit record, so P1 is not
behaviour-preserving as §6 asserts.

Six root causes. Nothing in them invalidates the architecture; what must be rewritten is §3's
mechanism statement, §4's 37 keys, §10 Q1–Q2, and §6's phase boundaries.

**The sharpest single sentence in the review**, from implementation-readiness: of the sixteen units on
P1's critical path, **zero are READY** — eight are blocked and seven underspecified. And from
zoom-out, on §10: *"As written this is a proposal, not a plan. Its central mechanism reads a value
whose content is unverified, and its largest artifact — 37 hand-written keys — is the thing that must
be rewritten if either question resolves differently."*

---

## RC1 scorecard — does the new mechanism dissolve the predecessor's four defects?

The user asked for this judged hard. Verdict: **three of four genuinely eliminated, one relocated, and
the new mechanism introduces four defects the old one did not have.**

| RC1 defect | Status |
|---|---|
| **1. `authorize` cannot reach request extensions** | **Eliminated in substance.** The decision is made before the handler, so nothing must be read back out — the shared-mutable cell and its forced parameter are both gone. But the table's stated *reason* is false: "Nothing is passed through extensions" — the identity itself travels through extensions (`src/auth/layer.rs:109`, read back at `:123-132`), and the proposed signature's own `identity` parameter can only come from there. The defensible claim is narrower: the data flow is outer-to-inner only. **And the signature is still not implementable** — `Option<Identity>` does not compile in axum 0.8 (RC3), which is the same *class* of defect as the original. |
| **2. Post-hoc, so the effect already happened** | **Eliminated.** Verified: `route_layer` wraps the endpoint, invoked only after a path match. `DELETE /workflow/kill/{id}` genuinely cannot execute. This is the plan's real achievement. |
| **3. The marker records a call, not a decision; action-blind** | **Relocated, not eliminated.** The action now comes from the table, not a handler, which kills the paste-the-wrong-action hole and the `let _ =` hole outright — a genuine win. But two new silent-failure modes with the same blast radius replace it: a route registered *after* the `route_layer` call is not covered at all (**fail-open**, RC2), and a table key that does not equal the runtime `MatchedPath` denies everything (**fail-closed at API scale**, RC1). The predecessor's §10 route-fold — which *was* structural — was dropped without being superseded. |
| **4. 500s engine.io polling, misses the 101 upgrade** | **Eliminated**, and for exactly the stated reason (verified: `src/server.rs:239-246`, `/socket.io` default path confirmed in socketioxide 0.16.3). The price is that the socket plane now has neither authentication nor authorization — the predecessor's RC4 bypassability bullet, carried forward unresolved. See RC4. |

**New defects the old mechanism did not have:** 405→403 and HEAD→403 with attacker-reachable unbounded
`error`-level audit records; fail-open on routes appended after the layer; a table key that differs
between harness and production; and a `const` that does not compile.

---

## Root causes

### RC1 — The mechanism's key is wrong in every place the document writes it, and the error is API-fatal because the design is fail-closed

Raised by all seven rubrics (design B1, codebase B1/B2/M9, impl B3/B4, comprehension B2, zoom-out B4,
structural B6, style B1/B2). Verified by the orchestrator directly against axum 0.8.7.

`Router::nest` does not create a nested service — it **flattens**, re-registering each inner route on
the outer `PathRouter` at the concatenated path. There is therefore one `route_id_to_path`, and
`MatchedPath` is set from it once, before dispatch. axum's own test asserts that a layer applied
**inside** a nested router observes the **full prefixed template**:

```rust
// axum-0.8.7/src/extract/matched_path.rs:280-297
assert_eq!(matched_path.as_str(), "/{a}/{b}");   // not "/{b}"
```

So the document contains **four** different spellings of its own key and none is right:

| Where | Spelling | Correct? |
|---|---|---|
| §4's 37 table rows | `/history/{id}` (no prefix) | **No** — matches nothing |
| §10 Q1's stated expectation | `/v1/history/{id}` | **No** for production |
| §3 line 45 ("the `/api/v1` router") | implies `/v1/...` keys | **No** |
| Production truth | `/api/v1/history/{id}` | — (`src/server.rs:240` + `src/api/mod.rs:11`) |
| Test-seam truth | `/v1/history/{id}` | — (`src/testing.rs:105`, **no `/api` nest**) |

Two consequences, both fatal as written:

1. **P1 as specified is a total control-plane outage.** Under §3 rule 1, every unmatched key is a 403.
   Keyed as §4 writes them, all 37 routes answer 403 everywhere. Keyed as §10 Q1 expects them, all 37
   answer 403 **in production only** — and §7's audit record does not arrive until P2, so the operator
   gets 403s with nothing in the log naming the action, route or reason.
2. **The plan's own gate cannot catch it.** §1's "`main` and the route tests both go through
   `router_with_auth`" is true of the *layer* and **false of the path prefix** — the only thing this
   mechanism keys on. The harness mounts at `/v1`, production at `/api/v1`. A table keyed for the
   harness passes "all 85 tests still pass" and 403s in production.

And §10 Q2's rationale is false: because `nest` flattens, **both** candidate placements observe the
identical string. Q2 is immaterial to the keys. §10 Q1's dismissal — "if it resolves differently, the
table's keys change and nothing else does" — is **the single most load-bearing wrong sentence in the
document**: resolving it correctly also moves `src/testing.rs` and all nine URIs in
`tests/http_routes.rs`, which the plan lists nowhere.

### RC2 — `route_layer` does not deliver rule 1's guarantee, and silently adds two failure modes the plan does not state

Design B2/B3, codebase B3/B4, impl B4/M3, orchestrator-verified end to end through the axum call
chain.

**(a) Fail-open on append.** "A route added anywhere, by anyone, is dead until it is classified" is
**false**. `route_layer` applies only to routes registered *before* the call — axum's own docs:
*"Additional routes added after `route_layer` is called will not have the middleware added"*
(`axum-0.8.7/src/docs/routing/route_layer.md:4-7`), and the implementation maps over `self.routes` as
they stand (`path_router.rs:326-333`). The repo already carries this warning at
`src/auth/layer.rs:14`. `v1::router()` is a single `.route()` chain whose established style appends at
the **end** (`src/api/v1/mod.rs:13-71`; the queues block was appended exactly that way) — precisely
where a `.route_layer(...)` terminator is bypassed. So the likelier mistake produces a route that is
authenticated but **unauthorized**, with no startup error, no 403 and no test coverage. §3 admits only
the root-router hole, which is the rarer and currently-uninstantiated one. The failure direction is
the opposite of what §3 claims: not "costs availability, not safety", but silent fail-open.

**(b) 405 and HEAD become 403.** Verified through the full chain: `Router::route_layer` →
`PathRouter::route_layer` (`path_router.rs:311-341`) → `Endpoint::layer` (`routing/mod.rs:761-775`) →
**`MethodRouter::layer`, not `MethodRouter::route_layer`** (`mod.rs:770-772`) → which maps the layer
onto the fallback too, `fallback: self.fallback.map(layer_fn)` (`method_routing.rs:990`). That fallback
is what produces the 405. axum's paired tests make the asymmetry explicit (`:1436-1438` vs
`:1421-1423`).

So `PUT /api/v1/history` answers **403 instead of 405**, and because axum routes `HEAD` to `get`
handlers without rewriting the method (`get_accepts_head`, `:1385-1390`), **HEAD on all 24 GET routes
becomes 403**. Both are live behaviour regressions in P1, so §6's "deliberately behaviour-preserving
in tier 1" is **false**; no existing test issues a HEAD or a wrong method, so neither is catchable by
P1's gate. Worse, §7 classifies rule-1 denials as `error`-level "deployment defects, not a caller's
mistake" — so **any authenticated caller can emit unbounded `error`-level audit records by spraying
wrong methods**, poisoning the only signal the plan gives operators.

**(c) What `route_layer` correctly buys, and should be recorded:** 404 is preserved — `route_layer`
leaves `fallback_router` and `catch_all_fallback` untouched (`routing/mod.rs:329-334`), so
`unknown_route_is_not_found` keeps passing. Using `.layer()` instead would break it: the non-`Option`
`MatchedPath` extractor rejects with **500** on an unmatched path. And `OPTIONS` never reaches the
layer, because tower-http's `Cors` short-circuits every `OPTIONS`
(`tower-http-0.6.7/src/cors/mod.rs:679-690`). So the placement choice is **not** cosmetic, as §10 Q2
implies — it is behaviourally load-bearing in a direction the plan never discusses.

### RC3 — Both code artifacts the plan mandates fail to compile, and the role vocabulary they depend on does not exist

Impl B1/B2/B5, codebase M1/M2/M6, design M3. This is the predecessor's RC1-defect-1 and blocker-18
recurring in new clothes: the mechanism is again specified in prose no signature can implement.

- **`identity: Option<Identity>` does not compile.** In axum 0.8, `Option<T>` as an extractor requires
  `T: OptionalFromRequestParts`, a **separate trait** from `FromRequestParts`
  (`axum-core-0.5.5/src/extract/option.rs:38-51`). `Identity` implements only `FromRequestParts`
  (`src/auth/layer.rs:123`); a crate-wide grep for `OptionalFromRequestParts` returns zero hits. The
  rest of the signature is fine — extractor ordering, `MatchedPath` and `Method` all check out.
- **`const CLASSIFICATION: &[(Method, &str, Classification)]` does not compile.** `http::Method`
  carries drop glue via `Inner::ExtensionAllocated(AllocatedExtension(Box<[u8]>))`
  (`http-1.4.0/src/method.rs:44-67`), so it is not `Copy`, `needs_drop` is true, and static promotion
  of the array temporary is refused. Needs a `static`, a `Copy` verb enum (which would *also* fix
  RC2(b) by construction), or `LazyLock`.
- **There is no `Role` type, no ordering, and no path from `Identity.roles` to a decision.**
  `Identity.roles` is a `BTreeSet<String>` whose only accessor is `has_role(&str)`
  (`src/auth/mod.rs:59`, `:117`). §5 gives a prose order and no `&str → rank` map, **no rule for an
  identity holding `{"admin"}` without `{"viewer"}`** — which the shipped `RoleMap` actually produces
  (test at `src/auth/mod.rs:340`) — no rule for an empty role set or an unknown string, and no
  reconciliation between §5's `permits` and §6's `required_role`, two names for one surface.
- **§5's "`RoleMap` already maps provider groups onto these three names" is half false.** It does drop
  unmapped provider groups (`:158-166`), but `RoleMap::parse` accepts **any** target string
  (`:144-153`), and `IMMORTAL_AUTH_DISABLED_ROLES` is `split_roles` of an unvalidated env string
  (`src/auth/config.rs:98`). `IMMORTAL_AUTH_ROLE_MAP=staff=viewR` parses and boots, yielding a
  principal whose role no `permits` arm names — after P1, 403 on everything, with no startup error and
  indistinguishable at runtime from a role-less identity.

The plan also has **no file-change list, no module declaration site, no lookup function signature, no
derives, no 403 response contract** (`AppError::Forbidden` already exists and is the obvious answer —
`src/error/mod.rs:42-44` — and the plan never says to use it), and **no startup-check location**. Four
distinct Zero-Decision Rule failures.

### RC4 — The socket plane makes the plan's headline claim false, and the plan says so itself three sections later

Design B4, zoom-out B3/M7, comprehension B4/M7, structural B5, impl M7, style M3. The single most
important *judgment* finding in this review.

§6 P3's done-column: *"This is what makes tier 2 safe to document."*
§8: the socket plane *"passes through no verifier and no authorization"*, streams history and logs, the
two options are *"undecided"*, and *"tier 2's threat model has a hole that `/api` authorization does
not close, **and saying otherwise would be false**."*

**Both cannot hold, and §8 is right.** Verified: `io.ns("/api", on_connect)` (`src/server.rs:238`);
the SocketIo layer wraps the whole router outside the nest (`:239-246`); `on_connect` performs no
authentication and discards the handshake payload (`src/ws.rs:499-514`); `history:subscribe` (`:550`),
`logs:subscribe` (`:625`) and `metrics:subscribe` (`:714`) are all reachable with no credential.
`src/api/mod.rs:19-21` already states this in a doc comment.

Cross-referenced against §5's role assignment: those three handlers cover `ListWorkflows`,
`ReadWorkflowHistory`, `ReadWorkflowLogs` and `ReadMetrics` — **four of the eleven `viewer` actions,
and the four that carry workflow inputs, outputs and logs.** So after P1–P4 ship in full, the entire
bottom tier of the hierarchy is reachable with **no credential at all**, over a parallel plane, on the
same port.

What P1–P4 actually buy, stated precisely: **they prevent an authenticated `viewer` from mutating and
an authenticated `operator` from purging.** That is real and worth having. It is not what tier 2 means
to an operator who has wired up their IdP.

Three compounding defects:
- **P3's sentence is of negative value**, because it licenses the one documentation change 0002 D8
  commits to ("tier 2 is the recommended default for self-hosted operators who have an IdP") whose
  safety it does not establish.
- **P5 has no gate.** Its done-criterion is "Stated as its own invariant, below" — pointing at a
  section that states a *hole* and two *undecided* options. A phase whose gate is an open question is
  not a phase.
- **P4 before P5 violates live, non-superseded text.** `auth-plan.md` §5 states in bold:
  *"queue-scoped policy must not be enabled until `ws-authz-plan.md` lands."* That file still does not
  exist. The document ships a phase order its own predecessor forbids, and cites §5 as live in §9.

§8 also omits the cheapest of the three available options: **do not register the namespace until it is
authorized** — one line at `src/server.rs:238`. It has a real product cost and may well be rejected,
but omitting the cheapest option from a two-option list, in the section conceding the design is
undecided, is not a neutral omission.

### RC5 — The supersession is not a partition, the document is orphaned, and three sections it blesses as live contradict it

Structural B1/B2/B3/B4/B10, comprehension B5/M6/M7.

The header kills `auth-plan.md` §9 (9.1–9.5), §10's chokepoint paragraph, §16 and §18, then blesses
five sections as standing. **Five of eighteen.** §§1–6, §11, §14, §15, §17 and the rest of §10 fall in
neither list, and a reader cannot determine their status. Three of them are now actively wrong:

- **Live §10 ¶3** (not the chokepoint paragraph, so it stands) mandates `const ROUTES` with
  `v1::router()` **built by folding over it** — "A new route cannot exist without a classification."
  §4 replaces that with a separate table plus runtime denial and **never says the fold is abandoned**.
  0002 D9's parked note still lists "the route fold" among engine-independent work, and
  `http-port-prerequisites.md:483-486` justifies leaving the run-route aliases alone *because* of that
  fold. The live text and the new plan specify two different routers — and the fold is precisely the
  structural guarantee RC2(a) shows the new design lacks.
- **Live §6** pre-rejects *both* of this plan's core choices on the record: "A role enum in Rust |
  Rejected…" (= §5) and "Authorization as a tower layer | Rejected…" (= §3). §2/§3 supply the rebuttal
  but never void §6.
- **Live §13** mandates `GET /api/v1/auth/metrics` — route 38, inside the layer's subtree, absent from
  §4's closed table, therefore **403 by rule 1 the day it lands**. §13 also specifies a Cedar-shaped
  record and an `IMMORTAL_AUTHZ_AUDIT` default of `denials` only, contradicting §7's "one per
  decision". **Live §12** still lists `IMMORTAL_POLICY_DIR`, `IMMORTAL_AUTHZ_AUDIT` and
  `IMMORTAL_POLICY_BYPASS`, all dead with §9. **Live §10 constraint 1** requires the layer to cover
  `/socket.io/*`, which §3 and §8 both contradict. **Live §10 constraint 2** instructs the reader to
  register `/healthz`/`/readyz` after the layers — i.e. outside the chokepoint, silently open.

And the document is **unreachable**: `grep -r authorization-plan` across the repo returns **zero
hits**. `auth-plan.md` still reads `Status: proposed` with no banner and no forward link, so a reader
arriving there reads dead text as live — including §9.2's "This table is the contract … it cannot
drift." 0002's header still reads "Decides for: `docs/auth-plan.md` §9 and §16". The house convention
for exactly this exists and was applied before (0001's sign-off gave `mtls-plan.md` a void-marking
banner). `http-port-prerequisites.md` is never cited, though the plan leans on three of its items and
its status line reads "implemented … **uncommitted**" — so "Depends on: nothing unbuilt" is true only
against an uncommitted tree.

### RC6 — The granularity is unargued and three-quarters unexercised; two of the five phases belong in other documents

Zoom-out B1/B1a/B2/M1/M2/M3, impl M6, design M9, codebase M4/M5.

**The 21-action enum has three behaviourally distinct values.** §5 collapses it onto viewer (11
actions) / operator (8) / admin (2). `permits` cannot tell `ReadCron` from `ReadWorkers`, and nothing
else consumes an `Action`. **Eighteen distinctions nothing reads.** The audit justification fails on
inspection: §7's record carries "action, method, matched path", and the action is a pure function of
`(method, matched_path)` *by construction of `CLASSIFICATION`* — zero information not already in the
two fields beside it.

Zoom-out ran the counterfactual: `GET` → viewer, everything else → operator, plus four exceptions
(`POST /logs`, `POST /logs/v2` → viewer; `DELETE /history/{id}`, `DELETE /queues/{task_queue}` →
admin) reproduces the full design **identically on all 37 routes**. The right conclusion is not to
adopt the heuristic — the 37-row table buys deny-by-default on a route added tomorrow, which is a good
reason for its size — but that **the table earns its keep and the enum does not**, and the plan never
argues the trade.

**The drift problem has a structural fix the plan declares impossible.** §4 concedes a route nothing
classifies cannot be caught at startup and §9 makes the router-walking test a non-goal, both correctly
about axum — and both accept a permanent two-list invariant maintained by discipline. Co-locating the
classification with the registration (one `macro_rules!` row expanding into both the `.route()` chain
and the table) makes drift a **syntax error**, deletes rule 1's entire runtime path, and restores the
guarantee RC2(a) shows is missing. Never mentioned.

**Catalog correctness, three defects the completeness check could not catch:**
- **`ReadQueueDepth` is factually wrong for all four routes it covers**, and §5 grants it to `viewer`.
  `get_workflow_queue` (`src/api/v1/server.rs:708-730`) returns `ClientStartWorkflowOptionsV1` — **the
  caller's workflow arguments**, the same body `run_workflow` deliberately refuses to log
  (`src/api/v1/run.rs:10-16`). `get_activity_queue` returns `RequestStartActivityOptionsV1`.
  `/running-calls` and `/running-activities` return `RunningProperties<..>` — *running* work, a
  different resource. Four payload-returning routes under one action whose name says "depth", with the
  role derived from the name.
- **`CancelQueued` (operator) composes to `PurgeQueue` (admin)**, defeating §4's own justification for
  splitting them: `GET /queues/{task_queue}` hands the operator the ids to iterate
  (`src/api/v1/queues.rs:319-335`).
- **`Classification::Unauthenticated` is dead and unreachable.** No §4 row uses it; the layer sits
  inside `AuthLayer`, which 401s credential-less requests before dispatch
  (`src/auth/layer.rs:107-116`), so "reachable without a role" cannot mean "reachable without
  authentication". No route in the repo needs it today — and the three routes that would
  (`/healthz`, `/readyz`, `/api/v1/auth/metrics`) are the ones live §13/§14 schedule.

**Two phases are not this plan's.** P4 (queue scoping) is, by §3's own words, "a data-layer filter",
not policy — and the filter already exists and is tested (`src/history_metadata.rs:64-111`, `:378-389`,
tests `:979-1042`). The only unbuilt piece is `Identity → Scope`, which needs artefacts the plan never
names (which claim, which env var, and whether a missing claim means `Scope::All` or
`Scope::Queues(vec![])` — opposite answers, neither chosen), and `Identity` has no queue-shaped field.
P4's gate is also **one route out of at least ten** that expose queue-attributable data; after P4 a
principal scoped to queue `a` still reads and *pauses* queue `b` through `GET /queues/{task_queue}`,
which takes the queue off the path. P5 is an undecided design (RC4). **P1/P2 is not a boundary either**
— §3 rule 1 already requires the audit record in P1, so P2 merely widens its call sites, and shipping
enforcement without audit is exactly the configuration in which RC1's outage is unrecoverable.

---

## Deduplicated blockers

| # | Blocker | RC | Raised by |
|---|---|---|---|
| 1 | `MatchedPath` is the full prefixed template; all 37 of §4's keys match nothing | RC1 | all seven |
| 2 | §10 Q1's expected value `/v1/...` is wrong for production (`/api/v1/...`) | RC1 | codebase, impl, design, comprehension |
| 3 | Test seam mounts at `/v1`, production at `/api/v1` — one table cannot satisfy both; the 85-test gate passes while production 403s on all 37 | RC1 | codebase, impl, design |
| 4 | §10 Q2's rationale is false — placement does not affect the keys; and Q2 is not cosmetic, it decides 404-vs-500 | RC1, RC2 | codebase, impl, zoom-out, design |
| 5 | §3 rule 1's "a route added anywhere is dead until classified" is false; a route appended after the layer is **fail-open** | RC2 | design, codebase, impl |
| 6 | `route_layer` wraps the 405 fallback → method mismatch answers 403, not 405 | RC2 | design, codebase, impl |
| 7 | `HEAD` dispatches to `get` without method rewrite → HEAD on all 24 GET routes becomes 403 | RC2 | design, codebase, impl |
| 8 | Rule-1 denials log at `error` as "deployment defects", so any caller can flood the error log via #6/#7 | RC2 | design, codebase, impl |
| 9 | §6 P1's "behaviour-preserving in tier 1" is false, and its gate cannot fail on #6 or #7 | RC2 | design, impl, style |
| 10 | `identity: Option<Identity>` does not compile — `Identity` lacks `OptionalFromRequestParts` | RC3 | impl, codebase, design |
| 11 | `const CLASSIFICATION` cannot be a `const` — `http::Method` has drop glue | RC3 | impl, codebase |
| 12 | No `Role` type, no ordering, no `&str → Role`, no rule for `{"admin"}` without `{"viewer"}` | RC3 | impl, codebase, comprehension |
| 13 | §5's "`RoleMap` already maps onto these three names" is false; nothing validates a role name, so a typo is 403-on-everything with no startup error | RC3 | impl, codebase, zoom-out, design |
| 14 | `permits` vs `required_role` — two names, one surface, never reconciled | RC3 | impl, comprehension |
| 15 | No file-change list, no module declaration site, no lookup signature, no derives, no 403 contract, no startup-check location | RC3 | impl, design |
| 16 | §6 P3's "makes tier 2 safe to document" is contradicted by §8 in the same document | RC4 | design, zoom-out, comprehension, structural |
| 17 | The socket plane leaves 4 of 11 `viewer` actions anonymously readable after P1–P4 | RC4 | design, zoom-out, comprehension |
| 18 | P5 has no done-criterion; its gate points at a section stating two undecided options | RC4 | design, zoom-out, comprehension, structural |
| 19 | P4 before P5 violates live `auth-plan.md` §5 ("not until `ws-authz-plan.md` lands", still absent) | RC4 | structural, design |
| 20 | P4 has no decided source for an identity's `Scope`, and covers 1 of ≥10 queue-exposing routes | RC4, RC6 | design, codebase, zoom-out |
| 21 | The supersession is not a partition — 13 of 18 sections unclassified | RC5 | structural, comprehension |
| 22 | Live §10 ¶3 mandates the route fold this plan abandons without saying so | RC5 | structural, comprehension, design |
| 23 | Live §6 pre-rejects both §3 and §5 on the record | RC5 | structural |
| 24 | Live §13 mandates route 38 (`/api/v1/auth/metrics`), unclassified → 403 on arrival | RC5 | structural, impl, design |
| 25 | Live §12/§13 still specify dead Cedar config and a contradicting audit default | RC5 | structural |
| 26 | Live §10 constraint 1 requires covering `/socket.io/*`, which §3 and §8 contradict | RC5 | structural, comprehension |
| 27 | `auth-plan.md` has no forward banner; nothing in the repo links this document | RC5 | structural, comprehension |
| 28 | `Classification::Unauthenticated` is dead, unreachable, and absent from the table that must contain it | RC6 | comprehension, codebase, impl, design |
| 29 | §4's table is not a faithful rendering of the 3-field const it specifies (2 columns, no `Classification`) | RC6 | structural, comprehension |
| 30 | `ReadQueueDepth` is wrong for all four of its routes; viewer gets caller workflow arguments | RC6 | codebase |
| 31 | `CancelQueued` (operator) composes to `PurgeQueue` (admin) | RC6 | codebase |
| 32 | P1/P2 is not a phase boundary — rule 1 requires the audit record in P1; enforcement without audit makes #3 unrecoverable | RC6 | zoom-out, design, impl |
| 33 | "tier 1"/"tier 2" are never defined and the one pointer cites D9 instead of D8 | — | comprehension |
| 34 | The 21-action enum has 3 behaviourally distinct values; granularity never argued | RC6 | zoom-out, impl, design |

## Majors worth acting on, grouped

**Scope that should be cut or moved.** P4 to its own document (data filter, not policy, by §3's own
words; filter already built and tested; only `Identity → Scope` unbuilt and unspecified). P5/§8 to its
own document with an owner and the third option listed. §10 Q3 (CORS) and Q4 (D7) out of §10 — neither
is a question of this design, and their presence makes the foundation look shakier than it is; §10
should hold exactly the two questions that gate §4. Delete `enum Action` and `required_role` in favour
of a `Role` third column, which also deletes §4's startup check and §5's exhaustiveness paragraph (the
argument is circular — it guards a failure mode that exists only because the enum exists).

**The one startup check that earns its place, and is absent.** Refuse to boot if any
`IMMORTAL_AUTH_ROLE_MAP` or `IMMORTAL_AUTH_DISABLED_ROLES` target is outside
`{viewer, operator, admin}`. 0002 lists this as unbuilt tier-3 work; §5 fixing the set to three names
at compile time makes it cheap, and this plan is what makes it P1-critical. Relatedly:
`IMMORTAL_AUTH_DISABLED_ROLES` **defaults to empty** (`src/auth/config.rs:98`, "Default: none" at
`:28`), so §6's "the only deployment configuration that exists today grants `admin`" is false — a
role-less tier 1 is legal, bootable, reaches every route today, and 403s on all 37 after P1.

**Tests.** §9 correctly declines a router-walking test, then names **no** test that proves
enforcement — candour about an impossible test standing in for a possible one. The needed test is one
`oneshot` per `CLASSIFICATION` row through the shipped router asserting not-403 as `admin`; it catches
blockers 1, 3, 6 and 7 on the first run. Two feasibility notes the plan should claim: the viewer
fixture is constructible today (`DisabledVerifier::new` behind `test_router_with_verifier`,
`src/testing.rs:100-106` — `viewer_verifier()` is a two-line sibling of `admin_verifier()`), and
**CI now runs the suite** (`.gitlab-ci.yml` has a `test` job with Redis), so the predecessor's "no
`cargo test` in CI" blocker is **resolved** and phase gates are enforceable. P1's "200 on
`GET /workers`" criterion is unchecked, though: `get_history` against `unconnected_redis_pool()` is a
**500**, which is why the existing suite uses `/v1/logging/metrics`.

**Claims about the code that need correcting.** "Nothing is passed through extensions" (the identity
is). "`RoleMap` already maps onto these three names" (half false). "already exists" for
`Scope::narrow` (the filter exists; every call site passes `Scope::All`, so the producing side is
absent and the non-`All` branches are exercised only by unit tests). "Three plans have now asked" D7
(this is the fourth). `owner` is `Option<WorkerOwner>`, not `WorkerOwner`. §3's `queues.rs:308-373`
range is one handler too wide — it contains `get_queue:319`, which *does* return `Result` and is the
counterexample to the sentence.

**CORS, corrected in the plan's favour and against it.** A 403 from inside the nest **does** carry
CORS headers, so `auth-plan.md` constraint 3 is met and §10 Q3 is not blocking in the way implied. But
the live defect is larger than stated: `permissive` is the outer layer and its `extend` overwrites
same-named headers, so responses carry `access-control-allow-origin: *` together with
`access-control-allow-credentials: true` — a combination the Fetch spec forbids, so **every
credentialed browser request is already rejected today**. Also: the test seam has no CORS layer, so no
test can assert any of it, and **no phase owns the collapse**.

**Structure and prose.** §3 carries four kinds of content in 72 lines (mechanism, predecessor
litigation, limitations, removed work) with unnumbered and therefore uncitable H3s. §9's non-goals
triplicate §3's limitations and §8's planes — three homes for one concept. Goals, Alternatives
Considered and Risks & Mitigations have **no sections at all**, and the Alternatives Rule is a stated
fail condition of the feature-spec standard (`auth-plan.md` §6 had a five-row alternatives table; the
house pattern was dropped). §6's phase table lost the Rollback column while strengthening the claim
that column evidenced. Three audit-record field lists disagree with each other, and §9 claims a
`tenant` field §7's list omits. Self-narrating candour recurs at ~2.3× the predecessor's rate (six
passages in 253 lines); deleting the editorializing loses information in none of the six. §3's RC1
table argues with a review rather than instructing an implementer and should be cut to two sentences
plus one attribution — while four other litigation passages (the `get_opt` trap above all) genuinely
earn their place and should stay.

---

## On the question of candour doing rhetorical work

The user asked specifically whether §3's "what it cannot do" and §8's "the two planes this does not
cover" are standing in for a design. The review's answer, converged from three rubrics:

**Mostly no, and in one place decisively yes.**

§3's "What it cannot do", §9's non-goals and §2's "what this plan deliberately does not decide" are
**good and should stay**. In each, naming the limit *is* the design: the limitation is accepted on an
argument (no resource records an owner — verified true), the cost is stated, and nothing downstream
depends on the hole being closed. §2's parking of D9 is correctly reasoned and correctly scoped.

**§8 is the exception, and it is the one that matters.** It names a hole on which the plan's headline
deliverable depends, declares the design *undecided*, schedules it last with no gate, and then — three
sections earlier — P3 claims tier 2 is safe to document. That is candour functioning as a **permission
slip**: the hole is converted from a blocker into an accepted limitation *inside the document*,
without the operator who inherits the risk ever being asked. 0002 D8 already commits to recommending
tier 2 as the default for self-hosted operators with an IdP. If this plan lands as written, that
recommendation ships with an unauthenticated read path on the same port.

The remedy is one word of grammar: **§8 is a precondition, not a disclosure.** Give it an owner, a
document name, and a stated gate on the tier-2 claim.

A second, smaller instance: §9's "A test that walks the router. Not possible, and it would prove
classification rather than enforcement" is literally true and correctly reasoned — and is then allowed
to stand in for the enforcement test that *is* possible and would have caught four of this review's
blockers.

---

## Verified correct — do not re-litigate

Recorded so the next pass does not re-open them. Full detail in `orchestrator_verification.md`.

**The catalog.** Exactly 37 `.route()` registrations in `src/api/v1/mod.rs:16-70`; §4's table has
exactly the same 37 method+path pairs over 21 distinct actions; **every path string and parameter name
matches character-for-character** (`{id}`, `{task_queue}`, `{workflow_id}`, `{activity_id}`) modulo
the prefix. 29 + 8 `queues.rs` routes = 37, as claimed. §5's assignment covers all 21 with none
unassigned or duplicated. No `GET` in the catalog mutates. The predecessor's §9.2 row defects are all
fixed. **`POST /activity/run` → `RunCall` is correct**: `/run/activity` and `/activity/run` are
aliases of one handler that dispatches a **Call** onto `call_queue`
(`src/api/v1/run.rs:56-77` → `src/service.rs:2411-2441`), not an activity.

**§2's premise.** `owner` is `Option<WorkerOwner { worker_id, instance_id }>`
(`src/history_metadata.rs:25-29`, `:35`), and a full-crate grep finds **no** human-creator field on any
persisted resource, cron definitions included. "No resource in Immortal records whose it is" holds and
does support parking D9 for owner-scoped policy.

**The `get_opt` trap.** `get_opt` has no `None` on the success path (`:114-216`, ends `Ok(Some(..))` at
`:200`) and fabricates `task_queue = "default"` at **exactly line 142**. Fetch-then-authorize would
have decided against invented data. The plan's best catch; keep it. Live symptom worth adding:
`GET /history/{id}` already answers 200 with a fabricated record for any well-formed id.

**`Scope` / `EffectiveQueues`.** Exist at `:64-111`; an empty permitted set short-circuits to `Empty`
at `:95` and `get_all` returns `Ok(vec![])` **before Redis** at `:384-387`; the
`unwrap_or_default()`-into-"no filter" trap is documented in-source at `:52-63`; unit tests at
`:979-1042`. Live code, not dead.

**The four bare-`Json` handlers** are exactly as described, and §3's conclusion that their missing
error channel does not affect authorization correctness is **right** — the 403 is the layer's,
produced before the handler runs.

**`/socket.io`.** Outside the nest; the path is `/socket.io` from socketioxide's default
(`socketioxide-0.16.3/src/io.rs:104`/`:78`; match at `engineioxide-0.16.2/src/service/mod.rs:152-157`).
RC1 defect 4 is genuinely eliminated. Note the socket.io *namespace* is literally `"/api"`
(`src/server.rs:238`) and is protocol-level, unrelated to the axum nest — worth one clause, since a
reader grepping to verify finds `"/api"` and may conclude the opposite.

**§1 in full**, including the 85-test count (exact: 69 under `src/`, 16 under `tests/`),
`the_shipped_router_authenticates_before_dispatch`, `IMMORTAL_AUTH_MODE` having no default, and tier
1's issuer `immortal:auth-disabled`. **§8's gRPC claim** (mTLS or nothing, `src/tls.rs:75-87`).
**Two CORS layers** at `:227`/`:241` and `:244`. **`MatchedPath` yields the template, not the concrete
path**, and is available before dispatch. **404 is preserved** by `route_layer`. **`axum::Router`
exposes no route enumeration** — still true. `strum` with `derive` is already a dependency
(`Cargo.toml:54`), so variant enumeration needs no new crate.

**Resolved since the predecessor review:** the missing `[lib]` target, the test seam, and the absent
`cargo test` CI job are all closed by the implemented `http-port-prerequisites.md`. RC2, RC3 and RC5 of
the predecessor are genuinely gone — RC2/RC3 dissolve with D9's parking. Only RC1 (relocated) and
RC4's bypassability bullet survive.

---

## Remedy path

| | Change | Effort |
|---|---|---|
| **R1** | **Settle the key before writing anything.** Move the root composition into the library — one `pub fn app_router(auth) -> Router` doing `Router::new().nest("/api", router_with_auth(auth))` — and have both `src/server.rs:240` and `src/testing.rs:105` call it, so harness and production produce identical `MatchedPath` values. Key the table on `/api/v1/...`. Close §10 Q1 and Q2 in the document citing `axum-0.8.7/src/extract/matched_path.rs:280-297`; neither is actually open. Then write §4's 37 rows **once**. | the critical path — nothing else is safe until this lands |
| **R2** | **Fix rule 1's three defects together.** Install the layer where appending cannot escape it (`route_layer` on `api::router()` inside `router_with_auth`), or adopt the macro co-location that makes drift a syntax error. Distinguish "path absent under every method" (403 + `error`) from "path present, method absent" (call `next`, let axum answer 405). Normalise `HEAD` to `GET` before lookup. Delete the "added anywhere, by anyone" claim and restate the guarantee with its real boundary. Record that `OPTIONS` never reaches the layer. | the largest single edit |
| **R3** | **Make the two code artifacts compile, and build the role vocabulary.** Choose `identity: Identity` or add `OptionalFromRequestParts`; choose `static`/`Copy`-verb-enum/`LazyLock` for the table (the `Copy` verb enum also fixes R2's method dimension); declare `Role` with its ordering, its `&str` mapping, its unknown-name policy and its set-vs-minimum rule; reconcile `permits` and `required_role` to one name; name `AppError::Forbidden` as the 403; add the file list, the module declaration, the lookup signature, the derives and the startup-check call site. | unblocks units 1–13 of P1 |
| **R4** | **Make §8 a precondition.** Delete P3's "safe to document" sentence; move the tier-2 gate to 0002 D8, conditioned on the socket plane *and* D7. Give the socket plane an owner, a document name and a real gate, and list the third option (do not register the namespace). Either front-load it or state plainly that P1–P4 restrict mutation only. Reorder P4 after it, or supersede `auth-plan.md` §5's prohibition with a restated reason. | table rewrite + one decision |
| **R5** | **Redraw §6.** Merge P2 into P1 (rule 1 already requires the record, and enforcement without audit makes R1's failure unrecoverable). Cut P4 to its own document. Restore a Rollback column or weaken the independence claim. Add the per-row `oneshot` sweep and the role-map target validation as P1 criteria. Replace "all 85 tests still pass" with "the full suite passes and no previously passing test changes behaviour". | table rewrite |
| **R6** | **Close the supersession.** Replace the header's two lists with a complete 18-row per-section disposition table for `auth-plan.md`; add §6, §10 wholesale, §12's Cedar half, §13 and §14 to the superseded set (or classify each explicitly). Put a status banner and forward link atop `auth-plan.md`; add this document to 0002's "Decides for" and to `http-port-prerequisites.md` §8. Add a companion-document register. State that the route fold is abandoned and that rule 1 is the price. | mechanical, and it is what makes the rest checkable |
| **R7** | **Cut the granularity and fix the catalog.** Replace `enum Action` with a `Role` third column, deleting §4's startup check and §5's exhaustiveness paragraph; or keep the enum and *argue* it. Fix `ReadQueueDepth` (split queued-vs-running, and reconsider viewer on routes returning caller arguments); resolve `CancelQueued` vs `PurgeQueue`; delete or justify `Unauthenticated`; classify the three routes live §13/§14 create. | small, high value |
| **R8** | **Prose.** Cut §3's RC1 table to two sentences plus one attribution; delete the six self-narrating passages; collapse the three audit field lists into §7 and add `tenant`; add Goals, Alternatives Considered and Risks sections; number §3's subsections; add a date, Audience and owner to the front matter; fix the `§7`→`§8` pointer and the bare `§9.1`. | ~20 lines of deletion plus three new sections |

**Answer D7 in parallel, not first — but stop carrying it.** The plan is right that D7 needs no code
from it and can void its value. It is wrong to schedule it a fourth time in a phase table with no
owner and no exam. D7 is fact-finding about deployment manifests; it does not block the middleware,
which is worth having either way. What it blocks is the *claim*. Gate the tier-2 documentation change
on D7 **and** the socket plane, in 0002 D8 where that claim lives, and remove D7 from this plan's §10.
Four plans have now asked it; a counter copied without incrementing has stopped being evidence.

---

## Note on scope vocabulary

Recorded because it is a standing project-wide ambiguity and this document touches it. Census:
`tenant` is the decided axis (0001 D3) and is live in code (`src/auth/mod.rs:55` and 24 occurrences
over 7 files); `namespace` is reserved for Kubernetes; casbin's `dom` survives only in historical docs
with zero occurrences under `src/`; and the axis the data actually supports is `task_queue`, via
`Scope`/`EffectiveQueues`. **This document adds no fourth word, which is correct.** What it does not do
is state that these are two different axes — one named and unenforceable, one unnamed and real. §9 is
the right home for that sentence.
