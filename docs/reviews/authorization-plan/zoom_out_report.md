# Zoom-out (simplicity & scope) — `docs/authorization-plan.md`

**Verdict: revise.** Not replace. The mechanism is the right one and it genuinely closes RC1: a
pre-dispatch `route_layer`, no resource entities, no extension marker, no post-hoc 500. That is a real
improvement over the superseded §9/§10 and the §3 RC1 table is honest about why. What needs revision
is the *size* of the artifact (B1, B2), the defensibility of its headline claim (B3), and the fact
that its central data structure is keyed on a value the plan has not verified and has already written
down in the wrong format (B4).

**§4's completeness claim is accurate** — 37 `.route()` calls in `src/api/v1/mod.rs:13-71`, and §4's
table covers all 37 with no phantom rows. That property is rare and the plan should keep it.

## Blockers

### B1 — §4+§5: the 21-action enum has 3 behaviourally distinct values. It is an indirection with no reader
Enumerating §5's assignment against §4's 21 actions:
- **viewer (11 actions, 21 routes):** `ListWorkflows`, `ReadWorkflowHistory`, `ReadWorkflowLogs`,
  `ReadMetrics`, `ReadAlerts`, `ReadWorkers`, `ListTaskQueues`, `ReadRegistry`, `ReadQueueDepth`,
  `ReadCron`, `ReadQueues`
- **operator (8 actions, 14 routes):** `RunWorkflow`, `RunCall`, `KillWorkflow`, `CreateCron`,
  `UpdateCron`, `DeleteCron`, `ControlQueue`, `CancelQueued`
- **admin (2 actions, 2 routes):** `DeleteWorkflowHistory`, `PurgeQueue`

11 + 8 + 2 = 21, so the enum has **three** distinguishable values in v1 and **eighteen** distinctions
that nothing reads. `permits` cannot tell `ReadCron` from `ReadWorkers`; nothing else consumes an
`Action` at all.

**The audit justification does not survive contact with §7.** §7's field list is "action, method,
matched path, …". The action is a pure function of `(method, matched_path)` *by construction of
`CLASSIFICATION`* — the table is the only thing that produces it. So the action field carries zero
information not already in the two fields beside it in the same record.

The one genuine thing an action name buys is grouping the five alias pairs (`POST /run/workflow` +
`POST /workflow/run`, both marked `// DEPRECATE` at `src/api/v1/mod.rs:15` and `:19`) under one stable
name that survives a path rename. That is worth a sentence, not an enum.

**§5's exhaustiveness argument is circular.** "Adding an `Action` variant without assigning a role is
a compile error" protects against a failure mode that *only exists because the enum exists*. If the
table's third element is a `Role`, you cannot write a row without one — the compiler enforces it
structurally, for free, and strictly more tightly. Same for §4's **startup check**: it catches "an
action nothing routes to", a defect unreachable once actions are not a separate namespace from routes.

**Cut:** delete `enum Action`, delete `required_role`, delete §4's startup check, delete §5's
exhaustiveness paragraph. §4's second column becomes one of three words.

### B1a — the counterfactual, with the numbers
A per-method default plus a short exception list is **exactly equivalent** to the proposed decision
function: default `GET` → viewer, everything else → operator; exceptions `POST /logs` → viewer,
`POST /logs/v2` → viewer, `DELETE /history/{id}` → admin, `DELETE /queues/{task_queue}` → admin.
**Four rows reproduce the full 37-route/21-action design with no behavioural difference whatsoever** —
not approximately, identically, on all 37 routes.

I am nonetheless **not** recommending the method heuristic, and the plan should say why, because it
currently never argues granularity at all. The 37-row table buys exactly one thing the heuristic
cannot: a route added tomorrow is **denied** rather than silently defaulted. A future
`DELETE /tenants/{id}` lands as operator under the heuristic and as 403 under the table. That is the
whole justification for the table's size, it is a good one, and §3 rule 1 is where it lives. **But it
justifies the *table*, not the *enum*.** The two are separable decisions and the plan treats them as
one. Keep 37 rows of `(Method, path, Role)`; drop the 21 names in between.

