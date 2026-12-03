# Consolidated Review Report — `docs/auth-authz-plan.md`

**Target:** `docs/auth-authz-plan.md` (1032 lines, `Status: proposed`, unrevised throughout the review)
**Pipeline:** EGM `/egm-review`, Preset 1 (consolidated report, all review rubrics), uninterrupted
**Reviewers:** 7 Goldfish subagents across 5 stages, each zero-context and read-only
**Semantic split:** no `## Detailed Implementation Plan` header or synonym → FeatureRange = 1..End,
DetailedRange = N/A. Stage 9 was run against the whole document, since its implementation-bearing
content is spread across §7–§12, §15 and §18–§20.

| Stage | Reviewer(s) | Verdict |
|---|---|---|
| 5 — Initial Zoom Out | `egm-zoom-out` | does not pass |
| 6 — Comprehension | `egm-comprehension` | FAIL |
| 7 — Critic | `egm-design`, `egm-structural`, `egm-style` | does not pass (all three) |
| 8 — Intermediate Zoom Out | `egm-zoom-out` | does not pass — **replace, do not revise** |
| 9 — Implementation Readiness | `egm-implementation-readiness`, `egm-codebase-details` | FAIL (both) |

**Overall: the document should be replaced, not revised.** Seven independent reviewers converged on
the same diagnosis from different angles. The architecture is largely sound and about 10–15% of the
text is worth keeping verbatim, but the document commits to implementation-level detail over a design
space whose governing decisions were never framed as decisions — and it was written without reading
`model.conf` or `docs/mtls-plan.md`, both of which already answer some of those questions differently.

## Reviewer claims rejected on verification

Recorded first, because a review's findings are only worth as much as its accuracy.

| Claim | Source | Finding |
|---|---|---|
| `jsonwebtoken`'s published line is 9.x, so the `"12"` pin would fail to resolve | Stage 6 #33 | **Wrong.** `cargo info jsonwebtoken` → 12.0.0. The reviewers have no network access; version claims from them are memory, not observation. |
| `socketioxide` is pinned 0.16.2 while the doc cites 0.16.3 | Stages 6, 7 | **Withdrawn.** `Cargo.lock` resolves **0.16.3**; `"0.16.2"` is a caret requirement. The document was right. |
| `src/middleware/mod.rs` does not exist | Stage 7 `egm-design` N1 | **Wrong.** It exists and is 0 bytes. The accurate statement is that `mod middleware` is never declared, so it is not compiled. |
| The router has 26 route registrations | Stages 5, 6 | **Wrong.** `grep -c '.route('` → **29**. The table's rows cover multiple registrations each. |

Three claims the reviewers verified *in the document's favour*, independently and repeatedly: the
§10.4 HTTP action table is complete against all 29 registrations (checked by four separate reviewers);
`§12`'s socketioxide mechanism is sound (`HttpExtension<T>` is outside the `extensions` feature gate
and implements `FromMessageParts`; `ConnectHandler::with` and `TryData<T>` exist); and §1's
`pub_key`/`jwt.pem` dead-read claim is exactly right.

## Priority 1 🔴 — Decisions that must precede any further work

None of these is a code question, and every one of them invalidates document content downstream.
They belong in a short decision record, not in a feature plan.

- **D1. Policy engine — DECIDED 2026-12-03: Cedar.** Adam's call, taken after this review recommended
  Casbin. The engine question is closed; what remains are the obligations the choice carries, listed
  under "Consequences of the Cedar decision" below. The original finding is kept for the record:
  `model.conf` is committed at the repo root — a complete
  Casbin RBAC-with-domains model already written against this domain (`r = sub, dom, obj, act`,
  subjects `usr_*`/`sa_*`/`wk_*`, objects `workflow:wf_123`/`queue:high`, `keyMatch2` patterns,
  `dom == "*"` for cross-tenant admins). `README.md:217` lists `[ ] Security (Casbin)`.
  `mtls-plan.md` is built on it in four places and §4 requires its interim matrix be "shaped so the
  `(sub, dom, obj, act)` tuple from `model.conf` is derivable". The auth plan mentions Casbin zero
  times and argues Cedar against "a role enum or a hand-rolled matcher" — not against the alternative
  the project already chose. Cost the losing branch explicitly (deleting `model.conf`, amending
  `README.md:217`, amending `mtls-plan.md` §4/§8) and weigh `cedar-policy` plus its parser against
  `README.md:27`'s ~10MiB goal.
