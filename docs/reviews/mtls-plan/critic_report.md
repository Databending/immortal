# Stage 7 — Critic Review

**Target:** `docs/mtls-plan.md`, FeatureRange lines 1–303 (§1–8)
**Reviewers:** `egm-design`, `egm-structural`, `egm-style` (isolated, parallel, no conversation history)
**Standards:** `feature-spec-standard.md` (design, structural); persona rubric (style)
**Date:** 2026-12-03

All three return **changes required**. The three agree on one root cause — the document's premises
were not settled before it was written — and disagree on nothing material.

All three independently verified codebase claims and found the citations accurate. The design critic
confirmed `rustls 0.23.35` + `ring` with no `aws-lc-rs`; that `RunningProperties` carries
`worker_instance_id`; that the worker's `Channel` is built once at `worker.rs:463` and cloned at
`worker.rs:900`; that `config.namespace` is never transmitted; and that the proto's 11 `Immortal`
RPCs are exactly the 11 rows of §8. The structural reviewer verified the heading hierarchy, table
well-formedness, fence balance and every sampled code anchor as clean.

---

# A. Design critique (`egm-design`)

## 🔴 B1 — The keystone premise is false, and it is what licenses skipping mechanism-level alternatives

**Anchors:** §1 line 19, §2.3 lines 83–84.

> "mTLS is the prerequisite for authorization." / "The certificate is the only place where
> `task_queue` and `namespace` can be made non-forgeable without inventing a token system first."

Authorization requires *authentication*; mTLS is one mechanism for it. And the certificate is not the
only non-forgeable carrier: a credential carrying a **stable workload identity** plus a server-side
grant table mapping identity → permitted queues makes `task_queue` exactly as non-forgeable, without
putting an application routing key inside an X.509 extension. The "token system" is not hypothetical
— `auth-authz-plan.md` §8 is already building one, and its §14 names the gRPC plane as its next
consumer.

§6.2 compares only *issuance* mechanisms — five ways to do the thing already chosen. Three real
alternatives are never evaluated:

