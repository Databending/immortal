# Implementation-Readiness Review — `docs/auth-plan.md`

**Rubric:** could a competent Rust engineer start Monday, and where exactly would they stop?
8 blockers, 13 majors, 8 minors.

> Reviewer note: this rubric's adapter had no write tool; the orchestrator transcribed the report.
> **[verified]** marks claims the orchestrator independently re-checked.

## Verdict

They can start Monday and will produce real, mergeable code — the document is unusually honest about
the codebase and every §2 and §11 citation checks out. **But they stop inside §18 step 3, and cannot
finish steps 5, 6 or 7 as written.** The reason is narrow and fixable: the plan specifies the *rules*
for the Cedar layer (§9.1's attribute contract, §9.4's fail-closed pass, §9.3's roles) but never
produces the two artifacts those rules operate on — `schema.cedarschema` and the per-action attribute
table — and never defines the three types `authorize` takes.

| §18 step | Status |
|---|---|
| 1. `Identity`, `StaticTokenVerifier` | completable, ~S |
| 2. `AuthLayer` on `/api/*` | completable, modulo an unspecified verifier-injection seam and error bodies |
| 3. `PolicyEngine` | **stops** — no schema, no policy file, no role-hierarchy mechanism, and §9.4's pass references a guarantee §9.1 never enumerates |
| 4. `ROUTES` fold | **stops on a design decision** — `const ROUTES` as specified cannot build a router |
| 5. `authorize` into `DELETE /workflow/kill/{id}` | **cannot be completed.** Steps 1–4 do not produce a `ResourceRef` type, the `KillWorkflow` attribute set, an error for "metadata found nothing", or a handler that can return an error at all |
| 6. chokepoint | **cannot be implemented** against §9.5's signature |
| 7. integration test | **blocked** on a missing library target, which §15 does not mention |

## ⬤🔴 Blockers

- **B1 — `ResourceRef`, `Source` and `Denied` are named and never defined.** `Action` gets one
  sentence; these get nothing — no variants, no fields, no construction rule, and no statement of how
  a `ResourceRef` becomes a Cedar `EntityUid` plus its attribute map and parents. Step 5 is *defined*
  as calling this function, so it is a type-design task before it is an implementation task. The
  signature is also sync and takes no connection, so the mandated fetch must happen in the handler
  and its result be carried **inside** `ResourceRef` — exactly the part left unwritten.
- **B2 — §9.1's attribute contract is stated as a rule and never tabulated.** §9.2 gives resource
  *types*, not attribute sets. So step 5 cannot know which fields the `KillWorkflow` resource must
  carry, and §9.4's startup pass **has no input** — unimplementable as specified, and it is a §12
  startup-refusal condition. Verified complication: `WorkflowHistoryMetadata`
  (`src/history_metadata.rs:32-46`) carries no `tenant`, so a `Workflow` entity cannot carry one.
- **B3 — neither `schema.cedarschema` nor `policies/00-default.cedar` is written, and §9.3's role
  hierarchy is not expressible where §9.3 puts it.** Both confirmed absent. The schema is the hard
  part: entity types, attribute types, `in` relations, 18 action declarations with `appliesTo`, and
  the `Role` type. **[orchestrator: Cedar parentage is entity data, not policy text —
  `cedar-policy-core-4.15.0/src/ast/entity.rs:533`. So the hierarchy must be synthesized per request
  from `Identity.roles`, a mechanism the plan does not describe.]**
- **B4 — §10's chokepoint is incompatible with §9.5's signature.** `authorize` receives no request
  handle; and even if the handler mutated a request extension, the request is moved into the handler
  and an outer layer sees only the `Response`. The marker must be shared-mutable, which forces a
  signature change on `authorize`.
- **B5 — there is no library target, so §14's `tests/auth/` cannot compile.** **[verified: no
  `src/lib.rs`; `Cargo.toml` declares only two `[[bin]]` targets.]** §15 identifies a *different*,
  real harness problem (`KubeClient::try_default()` at `src/server.rs:1609` — accurate) and treats it
  as the whole of it. The missing lib target is the larger half and is unmentioned. Either extract a
  lib (large: `src/server.rs` is >1700 lines with the router built inline) or keep everything
  in-crate under `#[cfg(test)]` (precedent exists) and drop `tests/auth/`.
- **B6 — `const ROUTES` cannot build a router as specified.** A fold over `{method, path, action}`
  has no handler to register, and `MethodRouter` is not const-constructible. A *second* mapping makes
  "a new route cannot exist without a classification" false — §4's goal. Repairable: give
  `RouteClass` a `route: fn() -> MethodRouter<AppState>` field, since non-capturing closures coerce
  to `fn` pointers in const items. As written the implementer must invent it. Related: §18 step 6
  wants "a deliberately unauthorized route", but §10 forbids one and `ROUTES` is a `const` — the
  fixture needs a `#[cfg(test)]` seam that is unspecified.
