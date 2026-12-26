# Design Report — `docs/authorization-plan.md` revision 2

**Lens:** `egm-design` (architecture & design critic) · **Standard:** `feature-spec-standard.md`
**Target:** `docs/authorization-plan.md` (403 lines, revision 2) · **Verdict:** revise

---

## Headline

Revision 2 is a real advance: the mechanism's load-bearing structural claim (§5.2) is now **correct**,
verified end to end against axum 0.8.7, and R1 is genuinely closed in design. But the document breaks
three things revision 1 had right, leaves one fail-open hole in the new rule set, and the **one
decision it asks sign-off for (§6's payload line) rests on a premise that is false in the code**. R8
is not closed at all.

## R1–R8

| | Verdict | Where |
|---|---|---|
| **R1** | **Answered** | §5.1. `app_router` is the right move; `/api/v1/...` is the right key; both revision-1 "open questions" correctly closed with the correct citation (re-verified `matched_path.rs:280-297` and `PathRouter::nest` at `path_router.rs:206-244` — `nest` flattens, so one `route_id_to_path`, one `MatchedPath` insertion at `:388-399`, set **before** method dispatch). Residual: the `.uri(` count (M10) and the overstated "compose identically" (M8). |
| **R2** | **Partially answered** | §5.2's placement claim is **correct and rigorously verified**. HEAD, 404, OPTIONS and the withdrawal are all right. But rule 2 introduces a **new fail-open** (B2) and non-`Verb` methods are unspecified (B6), which also invalidates §10's amplifier claim. |
| **R3** | **Substantially answered** | §7. `static` + `Copy` `Verb` does compile; `Role` with `Ord`, `effective_role() -> Option<Role>`, the unknown-name policy, the `permits`/`required_role` reconciliation, `AppError::Forbidden` (verified `src/error/mod.rs:44`, `:131-138`), the file list and `validate_role_names` all present. Residual: no layer signature and no stated identity-extraction contract (M9); "both startup checks" undefined (M5). |
| **R4** | **Partially answered — restated in the part that matters** | §8 deletes P3's sentence, lists the third option, moves the gate to 0002 D8 (verified `:77-83`; "Decides for" now names this plan at `:9-10`), and says plainly "P1 and P2 restrict mutation. They do not restrict reading." That is real. But it is **still a disclosure** on the point that counts: the exposure is materially understated (B7), and the plane is still scheduled after enforcement with its gate in another document. |
| **R5** | **Partially answered** | §9 merges P1/P2 with the right reason, moves queue scoping out, restores the Rollback column, adds the sweep and role-map validation, replaces "all 85 tests pass". Then breaks it: one criterion is **unsatisfiable** (B5), the sweep asserts a route that does not exist (B5), and the P2 rollback **does not work** (B4). |
| **R6** | **Partially answered** | 18-row disposition complete and checked against the real document; banner present (`auth-plan.md:5-10`) and consistent; `http-port-prerequisites.md:527-530` and 0002 updated; companion register exists; fold abandonment stated. Broken by **three "Live" rows that contradict this plan** (B8). |
| **R7** | **Partially answered** | `ReadQueueDepth`'s split is **correct and well-reasoned** (verified below). `Unauthenticated`'s deletion is right. The `PurgeQueue` answer is right for the wrong reason (M3). But the payload line is **unsound** (B1) and five catalog keys are **mis-keyed** (B3). |
| **R8** | **Not answered** | Replaced one failure mode with another. |

---

## Verified correct this pass — do not re-litigate

- **§5.2's structural claim is TRUE**, and it is the design's load-bearing safety property.
  `api::router()` is `Router::new().nest("/v1", v1::router())` (`src/api/mod.rs:10-12`), and
  `PathRouter::nest` (`path_router.rs:221-241`) flattens every inner route into the outer
  `PathRouter` at the concatenated path. By the time `router_with_auth` calls `route_layer`, all 37
  routes are in `self.routes` and `PathRouter::route_layer` (`:326-333`) maps over every one. A route
  appended at the end of `v1::router()`'s chain is registered *before* the nest, therefore before the
  layer. Revision 1's equivalent claim was false; **this one holds**.
- **Rule 2's mechanics work.** `Router::route_layer` → `PathRouter::route_layer` → `Endpoint::layer`
  → `MethodRouter::layer`, which maps the layer onto the fallback too (`method_routing.rs:967-993`,
  `fallback: self.fallback.map(layer_fn)` at `:990`; paired `layer`/`route_layer` tests at
  `:1412-1438` make the asymmetry explicit). So a wrong-verb request **does** reach the layer,
  `MatchedPath` **is** populated (set at `path_router.rs:388-399` on path match, independent of
  method), and calling `next` reaches the 405 fallback. Claim 3's mechanics are sound; its *policy* is
  not (B2).
- **Claim 4 holds.** `route_layer` leaves the fallback routers untouched; an unmatched path never
  reaches the layer and 404 survives.
- **Claim 5 holds.** `get_accepts_head` (`method_routing.rs:1384-1390`) confirms a GET-only method
  router answers HEAD via the `get` route with the method unrewritten, so layer-level HEAD→`Get`
  normalisation is both necessary and sufficient. No route in the repo registers `head`.
- **Claim 6 holds.** `Verb`/`Action` as fieldless `Copy` enums + `&str` have no drop glue; even
  `const` would now promote.
- **Claim 7 — the catalog is arithmetically right.** Exactly 37 `.route()` registrations in
  `src/api/v1/mod.rs:16-70`; 38 rows numbered contiguously; 23 distinct actions; viewer 11 /
  operator 11 / admin 1 = 23, none unassigned or duplicated. P2's denied-route list is **exactly**
  the operator+admin set, checked row by row. `get_call_queue` exists as a handler but is unregistered
  and correctly absent.
- **Claim 10 holds:** `admin` holds exactly one action.
- **Claim 11 holds:** `RoleMap::parse` accepts any target string (`src/auth/mod.rs:134-156`), `map`
  drops unmapped provider groups (`:159-166`), nothing validates targets, and `split_roles` of
  `IMMORTAL_AUTH_DISABLED_ROLES` is likewise unvalidated (`src/auth/config.rs:98`, `:220-222`). §7's
  correction of revision 1 is accurate.
- **§5.5's premises hold:** `WorkflowHistoryMetadata::owner` is
  `Option<WorkerOwner { worker_id, instance_id }>` (`src/history_metadata.rs:26-35`); `get_opt`
  fabricates `task_queue = "default"` at exactly `:142-145` and never returns `None` on the success
  path; the four bare-`Json` queue handlers are exactly as described (`src/api/v1/queues.rs:308`,
  `:337`, `:349`, `:361`).
- **Cross-document consistency (claim 14) is sound**, with one stale status line (N6).

---

## Blockers

### B1 — The payload line, the one decision needing sign-off, rests on a false premise. `BlobRef` is not a reference.
**Scope:** §6 (249-256), §13 Q1, §1 goal set.

§6 claims: "`GET /history/{id}` returns `args` as `BlobRef`s and stays viewer; fetching the blob
becomes operator." The first half is true only in type, not in content.

`BlobRef` is `{ path, size, present, loaded, data: Option<Vec<u8>>, metadata }`
(`src/history.rs:1167-1175`), and `get_blob_ref` (`:1039-1078`) **inlines the blob body whenever it is
under `max_size`, which defaults to 100 000 bytes** (`:1045`, `:1057-1067`:
`loaded: true, data: Some(data)`). `WorkflowHistoryMetadata::get_opt` calls it with `max_size = None`
for every arg and for the output (`src/history_metadata.rs:150-179`), **unconditionally — the `full`
flag only gates the activities list** (`:185-198`).

Consequences:
- **Route 7 `GET /history/{id}` (viewer) returns the caller's workflow arguments and the workflow
  output verbatim** for any payload ≤100 KB.
- **Route 6 `GET /history` (viewer) returns them in bulk.** `get_history` passes `full = false`
  (`src/api/v1/server.rs:329`) — which changes nothing about args — and `get_all` loops `get_opt` per
  id (`src/history_metadata.rs:409-414`) up to `HISTORY_MAX_LIMIT`.
- So `ReadWorkflowPayload` at operator protects exactly one thing: payloads **over 100 KB**. `viewer`
  still means "may read workflow payloads", precisely the defect §6 says it is fixing, and the same
  data `run_workflow` refuses to log at any level (`src/api/v1/run.rs:10-16`).

This is not a wording fix. Either the line moves (`ReadWorkflowHistory` and `ListWorkflows` become
operator, which guts `viewer`), or `get_opt` must stop inlining on the HTTP read path (a code change
this plan does not own and does not list), or the payload boundary is abandoned and said so. **Do not
take sign-off on §6 until this is resolved**; the signer is being shown a boundary that does not
exist.

### B2 — Rule 2 is fail-open on method addition. Goal 3 is false again, in a new way.
**Scope:** §5.3 rule 2 (149-151), §1 goal 3, §5.3 "The boundary on goal 3".

Rule 2 says: path present in the table, this verb absent → call `next`, let axum answer 405. That
inference is only valid if *the table's verb set equals the router's verb set for that path*. It does
not have to.

Add `.route("/history/{id}", put(server::replace_history))` — or any new method on any of the 15 paths
that already appear in the table — and forget the table row. The path **is** present, the verb **is**
absent, so rule 2 fires and the request is passed straight through to a live mutating handler **with
no authorization check, no audit record, and no 403**. Axum merges method routers for the same path,
so this is the single most likely way this API grows (the repo already has four paths carrying two
methods each).

This is the same fail-open the review graded a blocker in revision 1, relocated from the path
dimension to the method dimension — and it is worse, because revision 1's version required appending
after a layer call, whereas this one requires only adding a verb. Goal 3 is therefore still false, and
§5.3's "boundary on goal 3" paragraph does not name this case.

**Rules 1, 2, 3 are not jointly coherent:** rule 1's deny-by-default is keyed on *path*, while axum
dispatches on *(path, method)*, and rule 2 is exactly the gap between the two.

**Recommended fix:** do not pass through. Synthesise the 405 **in the layer**, from the table: path
present, verb absent → respond `405` with an `Allow` header built from the table's verbs for that
path. That is fail-closed, produces a *more* correct 405 than axum's (the `Allow` header becomes
table-derived), removes the amplifier question entirely, and makes the table authoritative in the one
dimension where it currently is not. It costs one match arm.

