# Stage 8 — Intermediate Zoom Out

**Target:** `docs/auth-authz-plan.md` (1032 lines, unrevised since Stage 5)
**Reviewer:** `egm-zoom-out` (Goldfish, zero-context, supplied with the Stage 5/6/7 reports)
**Standard:** `resources/document_standards/zoom-out-standard.md`
**Verdict: does not pass — replace, do not revise.**

The question put to this stage was whether the document is at the right altitude and scope to be
implementable, or whether it needs restructuring before the detailed findings are worth fixing. The
answer is the latter: fixing ~26 blockers in place would produce a longer document with the same
structural defect.

## Orchestrator verification note

Spot-checked claims all held: `docs/mtls-plan.md` is 715 lines and references `model.conf` at lines
17, 39, 109 and 239; `Cargo.toml` carries `kube 1.1.0` and `k8s-openapi 0.25.0`, so the deployment
target is Kubernetes. Earlier-verified facts this stage builds on are recorded in the Stage 5–7
reports.

## The altitude diagnosis

**Z1. The document is simultaneously too low and too high, and it is the same failure.** It spends
its detail budget at implementation altitude — Rust types, a full Cedar schema, shipped policy text,
a router sketch, crate pins — over a design space whose governing decisions were never framed as
decisions: which policy engine, which identity type, which word for the scope dimension, whether the
UI can obtain a token, where policy lives, whether an enforcement toggle exists. None is decided; all
are silently assumed by code written as though they were. That inversion is why the low-altitude
detail is not merely premature but actively harmful — it is load-bearing and wrong, and readers of a
plan at this altitude reasonably treat the snippets as the specification.

The right altitude is visible 40 lines away. `mtls-plan.md` §7.1 gives one 10-line type and stops;
its weight goes into "What exists today" with `file.rs:line` citations, "Non-goals for the first
version", "Decisions to confirm before implementation", and "Recommended first slice".
`alerting-system-plan.md` has the same spine. **The auth plan has none of those four sections**, and
its §5 "Decisions recorded" records three decisions while the body makes roughly twenty in passing.

**Z2. The threat model is never stated, which is the root cause of the scope explosion.** The
document never says who the attacker is, what they can reach, or what they must not do. §1
establishes that there is no auth; it never establishes what the absence costs. With no threat model
every provider, verifier and mode is equally justified — which is what §2 and §8 deliver.
`mtls-plan.md` §2.3 enumerates six concrete holes with proto line references and then derives its
scope from them ("Items 1–3 are the reason to do this work"). Nothing in the auth plan traces to
anything.

A threat model would also force a prioritisation question the document never asks: **is REST
authorization even the first thing to build?** Port 10000 is unauthenticated, fully privileged,
hardcoded `0.0.0.0:10000`, and is the data plane; port 3001 is plaintext. This plan authorizes the
control plane, defers the data plane, and concedes in §21 that it "may create a false sense of
completeness" — while a 715-line plan for the data plane sits in the same directory.

**Z3. This is five workstreams and two cross-document prerequisites, bound together only by the word
"auth"** — and the separation runs along *dependency* lines, not topic lines: (1) credential
verification, gated on which provider exists and on §22 Q1; (2) policy engine selection, gated on a
repo-level decision touching `model.conf`, `README.md:217` and `mtls-plan.md` §4/§8 — not a code
question at all; (3) API-shape surgery on port 3001, which is not authorization work and must land
first; (4) Socket.IO authorization plus the `src/ws.rs` rework, gated on the UI token work; (5)
tenancy, a declared non-goal built anyway. Plus TLS on 3001 and the gRPC plane, which belong to other
documents. §19 confirms the bundling rather than resolving it: a plan whose first step is "where most
of the code is" has not been decomposed, and its phases have no gates where `mtls-plan.md` §13 pairs
every phase with a risk and a numeric gate.

**Z4. Three identity models, three scope words, two policy engines, two module trees — for one
server.** This is the fact that makes revision pointless, because it is a question of which document
is authoritative, not of what any sentence says. Recorded in full in the Stage 5 report; this stage
adds that `mtls-plan.md` §1 calls `model.conf` "written but unused" and §4 requires the interim matrix
be "shaped so the `(sub, dom, obj, act)` tuple from `model.conf` is derivable". Only one of these can
be built, and no editing inside `auth-authz-plan.md` settles which, because the answer lives above
both documents.

**Z5. The hardest findings are API defects misfiled as authorization details.** The most useful new
framing in this stage. Four of the worst blockers are not authorization bugs — they are places where
the current API has no resource identity to authorize against, so no table row can fix them: the blob
routes' caller-supplied Redis key; `get_history`'s hardcoded 100-row window with no pagination;
`FetchLogs::Worker`/`TaskQueue` resolving to recomputed workflow sets; and `/activity/run` dispatching
a Call with no activity name. Each fix is an **API change**, each is valuable with or without
authentication, and their presence inside the auth plan is a large part of why it reads as
unimplementable.

**Z6. Eleven speculative mechanisms generated roughly half the accumulated findings; deleting them
fixes them.** Each is a feature built for a requirement nobody stated, and each is the sole source of
one or more blockers: `ChainVerifier`, RFC 7662 introspection, `ForwardedHeaderVerifier`,
`StaticTokenVerifier`, multi-issuer, tenancy, the metrics subsystem, the alerting integration,
log-only enforcement mode, hot reload with fingerprinting, and the `immortal policy check` CLI.
Remove them and about half the findings disappear without anyone fixing a sentence — the signature of
a scope problem rather than a correctness problem. The generator is §2's "Work with **any** identity
provider" followed by eleven product names: a product-compatibility requirement for an internal
control plane, written before the first provider exists. `Cargo.toml`'s `kube`/`k8s-openapi` means one
deployment model could have been chosen and four verifiers collapsed to one.

