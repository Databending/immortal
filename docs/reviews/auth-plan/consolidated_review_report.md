# Consolidated EGM Review — `docs/auth-plan.md`

**Date:** 2026-12-03 · **Target:** `docs/auth-plan.md` (474 lines)
**Rubrics run:** zoom-out, comprehension, design, codebase-details, implementation-readiness,
structural, style — seven zero-context Goldfish reviewers, plus orchestrator verification of every
load-bearing external claim.
**Binding context:** `docs/decisions/0001-worker-plane-identity.md` (D1–D4 decided, D5–D7 open).
No finding re-litigates D1–D4.

---

## Verdict

**Revise, do not replace.** This is a materially different outcome from the two reviews that preceded
it — `auth-authz-plan.md` and `mtls-plan.md` were both told to be replaced. This document earns its
place: its factual accuracy against the codebase is **unusually high** (of ~45 checkable `file:line`
citations, every line number checked was exact and no citation pointed at the wrong file), its §9.2
action catalog **covers all 29 registered routes with no gaps and no phantom rows**, and its §5
removals are almost all correct.

The failures are concentrated and fixable, and they fall into **five root causes**. Nothing here
invalidates the plan's architecture; what is missing is that **the two mechanisms the plan invents are
specified in prose that cannot be implemented as written**, and **the Cedar layer's actual artifacts
were never produced**.

The sharpest single sentence in the review, from implementation-readiness: the critical path is
`attribute table → schema → policies → entity builders → engine → ROUTES → authorize → test`, and
**everything on it except the last three units is document work that has not been done.**

---

## Root causes

### RC1 — The chokepoint is specified in prose that no signature can implement, and it is not fail-closed

Four reviewers independently (design B1–B4, comprehension B3, implementation-readiness B4). §10's
`AuthzPending` marker is the plan's substitute for the router-walking test it correctly rejects, and
it is in §18's first slice. Four distinct defects:

1. **`authorize` cannot reach request extensions.** §9.5's signature takes no request, no `Parts`, no
   extensions handle, and request extensions are moved into the handler, so an outer layer cannot
   observe a handler's mutation. The marker must be shared-mutable (`Arc<OnceLock<_>>` inserted by
   `AuthLayer`, which keeps its own clone), which **forces a parameter onto `authorize`** — the one
   thing §9.5 is most insistent against.
2. **It is post-hoc, not fail-closed.** A response middleware runs after the handler returned. On
   `DELETE /workflow/kill/{id}` the workflow is already dead (`src/api/v1/server.rs:118-133`); the
   caller gets a 500 indistinguishable from a transient fault, so a well-behaved client **retries the
   unauthorized mutation**. §10's "fails closed in production" is false.
3. **The marker records a call, not a decision.** `let _ = authorize(...)` compiles, silences
   `#[must_use]`, flips the marker, and returns 2xx — **an unauthorized delete returns 200**. It is
   also action-blind: `delete_history` and `get_wf_history` have identical signatures, so a pasted
   `ReadWorkflowHistory` satisfies the chokepoint and lets a `viewer` delete history reserved for
   `admin`.
4. **It kills Socket.IO.** *Verified:* the SocketIo layer wraps the **whole router**, outside
   `.nest("/api", …)` (`src/server.rs:1692-1699`), so engine.io requests are answered inside the
   layer and never reach a handler. With `AuthLayer` covering `/socket.io/*` per §10 constraint 1,
   every polling 200 becomes a **500** — from phase 2/3, not phase 6 — while the 101 upgrade is not
   2xx and passes unchecked.

**Fix:** the cell carries a decision (`Allowed{action, resource}` / `Denied`); `authorize` takes it
(accept the signature change); the middleware requires `Allowed` and cross-checks the action against
`ROUTES[MatchedPath]`. Scope it to the axum `/api/*` subtree, give the socket plane its own invariant,
and stop calling it fail-closed. For genuine pre-effect enforcement, mint a capability in `authorize`
and require it at the `state.immortal_service` seam — cheap, because every mutation funnels there.

### RC2 — The Cedar layer's artifacts do not exist, and one of them cannot exist in the shape specified

Three reviewers (design B5–B7, comprehension B1–B2, implementation-readiness B1–B3).