### B2 — §3/§4/§9: the plan declares the drift problem unsolvable and settles for runtime denial. The structural fix is available and not considered
§4: "a route nothing classifies cannot be checked at startup, because `axum::Router` exposes no route
enumeration … rule 1 handles it at runtime instead, by denying." §9 then makes "a test that walks the
router" a non-goal, "Not possible." Both statements are true about axum and both accept a permanent
two-list invariant maintained by discipline: `v1::router()` is one list of 37 registrations,
`CLASSIFICATION` is a second list of 37 rows, and nothing but a human keeps them in correspondence.

**The cheaper design is one list.** Co-locate the classification with the registration — a
`macro_rules!` row taking `(method, path, handler, role)` that expands *twice*: once into the
`.route()` chain and once into the `&[(Method, &str, Role)]` const. Each row is written once, used
twice, and cannot be half-written.

What that deletes, beyond the enum already cut in B1:
- §3 **rule 1 becomes unreachable** — an unclassified route is not a runtime condition, it is a syntax
  error. The 403-on-unclassified path, its `error`-level audit record, and §7's "denials from rule 1
  log at `error`" paragraph all go.
- §4's startup check (already cut in B1).
- §9's "not possible" non-goal becomes "unnecessary".
- The whole class of "someone registers a route on the root router" is narrowed, because the
  registration macro is the only way to add a `v1` route.

This is the single largest simplification on the table and the plan does not mention it. A plan whose
answer to "how do we keep two lists in sync" is "we deny at runtime when they diverge" has accepted
the divergence as permanent.

### B3 — §6 P3's tier-2 claim is not defensible, and §8 is why
P3's "Done when" ends: "This is what makes tier 2 safe to document." It is not, and §8 says so three
sections later. Verified: `io.ns("/api", on_connect)` (`src/server.rs:238`); the SocketIo layer wraps
the **whole** router, outside `.nest("/api", …)` (`:239-246`); `src/api/mod.rs:19-21` states this in a
doc comment — "The websocket plane is therefore still unauthenticated"; the namespace's handlers are
`history:subscribe` (`src/ws.rs:550`), `logs:subscribe` (`:625`), `metrics:subscribe` (`:714`). No
verifier, no credential, no `Identity`.

Cross-referencing B1's role breakdown: **those three handlers cover `ListWorkflows`,
`ReadWorkflowHistory`, `ReadWorkflowLogs` and `ReadMetrics` — four of the eleven `viewer` actions, and
the four that matter.** So after P1–P4 ship in full, the entire bottom tier of the hierarchy is
reachable with **no credential at all**, over a parallel plane, on the same port.

What P1–P4 actually buy, stated precisely: **they prevent an authenticated `viewer` from mutating, and
an authenticated `operator` from purging.** That is real and worth having. It is not what tier 2 means
to an operator who has wired up their IdP — they will reasonably assume their directory cannot read
workflow payloads and logs, and it can.