### B3 — Five catalog keys do not match the registered route templates.
**Scope:** §6 rows 34, 35, 36, 37, 38.

`MatchedPath` is the registered template **including parameter names**. The table writes
`/queues/{tq}/…` and `/queued-workflows/{id}` / `/queued-activities/{id}/{aid}`; the registrations are
`"/queues/{task_queue}/pause"`, `"/queues/{task_queue}/resume"`,
`"/queues/{task_queue}/workflow-order"`, `"/queued-workflows/{workflow_id}"`,
`"/queued-activities/{workflow_id}/{activity_id}"` (`src/api/v1/mod.rs:45-58`). Five keys that match
nothing → five routes answering 403 under rule 1, including every queue control and both
cancellations.

The prior review verified revision 1's table matched **character-for-character** and listed that as a
property that "should survive the revision intact". Revision 2 broke it by abbreviating for column
width. The per-row sweep would catch it on the first run *if* the sweep builds URIs from the router
rather than from the table — which the plan does not say. Write the rows out in full; the table is a
source file, not prose.

### B4 — P2's rollback does not exist.
**Scope:** §9 P2 Rollback (347), §11.

"Set `IMMORTAL_AUTH_DISABLED_ROLES=admin` and tier 1 behaviour returns." That variable is read **only**
under `AuthMode::Disabled` (`src/auth/config.rs:95-99`). P2 is the OIDC phase. Setting it in `oidc`
mode is a **no-op**.