- **The per-action attribute table is never written.** §9.1 declares that the declarations exist;
  §9.2 gives resource *types* only. So §9.4's startup pass **has no input**, and §18 step 5 cannot
  know which fields a `KillWorkflow` resource must carry.
- **It cannot be expressed per-action in a Cedar schema.** Cedar types attributes per entity *type*.
  One `Immortal::Workflow` carrying `{workflow_type, task_queue}` for `RunWorkflow` and fetched
  metadata for the id-addressed actions forces a union with most members **optional** — and optional
  attributes are exactly what `ValidationMode::Strict` cannot check an unguarded read of. **§6's whole
  justification for choosing Cedar over Casbin is surrendered for the one entity type carrying every
  destructive action.** Fix: split into `WorkflowRequest` and `Workflow` with all contract attributes
  **required**; strict validation then does §9.4's job for free.
- **The role hierarchy has no home.** *Verified in source:* parentage is entity **data**
  (`cedar-policy-core-4.15.0/src/ast/entity.rs:533`, `Entity::new(uid, attrs, indirect_ancestors,
  parents, tags, extensions)`); a policy's `in` operator *tests* membership and cannot *establish*
  it. So §9.3's "the hierarchy is declared in the policy directory" is **false as written**, it
  collides with §9.1's "There is no entity store", §14 creates no entities file and no builder module,
  and §9.1's entity list omits `Immortal::Role` entirely.
- **`schema.cedarschema` and `policies/00-default.cedar` are named and never written**, and
  `ResourceRef`, `Source` and `Denied` appear in the only mandated signature and are never defined.

### RC3 — §9.4's startup `forbid` pass should be deleted, because rule 3 already does the work

Design B6, verified by the orchestrator against the crate source. The pass is **not implementable**
(no machine-readable input; "the actions it scopes" is undefined for conditions that narrow the
action; it needs a policy-AST traversal), **not sufficient** (attribute absence is one of several
error classes — type errors, overflow, extension failures, and entities missing from the per-request
slice all skip a `forbid` invisibly), and **not necessary**.