- **B7 — §16 phase 2's gate contradicts §12's startup checks; the phase will not boot.** The check
  is not mode-gated and the bind is hardcoded non-loopback. Second defect in the same row: the gate
  requires "chokepoint test green" but no `authorize` call exists until phase 4 — so either the
  middleware is live and the whole API 500s, or it ships inert and the gate is not checkable. **A
  phase-2 gate depends on phase-4 work.**
- **B8 — §12's variable list is incomplete where it claims completeness, and `IMMORTAL_AUTH_CONFIG`
  has no format.** No variable for the `kind` claim or the roles claim; two overlapping config
  surfaces; no file schema; no answer to whether `IMMORTAL_AUTH_ROLE_MAP` is inline or a path. §15's
  claim-mapping tests — "the evidence for provider portability, nothing else is" — cannot be written
  without that format.

## 🟡 Major

**M1 — §18's "After §11 lands" is over-broad; only one §11 bullet blocks the slice.**
`http-port-prerequisites.md` does not exist, but the plan is **not** globally blocked by that: §11's
bullets are described concretely enough to execute from §11 itself.

| §11 bullet | Blocks | Verified |
|---|---|---|
| `kill_workflow` swallows errors into 200 `Json(())` | **slice step 5** — a 403 has nowhere to go | `src/api/v1/server.rs:118-133` |
| four cron routes return `AnyhowError` → unconditional 500 | the 6 cron rows (phase 4) | `cron.rs:41,53,65,76`; `error/mod.rs:126-133` |
| `update_cron` discards its path id | the `UpdateCron` row only | `cron.rs:51` |
| `BlobRef.path` is a caller-supplied Redis key | the 2 blob rows | `server.rs:152,158`; `history.rs:1022` |
| `/activity/run` dispatches a Call | naming only | `run.rs:31,39` |
| `FetchLogs::Worker`/`TaskQueue` | the 2 log rows; gated on §17.4 | `ws.rs:47-51`, `:443` |
| `get_history` 100-row window | **nothing in this plan's scope** | `server.rs:233` |
| run handlers `println!` the body and `.unwrap()` | nothing | `run.rs:12-20,33-41` |

The pagination bullet deserves correction: §9.3's three roles are all-read and §5 defers queue-scoped
policy, so **nothing in v1 derives a `task_queues` filter**. Pagination is a valuable independent
fix, not a gate.

**M2 — §11 bullet 4's replacement is underspecified for half the blob space.** A
`(workflow_id, field)` 2-tuple is insufficient: the key builders include
`run_output_blob_key(workflow_id, activity_id, run_id)` and `activity_input_key(workflow_id, activity_id)`
alongside the workflow-level ones. It is a 4-ish-variant enum. Also `BlobRef.path` is *already* a
logical path ("`workflow.output`") persisted inside `WorkflowHistoryMetadata` — so the change must
state whether the persisted type is touched, and if so, **D3's "no `schema_version` bump" reasoning
does not cover it**.

**M3** — `DisabledVerifier`'s synthesized `Identity` is unspecified, and it is the **default**
identity source. **M4** — no verifier-injection seam, and `StaticTokenVerifier` has no mode value, so
nothing selects it in §18 step 2's running server. **M5** — §9.2 omits the three routes §14 creates;
knock-on, phase 3's gate reads a counter served from an authenticated endpoint. **M6** — two §9.2 rows
have no derivable entity id (`GET`/`POST /crons`; `RunWorkflow`, whose `workflow_id` is
**[verified `immortal-lib/proto/immortal.proto:200`, `optional`]**). **M7** — **there is no CI test
job**: `.gitlab-ci.yml:38-64` runs only `cargo build`, so phase 1's "existing suite green" and phase
2's "chokepoint test green" have **no enforcement point**, and `.gitlab-ci.yml` is not in §14's
modified list. **M8** — error paths are specified by name only: no status split between
`Unauthenticated` and `InvalidCredential`, no status for a metadata fetch returning `None` (404 leaks
existence, 403 is safe), no status for Redis unavailable on a destructive route that previously needed
no read, no chokepoint-500 body, and **JWKS unavailable at startup is undefined**. **M9** — no
mechanism for §10's `/socket.io/*` layering: `/socket.io` is not an axum route and `Router::layer` can
only wrap registered routes. **M10 — nothing ships the policies into the image**: `Dockerfile:5-6`
copies only the binary and tokio-console, `Dockerfile` is not in §14's modified list, and
`IMMORTAL_POLICY_DIR` has no default — so **§17.3 is code-blocking, not merely deployment**. **M11** —
§4's measured latency goal has no harness, no `benches/`, no `criterion`. **M12** — §11's changes break
clients with no migration step, no consumer inventory, and **the UI is not in this repository**, yet
§10 assigns it real behaviour; §14 lists no client-side work. The plan already keeps `/run/workflow`
and `/workflow/run` as aliases, so additive-alias deprecation is the obvious pattern. **M13** — two
§16 rollback cells are weaker than they read: phase 5's "restore the wildcard policy" is a redeploy,
and phase 3's `IMMORTAL_AUTH_MODE=disabled` **refuses to coexist** with an engaged
`IMMORTAL_POLICY_BYPASS`.