P1–P4 are not of negative value in themselves. **P3's sentence is**, because it licenses the one
documentation change (0002 D8's "tier 2 is the recommended default") whose safety it does not
establish. Delete that sentence; move the tier-2 documentation gate to P5's completion.

**On ordering:** the socket plane should be P1 or the namespace should close. The plan lists two
options in §8 while omitting **the third, which dominates both on cost**: do not register the
namespace until it is authorized — one line at `src/server.rs:238`. It has a real product cost (the UI
loses live history, logs and metrics) and the plan may well reject it, but omitting the cheapest
option from a two-option list, in the section conceding the design is undecided, is not neutral.

### B4 — §10 Q1 and Q2 are the same question; §3 answers it as decided; §4's 37 keys are already in a format Q1 contradicts
Three statements that cannot all stand:
1. §3: "One `route_layer` on the `/api/v1` router, inside `AuthLayer`" — stated as the design.
2. §10 Q2: "Where does the layer go: `route_layer` on `v1::router()` or on the `/api` nest?" — stated
   as open, with the distinction characterised as cosmetic.
3. §10 Q1: "The design rests on it being `/v1/history/{id}`" — while **every one of §4's 37 rows is
   keyed `/history/{id}`, with no prefix at all.**

So the table is already inconsistent with the plan's own statement of what its keys will be. And Q2 is
not cosmetic: layer placement determines whether routing has happened when the middleware runs, and
therefore whether `MatchedPath` is populated at all. Q1 is not independent of Q2 — it is a function of
it.

**As written this is a proposal, not a plan.** Its central mechanism reads a value whose content is
unverified, and its largest artifact — 37 hand-written keys — is the thing that must be rewritten if
either question resolves differently. "Verify before P1" is too late; the table should not be written
until both are answered, which is an afternoon reading axum 0.8.7. Resolve, then write §4 once.

## Majors

- **M1 — §6 P4 (queue scoping) is not in this plan's scope, by the plan's own argument, and most of it
  is already built.** §3 states it plainly: "Queue scoping does not go through policy. It is a
  data-layer filter." A data-layer filter is then listed as a phase of an authorization plan. Verified
  as already existing and tested: `EffectiveQueues` and `Scope::narrow`
  (`src/history_metadata.rs:74`, `:88-105`); Lua-side consumption with `Empty` short-circuiting before
  Redis (`:378-389`); unit tests at `:979-1014`. The *only* unbuilt piece is `Identity → Scope`, and
  that needs artefacts the plan never names: which claim carries the permitted queues, what env var
  configures its name, how it maps, and what an identity with no such claim resolves to (`Scope::All`
  or `Scope::Queues(vec![])` — opposite answers, both defensible, neither chosen). `Identity` has no
  queue-shaped field today (`src/auth/mod.rs:49-59`). **Cut P4 to its own document.** Different
  mechanism (data filter, not deny), different failure mode (wrong results, not 403), different
  unbuilt surface (claim plumbing).
- **M2 — §6 P1/P2 is not a phase boundary.** §3 rule 1 already requires the audit record in P1; §7's
  field list is what that record must carry; P2 is then "audit record on every decision". The record
  exists in P1 and P2 merely widens its call sites. No deployable state in between, no rollback that
  distinguishes them. Merge P2 into P1.
- **M3 — §6 P3's substance is one integration test and a doc change, and P1's exam already depends on
  P3's prerequisite.** P1's "Done when" includes "a `viewer` identity gets 403 on `DELETE /history/{id}`"
  — which requires a non-admin identity, i.e. P3's subject matter. In practice it is cheap, and the
  plan should say where from: `src/testing.rs:86` already has `admin_verifier()` building a
  `DisabledVerifier` with a role set, so `viewer_verifier()` is a two-line sibling. The plan proposes
  new test scaffolding without naming the existing utility it extends. **Net on §6:** five phases
  collapse to **one phase (layer + table + audit, behaviour-preserving in tier 1), one integration
  test, and two separate documents**. That matches the actual size of the work.
- **M4 — D7: asking a fourth time, in a phase table, is an evasion — but the fix is a scope gate, not
  a sequencing note.** 0001's "Still open" asks it; 0002's "Still open" item 3 asks it; the
  predecessor review said it "can invalidate the value of this entire plan without invalidating a line
  of its code". This plan reproduces that sentence and then schedules P1–P5 regardless, with no owner,
  no deadline and no exam. The honest structure: D7 is fact-finding about deployment manifests,
  costing no code, and it does not block the middleware. What it blocks is the *claim*. So ship the
  middleware without D7; gate the **tier-2 documentation change** on D7 *and* on §8's socket plane,
  in 0002 D8's consequences where the tier-2 claim lives; and move D7 out of this plan's §10 entirely.
- **M5 — §5's "the hierarchy lives here and nowhere else" is false, and the plan's own
  anti-dual-surface argument demands closing it.** `RoleMap::map` drops unmapped **provider** roles
  (`src/auth/mod.rs:158-160`) but places no constraint on the **target** names
  (`:144-153` collects whatever strings the operator wrote). So `immortal-ops: operater` produces an
  identity whose role no `permits` arm names — 403 on everything, indistinguishable at runtime from a
  role-less identity. 0002 lists this validation under "Tier 3 work that does not exist", and it is a
  tier-2 defect. One line, where §4's startup check used to be: refuse to boot if any role-map target
  is outside `{viewer, operator, admin}`. **This is the only startup check that earns its place, and
  it is the one the plan does not have.**
- **M6 — Heilmeier: no cost, no effort, no timeline, no rollback.** Objectives, state of the art and
  new approach are clear and well argued. Missing: how much work each phase is, in what order beyond
  "P1 first", and what rolling back looks like. Sizing the rows would have surfaced M1 and B3 without
  review.
- **M7 — Does the candor substitute for design? In one place, yes.** §3's "What it cannot do", §9's
  non-goals and §2's "what this does not decide" are genuinely good and should stay — all cases where
  naming the limit *is* the design: the limitation is accepted on an argument, the cost is stated, and
  nothing downstream depends on the hole being closed. **§8 is the exception, and it is the one that
  matters.** It names a hole on which the plan's headline deliverable depends, declares the design
  "undecided", schedules it last, and then P3 claims tier 2 is safe to document. That is candor
  functioning as a permission slip: the hole is converted from a blocker into an accepted limitation
  inside the document, without the operator who inherits the risk ever being asked. The remedy is one
  word of grammar: **§8 is a precondition, not a disclosure.**
- **M8 — What the plan is not doing that it must, at scope level.** (1) Resolve Q1/Q2 before writing
  §4. (2) Name the socket plane's owner and gate the tier-2 claim on it. (3) Validate role-map targets.
  (4) State the granularity trade — as written the plan never argues why 21 actions rather than 3
  roles, and the answer turns out to be "nothing; the table is what earns its keep".

## Nits

- **N1 — §3, RC1 table:** "§7 covers it separately" for `/socket.io`. §7 is the audit record; §8 is
  the planes. §6 P5 points at §8 correctly, so this one cross-reference is stale.
- **N2 — §4:** `PurgeQueue`'s one-sentence justification is the only per-action rationale in a 21-row
  catalog. Under B1 it disappears with the enum; if the enum survives, the other twenty rows need the
  same sentence or none of them does.
- **N3 — §10 Q3 (CORS) does not belong here.** Verified: `CorsLayer::very_permissive()` at
  `src/server.rs:227`, applied `:241`; `CorsLayer::permissive()` at `:244`. Two layers, pre-existing,
  with a known fix. That is a bug report, not an open question of this design, and its presence makes
  the plan's foundation look shakier than it is — two of four "open questions" (Q3, Q4) are not about
  this plan. Cut both; §10 should have exactly the two questions that gate §4.
- **N4 — §9:** "A test that walks the router. Not possible" — true of axum, moot under B2.
- **N5 — §1 says 85 tests; 0002 says 83.** Harmless drift, but 0002's "Already true in code" block is
  the one both documents cite as authoritative.

## Summary of cuts and restructures

| | Change | Effect |
|---|---|---|
| **Cut** | `enum Action` (21 variants), `required_role`, §4's startup check, §5's exhaustiveness paragraph | Table's third column becomes `Role`. Same behaviour on all 37 routes. |
| **Restructure** | Co-locate classification with route registration (one macro, one list) | Deletes rule 1's runtime path, §7's `error`-level paragraph, §9's "not possible" non-goal; makes drift a syntax error. |
| **Cut to its own doc** | P4, queue scoping | It is a data filter, not policy (§3 says so); the filter already exists and is tested; only `Identity → Scope` is unbuilt and it is unspecified. |
| **Cut to its own doc** | P5 / §8, socket plane — with a third option listed (close the namespace) and an owner | It is the plane that decides whether any of this closes tier 2. |
| **Merge** | P2 into P1; P3 into "one integration test" | §6 becomes one phase, one test, two documents. |
| **Delete the sentence** | P3's "This is what makes tier 2 safe to document" | Move the tier-2 gate to 0002 D8, conditioned on §8 *and* D7. |
| **Move out** | §10 Q3 (CORS) and Q4 (D7) | §10 keeps only the two questions that gate §4. |
| **Add** | Role-map target validation at startup | The only startup check that earns its place. |
| **Sequence** | Answer Q1+Q2, *then* write §4's 37 rows once | Today every row is keyed in a format Q1 contradicts. |

What remains is roughly: one `route_layer`, one 37-row `(Method, path, Role)` table co-located with
the router, one `permits` function over three role names, one audit record, and one startup check.
That is the smallest thing that closes §1's gap on the `/api` plane — and it is a materially smaller
document than the one under review, with the same enforceable property.