*Verified in `cedar-policy-core-4.15.0/src/authorizer.rs:130-147`:* on an evaluation error the
authorizer pushes `AuthorizationError::PolicyEvaluationError { id, error }` into `errors` — **carrying
the policy id** — *then* sets `satisfied = false` and files the policy under `ErrorState::Error`, and
those errors reach the response. **So §9.4 rule 3 ("a non-empty `diagnostics().errors()` on an `Allow`
is a hard denial") catches every error class and names the offending policy.** The startup pass
catches one class, statically and imperfectly, at high cost.

Two further notes. The fail-open behaviour is **not a configurable default**: `ErrorHandling` is a
**private** enum with a single `#[default] Skip` variant (`:56`, `:136`), so the three rules are the
*only* available mitigation — which the plan should state, because a reader may go looking for the
knob. And **rule 3's blast radius is unaccounted**: one typo denies every request in that policy's
scope, with "restart to reload" (§9.5) making the MTTR a redeploy. **Recommended replacement:** a
one-line check that no `forbid` carries a `when`/`unless` clause at all — strictly stronger than the
analyzer — plus rule 3 as the runtime net.

### RC4 — §16's phases are drawn in the wrong places; two of six cannot be executed as described

Five reviewers (design B8–B11, style B1, comprehension B5, implementation-readiness B7, structural).

- **Phase 2 cannot boot.** §12 refuses a non-loopback bind without
  `IMMORTAL_TLS_TERMINATED_AT_INGRESS=true`, unconditionally; *verified:* the bind is hardcoded
  `0.0.0.0:3001` (`src/server.rs:1707`). Phase 2's gate is "boots unchanged with **no new config**"
  and its rollback "no config required". Mutually exclusive. **Fix:** gate the check on
  `IMMORTAL_AUTH_MODE=oidc`; warn under `disabled`.
- **Phase 2 also bricks the API.** Its gate requires "chokepoint test green", so the middleware must
  be installed — but no `authorize` call exists until phase 4, so every 2xx on all 29 routes becomes
  a 500. **The chokepoint must ship in the same phase as its call sites**, and the gate must be
  "every §9.2 row returns 2xx with `AuthzPerformed`".
- **Phase 4 is not shadow-equivalent, and its gate cannot fail.** A wildcard `permit` evaluates a
  policy that allows everything, so the audit log carries **no information about what §9.3's policies
  would have decided** — every phase-5 risk (wrong resource derivation, a missing attribute, an empty
  role map) stays invisible until phase 5, which remains a flag day. And since a wildcard permit
  produces no denials, "no denial that should have been an allow" is satisfied on day one. **Fix:**
  two `is_authorized` calls — enforce with the wildcard set, evaluate and log with the real set. Same
  engine, same entities, so it genuinely is "shadow mode with no second code path", which is what
  §16 claims and does not deliver.
- **Phases 4–5 are bypassable.** Socket.IO connect is anonymous until phase 6 (*verified:*
  `src/server.rs:1691`), so a principal denied `ReadWorkflowLogs` on `/api/v1/logs/v2` opens a socket
  and emits `logs:subscribe` for the same workflow with no token. The enforcement milestone is
  trivially bypassable across the whole read surface for two phases, against a §3 top-three property.
- **The default is authentication-off and no check catches it.** `IMMORTAL_AUTH_MODE` defaults to
  `disabled`; §8's "`DisabledVerifier` **requires** `IMMORTAL_AUTH_MODE=disabled`" therefore guards
  nothing; and §12's refusal list omits "mode `disabled` on a non-loopback bind". §4's "fail closed on
  any misconfiguration that would widen access" is contradicted by the plan's own default. On top of
  that, `DisabledVerifier`'s synthesized identity is never specified — role-less means development is
  403-on-everything, and fabricated `admin` means a header-driven authentication bypass.

### RC5 — The plan's first phase is owned by a document that does not exist, and there is no test infrastructure to gate it

Four reviewers. *Verified:* **all four companion documents are missing** —
`http-port-prerequisites.md`, `ws-authz-plan.md`, `ws-fanout-fix.md`, `worker-plane-transport.md` —
and three of them are asserted in the present indicative ("owns them", "belongs in") with no hedge.
`http-port-prerequisites.md` is the **critical path for the entire plan** (§11 + §16 phase 1), and a
reader following phase 1 → §11 → that filename hits a dead end with no signal that they must write
it. The document needs a **companion-document register** (name, status, what it owns, which phase it
blocks); §14 is the natural home and lists none of them.

And the gate over that phase is close to vacuous. *Verified:* **17 test functions in the whole
crate** (7 `log_archiver`, 3 `alerting`, 3 `server`, 3 `history`, **1** `api/v1/server`), **no
`tests/` directory**, **no `[dev-dependencies]`**, **no `[lib]` target** (only `[[bin]] server` and
`[[bin]] worker`) — so §14's `tests/auth/` **cannot compile at all**, because a `tests/` file links
against a library target and there is none. §15 identifies a different real problem (`AppState` needs
live Redis and a working kubeconfig via `KubeClient::try_default()`, `src/server.rs:1609` — accurate)
and treats it as the whole of it; the missing lib target is the larger half. *Verified:*
`.gitlab-ci.yml:38-64` runs only `cargo build` — **there is no `cargo test` in CI anywhere**, so phase
1's "existing suite green" and phase 2's "chokepoint test green" have no enforcement point, and
`.gitlab-ci.yml` is not in §14's modified list.

---

## Deduplicated blockers

| # | Blocker | RC | Raised by |
|---|---|---|---|
| 1 | `authorize`'s signature cannot implement the chokepoint | RC1 | design, comprehension, impl |
| 2 | The chokepoint is post-hoc; the side effect already happened | RC1 | design |
| 3 | The marker records a call, not a decision; `let _ =` defeats it; action-blind | RC1 | design |
| 4 | The chokepoint 500s engine.io polling and misses the 101 upgrade | RC1 | design |
| 5 | The §9.1 per-action attribute table is never written | RC2 | comprehension, impl |
| 6 | That contract is not expressible per-action in a Cedar schema | RC2 | design |
| 7 | The role hierarchy has no home; Cedar policy cannot declare parentage | RC2 | design, comprehension, impl |
| 8 | `schema.cedarschema` and the policy file do not exist | RC2 | impl |
| 9 | `ResourceRef`, `Source`, `Denied` undefined in the only mandated signature | RC2 | impl, comprehension |
| 10 | §9.4's startup pass is unimplementable, insufficient and unnecessary | RC3 | design |
| 11 | §12's startup check vs §16 phase 2's gate — the server cannot boot | RC4 | style, comprehension, impl |
| 12 | Phase 2 bricks the API (chokepoint without call sites) | RC4 | design, impl |
| 13 | Phase 4 is not shadow-equivalent and its gate cannot fail | RC4 | design |
| 14 | The default configuration is authentication-off and no check catches it | RC4 | design |
| 15 | Socket.IO is anonymous through phases 4–5, bypassing enforcement | RC4 | design |
| 16 | No `[lib]` target, so `tests/auth/` cannot compile | RC5 | codebase, impl |
| 17 | Phase 1 is owned by a nonexistent document; all four companions missing | RC5 | structural, comprehension, impl, zoom-out |
| 18 | `const ROUTES` as specified cannot build a router | — | impl, comprehension, design |
| 19 | §9.1's "one Redis read" is false — ~11 round trips, loads 100 KB payloads | — | codebase, orchestrator |
| 20 | `GET /crons` cannot satisfy §9.1 → guaranteed error | — | codebase, design |
| 21 | `PATCH /crons/{id}/status`'s row is impossible; §9.2 and §11 point opposite ways | — | comprehension, design |
| 22 | §8 cites a §5 revocation non-goal that §5 does not contain | — | structural |
| 23 | §14 lists the README edits as both outstanding and already applied | — | structural |
| 24 | §12's variable list is incomplete exactly where it claims completeness | — | comprehension, impl |
| 25 | §18 steps 4+5+6 are mutually inconsistent → 28 routes return 500 | — | zoom-out |
| 26 | §11 is one monolithic gate; only one bullet blocks the first slice | — | zoom-out, impl |

## Majors worth acting on, grouped

**Scope that should be cut.** Cursor pagination (zoom-out M2, impl M1, design M9) — §9.3's roles are
all-read and §5 defers queue-scoped policy, so the `task_queues` derivation is **dead code in v1**;
*verified:* pagination is offset-based **in Lua** (`src/history_metadata.rs:253-306`), so converting
it rewrites the script and the index's ordering contract — a storage change sitting in a phase whose
rollback claims independence from auth. `IMMORTAL_POLICY_BYPASS` (zoom-out M3) is redundant with
phase 5's own "restore the wildcard policy", both needing a restart and deployment access.
`IMMORTAL_AUTH_TENANT_CLAIM` is a knob with no behaviour in v1.

**§9.2 completeness and correctness.** It covers all 29 existing routes (orchestrator-verified) but
**omits the three routes §14 creates** — and `GET /api/v1/auth/metrics` sits inside the `AuthLayer`
subtree, so unclassified it carries `AuthzPending` and 500s by §10's own invariant. `/healthz`'s
posture disclosures ("bypass is on") are actionable intelligence for an unauthenticated prober. Two
rows have no derivable entity id: the cron collection routes, and `RunWorkflow` — *verified:*
`optional string workflow_id = 5` (`immortal-lib/proto/immortal.proto:200`), so the id is
caller-supplied or absent, and a principal permitted on queue A can name a run on queue B. The
`ReadWorkers`/`ListTaskQueues` row packs **two actions**, which §10's one-action-per-path `ROUTES`
cannot transcribe and §15's "one request per row" under-counts. `/blob/download` should be
`/history/blob/download`.

**Claims about the code that need correcting.** §11's `FetchLogs` bullet is true of Socket.IO and
**false of the two HTTP routes §9.2 classifies**: *verified:* `src/utils/log.rs:108-148` has the
entire `Worker` arm **commented out** and `:149` is a `TaskQueue` no-op, and `/logs/v2` rejects
non-Workflow variants outright (`src/api/v1/server.rs:353-358`). So §17.4's "hardest
resource-derivation problem in the catalog" is **dead code** within this plan's HTTP scope, and the
right HTTP behaviour is to reject, not to authorize a conjunction. §5's tenant-enforcement scope omits
a **third** dispatch map, `call_queue` (`src/service.rs:110`), which is the queue the `RunCall` route
actually uses and is keyed by neither tenant nor task queue. §11's error bullet under-enumerates:
`DELETE /history/{id}` swallows identically, and four handlers `.unwrap()` the pool and therefore
**panic** rather than return any status.

**Operational gaps.** JWKS outage on **restart** is undefined (§12's refusal list omits a failed
initial fetch, there is no key cache, so a provider outage during any pod restart is a total
control-plane outage); unknown-`kid` during rotation returns 401, logging users out, where 503 +
`Retry-After` is correct. A socket authenticated once **outlives its token**, defeating the only
revocation mechanism §5 relies on. The audit record cannot say **which policy set** decided — no
bundle digest, no bypass flag — so a rolling deploy's allow and a bypassing pod's allow are
indistinguishable. §4's 100 µs budget has no instrument (§13 rules out histograms, §15 has no
benchmark, there is no `criterion`), is contradicted by §9.1, and §8 specifies **no verification
cache**, so every UI poll re-verifies from scratch.