## 🟢 Minor

The `Identity` extractor is never named. §9.2's `/blob/download` would 404 if copied. The deleted
echo handler `history-notifications` answers with an `AckSender`, so a client may await its ack —
worth a "confirm no UI listener" step. §9.4's pass needs AST introspection whose feasibility is a
spike, not a fact. §14's "Created" list has no home for config/role-map parsing, `AuthMetrics`, or the
audit emitter, and leaves `ROUTES` ownership ambiguous between `src/authz/routes.rs` and
`src/api/v1/mod.rs`. §2's `model.conf` link is dead. §18's "28 mechanical routes" undercounts the
shape: 29 registrations → 18 actions → ~8 resource-derivation families. §14's `src/middleware/`
deletion is accurate (0-byte, undeclared).

## Triage of §17's six open decisions

| § | Decision | Blocks code? | Blocks deployment? | Slice-blocking? |
|---|---|---|---|---|
| 17.1 | UI OIDC client (= D5) | No | **Yes**, phases 3–6 | No — slice uses `StaticTokenVerifier` |
| 17.2 | Which provider; pinnable `aud` | Marginal (fixture shapes) | **Yes**, phase 3 | No |
| 17.3 | Where policy comes from (= D6) | **Yes** — the loader's source, `IMMORTAL_POLICY_DIR`'s default, whether `include_str!` is used | Yes | **Yes** — step 3 writes that loader |
| 17.4 | Do `FetchLogs::Worker`/`TaskQueue` survive | **Yes** — a set-valued resource is a different `authorize` shape | No | Blocks `ResourceRef`'s final shape |
| 17.5 | Is ingress TLS terminated | No | **Yes** — decides whether phase 2 boots at all | Only via B7 |
| 17.6 | What reaches 3001/10000/6669 (= D7) | No | **Yes** — the *sequencing* decision | No |

**Two corrections to §17's own framing.** (a) 17.3 is presented as "only needs to be a deploy-time
answer" — it is not; it determines the loader's code. (b) D7 needs no code, but its real force is
§5's: "anything that reaches [port 10000] performs the same mutations this plan authorizes, with no
audit record, which makes HTTP authorization decorative in a deployment that exposes it." **D7 can
invalidate the value of this entire plan without invalidating a line of its code**, so answer it in
parallel with week 1, not before it.

## §16 gate checkability

| Phase | Checkable? | Why |
|---|---|---|
| 1 | Partly | "Existing suite green" has no CI job; "no API consumer broken" has no mechanism |
| 2 | **No** | Contradicts §12 + the hardcoded bind; "chokepoint test green" needs phase-4 work |
| 3 | Partly | Reads a counter on an endpoint §9.2 does not classify; socket auth leaks in from §10 |
| 4 | Yes | The strongest row — but needs `authorize` in all 29 registrations first, which is not itself a phase |
| 5 | Yes | Rollback costs a restart |
| 6 | Yes | But its content partly already shipped in phase 3 |

## Implementation breakdown

Sizes: **S** ≤ half a day, **M** 1–2 days, **L** 3–5 days, **XL** > 1 week.

### Week 0 — document and fact work, zero code (parallel, ~2 days)