To reach the stated state an operator must also set `IMMORTAL_AUTH_MODE=disabled`, which swaps in
`DisabledVerifier` — a verifier that accepts **every request with no credential at all**
(`src/auth/dev.rs:49-55`, warning only, no refusal: `src/server.rs:127-135`). So the published
rollback for an *authorization* misconfiguration is "turn off authentication for the whole HTTP API".
That is not a rollback; it is a bigger incident than the one it mitigates, and it is published in the
one column an operator reads under pressure.

### B5 — P1's done-criteria contain one that cannot pass and one that cannot be run.
**Scope:** §9 P1 (346), §5.3 (155), §6 (206-209).

1. "an unknown path under `/api/v1` answers 403" directly contradicts §5.3's "An unmatched path never
   reaches the layer, so 404 is preserved by construction" — and §5.3 is the one that is true. Rule
   1's 403 fires only for a path that *is* registered and is *absent from the table* — a different
   condition, which the criterion does not express and which no test can provoke without adding an
   unclassified route on purpose. As written, P1 cannot be signed off, and the fix is not cosmetic:
   the document conflates "unknown path" with "unclassified route" in both places, which is the
   distinction the whole deny-by-default argument turns on.
2. "a per-row `oneshot` sweep asserts all **38** rows" — row 15, `GET /auth/metrics`, **does not
   exist**. Mandated by live `auth-plan.md` §13 and not created by any phase of this plan. The sweep
   will 404 on it. Either the sweep asserts 37 rows and the document says which row is pre-classified,
   or P1 creates route 15 (and then owes the `AuthMetrics` counters live §13 also mandates — currently
   unowned by any phase). §6's own header compounds this: "Routes 1–37 are the `.route()`
   registrations" is false under its own numbering, since the registrations are rows 1–14 and 16–38.