- **D2. One identity model, and the entity id must include the issuer.** `Identity` (`src/auth/`) vs
  `mtls-plan.md`'s `Peer` (`src/identity/`) are two types for one server, and `mtls-plan.md:241`
  reserves `usr_*` "for the human identities that arrive with the HTTP-port plan" — a seam cut for
  this document, which does not use it. Independently: using `sub` alone as the Cedar entity id
  collides across issuers, so the id must be `issuer|sub` or a hash of the pair.
- **D3. One word for the scope dimension.** `tenant` (this plan) vs `namespace` (`mtls-plan.md`, and
  live at `src/server.rs:417`, written into every archived log envelope) vs `dom` (`model.conf`).
  `namespace` is the only candidate already present in all three. If the eventual data boundary is
  `namespace` while policy is written against `tenant`, the migration *is* the authorization redesign
  §2 promises to avoid.
- **D4. Which document owns which port**, written into both.
- **D5. Does the UI have, or can it get, an OIDC client?** (§22 Q1.) This is a **gate on the whole
  plan**, not on phase 4: the observe phase's entire value is seeing which principals hit which
  routes, and the UI is the dominant caller.
- **D6. Where does policy live** — ConfigMap, image, or S3? (§22 Q5.) It decides whether reload is a
  directory scan, a remote fetch, or does not exist.
- **D7. Write a threat model**, and derive the ordering of this work against `mtls-plan.md` from it.
  The absence of one is the root cause of the scope explosion: with no attacker and no stated cost of
  the status quo, every provider, verifier and mode is equally justified.

## Consequences of the Cedar decision (D1 = Cedar)

Choosing Cedar closes D1 and leaves these obligations, all of which were findings in their own right:

1. **Retire `model.conf` explicitly** — delete it, amend `README.md:217` (`[ ] Security (Casbin)`),
   and amend `mtls-plan.md` §4/§8, whose commitment that the interim matrix be "shaped so the
   `(sub, dom, obj, act)` tuple from `model.conf` is derivable" is now void. Leaving the file inert
   is what let two plans specify different engines without anyone noticing.
2. **Write the Alternatives Considered section anyway** (X1 — the standard requires it). It now has a
   real argued answer rather than the straw man in §10.1, and it is the artifact that stops this
   question being reopened.
3. **Fix the fail-open semantics (S1).** Cedar-specific and non-negotiable: guard every optional
   attribute read with `has`, prefer absent `permit`s over attribute-dependent `forbid`s, treat a
   non-empty `diagnostics().errors()` on an `Allow` as a hard denial plus an alert, and add a startup
   pass that refuses to start if any `forbid` reads an attribute not guaranteed at every call site of
   the actions it scopes.
4. **Resolve the entity contract (A1).** Make the entity slice *total* per action — define the
   attribute set each action's resource must carry, and have a handler that cannot supply them error
   rather than omit. This is the finding that showed the ABAC capability used to justify Cedar does
   not currently work on `kill_workflow`/`delete_history`, so it is the one that most needs settling
   for the choice to pay off: either those routes fetch metadata before authorizing, or the schema
   marks the attributes optional and task-queue-scoped policy is knowingly inert on them.
5. **Accept and state the dependency cost** against `README.md:27`'s ~10MiB goal, rather than leaving
   it unaddressed.