| # | Work unit | Size | Blocked by |
|---|---|---|---|
| 0a | Answer D7/§17.6: what reaches 3001/10000/6669 under the production manifests | S | needs an operator, not an engineer |
| 0b | Answer §17.3 (policy source) and §17.5 (ingress TLS) | S | — |
| 0c | Answer §17.4 (`FetchLogs` variants' fate) | S | — |
| 0d | **Write the §9.1 attribute table** (18 actions × required resource attributes) | M | **B2** |
| 0e | **Write `schema.cedarschema`** | M | **B3**, B2 |
| 0f | **Write `policies/00-default.cedar`** + the role-hierarchy construction mechanism | M | **B3** |
| 0g | Define `Action`, `ResourceRef`, `Source`, `Denied` + the `→ Entity` mapping | M | **B1**, M6 |
| 0h | Decide the chokepoint propagation mechanism; restate §9.5's signature | S | **B4** |
| 0i | Decide `RouteClass`'s handler field and the `#[cfg(test)]` route seam | S | **B6** |
| 0j | Decide error shapes and statuses (401 split, 403-vs-404, chokepoint body, JWKS-at-startup) | S | **M8** |
| 0k | Decide test topology: lib target vs in-crate `#[cfg(test)]` | S | **B5** |
| 0l | Decide `DisabledVerifier`'s identity and the verifier-injection seam | S | **M3**, **M4** |

### Week 1 — the §18 slice, re-ordered (~6–8 days)

| # | Work unit | Size | Deps | Blocked by |
|---|---|---|---|---|
| 1 | Test topology: `[dev-dependencies]`, `tower` `util`, fixture keys, JWKS stub; lib target or in-crate module | M (L if lib extraction) | 0k | B5 |
| 2 | **CI test job** in `.gitlab-ci.yml` + fixture generation | S | 1 | M7 |
| 3 | `AppState` surgery: drop `pub_key` + `without_validation_arguments`, delete the loader, delete `jwt.pem` and its `.gitignore` entry, README edit; add a constructor needing neither Redis nor kubeconfig | M | 1 | B5's second half |
| 4 | `src/error/mod.rs` variants; convert `kill_workflow` and the four cron handlers to `Result<_, AppError>` | S–M | 0j | **the only §11 work the slice needs** |
| 5 | `src/auth/{mod,identity,verifier}.rs` + `StaticTokenVerifier` (`blake3` already a dep) | S–M | 3 | 0l |
| 6 | `src/authz/{action,entity}.rs`: `Action`, `ResourceRef`, entity builders | M | 0g | B1, B2 |
| 7 | `cedar-policy` 4.15 + `src/authz/engine.rs`: load, strict validation, `authorize`, diagnostics-as-deny, the §9.4 pass | M–L | 6, 0e, 0f | B3, B2, §17.3 |
| 8 | `src/auth/layer.rs`: `AuthLayer` on `/api/*`; marker via 0h; collapse the two `CorsLayer`s; register health routes after all layers | M | 5, 4 | B4 |
| 9 | `src/authz/routes.rs`: `ROUTES` with all 29 + 3 new, `RouteClass` carrying the handler, the fold, structural test | M | 6, 8 | B6, M5 |
| 10 | Wire `authorize` into `DELETE /workflow/kill/{id}`: metadata fetch, `ResourceRef`, audit, `AuthMetrics` | M | 4, 6, 7, 9 | B1, B2, M8 |
| 11 | Response-middleware chokepoint + its `#[cfg(test)]` unauthorized-route fixture | S–M | 8, 9, 10 | B4, 0i |
| 12 | Integration test: 401 / 403 as `viewer` / 2xx as `operator` on the kill route | S | 1, 3, 9, 10 | B5 |

### Week 2+ — breadth and the remaining prerequisites

| # | Work unit | Size | Blocked by |
|---|---|---|---|
| 13 | Remaining §11 items, each independent: cron path-id mismatch (S); `/activity/run` rename with an additive alias (S); strip `println!`/`.unwrap()` (S); typed blob reference enum (M); pagination + `task_queues` push-down (M) | L total | M2, M12 |
| 14 | `authorize` across the other 28, by family: `System`-only ×9 (S); `TaskQueue`-from-path ×2 (S); `Workflow`-metadata ×3 (S); cron ×6 (S–M); body-derived run routes ×2 (M); logs ×2 (M–L) | L–XL | §17.4, M6 |
| 15 | §12 config surface: claim vars, `IMMORTAL_AUTH_CONFIG` format, `toml`, all four startup refusals, gRPC-bind logging | M | B8, B7 |
| 16 | `OidcVerifier` + JWKS client + the full §15 verifier matrix incl. algorithm confusion | L | §17.2 |
| 17 | Claim-mapping table-driven tests over several providers | M | B8 |
| 18 | Policy packaging: `Dockerfile`/ConfigMap, `IMMORTAL_POLICY_DIR` default | S | M10, §17.3 |
| 19 | Phase-4 wildcard-permit rollout + one business week of audit | S code / 1 week elapsed | — |
| 20 | Phase 5: swap in the §9.3 policies; rehearse the break-glass | S | M13 |
| 21 | Socket.IO: the `/socket.io/*` mechanism, connect middleware, `UseEventStream`, delete the echo handlers | M–L | M9 |
| 22 | Latency harness for §4 | S–M | M11 |

**Critical path:** 0d → 0e → 0f → 6 → 7 → 9 → 10 → 12. **Everything on it except the last three
units is document work that has not been done.** Monday is best spent on units 1–5, which are
unblocked and real; by Tuesday afternoon the engineer is waiting on 0d–0g.