**Structure and prose.** §5 is a 47-line catch-all carrying §2, §3 and §11 content and
forward-referencing five later sections. §11 sits eleventh but is the first work item. §12's
fourteen-variable middot run asserts a completeness that only a table could make visible, and 12 of
14 variables have no default. Startup validation is authored in four places. There is no
design-principles section and **no single view of the request path**, both of which the house
reference has. §7's central invariant is a subjectless fragment that §16 later quotes by name. Five
passages narrate the document's own candour, and four litigate the predecessor without warning off a
real trap — though **three others earn their place** and should stay: §5's "already in the schema"
correction, §9.5's `Authorized<Action::KillWorkflow, _>` note, and §10's "walks the router" note.

---

## Verified correct — do not re-litigate

Recorded so the next pass does not re-open them. **§2, every row**: 29 route registrations (counted
individually, all distinct); `pub_key` read nowhere; `.expect("no file found")` on line 514 exactly;
`EXTERNAL_AUTH_JWK_URIS` at `.env:21` with zero source hits; `src/middleware/mod.rs` 0 bytes and
undeclared; two `CorsLayer`s at `:1680`/`:1697`; binds at `:1707`/`:1572`; no health endpoint.
**§9.2 covers all 29 routes with no gaps and no phantom rows** — a completeness property most such
tables fail. **§9.4's Cedar semantics are accurate**, including the `ErrorHandling::Skip` citation.
**§14's dependency analysis is correct and current**: `cedar-policy` 4.15.0 and `jsonwebtoken` 12.0.0
are both the present `max_stable_version`; `arc-swap`/`async-trait`/`ipnet`/`subtle`/`reqwest` are in
the lock at the stated versions; `reqwest 0.12.24` is `rust-s3`'s client and does carry `native-tls`,
so a `rustls-tls`-only stack is genuinely unachievable; `[dev-dependencies]` does not exist. **§7's
"no migration needed" is right**: `IMMORTAL_NAMESPACE` genuinely records the k8s namespace
(`src/server.rs:417`), `ArchiveLogEnvelope.namespace` is that field, and `AlertEventV1.tenant` is
already `tenant` — D3 costs nothing in code. All four "already applied on sign-off" items verified.
§9.5's rejection of the extractor-based variant is correct Rust; §10's rejection of a router-walking
test is correct (`axum::Router` exposes no enumeration); the `ROUTES` fold is feasible against axum
0.8 despite three paths carrying multiple methods. §14 declaring modules only in `src/server.rs` is
**correct** — `src/worker.rs` declares only three modules, so no second declaration is needed; an
earlier review of the superseded plan claimed otherwise and was wrong.