1. IdP client-credentials bearer token verified through the `Verifier` trait being built next door,
   with queue scoping in Cedar policy (the auth plan's own proposal).
2. Mesh mTLS with peer identity from `x-forwarded-client-cert`.
3. Network boundary only (NetworkPolicy + non-wildcard bind) — i.e. do nothing here and spend the
   effort on port 3001.

The one macro-alternative addressed — mesh sidecars, line 172 — is dismissed on a claim that is
wrong as stated ("leaves the server with no in-process identity … impossible without reading
mesh-specific headers"). Linkerd and Istio both surface peer identity in-process via XFCC, and
`auth-authz-plan.md` §8.2 already specifies the `trusted_proxies` + `proxy_secret` machinery that
makes trusting such a header safe. Restated honestly — "costs one header parser plus a trusted-path
guard we are building anyway" — the rejection no longer obviously holds.

**Fix:** rewrite §1's claim as "mTLS is *one* way to authenticate the worker plane, and the one that
needs no token issuer," then add an alternatives section comparing the three options on: dependence on
an IdP reachable from every worker; credential exfiltration/replay risk (mTLS's genuine win — a stolen
bearer token is replayable from anywhere, a key in a pod's memory is not); operational cost of
issuance and rotation; and whether queue scoping lives in PKI or in policy. State which axis decides.

## 🔴 B2 — Two identity types, two policy engines, two decision points

**Anchors:** §7 lines 213–242, §8, §17; vs `auth-authz-plan.md` §7, §10, §14, §17.

See also Stage 5 Blocker 1 and Stage 6 Blocker 7 — all three stages found this independently.

The addition this reviewer makes: **two decision points over one `ImmortalService` is a permanent
defect, not a phasing artefact.** The REST handlers call the same service methods in-process (auth
plan §11.3 calls `start_workflow_internal` directly), so the §8 matrix governs only callers arriving
over gRPC. The plan's own goal at line 98 — "keep the authorization decision in one place" — is
already violated by the sibling plan's existence. And §7.1's string flattening (`wk_<ns>_<tq>`) is
premature work *against* Cedar, which wants entity UIDs with typed attributes, not prefixed strings.

**Fix:** make §7 produce `Identity` (not `Peer`), implemented as the `SpiffeVerifier` the sibling plan
already names, with `PrincipalKind::Worker`, `tenant` from the certificate, and
`attributes = {task_queue}`; delete §8's matrix in favour of the Cedar actions already in the sibling
schema; and either delete `model.conf` or state that casbin is dead. If casbin wins instead, the
sibling plan's §10 must be withdrawn. Either way §17 must be reconciled with that plan's removal of
`jwt.pem`.

## 🔴 B3 — "Cross-namespace dispatch is denied" is unimplementable, and §3/§4 oversell the isolation

**Anchors:** §8 lines 301–302; §3 lines 91–93; §4 line 112.

Queues have no namespace. `workflow_queue` / `activity_queue` (`service.rs:129`, `:143`) are keyed by
task-queue string alone; dispatch eligibility is `capacity > 0 && task_queue matches && type
registered` (`service.rs:1680`, `:1960`); and §4 declares re-keying a non-goal. A dispatch request
carries no target namespace, so the rule evaluates as "caller's namespace == caller's namespace" —
vacuous.

**The failure mode is worse than vacuous: it is a silent cross-tenant leak.** With cert-carried
namespaces, a service account in ns A calling `StartWorkflow` for queue `build` is matched against a
*ns B* worker registered for `build`, and ns B's worker receives ns A's payloads. §2.3 hole 6 is
therefore **not** closed; it is made more dangerous, because §3 and §4 assert the server "will reject
cross-namespace claims," which an operator reads as isolation.

**Fix:** either (a) scope v1 to a single namespace, delete the namespace claims from §3/§4/§8, and
keep the certificate field recorded-only with an explicit "this is not tenancy" warning; or (b) make
namespace part of the queue key at registration and dispatch — a mechanical change at four call sites,
and the only version of §8's last paragraph that means anything. Do not ship the prose without (b).

## 🔴 B4 — The threat model names no attacker and no network boundary, and the premise its cost rests on is an open question

**Anchors:** §2.3 lines 56–84; §17; §19.8.

Every hole is framed as "any process that can reach port 10000." Whether such a process exists is
left unanswered until §19.8. Two cases, and the document does not choose:

- 3001 is externally reachable → the attacker has a strictly easier and more powerful path, and this
  plan's value is near zero until that is fixed.
- Neither port is reachable → the attacker is an already-admitted in-cluster workload. A real threat,
  but a much narrower one than §2.3's framing, and it must be argued against NetworkPolicy plus the
  sibling plan's token verifier.

**Exploitability is overstated for holes 2–4 in a way that matters to sequencing.** The reviewer
checked, and the orchestrator confirmed: `activity_run_id` is `Uuid::new_v4()` (`service.rs:1864`),
completion is matched on it (`service.rs:574`, `:796`), and workflow epochs are server-assigned. So
forged completions and re-attach theft require a run id obtainable only by (i) first exploiting hole 1,
or (ii) reading the **unauthenticated REST history API**. Both routes put port 3001 on the critical
path of this plan's own threat model.

**Fix:** add a §2.0 naming the attacker, stating the current network boundary as fact (answer §19.8
*before* approval, not after), and stating the sequencing decision explicitly. Annotate holes 2–4 with
their run-id prerequisite.

---

## 🟡 Major — design

**M1 — The recommended PKI puts the root of the authorization model in a Kubernetes Secret, inside the
cluster whose workloads are §2.3's attacker.** A cert-manager `Issuer` of kind CA keeps the CA key in
a `Secret`. Anyone with `get secrets` in that namespace can mint `spiffe://td/ns/*/worker/<any queue>`
and the server's own leaf, defeating §7.3 and §8 entirely. The plan says nothing about CA key
protection, who operates the CA, or the CA-compromise response (§11.2 assumes a *planned* rotation).
Fix: an intermediate under an org root with the Immortal CA key held outside the data-plane cluster, or
Vault/SPIRE with the key in a KMS/transit backend; RBAC on the issuing Secret; and a stated
CA-compromise playbook. Resolve before §19.1, not after.

**M2 — Encoding `task_queue` in the SAN couples certificate issuance to application routing config.**
Unstated consequences: every new queue needs a new `Certificate` and identity before a worker can
serve it; a worker serving two queues is unrepresentable; dynamic or per-tenant queue names become PKI
operations; renaming a queue is a PKI migration. The alternative — stable per-workload identity with
queue permission as a *grant* — is exactly what §8 lines 297–299 says it wants and what the auth plan
§14 proposes. §19.3 asks "URI SAN or simpler scheme?" but never the load-bearing question: *should the
task queue be in the certificate at all?* (Converges with Stage 5 Major 4.)

**M3 — "A future SPIFFE/SPIRE migration is mechanical" is unbacked and probably false.** SPIRE IDs come
from registration entries keyed on attestor selectors; the Kubernetes registrar's canonical form is
`spiffe://td/ns/<k8s-namespace>/sa/<k8s-service-account>`. That form semantically collides with this
plan's `/ns/<immortal-namespace>/sa/<name>` — same path shape, different meaning of both segments — and
cannot express `/worker/<task-queue>` without one registration entry per queue plus a distinct selector
per worker pool, i.e. the M2 coupling again inside SPIRE. SVIDs also arrive over the Workload API with
~1h TTLs and are **not files on disk**, so the §9.3/§10.2 "reload PEMs from disk per dial" design does
not carry over. Either downgrade the claim to "the URI shape rhymes with SPIFFE" or specify the
registration-entry model.

**M4 — The closures for holes 2 and 3 are pool-granular, not instance-granular.** `Peer.subject` is
`wk_<ns>_<task_queue>`, so every worker in a pool has **the same** identity. The re-attach and
completion checks therefore permit any pool member to steal or forge any sibling's work — possibly an
acceptable trust boundary, but §7.3 says "Closes hole 2" / "Closes hole 3" without qualification.
Also: the chain is `instance_id` → `workers` map → `Peer`, `instance_id` is a self-asserted UUID, and
`RegisteredWorker` (`server.rs:544-559`) has no peer field, so "a lookup, not new bookkeeping" is not
true. (`RunningProperties.worker_instance_id` does exist at `server.rs:588`, so the *running* side of
the claim is correct.) The chain's strength is bounded by the `instance_id` reclaim race that §7.3
line 270 puts out of scope — and with a pool-wide subject, "same subject" no longer constrains who wins
that race. Fix: state the granularity honestly, or bind `instance_id` to something the certificate
carries.

**M5 — A 24-hour leaf plus terminate-at-`notAfter` converts a rare failure into a scheduled,
fleet-wide one, on top of a race the plan won't fix.** `IMMORTAL_MTLS_MAX_STREAM_AGE` defaulting to
`notAfter` force-closes every worker's stream at least daily. Each closure runs: orphan-marking of all
that worker's workflows (`server.rs:808-824`), a **10-second** window before the watchdog re-queues
them at a **new epoch** (`service.rs:1017` — workflow bodies re-run from the top), and a reconnect that
must win the documented `Instance ID already registered` race on a flat 1-second retry loop. Lose that
race for ten seconds and in-flight workflows are re-dispatched. Activity re-attach is also conditional
on `claimed run_id == latest run_id`, so a re-queued activity's prior claim is dropped. §18 tests the
happy path only. What the server-side termination *buys* is also unexamined: the peer is the same
process with the same key, so without revocation expiry is the only way to evict a decommissioned
identity — a real benefit, but it should be argued. Fix: default `MAX_STREAM_AGE` to none with
client-side proactive recycle only; fix de-registration so a new registration from the same instance
synchronously evicts the old entry; keep worker leaves at days until both land.

**M6 — The stated revocation strategy is not in force during the phases that first enforce.** Short
lifetimes replace revocation (§4, §6.4), but §13 phase 5 shortens lifetimes *after* enforcement (phase
3), and out-of-cluster workers stay at 7 days permanently. At the moment enforcement begins the
exposure window for a leaked key is the lifetime actually in use — unstated for that window — and the
only emergency response is a compressed CA rotation, which invalidates *every* peer: a full-fleet
outage to evict one identity, and still up to a leaf lifetime for external workers. §12's serial
denylist is gated on "a concrete need"; §2.3 *is* the concrete need. Fix: make the denylist in-scope
for phase 1 (a Redis set plus one lookup in a layer already being written) and state the exposure
window per phase.

**M7 — No path is given for out-of-cluster workers to reach the gRPC port with the certificate
intact.** mTLS requires L4/TCP passthrough; no L7 gRPC ingress can terminate TLS and preserve
`peer_certs()` (that is the XFCC pattern §6.2 rejected). External workers are mentioned twice but the
topology they imply is not: an L4 Service/NLB or `ssl-passthrough`, the server leaf carrying the
external DNS name, and the handshake timeout becoming an internet-facing slowloris surface. Either
declare external workers out of scope for v1 or specify the path.

**M8 — The permissive posture has no end condition in the type model, and `permissive` is the default
for new deployments.** Three parts: (i) `Principal` has no `Anonymous` variant and §8 no anonymous
column, yet §9.4 requires a synthesized anonymous `Peer` — what namespace does it get? Under §8's
default rule, the server's namespace is a fail-open; empty makes every row undefined. (ii)
`IMMORTAL_MTLS_MODE` defaults to `permissive`, so a **brand-new** deployment that never had a
migration inherits the migration posture permanently; contrast `auth-authz-plan.md` §4.6, which makes
auth-off an explicit, loudly-logged, health-reported choice. Default to `enforce` when a TLS address
and material are configured. (iii) §16 calls this the plan's real risk and offers "put a deadline on
it" — a deadline is not a mechanism. (Converges with Stage 5 Major 6 and Stage 6 Blocker 2.)

**M9 — The matrix does not emit `(sub, dom, obj, act)`, the one property it claims to exist for.**
Rows are keyed by RPC with glyphs per role; the only `obj` is a parenthetical (`obj = queue:<tq>`). No
`act` vocabulary, no `obj` grammar for workflows/runs/crons (contrast `model.conf`'s own examples
`workflow:wf_123`, `run:run_789`), no mapping from (RPC, request fields) → (obj, act). Since "shaped so
the tuple is derivable" is the stated justification for hand-rolling a matrix, the derivation must be
in the document. (Converges with Stage 6 Blocker 8.)

**M10 — "Exactly once per request" is the wrong unit, and there is no latency budget.** Workers hold
**one** connection and issue unary `StartActivity` and completions on it, so a layer that x509-parses
the leaf and blake3-hashes the DER does per-RPC work on the hot path of every activity dispatch,
including retries. The efficient unit is once per *connection*. The sibling plan budgets its auth cost
explicitly (§17: "<100 µs"); this plan gives no number. Fix: build the `Peer` at connection-accept
time or memoize on the `Arc` identity of the peer-cert chain, and state a budget. (Converges with
Stage 6 Major 26.)

**M11 — "Plaintext payloads" is only half-mitigated.** The same workflow inputs/outputs and `LogEvent`
bodies travel to Redis over a plaintext `redis://` URL (a non-goal at §4) and to S3 archives.
Encrypting the worker hop is still worth doing, but listing it as a hole this plan "closes" oversells
the control. One sentence: "in transit to workers only; Redis and archive hops remain plaintext (§4)."

**M12 — The server's own identity is namespaced, making cron unusable in any namespace but the
server's.** `IMMORTAL_NAMESPACE` is a single server-wide value, so the leaf is `/ns/<server-ns>/server`
and the subject `srv_<ns>`. But one server serves peers in many namespaces under §8's model, and crons
are defined in a ConfigMap carrying `workflow_type` + `task_queue` with no namespace
(`cron.rs:228-237`). Under §8's default rule the cron self-dial can only start workflows in the
server's own namespace. Either give the server a namespace-less or wildcard identity with an explicit
"superuser identity" note, or state that cron is single-namespace. (Converges with Stage 6 Major 21.)

**M13 — The self-dial is accepted as a given and the cheaper alternative is not evaluated.** It is why
the server leaf needs dual EKUs (the plan's own "most common first-run failure"), why DNS SANs and the
`localhost` default matter, why §8 has a `Server` column, and why `srv_` exists. The alternative — cron
calling `ImmortalService` in-process — is never mentioned. It is a real refactor (`ImmortalService`
owns `Arc<Mutex<CronManager>>` at `service.rs:48`, so the reverse reference needs a `Weak` or an mpsc
of start-requests) but it deletes a whole class of PKI special cases plus the `.unwrap()` that panics
the reconcile loop. Evaluate and reject it on the record, or do it. (Converges with Stage 5 Major 5.)

**M14 — No cost, scale or success numbers, and no key algorithm.** Nothing states fleet size,
simultaneous handshakes on restart or during a rotation storm, or their CPU cost. Concretely missing
from §6.3/§6.4, which specify SANs, EKUs and lifetimes: **the key algorithm and size.** cert-manager's
CA issuer defaults to RSA-2048 unless `privateKey.algorithm: ECDSA` is set, and an RSA-2048
server-side handshake is roughly an order of magnitude more expensive than ECDSA P-256 — in a design
whose own §18 calls mass reconnect "a routine event, not a stress case." Also absent: a position on
session resumption/tickets, and any success metric beyond §13's gate. Add fleet-size assumption,
`ECDSA P-256` (or a defended RSA choice), a handshake-storm estimate, and one or two success metrics.

## 🟢 Nits — design

- **N1** — `ImmortalServerless.Run` (`immortal.proto:521`) is uncovered by §2.1 and §8. Dead code
  (`src/models/mod.rs:7`), so one line of disposition closes it.
- **N2** — No interim mitigation offered. The sibling plan makes network isolation a hard, documented
  requirement and logs whether the bind is loopback-only. This document observes `0.0.0.0:10000` and
  proposes nothing until phase 1 of five. Narrowing the bind, a NetworkPolicy and a documented boundary
  are free and belong in phase 0.
- **N3** — blake3 fingerprints are not reproducible with `openssl x509 -fingerprint -sha256`,
  cert-manager or SPIRE, and the truncation length is unspecified. (Converges with Stage 5 Major 11 and
  Stage 6 Major 20.)
- **N4** — `wk_<ns>_<tq>` cannot be parsed back: `ns="a_b", tq="c"` and `ns="a", tq="b_c"` collide, and
  real queue names contain `.` (`builder.postgres`). §6.3 forbids only `/`.
- **N5** — The phase-3 gate is blind to the callers most likely to be missed: it proves the *plaintext*
  listener is idle but says nothing about cert-less clients on the **TLS** listener in permissive mode,
  and `/api/v1/workers` lists only registered streaming workers — the cron self-dial, service accounts
  calling `StartWorkflow`, and the example client never appear. Add an anonymous-peer counter on the TLS
  listener and require it zero too.
- **N6** — The plan's own operator-visibility feature publishes PKI metadata (`not_after`, subjects,
  serials) on the unauthenticated port it declares out of scope.

## The strongest counter-argument (design critic's summary)

> "You are buying authentication for the better-protected surface with the more expensive mechanism,
> and paying for it in the one currency the system is short of."

Port 3001 serves kill-workflow, delete-history and read-every-payload with no auth and
`very_permissive` CORS. Port 10000 sits behind the same boundary. An attacker who can reach one can
almost certainly reach the other, and 3001 is both easier to exploit and strictly more powerful — and
is the practical source of the run ids that make holes 2–4 exploitable at all. Ahead of fixing that,
this plan proposes a CA per environment, per-queue issuance, 24-hour rotation, CA overlap procedures,
mid-stream expiry handling riding on a known reclaim race, a dual listener, a five-phase rollout, a
second identity type and a second policy mechanism — for a v1 whose real deltas over "NetworkPolicy +
fix 3001" are: transport encryption on one hop of three, exclusion of unauthenticated outsiders,
queue-binding at registration, and pool-granular completion ownership. The namespace isolation is
prose (B3), and §8 grants workers every client-facing RPC anyway, so hole 4 remains open for any
certificate holder.

**What survives the counter-argument** — and what the document should lead with instead of line 19:
(1) a bearer token is replayable from anywhere once exfiltrated, a private key in a pod is not, and for
a system whose RPCs amount to arbitrary code execution on any worker pool that difference is worth
something; (2) mTLS needs no IdP reachable from every worker, which matters for out-of-cluster workers;
(3) transport encryption on the worker hop has to happen somehow, and a mesh is a bigger dependency
than a CA. That is a defensible case for mTLS **as the worker-plane verifier under the sibling plan's
architecture**, sequenced after or alongside the 3001 work, with the task queue as a policy grant
rather than a SAN component. It is not a case for a parallel identity model, a parallel policy engine,
or doing this first.

---

# B. Structural review (`egm-structural`)

Hierarchy, table well-formedness, fence balance and code-anchor accuracy are all **clean**. Separator
style matches the house majority. The defects are missing mandatory sections and self-consistency.

## 🔴 Blockers

**S1 — No Risks & Mitigations section anywhere in the audited range.** The standard makes "Risks &
Limits" a top-level pass/fail requirement. The risk material lives at §12, §16 and §18 — all inside
the implementation half, reviewed separately. So consequences introduced *in* the range are unmitigated
as written: §5.3 and §7.3 introduce `permissive`, the single largest residual risk in the design, and
the range never states that risk or its mitigation. Handshake cost on mass reconnect — the one
scalability limit a TLS change introduces — is likewise absent. A reader given lines 1–303 as the
specification cannot confirm that major risks and alternatives have been addressed.

**S2 — No top-level "Alternatives Considered" section; the only alternatives table is scoped to one
sub-decision.** Converges with design B1. The structural addition: the §6.2 table **mixes dimensions**
— "Service mesh (Linkerd/Istio) sidecars" is not an issuance mechanism but an alternative to
mTLS-in-process, so the document's one genuine transport-level alternative is buried as a row in a
table about PKI tooling, where a reader looking for "why mTLS" will not find it. Also: §7.2 asserts "a
tower layer, not an interceptor on each method" with no rejection rationale, even though
`auth-authz-plan.md` §14 names the interceptor as the seam.

**S3 — No Proposed Architecture section.** The standard requires component layout, data flows and
ecosystem integration. The range runs §5 principles → §6 PKI → §7 types → §8 matrix with no section
laying out the components and the request path end to end (plaintext listener, TLS listener, acceptor,
identity layer, request extensions, handler, claim-binding check, CA/issuer, worker dialer, self-dial).
The ASCII block at 146–150 is a CA signing hierarchy, not a component or data-flow diagram. **Both
siblings have this section and both open it with a `text`-fenced diagram** — alerting §5 line 63, auth
§6 line 88 (including the `AuthLayer → Verifier → Identity → PolicyEngine` flow this plan's §7.2
parallels). This is the clearest deviation from house precedent, and the reason §7.2's four-step
procedure arrives with no picture of where in the stack it sits.

**S4 — The range commits to casbin and never cites the sibling plan that owns authorization.**
Converges with design B2 and Stage 5/6. The structural evidence: grepping the whole document returns
**zero** matches for `auth-authz`, `Cedar` or `cedar` (orchestrator confirmed). The stub at line 107
("It is a separate plan; see §17") makes this worse by pointing at §17 of *this* document — a section,
not a plan — while the actual separate plan, which covers precisely the `jwt.pem` /
`EXTERNAL_AUTH_JWK_URIS` machinery §2.1 describes, goes uncited. Must be reconciled *in the range*:
either adopt the Cedar seam, or state explicitly in §4 and §8 that `auth-authz-plan.md` §10/§14 is
superseded.

## 🟡 Major

**S5 — "Phase 1" / "Phase 2" are load-bearing, overloaded and undefined at first use.** §4 line 108 and
§8 line 281 are the first uses and define nothing. The later systems disagree: §9 uses phase 1 =
tonic's built-in config, phase 2 = own the acceptor (echoed by §12), while §13's table makes phase 1 =
"mTLS listener alongside plaintext; permissive", phase 3 = enforcement, phase 5 = the owned acceptor.
Under §13 the §8 matrix is not phase 1 at all. §4's title adds a third term, "the first version". Pick
one axis, define it in the range, rename the other.

**S6 — §7.1's subject encoding is ambiguous and its "lines up with `model.conf`" claim is two-thirds
true.** `model.conf:2` reads `# sub = subject (usr_*, sa_*, wk_*)` — there is no `srv_*` (orchestrator
confirmed). §2.1 reports that list correctly, then §7.1 introduces `srv_<ns>` and claims the prefixes
"line up … with nothing to recompute." One of the three kinds is new and needs a `model.conf` change
the document never mentions, and §8's Server column depends on it. Separately, the underscore encoding
is ambiguous while §6.3 forbids only `/`. Note also that §6.3 places the `/` check "at registration"
while the URI is fixed **at issuance** — a rule in the wrong lifecycle stage.

**S7 — The numbered holes have no complete disposition, and the justification list is internally
inconsistent.** §2.3 numbers six holes and later sections reference them by number, but §7.3 maps only
1–3. Holes 4, 5 and 6 never get an explicit "closed here / partially / out of scope" statement. The
ranking is also inconsistent: line 83 says "Items 1–3 are the reason to do this work," yet hole 4 is
described as making port reach "equivalent to arbitrary code execution on any worker pool" — strictly
more severe. And hole 4's RPC enumeration is incomplete: the proto also exposes `StartActivity`,
`CallAsync` and `Sleep`, all equally open, and §8's own matrix lists them. The problem statement
under-counts the attack surface its own matrix covers. A traceability row per hole would fix it.

**S8 — Settled and unsettled decisions are indistinguishable inside the range.** §6 reads as decided
("Recommendation: cert-manager", "Identity lives in a URI SAN", "One CA per deployment"), but §19 lists
issuance, trust-domain scoping and the SAN scheme as still to confirm, and §19.4 asks whether the
certificate namespace gates the queue maps at all. Nothing in the range forward-references §19.
`auth-authz-plan.md` solves exactly this with "## 5. Decisions recorded" placed early; alerting pairs
its design with "## 16. Decisions to confirm". This plan has the open-questions half but not the
recorded-decisions half, and it is missing from the part of the document where the decisions are used.
This is the sibling-structure gap with the most practical cost.

## 🟢 Nits

- **S9** — Section ordering deviates from house order (both siblings: Purpose → Goals → Non-goals →
  Principles → Architecture). Here §2 "What exists today" is interposed. The section is valuable; the
  house-consistent placement is after Goals/Non-goals, or as §1.1.
- **S10** — Unnumbered pseudo-headings inside numbered sections ("Alternatives considered:" line 166,
  "Rules:" line 188). Siblings promote equivalent blocks to real headings. The alternatives table in
  particular needs a referenceable heading.
- **S11** — Untagged code fence at line 146; both siblings tag ASCII diagrams `text`. The `rust` block
  at 219 is correct.
- **S12** — §2.1's table has a dead column (`Auth` reads `none` for all three rows, discriminating
  nothing) and is then restated in prose. Either move the anchors into the cells, as §2.2 does, or drop
  the column.
- **S13** — The glyph carries two meanings in §8: `RegisterWorker` and the three completions are
  conditional on checks named in Notes, while `Notify`/`Sleep`/`ExecuteWorkflow` are unconditional. A
  third glyph or a "Conditional" column would let the matrix stand alone.
- **S14** — Role naming drifts across four spellings: `Principal::Service`, "Service account (workflow
  starter)", "Worker / SA leaf", prefix `sa_`, column header "Service account" — plus `Principal` here
  vs `PrincipalKind` in the sibling.
- **S15** — Cross-reference style is inconsistent: line 59 links `[worker-protocol.md §2–3]`; lines 64,
  270, 294 cite bare text. All targets exist, so integrity is fine; only style varies. No in-range link
  uses a `#heading` fragment, so no reference lands on the cited section.
- **S16** — The proto's second service is unacknowledged, leaving an RPC with no matrix row (see N1).

> **Orchestrator note — one structural finding rejected.** The report's out-of-range observation claims
> line 645's citation of `alerting-system-plan.md §16` is wrong. It is correct: §16 of that document is
> "Decisions to confirm before Phase 2" and its question 3 is "What deployment boundary protects
> administrative APIs until Immortal has first-class authz?" — exactly what was cited. No change.

---

# C. Style review (`egm-style`)

**Verdict: changes required.** Most of §2 and §6 need no editing. The defect is localised and
consistent: *the author argues with the reader.* Roughly a dozen sentences spend their budget asserting
that a point is important, correct or obvious rather than stating it, and §6.2 is written as verdicts
instead of reasons. Two findings are substantive rather than cosmetic.

## 🔴 Y1 — Prose asserts an alignment the adjacent code block disproves

**Anchor:** lines 239–242. Same defect as S6, reached independently from the text alone.

Line 40 states `model.conf` defines three subject shapes; line 228 introduces a fourth, `srv_<ns>`,
which is not in that set. The sentence summarises away the gap: a reader concludes `model.conf` already
accommodates the server principal and discovers at implementation time that it does not. **This is the
one place in the range where fluff hides a work item.**

Replacement:
> "`wk_*` and `sa_*` match the subject shapes already in [`model.conf`](../model.conf), so the eventual
> casbin request is `(peer.subject, peer.namespace, obj, act)` with nothing to recompute. `srv_*` is new
> and must be added to `model.conf` when casbin lands; `usr_*` stays reserved for the human identities
> that arrive with the HTTP-port plan."

## 🟡 Major — style

Each finding below quotes the defect and gives a concrete replacement; the full replacements are in the
reviewer's report and should be applied verbatim where the finding is accepted.

| # | Anchor | Defect |
|---|---|---|
| Y2 | 19–20 | "the win" is sales register, absent from both siblings; "smaller half"/"larger half" cannot both be halves; "**the** prerequisite" overclaims, as line 84 concedes a token system is an alternative route |
| Y3 | 58 | "These are not hypothetical" argues with an objection the reader has not raised; the second clause carries all the content |
| Y4 | 92 | "first-class field" is unmeasurable, and the clause after the comma denies the one before it — if `namespace` is not in the wire protocol it is not a field of it |
| Y5 | 104 | "usefully" hedges a claim that is false without it (browsers *can* present client certificates) and hides the mechanism: per-user enrolment into the OS or browser certificate store |
| Y6 | 154–155 | "the single most common first-run failure" ranks against a population that does not exist — no deployment of this system exists yet |
| Y7 | 159–163 | "lowest-friction option" asserts the conclusion the table below is already making; the colon-list is the evidence |
| Y8 | 169 | "Correct long-term answer" and "natural home" are opinions; "once mTLS is proven" names no criterion, so the row cannot be acted on |
| Y9 | 172 | "for free" is loose (sidecars cost CPU and memory); "Explicitly rejected: the point is the `Peer`, not the tunnel" is the document complimenting its own thesis |
| Y10 | 194–195 | "they are already a bad idea" is an opinion; the parenthesis already contains the justifying fact |
| Y11 | 263 | "This is where the holes in §2.3 actually close" — "actually" faintly implies the preceding sections did not deliver; the heading already says what the section does |
| Y12 | 273 | "touches real server logic" uses "real" as an intensifier, implying the rest of the plan is not |
| Y13 | 296–299 | "which is exactly why" presents a design choice as vindicated by the argument constructed to vindicate it; "the useful restriction" is a judgment where "the effective restriction" is a statement |
| Y14 | 149 vs 186, 223–224 | "peer" names two different sets: §6.1 defines "peer leaves" as excluding the server, but §7.1's `Peer` covers `Principal::Server` and the server dials itself with `clientAuth`. A reader building the PKI from §6.1 will not issue the server a peer identity. Relabel the tree "client leaves" and note the server leaf is both |
| Y15 | 285–294 | Tick/cross glyphs diverge from house convention — `worker-protocol.md` §4.1 uses `yes`/`no`/**never**, alerting uses words throughout — and do not survive plain-text grep, which matters for a table an implementer will diff against the code |
| Y16 | 174–175 vs 208 | The same lifetime stated twice, once vaguely ("days, not years" vs §6.4's 7 days), inviting drift |

## 🟢 Nits — style

Y17 §2.3 heading filler ("specific"); Y18 line 43 conversational opener ("So:"); Y19 lines 83–84
asserts motivation and states an absolute before its scope; Y20 "re-plumbing call sites" jargon, and
"shaped so" recurs at 98, 108, 299; Y21 line 106 "half-present" is vague; Y22 line 115 "Worth doing" is
a judgment in a non-goal; Y23 line 118 "mechanical" unquantified (and see design M3, which says it is
false); Y24 line 179 "entirely" decorative, and CN's limit is 64 bytes; Y25 line 196 filler "Note";
Y26 lines 210–211 wordy; Y27 lines 170–171 "Good"/"Fine" as table verdicts, and the column header "Why
not first" promises reasons while three of four cells deliver verdicts — rename it "Trade-off";
Y28 lines 251–252 version pinned twice (here and §9.1); Y29 line 71 "behaviour" — **confirmed: this is
the only file in `docs/` using UK spelling**, line 475 has the same issue; Y30 mid-sentence bold used
nine times for rhetorical stress where `worker-protocol.md` reserves bold for normative keywords —
keep lines 151 and 258, unbold the rest.

**Not flagged** (checked, consistent with house voice): §5's bold-led numbered principles; the front
matter, which matches the sibling exactly; the `## 4. Non-goals for the first version` heading, which
matches alerting verbatim; the line-anchored citation style; the factual §2.1/§2.2 tables.