### B6 — Methods outside `{GET, POST, PATCH, DELETE, HEAD}` are unspecified, which reopens §10's amplifier.
**Scope:** §5.3 (144-146), §10 (367-369).

`Verb` has four variants, so `Method → Verb` is fallible: `PUT`, `TRACE`, `CONNECT` and arbitrary
extension methods (`http::Method` permits any token) have no `Verb`. The document never says what the
layer does with them.

If the implementer routes them to rule 1 (the natural reading of "fail closed"), then **any
authenticated caller can emit unbounded `error`-level audit records by spraying methods** — the exact
amplifier §10 claims rule 2 removed. §10's "Rule 2 removes the amplifier; the levels are safe once it
exists" is therefore **unproven as written**: rule 2 covers only the four known verbs. If instead they
pass through, 405 is correct but the behaviour is unstated and the fail-closed posture has a second
undocumented hole.

Note also that §5.2's "`OPTIONS` never reaches this layer" is true **only because** `CorsLayer`
short-circuits preflight — and §13 Q3 proposes editing the CORS layers, in the same file as
`app_router`. The invariant is one refactor away from being false, and in the test harness it is
**already** false: `app_router` as specified contains no CORS layer, so `OPTIONS` reaches the layer in
every `oneshot` test (M8).

### B7 — The anonymous socket plane carries payload *content*, so §8 understates the exposure and operator-level reads are anonymously bypassable.
**Scope:** §8 (317-322), §1 goal 1, §6's payload line.

§8 says the anonymous socket handlers cover "four of the viewer-level reads — `ListWorkflows`,
`ReadWorkflowHistory`, `ReadWorkflowLogs`, `ReadMetrics`". Verified against `src/ws.rs`: `on_connect`
performs no authentication and discards the handshake payload (`:499-514`); `history:subscribe`
(`:550`), `logs:subscribe` (`:625`) and `metrics:subscribe` (`:714`) are all reachable with no
credential. The *framing* is wrong in three ways, two of them against the plan:

- **It is not viewer-level data.** `history:subscribe` streams `Notification`, and
  `Notification::WorkflowStarted(Uuid, WorkflowHistory)` carries `args: Vec<Payload>` and
  `output: Option<Payload>` — the raw payload bytes, not `BlobRef`s (`src/lib.rs:76-86`,
  `src/history.rs:54-68`). `ActivityRunStarted`/`ActivityRunFailed` carry
  `ActivityHistory.input: Option<Payload>` (`src/history.rs:98-117`). So **`ReadWorkflowPayload` — the
  operator-level action §6 asks sign-off for — is readable with no credential at all**, for any
  workflow whose id the caller knows. A viewer gets ids from `GET /history` and then reads payloads
  over the socket. That is a concrete privilege-escalation path from viewer to operator, on the same
  port, which the document does not mention.