## Corrections to two reviewers, and one to the orchestrator

- **Zoom-out m3** proposed one global `AuthLayer` as simpler. Design M2 shows that covering
  `/socket.io/*` **forces** the layer outside `SocketIoLayer` — i.e. effectively global — and that the
  resolution is an internal allowlist of unauthenticated prefixes, which is the exact artifact §10
  claims cannot exist and which `ROUTES` does not govern. Both are right; the combined finding is that
  global is forced and the allowlist must be the same table.
- **Comprehension** flagged §9.4 citing `cedar-policy-core` while §14 depends on `cedar-policy`. The
  cited behaviour is real in core 4.15.0 (orchestrator-verified), so the citation is accurate; the
  legitimate concern is only that an implementer cannot verify it through the public crate they are
  permitted to depend on.
- **Orchestrator self-correction.** My first pass reported §9.1's fetch as "two round trips, not one".
  That understated it: the per-argument and output blob reads are also unconditional, and each is
  `EXISTS` + `STRLEN` + a `GET` of up to 100 KB. The codebase-details rubric was right at ~11 round
  trips with payload loads. Corrected in `orchestrator_verification.md`.

## Remedy path

| | Change | Effort |
|---|---|---|
| **R1** | Fix the chokepoint's four defects together: decision-carrying cell, `authorize` takes it, middleware cross-checks `ROUTES[MatchedPath]`, scoped to `/api/*`, socket plane gets its own invariant. Stop calling it fail-closed; add the service-seam capability for real pre-effect enforcement | the largest single edit |
| **R2** | Split `Workflow` into request- and run-shaped types, all contract attributes **required**; write the attribute table, the schema and the policy file; give the role hierarchy a file and a loader | the critical path |
| **R3** | Delete §9.4's startup pass; replace with "no `forbid` may carry a condition" + rule 3, and state rule 3's blast radius and restart-length MTTR | a net deletion |
| **R4** | Redraw §16: chokepoint ships with its call sites; phase 4 becomes dual-evaluation; socket connect auth precedes enforcement or the namespace closes; default to `oidc` and refuse `disabled` on a non-loopback bind; gate the TLS check on mode | table rewrite |
| **R5** | Demote §11 from a monolithic phase to a per-row precondition column in §9.2; add a companion-document register; state that each prerequisite lands with route-level tests | table rewrite |
| **R6** | Decide the test topology (lib target vs in-crate), add a `cargo test` CI job, and correct §9.1's read cost — using `HMGET` on the meta hash, which makes the "one read" claim true as written | small, unblocks §15 |
| **R7** | Define `ResourceRef`, `Source`, `Denied`; fix the three §9.2 row defects; add the three created routes to the catalog | small |