6. **Cedar does not settle D2 or D3.** The identity model (`Identity` vs `mtls-plan.md`'s `Peer`), the
   `issuer|sub` entity id, and the scope vocabulary (`tenant` vs `namespace`) are still open, and the
   Cedar schema's own `namespace` keyword needs disambiguating from the tenancy axis wherever both
   appear.

## Priority 2 🔴 — Security defects that would ship exploitable

- **S1. Cedar `forbid` policies fail open, and the document asserts the opposite twice.** Verified in
  `cedar-policy-core-4.15.0/src/authorizer.rs`: `ErrorHandling::Skip` is the only mode, and on an
  evaluation error `satisfied = false` routes `(false, Effect::Forbid)` into `false_forbids` — the
  prohibition does not apply. §10.3 and §10.7 both claim a missing attribute "evaluates to a denial",
  and §10.5 ships two `forbid` policies of exactly the vulnerable shape as
  `policies/00-default.cedar`. Worse, the failure is **route-dependent**: whether `status` is present
  depends on which handler you arrived through, so the same policy text means different things at
  different call sites.
- **S2. `role_map` defaults to `strict = false`, so any token bearing a group named `admin` becomes an
  administrator.** With pass-through on and §10.5 granting everything to `Role::"admin"`, any token
  from any configured issuer carrying that group name is a full admin with the operator never having
  written it down — and IdPs routinely let end users influence group claims. §2 promises to "fail
  closed on every misconfiguration that would otherwise widen access"; here the default *is* the
  misconfiguration. Invert to `strict = true`, and state that token-sourced attributes are
  self-asserted and must not appear in `forbid` conditions.
- **S3. TLS for the authenticated surface is never mentioned** — not in goals, non-goals, risks or
  failure modes. The plan adds bearer tokens to a listener binding plaintext `0.0.0.0:3001`, making
  every credential replayable on the wire. TLS appears twice in 1032 lines, both about mTLS as a
  future verifier; §20's `rustls-tls` is outbound JWKS. `mtls-plan.md` §17 hands this requirement to
  this plan by name.
- **S4. `update_cron` ignores its path id**, so authorizing on it is a bypass by construction: the
  handler takes `Path(_cron_id)` and mutates `cron.id` from the body, while §10.4 specifies
  "`Cron` from id".
- **S5. `/history/blob` is a confused deputy over an unvalidated Redis key.** `BlobRef.path` goes
  straight into `GET <key>`. Legitimate keys embed the workflow id so a parse is possible, but the
  plan states no grammar, no rejection rule, and no requirement to re-derive the key from the parsed
  id — so an implementer can satisfy the plan by parsing an id and then reading whatever key the
  caller sent.
- **S6. `FetchLogs::Worker` bypasses task-queue scoping entirely.** It resolves up to 1000 workflows
  from history inside the producer loop and streams all their logs, while `ReadWorkflowLogs` applies
  to `Workflow` only. A principal authorized for one workflow re-issues the request as
  `Worker([...])` and reads everything that worker touched.
- **S7. `logs:unsubscribe` is a cross-principal availability attack, and §12.2 waves it away.** The
  handler derives `job_id` from the client request and calls `dec_and_maybe_stop`, decrementing a
  process-global refcount and cancelling the **shared** producer at zero, with no check that this
  socket ever subscribed. The stated rationale — "leaving a room you are in is never a privilege
  escalation" — does not survive contact with the code.
- **S8. Room ids are a 64-bit `DefaultHasher` of attacker-controlled JSON**, and §12.2 makes room
  identity the authorization boundary for log delivery. A collision between two differently-scoped
  subscriptions becomes a cross-scope leak with no check behind it. Switch to blake3 (already a
  dependency) before rooms carry security weight.
- **S9. The default policies leak across tenants.** Only the admin permit has a tenant condition; the
  operator and viewer permits have none — contradicting §13's claim that "a cross-tenant request is
  denied by policy", §2's goal and §5's recorded decision. §13 and §10.5 also use `in` and `==`
  interchangeably; they are different Cedar expressions.
- **S10. `ForwardedHeaderVerifier`'s guards miss the realistic attack.** Nothing requires the proxy to
  **strip** inbound identity headers, so a proxy that sets `X-Forwarded-Groups` without clearing a
  client-supplied one lets an authenticated user self-promote with both guards satisfied. And in
  Kubernetes the immediate peer is routinely kube-proxy or the ingress pod, so operators will widen
  `trusted_proxies` to the pod CIDR — after which every pod is a trusted proxy.
- **S11. The broadcast fan-out leak is real and pre-existing.** `socket.join("history-update")` is
  unconditional and every client receives every workflow's notifications. The plan correctly
  identifies it, then proposes per-scope rooms that re-derive RBAC inside an ABAC design — breaking
  for any policy that is not a pure function of (role set, task queue), including §10.5's own
  `team_ids` example — with a fallback keyed on the *notification's* scope being unresolvable rather
  than the *principal's* policy being inexpressible, so the real failure is invisible to it.

## Priority 3 🔴 — Mechanisms that do not work as specified

- **A1. The Cedar schema's required attributes are unpopulatable on the destructive routes**, and this
  disables the capability used to justify choosing Cedar. `Workflow` requires `name`/`task_queue`/
  `tenant`; `kill_workflow` and `delete_history` receive only a `Path<Uuid>`. §10.5's flagship
  `team_ids.contains(resource.task_queue)` policy therefore cannot evaluate to Allow on
  `KillWorkflow` as specified.
- **A2. Refusing to start on an unreachable JWKS would take down the data plane.** §16's rationale
  ("rejecting every request anyway") holds only for the control plane; the gRPC worker plane needs no
  auth in this version and carries registration, dispatch, completion and orphan adoption. Start,
  serve gRPC, and 503 the authenticated surfaces until the first successful fetch.
- **A3. The Socket.IO handshake-`auth` fallback is impossible as designed.** `AuthLayer` 401s before
  the socket exists, so the connect middleware's `TryData` is unreachable; §12.1 and §19.4 are
  mutually exclusive. Separately the namespace is `/api`, not `/`, and the engine.io HTTP path is the
  crate default `/socket.io` — outside `/api`, which is what decides where the layer mounts.
- **A4. `/healthz` ends up behind auth and `/api` is authenticated twice.** `Router::layer` wraps every
  route registered so far, and the health route is added before the outer layer — so the endpoint
  §4.6/§8.4/§16 rely on to report `auth: "disabled"` requires auth, and §17's one-signature cost model
  is invalidated.
- **A5. The route coverage test cannot be built** — `axum::Router` 0.8 exposes no route enumeration —
  and it is the sole mechanism for §2's "a new route cannot silently ship unprotected". It also
  couldn't prove the property if it did exist: it shows a route was *classified*, not that the handler
  calls `require` with the right action and resource before the side effect. **Fix: invert the
  dependency so `const ROUTES` is what the router is folded from**, making completeness structural;
  and add a runtime chokepoint (an `AuthzPending` marker that a response middleware turns into a 500)
  so the guarantee is fail-closed rather than CI-only.
- **A6. Shadow/log-only mode is undefined and self-contradictory.** It appears in no config table, and
  its two possible readings both fail: a 401 makes phase 2 breaking, while a synthetic anonymous
  identity violates §7's own invariant that `Identity` is "produced only by a `Verifier`".
- **A7. `ChainVerifier` cannot serve the use case it was introduced for.** An opaque CI token is an
  unparseable JWT to the OIDC verifier → `Invalid` → short-circuit → the static verifier never runs.
  Replace ordered-try with selective claiming via an applicability predicate.
- **A8. The break-glass does not address its own risk.** Bypassing authentication while real policy
  still evaluates cannot recover from a bad policy — which is the stated risk. A policy bypass is the
  honest answer, since Cedar's forbid-wins semantics make a bootstrap `permit` impossible.
- **A9. `RunWorkflow` is transitive authority.** The started workflow runs with the engine's full
  authority and dispatches to any queue, so task-queue scoping is an intent boundary, not a
  confinement boundary — while §10.5 reads as if it were the latter. And because the gRPC plane is
  unauthenticated, anything with network access performs the same mutations REST now authorizes,
  without an audit record: REST authorization is decorative in such a deployment, not merely
  incomplete.
- **A10. `/api/v1/activity/run` enqueues a Call, not an Activity**, and there is no Call entity.
  "Call" is first-class here (`call_queue`, `running_calls`, `/running-calls`), and the policy model
  omits it while modelling an `Activity` no covered surface instantiates.
- **A11. The `System` entity collapses every operational read.** Seven routes flatten to one
  deployment-wide resource, discarding a task queue that is sometimes right there in the path, and
  `TaskQueue`/`Worker` are declared but dead. The per-row history filter is also silently wrong:
  `get_history` hardcodes a 100-row window with no pagination, so a narrowly-scoped principal sees an
  empty list with no signal.
- **A12. The one decision point has four names and signatures**, `Action` is used as both a type
  parameter and a value (the former does not compile), and ~12 named types are never defined
  (`AuthzRequest`, `require`, `Authorized`, `WorkflowRef`, `SystemRef`, `Source`, `RoleHierarchy`,
  `Denied`, `AuthError`, `VerifierHealth`, `ConnectRejected`, the `AttrValue`→Cedar conversion).
  Three code samples do not compile against current signatures.

## Priority 4 🟡 — Work the plan requires and never schedules

A health endpoint (none exists; four sections depend on one) · a metrics substrate (none exists; §15
needs labels and histograms the atomic-snapshot house pattern cannot express) · the alerting enum
extension (three closed single-variant enums plus a hardcoded fingerprint; there is no `AlertRule`
type at all) · a TOML parser · `[dev-dependencies]` and a test harness (no `tests/` dir; `AppState`
needs a live Redis **and** a kubeconfig) · `into_make_service_with_connect_info` for `trusted_proxies`
· `AppState.authz` and socketioxide `with_state` registration · return-type churn across ~29 handlers,
including four cron routes whose `AnyhowError` always yields 500 · the `immortal policy check` CLI ·
**a file-change list** (the standard's first requirement, entirely absent) · operator docs for four
sections that require them · and six config keys specified outside §9 or nowhere
(`IMMORTAL_TENANT_MODE`, `IMMORTAL_CORS_ORIGINS`, the enforcement toggle, the role hierarchy, the
introspection endpoint and credentials, the §12.4 sweep interval).

## Priority 5 🟡 — Scope

**Eleven speculative mechanisms produced roughly half of all findings, and deleting them resolves
those findings without editing a sentence:** `ChainVerifier`, RFC 7662 introspection,
`ForwardedHeaderVerifier`, `StaticTokenVerifier` (beyond test fixtures), multi-issuer, tenancy (a
declared non-goal in §3 and §13, built anyway), the metrics subsystem, the alerting integration,
log-only mode, hot reload with fingerprinting, and the CLI. The generator is §2's "work with **any**
identity provider" followed by eleven product names — a product-compatibility requirement for an
internal control plane that per §22 Q1 may have no OIDC client at all. `Cargo.toml` carries `kube` and
`k8s-openapi`, so one deployment model was knowable and four verifiers could have been one.

**Four of the worst blockers are not authorization bugs**: the blob key, the history window, the
`FetchLogs` variants and the activity/Call naming are places where the current API has no resource
identity to authorize against. No table row fixes them; each needs an API change, each is valuable
with or without authentication, and filing them under authorization is much of why the document reads
as unimplementable.

## Priority 6 🟡 — Document structure

Missing, against a standard that requires them and siblings that have them: an **Alternatives
Considered** section (mandatory; `mtls-plan.md` §6.2 is the house pattern, with a "Why not first"
column) · **What exists today** (current-state facts are scattered across six sections) · **a
Recommended first slice** (both siblings end with one; §19 step 1 being "where most of the code is" is
its opposite) · **a threat model** · **a file-change list**. Present but wrong: §5 "Decisions
recorded" is pure duplication sitting in citation chains it adds nothing to; §22 Q2 and Q4 are decided
in the body (Q4 cites §11.5, which says "is resolved"); §19 has no gates, no rollback and no sizing of
any kind, where `mtls-plan.md` §13 pairs every phase with a risk and a numeric gate.

## Priority 7 🟢 — Factual and editorial corrections

`jwt.pem` is a **live startup landmine**, not dead weight — `get_file_as_byte_vec` does
`.expect("no file found")`, so the server panics on boot without it, which is why `README.md:122`
documents generating it; removing the read is a bug fix, and §19.1 must also name the README and
`.gitignore` edits · §12.3 misdescribes the existing `select!`: `rx.recv().await` sits **inside** the
sleep arm's body, not in a `select!` arm, and the task is spawned on a 0→1 refcount with a
`CancellationToken` stored nowhere and a count that drifts, so "keep the single consumer task" rests
on a reading the code does not support · §20's dependency accounting is wrong in both directions
(five of eight additions are already in `Cargo.lock`; `rust-s3`'s client *is* `reqwest`, so there is
nothing heavyweight to add — but the resolved `reqwest` already carries `native-tls`, and Cargo unions
features, so "`rustls-tls` only" is unachievable) · §17's crypto figures have the ordering inverted
(RSA verification with e=65537 is one small-exponent modexp; ECDSA P-256 verification needs two scalar
multiplications — these look like signing costs) and the budget omits double verification, the 100
per-row evaluations, fan-out and introspection · "ten-line starter policy set" for a ~50-line artifact
· RFC 8693 is Token Exchange, not the space-delimited `scope` definition (RFC 6749 §3.3) · §10.1 cites
§4.5 for deny-by-default, which is principle 7 · §1 says `src/api/mod.rs` nests `/api/v1/*`; it nests
`/v1` · §14's "already in the schema" is half true (`PrincipalKind::Worker` is absent and no action
targets `entity Worker`) · §10.2's `Workflow."name"` is `workflow_type` everywhere in the code · §7
says `email` is "never used for access" while §10.2 exposes it to policy, and `scopes` has no consumer
at all · two §10.5 policy comments describe conditions their bodies do not implement · the §11.1
sketch reproduces the duplicated CORS its own prose condemns, and §11.1 and §19.5 disagree on when the
CORS fix lands — with the allowlist currently landing *after* enforcement · the `src/authz/` code span
wraps mid-span and renders as a nonexistent path · §10.4's "exactly one action and one resource" is
falsified eight lines later by its own table · `mod middleware` is declared nowhere, so that file is
not compiled · `run_activity` carries the identical payload `println!` and `.unwrap()` the plan names
only for `run_workflow` · `kill_workflow` swallows errors into a 200 `Json(())`, so a 403 has nowhere
to go.

## Traceability matrix

| Item | Stage 5 | Stage 6 | Stage 7 | Stage 8 | Stage 9 |
|---|---|---|---|---|---|
| D1 engine choice | B1 | #32b | C10 | Z4 | M6 |
| D2 identity model / entity id | B2 | #32a | C4, C10 | Z4 | — |
| D3 scope vocabulary | B2 | — | C25 | Z4 | nit 4 |
| D4 port ownership | B2 | — | C10 | Z2, Z4 | — |
| D5 UI token gate | M13 | #30 | C15 | Z3 | R28 |
| D6 policy location | nit 4 | #30 | — | — | R28 |
| D7 threat model | — | — | — | Z2 | — |
| S1 forbid fails open | — | #26 | C1 | Z7 | B1 |
| S2 strict=false escalation | — | — | C2 | Z7 | — |
| S3 no TLS | — | — | C3 | Z2 | — |
| S4 update_cron bypass | — | — | — | — | B4 |
| S5 blob confused deputy | M8 | #29 | C7 | Z5 | B11 |
| S6 FetchLogs bypass | M7 | #11 | C8 | Z5 | B3 |
| S7 unsubscribe DoS | — | #28 | C12 | — | M2 |
| S8 room hash boundary | — | — | C6 | — | — |
| S9 tenant leak in defaults | — | #24 | C24 | — | M10 |
| S10 forwarded-header strip | — | #19 | C19 | Z6 | M14/R25 |
| S11 fan-out leak + rooms | M6 | #10 | C6 | — | M3 |
| A1 required attrs unpopulatable | — | #3 | C1 | — | B1 |
| A2 JWKS startup kills data plane | — | — | C9 | — | — |
| A3 handshake auth impossible | nit 2 | #5 | C5 | Z7 | M1/R19 |
| A4 healthz behind auth | — | #6 | C5 | — | B8 |
| A5 coverage test | M6 | #4 | C11 | Z7 | B3/B10 |
| A6 shadow mode undefined | M10 | #7 | C15 | Z6 | B1/R1 |
| A7 ChainVerifier | M1 | #12 | C13 | Z6 | — |
| A8 break-glass | — | #8 | C14 | — | — |
| A9 transitive authority | — | — | C18 | Z2 | nit 13 |
| A10 activity is a Call | M9 | — | nit | Z5 | B2 |
| A11 System collapse / history window | — | — | C16, C17 | Z5 | M10/nit 10 |
| A12 four signatures / undefined types | — | #1, #2 | C23 | Z1 | B9/M11/M12 |
| P4 unscheduled work | M3, M4 | #20, #22, #31 | C22, C31 | Z6 | B5–B8, R29 |
| P5 scope | B3 | — | — | Z3, Z6 | R17 |
| P6 structure | — | — | C30 | Z1 | R16, R17 |

## What to carry forward (~10–15%)

§3's non-goals, the best part of the document and the right discipline applied to the wrong scope ·
§4.1 verify-never-issue and the no-credential-store stance · `&Parts` rather than a pre-extracted
token, with the no-body-buffering rule · the `alg` allowlist with explicit HMAC-in-JWKS rejection and
a dedicated algorithm-confusion test · JWKS key retention across refresh failures with a bounded
unknown-`kid` refresh · `AttrValue` instead of raw JSON into the engine · policy ids in the audit
record but never in the response body · the §10.4 HTTP action table, verified complete by four
reviewers · the §18 claim-mapping test matrix as the only honest evidence for any portability claim ·
and the insight that broadcast fan-out is an access path — correct, original, and the one part of §12
that should survive.

## Recommended replacement

Five artifacts, in dependency order. Only the first needs the user.

1. **`docs/identity-decisions.md`** (~2 pages) — D1–D7, one Alternatives table per decision in the
   `mtls-plan.md` §6.2 pattern.
2. **`docs/http-port-prerequisites.md`** (~1 page, no authentication in it) — the Priority-5 API
   surgery plus transport and hygiene: typed `(workflow_id, field)` blob reference; cursor pagination
   and a task-queue filter on `get_history`; a decision on `FetchLogs::Worker`/`TaskQueue`; the
   activity-vs-Call naming; `update_cron`'s path/body mismatch; `IMMORTAL_CORS_ORIGINS` replacing
   `very_permissive()` and the duplicate layer; the ingress-TLS assumption with a startup check;
   removal of `pub_key`/`jwt.pem` **with** the README and `.gitignore` edits; the dead
   `src/middleware/`; the `println!`/`unwrap` pairs in both run handlers; `kill_workflow`'s swallowed
   errors. **Highest value of the five, and it needs no decisions from (1).**
3. **`docs/auth-plan.md`** (150–250 lines, written against (1), landing after (2)) — one verifier,
   `Identity`, `AuthLayer` on both HTTP paths stated separately, **one** decision function with one
   signature, three roles, the chosen engine and policy source, the §10.4 table preserved, a runtime
   fail-closed chokepoint, error mapping, the test matrices. Non-goals extended with everything
   Priority 5 lists. Follow the sibling spine: What exists today / Non-goals for the first version /
   Decisions to confirm / Recommended first slice.
4. **`docs/ws-fanout-fix.md`** — a bug-fix plan independent of auth: the `select!` latency, the
   never-signalled `CancellationToken`, the drifting refcount, `on_disconnect` decrementing per job
   id, `logs:unsubscribe` cancelling other principals' producers, and the `DefaultHasher` room keys.
   Socket.IO *authorization* then becomes a short document gated on D5.
5. **Worker plane** — merge into `mtls-plan.md` or subordinate to it per D4. §14's `SpiffeVerifier`
   sketch should be deleted rather than revised: `mtls-plan.md` §7.2 specifies a per-stream `Peer`
   from `TlsConnectInfo`, deliberately not re-checked per frame, which is a different lifecycle from
   `Verifier::verify(&Parts)`.