- **`ListWorkflows` is not actually reachable** over the socket: `HistoryWatch` is
  `Workflow(Uuid) | Workers` (`src/ws.rs:80-108`) and there is a test pinning that there is "no way to
  subscribe to the whole instance" (`:885`). Naming it inflates the list.
- **`ReadWorkers` is reachable and is not listed** (`HistoryWatch::Workers` →
  `WorkerAdded`/`WorkerRemoved`, `:121-124`).

So the honest sentence is stronger than the one in §8 and cuts against the plan: *the socket plane
serves operator-level payload content anonymously*. Until that sentence is in §8, §8 is still
candour-as-permission-slip on the one fact that matters — it just moved from "undecided design" to
"understated inventory".

### B8 — Three rows marked **Live** in §2 contradict this plan.
**Scope:** §2 rows 4, 5, 12.

The disposition is now complete (18/18), which was R6's ask. But completeness is not correctness:

- **§4 "Live; §1 above extends it"** is false. Live `auth-plan.md:55-63` reads: "Express all access
  rules as Cedar policy validated against a schema, **not as Rust conditionals**" (contradicted
  outright by §7's `match`), "Make an unprotected route impossible to add: **structurally, not by
  convention**" (abandoned by §5.3, which explicitly makes it review discipline), and "Add under
  100 µs of fixed cost per request, **measured rather than asserted**" (no phase measures anything).
  §1 does not extend §4; it **replaces two of its goals and drops a third**. Say so.