**Answer D7 in parallel, not first.** It needs no code, but §5 states its force plainly: anything
reaching port 10000 performs the same mutations this plan authorizes with no audit record, "which
makes HTTP authorization decorative in a deployment that exposes it." **D7 can invalidate the value of
this entire plan without invalidating a line of its code.** Three independent plans have now asked it.

---

## Addendum — `http-port-prerequisites.md` appeared during this review

**Recorded at 13:42, after the seven rubrics had been dispatched.** `docs/http-port-prerequisites.md`
now exists (294 lines, untracked), written by the session that owns `auth-plan.md` while this review
was running. Every rubric that read the repo before that moment reported it missing, and four of them
did. **That half of RC5 is therefore partly resolved, and the reports above are stale on this one
point.** The finding is kept rather than deleted, because it was true when raised and because the
remainder of RC5 is unaffected.

What the new document changes:

- **Blocker 17 is downgraded for this companion only.** §11's owner exists, has a `Status: proposed`
  banner, an explicit **Owns:** line pointing at `auth-plan.md` §11, eight items at `### 3.1`–`### 3.8`
  with **P1/P2 priorities**, and its own `## 4. Sequencing`, `## 5. Client impact`,
  `## 6. Decisions to confirm` and `## 7. Testing` sections. The P1/P2 split independently addresses
  zoom-out **B1** and implementation-readiness **M1** — that §11 is not one monolithic gate.