**Z7. The fail-open and privilege-escalation blockers are symptoms of the altitude, not independent
bugs.** The Cedar fail-open claim, the `strict = false` admin escalation, and the coverage test that
cannot prove its guarantee share one cause: a mechanism specified in concrete code before its
semantics were established. They are the same defect three times — a guarantee asserted in prose, a
mechanism sketched in code, and no step in between where the mechanism was checked against the
guarantee. A document at decision altitude would have stated the guarantee and left the mechanism to
a spike, which is exactly what the unverified `socketioxide` assumptions needed and did not get.

**Z8. The prose quality is part of the problem.** The writing is confident and well organised, which
is why three stages were needed to establish that the mechanisms do not deliver the guarantees. A
150-line document at decision altitude would have made the `model.conf` collision visible on page
one; a 1032-line document at implementation altitude hid it behind a Cedar schema.

## Why revision cannot work

1. **Ordering.** Nearly all ~26 blockers are downstream of decisions never framed as decisions. Fix
   them individually and each fix is a guess at a decision; make the decisions and most never arise.
2. **Authority.** One of `auth-authz-plan.md` and `mtls-plan.md` must become subordinate to the other,
   and `model.conf` must be adopted or deleted with `README.md:217` amended. That cannot be written
   inside either document.
3. **Size.** The length is not incidental to the defects — it is the mechanism by which a repo-level
   contradiction went unnoticed for 1032 lines.

## Proposed replacement

Five artifacts, in order. Only the first needs the user.

- **A. `docs/identity-decisions.md`** (~2 pages, a decision record, not a feature plan). One
  Alternatives table per decision in the `mtls-plan.md` §6.2 house pattern: policy engine (Cedar vs
  Casbin vs OPA vs hand-written matrix vs gateway-only, costing the losing branches explicitly and
  weighing dependency size against `README.md:27`); one identity model, reconciling `Identity` with
  `Peer`; one word and one source of truth for the scope dimension (`namespace` is the only candidate
  already in the code, in `model.conf` as `dom`, and in the sibling plan); which document owns which
  port, written into both; §22 Q1 answered as a **gate**; §22 Q5 answered, since it decides whether
  reload exists; and a one-paragraph threat model, from which the ordering against `mtls-plan.md`
  follows.
- **B. `docs/http-port-prerequisites.md`** (~1 page, no authentication in it). The Z5 API surgery plus
  transport and hygiene: typed `(workflow_id, field)` blob reference; cursor pagination and a
  `task_queues` filter on `get_history`; a decision on `FetchLogs::Worker`/`TaskQueue`; the
  activity-vs-Call naming; `IMMORTAL_CORS_ORIGINS` replacing `very_permissive()` and the duplicate
  layer; the ingress-TLS assumption with a startup check; removal of `pub_key`/`jwt.pem` and the
  uncompiled empty `src/middleware/mod.rs` **with** the `README.md:122-126` edit; the
  `println!`/`unwrap` pairs in both `run_workflow` and `run_activity`; `kill_workflow`'s errors
  swallowed into a 200. **The highest-value document of the five, and it needs no decisions from A.**
- **C. `docs/auth-plan.md`** (150–250 lines, written against A, landing after B). One verifier (JWKS,
  single issuer); `Identity`; `AuthLayer` on `/api` **and** the engine.io HTTP path as two distinct
  paths; **one** decision function with **one** signature; three roles; the chosen engine and policy
  source; the §10.4 HTTP action table preserved as-is; a runtime fail-closed chokepoint rather than a
  CI classification test; error mapping; the verifier and claim-mapping test matrices. Non-goals
  carried over verbatim and extended with everything Z6 lists. Spike `socketioxide` before writing any
  §12.
- **D. `docs/ws-fanout-fix.md`** (a bug-fix plan, independent of auth). The `tokio::select!` that drops
  notifications, the never-signalled `CancellationToken`, the drifting refcount, `on_disconnect`
  decrementing per job-set entry, `logs:unsubscribe` cancelling other principals' producers, and room
  ids from a 64-bit `DefaultHasher` of attacker-controlled JSON. Socket.IO *authorization* then
  becomes a short document gated on A's answer to §22 Q1, and must not re-derive RBAC inside rooms.
- **E. Worker plane.** Merge into `mtls-plan.md` or subordinate to it per A. §14's `SpiffeVerifier`
  sketch should be deleted rather than revised: `mtls-plan.md` §7.2 specifies a per-stream `Peer` from
  `TlsConnectInfo`, deliberately not re-checked per frame — a different lifecycle from
  `Verifier::verify(&Parts)`, so "fits the trait without touching the request path" is false.

## What to carry forward (~10–15% of the file)

§3's non-goals, which are the best part of the document and the right discipline applied to the wrong
scope; §4.1 verify-never-issue and the no-credential-store stance; `&Parts` rather than a
pre-extracted token with the no-body-buffering rule; the `alg` allowlist with explicit HMAC-in-JWKS
rejection and the algorithm-confusion test; JWKS key retention across refresh failures with a bounded
unknown-`kid` refresh; `AttrValue` instead of raw JSON into the engine; policy ids in the audit record
but never in the response body; the §10.4 HTTP action table, independently verified complete by all
three Stage 7 reviewers; the §18 claim-mapping test matrix as the only honest evidence for any
portability claim; and the insight that broadcast fan-out is an access path — correct, original, and
the one thing in §12 that should survive into D.