- **§5 "Live. Its socket-plane prohibition is honoured"** — the prohibition is honoured (verified:
  `auth-plan.md:87-88`, and queue scoping is moved out, so blocker 19 is closed). But the *same
  bullet* asserts "The upgrade is authenticated (§10) and connect requires a coarse
  `UseEventStream`" (`:83-85`), which is **factually false today** and is contradicted by this plan's
  §8 — and it leans on §10, which §2 supersedes wholesale. Its conclusion ("With the three roles in
  §9.3 that is not a policy violation, because all three may read everything") is void twice over:
  §9.3 is superseded, and in §6's catalog the three roles do **not** all read everything.
- **§12 "Live except its policy-directory and `ValidationMode` half"** — the string "ValidationMode"
  does not appear in §12 at all (dangling reference). More importantly, Live §12 still specifies
  `IMMORTAL_AUTHZ_AUDIT` (`denials` | `all`, **default `denials`**) at `auth-plan.md:359`, which
  contradicts §10's non-configurable "one record per decision"; still specifies
  `IMMORTAL_POLICY_BYPASS` as the break-glass that "must bypass **authorization**, not
  authentication" (`:365-368`), which this plan neither implements nor voids while inventing a
  different (and broken — B4) break-glass; and still makes startup refuse to boot when "the §9.4
  `forbid` pass fails" (`:370-372`), citing a superseded section. Prior blocker 25 is **not** closed.

---

## Majors

**M1 — `Ord` on `Role` is the wrong abstraction for this catalog, and §6's hardest decision is the
proof.** §7 (283), §6. A total order means every capability is nested, so "may read sensitive data"
and "may mutate" must lie on one chain. They do not. The catalog contains exactly one read
restriction (`ReadWorkflowPayload`, plus `ReadQueuedWork`), and the only way to express it under `Ord`
is to put it **above all mutation** — so the sole way to let someone read workflow payloads is to also
grant them `KillWorkflow`, `PurgeQueue`, `ControlQueue` and `CancelQueued`. The role a real deployment
wants here — a support engineer or auditor who reads payloads and mutates nothing — is
**unrepresentable**, and the document never notices because it never states the orthogonality. This is
the shape question, and the answer is that the catalog has two axes (read sensitivity, mutation
authority) collapsed onto one. `Ord` is cheap and fine for a three-name hierarchy; it is not fine as
the *reason* the payload line lands at operator. If the payload line survives B1, a permission set (or
one orthogonal `may_read_payloads` flag) is the honest encoding — and the document should at least
record the trade it is making.

**M2 — Operator composes up to `admin`'s one action, by §6's own argument.** §6 (268-271), §13 Q2.
`ClientStartWorkflowOptionsV1.workflow_id` is caller-supplied (`immortal.proto:200`) and
`start_workflow_internal` applies **no uniqueness check** — it uses the supplied id verbatim and
enqueues under it (`src/service.rs:2564-2567`). An operator holding `RunWorkflow` can therefore start a
workflow under an existing workflow id and have the worker overwrite that history record's metadata
hash, args and output blobs (`WorkflowHistoryMetadata::store`, `src/history_metadata.rs:218-312`). The
composition argument that demoted `PurgeQueue` **dissolves the last boundary too**.
`DeleteWorkflowHistory` is a boundary only against callers who cannot destroy the record another way,
and operators can. Run the argument to its conclusion and `admin` holds **zero** effective actions —
a worse answer than §6's "two effective roles plus a nominal third". Either find a genuine admin
boundary (role-map or configuration changes are the obvious candidates, and live §12's break-glass is
literally sitting there), or drop to two roles and delete `Admin`. Do not ship a three-value `Ord`
whose top value is decorative.

> **Contested.** The second codebase-details instance examined the same question and concluded
> "nothing composes to `DeleteWorkflowHistory` — no other route deletes history, and
> `KillWorkflow`/`PurgeQueue`/`CancelQueued` all act on live or pending work." The two readings differ
> on whether overwriting a history record via a re-used `workflow_id` is equivalent to deleting it.
> **This needs settling before §13 Q2 can be answered.**

**M3 — The `PurgeQueue` demotion cites the wrong route and is self-contradictory as written.** §6
(258-261). The argument is "an operator holding `CancelQueued` and `ReadQueuedWork` can cancel every
queued item individually… It would become [a boundary] if queued-work enumeration were restricted; it
is not." But §6 **does** restrict `ReadQueuedWork` to operator. The sentence only holds because of a
route it does not name: `GET /queues/{task_queue}` (row 32, `ReadQueues`, **viewer**) returns
`TaskQueueDetail { workflows, activities }`, a full positional enumeration of every queued item with
the exact ids cancellation addresses (`src/api/v1/queues.rs:319-335`, `:254-306`, `:44-71`). So: the
composition holds (cancel removes items one at a time — `:396-434`, and `purge_task_queue` removes the
same two queues), `PurgeQueue` at operator is the right answer, and the stated justification is wrong.
Fix the citation, and note the consequence: **`ReadQueuedWork` at operator buys nothing for ids** —
only for the payloads (`input` / `activity_input`), which is the real and good reason it is operator.
Say that instead.

**M4 — P1 has no runtime kill switch, and the plan neither implements nor voids the one live
`auth-plan.md` specifies.** §9 P1 Rollback, §11 risk 1, §2 row 12. P1's own stated failure mode is "a
mis-keyed table denies all 38 routes" — a total control-plane outage. The only published mitigation is
"revert one commit", i.e. a rebuild-and-redeploy cycle, during which the operator cannot read history,
cancel work or pause a queue. Live `auth-plan.md:365-368` already specifies `IMMORTAL_POLICY_BYPASS`
for exactly this scenario and explains why it must bypass authorization rather than authentication.
This plan leaves it Live and unimplemented. Given B3 (five keys already wrong), an
`IMMORTAL_AUTHZ_ENFORCE=false` (or a log-only mode) is cheap, is already the project's documented
intent, and is the difference between "an outage" and "a warning in the log".

**M5 — "both startup checks" is undefined.** §9 P1 (346), §5.4 (174), §7. §7 names exactly one
(`validate_role_names`). §5.4 says "startup checks", plural. P1 says "both". An implementer cannot
tell what the second one is; a reviewer cannot tell whether it shipped. (Live §12 names three more —
TLS-at-ingress, policy-set validation, the `forbid` pass — none of which this plan claims.)

**M6 — §10 silently drops `source` from the field set it claims to reconcile.** §10 (360-365). Live
§13's list is "subject, issuer, tenant, kind, roles, action, resource, **source**, policy ids, and
outcome" (`auth-plan.md:384-385`). §10 keeps nine fields, explains the omission of `resource` and
`policy ids`, and never mentions `source`. For a denial record, the client address is the field an
operator needs first — it is the only one that distinguishes "one misconfigured client" from "someone
probing". Either carry it or say why not (and if the answer is "the layer cannot see it behind an
ingress", say *that*, because it is a deployment fact worth writing down).

**M7 — The gRPC plane has been deleted from the document, and goal 1 is now unqualified.** §1 goal 1,
§8. Revision 1's §8 covered both unauthenticated planes; revision 2's covers only the socket. Port
10000 now appears nowhere except an oblique companion-table reference to D7. A fresh reader of this
document cannot learn that a second plane performs every mutation this plan authorizes, with no
authorization and no audit record (0002 D8 `:73-76` says so; live `auth-plan.md:96-108` says so at
length). §1 goal 1 reads "No HTTP route performs a mutation…" — true of `/api/v1` and silently false
of the gRPC port and of socket.io's HTTP polling transport. Scope goal 1 to `/api/v1` explicitly and
restore one clause about 10000.

**M8 — `app_router` does not make harness and production compose identically; §11's risk mitigation
overstates it.** §5.1 (103-119), §11 risk 1. `app_router` returns only the nest. Production then wraps
it in `CorsLayer::very_permissive()`, `CorsLayer::permissive()` and the SocketIo layer
(`src/server.rs:243-262`); the harness wraps it in nothing. What `app_router` equalises is the **path
prefix**, which is what the key depends on — correct and sufficient for R1. But "§11: the per-row sweep
runs against the same `app_router` production uses" is not true of the stack, and the difference is
behaviourally live in at least one direction the plan depends on: `OPTIONS` reaches the layer in tests
and not in production (B6). Narrow the claim to the prefix, and state that the two CORS layers and the
socket layer remain outside the shared composition.

**M9 — The layer's own contract is unspecified: no signature, no ordering requirement, no
absent-identity rule.** §5.2, §5.4, §7. §5.4 lists `authorize` among the created items; §7 gives
signatures for `lookup`, `required_role` and `permits` but **not** for `authorize` or the layer. Three
decisions fall out and none is made: (a) the authz layer must sit **inside** `AuthLayer` — i.e.
`router().route_layer(authz).layer(auth)`, since `.layer` applied later is outermost — and if an
implementer writes it the other way every request 403s; (b) how the identity is obtained (the
extension at `src/auth/layer.rs:109`, since `Identity: FromRequestParts` exists at `:123-133` but
`Option<Identity>` still does not compile); (c) what happens when the extension is **absent**. R3 asked
for this explicitly; it is the residual.

**M10 — "Six `.uri(` values" is wrong: there are ten call sites and eleven path literals.** §5.1 (116),
§5.4. `tests/http_routes.rs:37, 64, 82, 103, 152, 175 (two literals in one array), 181, 211, 239, 264,
289`. A wrong count in the one unit on the critical path is the kind of thing that leaves a test
404ing; it also under-sizes the edit. Four doc comments go stale with the same change and are not in
§5.4's modified list (`src/api/mod.rs:16-17`, `src/auth/layer.rs:10-14`, `src/testing.rs:91-94`,
`tests/http_routes.rs:7-9`).