- **`## 7. Testing` addresses the second half of my own §16-phase-1 finding** (that "existing suite
  green" cannot detect what §11 breaks). Whether it does so adequately is unreviewed.
- **`## 5. Client impact` addresses implementation-readiness M12.**
- **Its §3.4 independently found the `to_room_id_hashed` collision** that the codebase-details rubric
  raised as N9 — two reviewers converging from opposite directions on the same defect is worth
  recording.
- **Three companions are still missing:** `ws-authz-plan.md`, `ws-fanout-fix.md`,
  `worker-plane-transport.md`. The companion-document register recommended in R5 is still wanted, and
  `auth-plan.md` §11's "owns them" is now true for one of four.

**Unchanged by this document:** RC1 (the chokepoint), RC2 (the Cedar artifacts), RC3 (the `forbid`
pass), RC4 (the phase boundaries), the missing `[lib]` target, and the absent `cargo test` CI job.
Those are all `auth-plan.md`'s or the build's, not §11's.

**This document has not been reviewed.** It was created after dispatch, so no rubric read it. It
should get its own pass before anyone implements from it — in particular its P1/P2 sequencing against
§9.2's per-row preconditions, and whether its blob-reference design covers the four-variant key space
the codebase-details rubric identified (`run_output_blob_key`, `activity_input_key`,
`workflow_args_key`, `workflow_output_key`) rather than the `(workflow_id, field)` pair §11 proposed.

### Addendum 2 — the owning session's response, and one confirmed live bug

The session that owns `auth-plan.md` re-verified each relayed finding against source before accepting
it, rather than taking the relay. `http-port-prerequisites.md` has changed again since 13:42.

**Incorporated after independent re-verification:** M1 (`FetchLogs` dead on the HTTP path) into its
§3.4, M4 (error paths under-enumerated) into its §3.5, and RC5's missing `[lib]` target as a new item
3.9, sequenced first with the lib-split cost flagged as unknown.

**Two improvements on the review's own recommendations, both accepted here:**

1. **§3.4 now splits the `FetchLogs` decision per transport**, because "does the variant survive" has
   two different answers today. The HTTP half becomes: **reject a non-Workflow variant with a 400
   rather than returning an empty 200**, independent of the larger §17.4 decision. That is better
   than this review's framing, which treated the variants as one question. An empty `200` for an
   unsupported request shape is wrong on its own merits — *verified:*
   `src/api/v1/server.rs:353-358` returns `TieredLogPage { logs: vec![], next_cursor: None }`.
2. **The cursor/pushdown split on §11's pagination bullet.** Three rubrics recommended cutting the
   item; the correct resolution is narrower. The **cursor** is a storage change (the Lua script and
   the index's ordering contract) and is cut. The **task-queue pushdown** is pure plumbing —
   `get_all` accepts `task_queues`, `get_all_workflow_ids` forwards it, and
   `lua/get_all_workflows.lua:103` already implements the filter — and it is kept, on a justification
   the original cut did not address: **without it, an empty page is indistinguishable from a
   denial**, the same ambiguity M1 identifies on the log routes. §3.3 is now "P1 in part".
   **One refinement this review adds:** in v1 the derived set is always "all", because §9.3's
   `viewer` reads everything — so the pushdown ships **exercised by nothing**. It needs a test that
   drives it with a synthetic narrowed set, or it rots until queue-scoping arrives and is first
   exercised in production.

**RC1–RC4 remain untouched and unstarted.** The owning session confirms the P1/P2 split that answered
zoom-out B1 and implementation-readiness M1 was **coincidence, not a response**. This review's
addendum 1 implied otherwise; corrected here.

**Confirmed live bug — `to_room_id_hashed` builds the wrong variant.** Raised by the
codebase-details rubric as N9, raised independently by the owning session, and verified here:

```rust
// src/ws.rs:61-65
FetchLogs::TaskQueue(task_queues) => {
    let mut task_queues = task_queues.clone();
    task_queues.sort();
    &FetchLogs::Worker(task_queues)   // <-- constructs Worker, not TaskQueue
}
```

The enum carries `#[serde(tag = "type", content = "spec")]` (`src/ws.rs:45-46`), so **the variant tag
is part of the serialized JSON** — which is what makes this a true collision rather than a cosmetic
slip. Both arms serialize to `{"type":"Worker","spec":[...]}`, hash identically, and yield one
`logs:{hash}` room. `TaskQueue(["x"])` and `Worker(["x"])` share a room and a producer.

Severity today is gated on a worker id colliding with a task-queue name, so it is low **now** —
`FetchLogs::TaskQueue` is also a no-op in the producer (`src/ws.rs:443`). The owning session's
forward-looking framing is the right one and is adopted: **once rooms are the enforcement boundary,
two differently-authorized subscription shapes mapping to one room is a disclosure path, and it is
invisible to any check that runs before the join** — the collision happens inside the room-id
derivation, after authorization has already decided on the (variant, values) pair. This is exactly
the class of latent bug that becomes severe at the moment of the auth change, so it belongs in the
prerequisites document rather than deferred to `ws-authz-plan.md`. The fix is one word.

**Still unowned: there is no `cargo test` in CI.** *Verified:* `.gitlab-ci.yml` has two jobs; the
`server` job's script is `cargo +nightly build --bin server --release` plus a `tokio-console` install.
No test invocation anywhere, and it does not even build `--bin worker`. So RC5's `[lib]` target, once
added, **will be neither built nor tested by CI** unless that job changes. The owning session has not
checked this and it is not in its document.