**M11 — Unbounded `warn`-level amplification remains, unremarked.** §10. Rule 2 (if B6 is fixed)
removes the `error` amplifier. Rule-3 denials still log at `warn`, one per request, with no sampling,
rate limit or dedup named anywhere. Any authenticated `viewer` can emit unbounded warn-level audit
records by looping a denied route. That may be acceptable — denials are *supposed* to be recorded —
but the document asserts "the levels are safe once [rule 2] exists" and that assertion should carry
the second half of its own reasoning.

---

## On provenance: review-narration has replaced self-narration

**Severity: Major. Scope: whole document.** R8 asked for six self-narrating passages to be deleted.
Revision 2 deleted them and added **more than twice as many** passages that narrate the review
instead. Counting: the front matter, §1's closing line, §4's preamble, §5.1 (twice), §5.3 (twice), §6
(five times — including the headline "Four changes from revision 1, three of them corrections"), §7,
§8's entire opening paragraph, §9 (three times), §10's second paragraph, §12's last bullet. Fourteen
passages in 403 lines.

The test is whether deletion loses instruction. Applied honestly:

- **Earns its place (keep, compressed to one clause):** §5.1's statement of the key, because the wrong
  key is a live hazard and the citation is the proof. §7's "`RoleMap` does not map onto these three
  names", because it is a fact about shipped code that motivates a startup check. §6's
  `ReadQueueDepth` explanation, because the payload facts *are* the argument.
- **Does not (delete):** §8's opening paragraph is a literary critique of a document the reader cannot
  see, placed at the top of the section that tells them their read plane is open — the reader needs
  the *inventory*, not the rhetoric, and B7 shows the inventory is where the work was missing. §10's
  second paragraph justifies a log level by a defect that no longer exists. §9's "P1 is not
  behaviour-preserving, **as revision 1 claimed**" and "merged where revision 1 split them" carry an
  instruction and an attribution; keep the instruction. §6's "Four changes from revision 1, three of
  them corrections" frames the four most important design decisions in the document as diffs against
  an artifact nobody will read.

A reader who never saw revision 1 is **not** well served: they encounter a document that argues with a
ghost, and in three places (§8, §10, §6's framing) the argument displaces the content they actually
need. The remedy is the same one the review gave: one dated changelog line at the top — "Revision 2:
key moved to `/api/v1`, payload reads split, queue scoping and the socket plane moved to their own
documents" — and the body written as instruction. ~25 lines of deletion, losing nothing.

---

## Nits

- **N1.** §5.3's boundary paragraph says "A route added to `api::router()` after the nest… is outside
  this layer altogether." That is **wrong** — anything registered inside `api::router()` is registered
  before `router_with_auth` applies the layer, so it is covered. The error is in the safe direction
  (it understates coverage), but it misdescribes the mechanism's own boundary in the one paragraph
  devoted to stating it precisely. The real boundary is: routes added in `router_with_auth` *after*
  the `route_layer` call, in `app_router` beside the nest, or at the root.
- **N2.** "denies all 38 routes" (§5.1, §9) — 37 exist.
- **N3.** §5.3 says `http::Method` "cannot sit in a `const` table", then §7 declares a `static`. With
  a `Copy` `Verb` the obstacle is gone and `const` would work; the `static` is fine but the stated
  reason is now vestigial and will confuse the implementer into thinking `static` is load-bearing.
- **N4.** R5 asked for §10's non-design questions to be moved out. D7 moved (good); the CORS question
  did not (§13 Q3). It is a CORS defect, not an authorization decision.
- **N5.** `AppError::Forbidden` is also the rejection for `Identity`'s extractor
  (`src/auth/layer.rs:131`), so "role denied" and "route not behind `AuthLayer`" produce
  byte-identical responses. With the layer installed the second cannot happen — but the sweep cannot
  distinguish them, so a composition mistake would read as a policy denial.
- **N6.** `http-port-prerequisites.md:3` still reads "all items implemented 2026-12-04,
  **uncommitted**" while this plan's companion table calls it Implemented and `cffe301` is in the log.
- **N7.** §2's row for §5 titles it "Non-goals"; the section is "Non-goals for the first version".
  Harmless, but the disposition table is the thing a reader diffs against the document.

---

## Standard compliance (`feature-spec-standard.md`)

- **Problem Statement / Goals & Non-Goals:** present (§1, §12). Goal 1 needs scoping (M7); the goal
  *set* is missing the property §6 spends its longest paragraph on — no goal mentions restricting
  reads, while §6 draws a read boundary and §8 concedes reads are open. Name the asymmetry in §1 or
  drop the payload line.
- **Proposed Architecture:** present and, modulo B2/B6, sound.
- **Alternatives Considered:** §4 now exists — this closes the Alternatives Rule, which revision 1
  failed outright. The rebuttals are fair; the "a rule change was already a deploy" point against the
  Cedar rejection is the strongest thing in the section.
- **Risks & Mitigations:** §11 exists. Two of its five mitigations do not hold as stated (risk 1 →
  M8; and no row covers the fail-open in B2, the biggest risk the design now carries).
- **Risks & Limits:** §5.5 and §12 are good and should survive. No performance limit is stated
  anywhere, against a Live §4 goal that demands a measured one (B8).
