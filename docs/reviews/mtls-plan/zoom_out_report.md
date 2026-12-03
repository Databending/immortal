# Stage 5 — Initial Zoom Out Review

**Target:** `docs/mtls-plan.md`, full file (lines 1–715)
**Reviewer:** `egm-zoom-out` (isolated, no conversation history)
**Standard:** `zoom-out-standard.md`
**Date:** 2026-12-03

Context sufficiency: **passes.** The reviewer verified the load-bearing claims in §2 independently —
`namespace` appears zero times in `immortal.proto`; `task_queue` is a free-form string at
`immortal.proto:295`; `cron.rs:187-193` does `Client::connect(IMMORTAL_URL).unwrap()` and then calls
the server's own RPCs; `Cargo.lock` carries rustls 0.23.35 and ring 0.17.14 with no aws-lc-rs.

The review fails on **simplicity and duplication**, not on missing context.

> The reviewer also read `docs/auth-authz-plan.md`, which was not in the supplied context but sits in
> the same directory with the same `Status: proposed`. Blocker 1 depends on it.

---

## 🔴 Blocker 1 — Duplicates and contradicts the sibling `docs/auth-authz-plan.md`

**Scope:** §7.1, §8, §17, and the `model.conf` framing in §1/§2.1.

`docs/auth-authz-plan.md` already defines `Identity` in `src/auth/identity.rs`, `PrincipalKind`, an
`Arc<dyn Verifier>` trait, and **one** decision point `authorize()` in `src/authz/engine.rs` backed
by **Cedar**. Its §14 names the gRPC worker plane as the explicit next increment and says: "mTLS as
an alternative verifier, since a mesh usually provides worker identity already and a
`SpiffeVerifier` reading the peer certificate fits the trait without touching the request path,"
plus a `PrincipalKind::Worker` variant and an `Immortal::Worker` Cedar entity already in its schema
with `RegisterWorker`/`CompleteTask` actions "scoped by task queue."

This plan proposes a parallel stack for the same job. Direct contradictions:

| Dimension | `mtls-plan.md` | `auth-authz-plan.md` |
|---|---|---|
| Policy engine | casbin (`model.conf`) | Cedar |
| Identity type | `Peer` / `Principal` in `src/identity/mod.rs` | `Identity` / `PrincipalKind` in `src/auth/identity.rs` |
| Subject form | `wk_*` / `sa_*` / `srv_*` strings | Cedar entity UIDs |
| Tenancy field | `namespace` | `tenant` |
| `jwt.pem` | §17 extends it | §1 removes it as "dead weight" |
| Service mesh | §6.2 "explicitly rejected" | §14 "a mesh usually provides worker identity already" |

**Rationale:** two principal models, two module trees, two policy engines and two decision points for
one authorization problem. This is the failure the standard's "Leverage Existing" and "One decision
point" criteria exist to catch, and the plan's own §3 goal ("keep the authorization decision in one
place") is violated at the document level.

**Resolution required before implementation:** either rewrite this as the `SpiffeVerifier` plus
worker-plane-policy contribution to the auth plan, or declare the auth plan dead and delete the
casbin / `jwt.pem` framing. One of the two documents must stop defining a principal model.

## 🔴 Blocker 2 — The cheapest alternative to mTLS is never evaluated

**Scope:** §2.3 (lines 83–84), §6.2, and the absence of an alternatives section for the core mechanism.

§2.3 dismisses the entire non-PKI option space in one clause: the certificate is "the only place
where `task_queue` and `namespace` can be made non-forgeable without inventing a token system
first." §6.2's "Alternatives considered" compares only *issuance* mechanisms — four of five are PKI,
the fifth is a mesh. No section weighs mTLS-as-identity against a bearer credential.

The clause is not true for this repo. A verified bearer credential carrying task queue and tenant
closes holes 1–4 identically and needs no CA, no SAN grammar, no `Certificate` per workload, no
CA-rotation runbook, no hot-reload acceptor and no CRL path — and per Blocker 1 the verifier is
already being built (auth plan §8.1 OIDC/JWKS, §14 "the same `Arc<dyn Verifier>` against request
metadata"). The encryption half can come from ingress or a mesh; §6.2 rejects the mesh *solely*
because it leaves no in-process identity, an argument that evaporates once a token supplies it.

**Rationale:** the plan selects the most operationally expensive of three viable designs without
comparing their costs. §19 asks eight questions, none of which is "is mTLS the right mechanism."

**Fix:** add a comparison of (a) mTLS-as-identity, (b) token-as-identity over mesh/ingress TLS,
(c) token over server-only TLS, scored on operational burden. Then pick.

## 🔴 Blocker 3 — The 24-hour worker leaf is an unexamined premise that generates four subsystems

**Scope:** §6.4 table, cascading into §9.3, §10.2, §11.3, §13 phase 5, §16.

Nearly all the expensive machinery in the plan exists only to survive the 24-hour choice: the
per-dial reloading connector (§10.2, which the doc itself calls "the single most important
implementation detail in this plan"), mid-stream expiry handling plus `IMMORTAL_MTLS_MAX_STREAM_AGE`
plus client ⅔ stream recycling (§11.3), the owned acceptor with `ArcSwap`, a reload poll, reload
metrics and a malformed-PEM path (§9.3), the phase-5 ordering constraint (§13), and the
orphaned-work failure row (§16).

The stated justification is that "short leaf lifetimes are what replaces revocation" (§6.4, §12) —
but §12 declares revocation out of scope and names CA rotation as the emergency response. **The
lifetime is doing work for a requirement the plan explicitly dropped.**

cert-manager's default posture is 90 days at ⅔ renewal, which §6.4 already applies to the server
leaf. At 90 or even 30 days a normal worker redeploy outlives nothing: the mid-stream-expiry
subsystem, the max-stream-age knob and the urgency of §9.3 all disappear, and §11.3's premise stops
being true in practice.

**Rationale:** this single decision collapses more of the plan than any other, and §19 does not ask
it (19.5 asks about phase-2 timing, 19.6 about revocation — both downstream of it).

---

## 🟡 Major findings

**4 — `task_queue` in the SAN makes queue topology a PKI concern, and §6.3 contradicts §8.**
§6.3 encodes the task queue into the identity URI; §8 then treats the queue as a *grant*
(`obj = queue:<tq>`, "not identity"). The same string is identity in one section and policy in
another. Costs of the identity model: adding or renaming a queue becomes a certificate issuance; one
`Certificate` per (tenant × queue); the "reject queue names containing `/`" rule exists only to
protect the URI encoding; a worker can never serve two queues. Identity should name the workload
(`.../worker/<name>`) and queue eligibility belongs in policy — which also makes §7.3's registration
check "may this workload serve queue X", the check actually wanted, and reconciles the two halves of
the document. Auth plan §14 already sketches this ("scoped by task queue — which is the interesting
policy").

**5 — The server should not be a gRPC client of itself; fix the root cause instead of certifying it.**
`src/cron.rs:187-193` builds a fresh `Client::connect(IMMORTAL_URL)` inside `reconcile`, which
`src/server.rs:1707-1717` runs on a 5-second loop, then calls `start_workflow_v1` / `call_async_v1`
on it — same process. `ImmortalService` is already `Arc`-cloned into the axum router. The plan
accommodates the self-dial rather than removing it and pays for it five times: a dual-EKU server leaf
(§6.1), the `localhost`-vs-Service-DNS SAN problem (§6.3), a `srv_<ns>` subject, a `Server` variant
in `Principal` and a `Server` column in §8, and a full TLS handshake every reconcile pass. §10.3
already identifies the `.unwrap()` there as a bug. Deleting the self-dial is a smaller change than
certifying it, and removes one of the two first-run failure classes §6.1 and §16 lead with.

**6 — `IMMORTAL_MTLS_MODE=permissive` is redundant given the dual listener.**
§9.4 already runs plaintext beside TLS so unmigrated workers keep working, and §13 phase 2 migrates
one pool at a time. The TLS listener can therefore require client certificates from day one, with
"repoint a pool at the TLS port" as the migration unit. Keeping both buys an optional-client-auth
verifier path, an anonymous `Peer` on the TLS path as well as the plaintext path, a mode flag
threaded through the identity layer *and* §7.3's claim binding, a mode dimension in the §18 test
matrix, and §16's "`permissive` left on indefinitely" row — which the doc itself calls "the real risk
in this plan." Removing the flag deletes an env var, a code path, a branch in every claim-binding
check, and the plan's self-identified top risk. §19.7 then becomes "when do we delete the plaintext
listener", observable from connections rather than from policy discipline.

**7 — The phase-3 gate depends on metrics infrastructure that doesn't exist and isn't in scope.**
§13 gates enforcement on `immortal_grpc_plaintext_connections_total` being flat at zero. §15 says
counters are "exported alongside the existing metrics stream", but that stream is CPU/mem samples
broadcast to the UI over Socket.IO. `alerting-system-plan.md` §12 states plainly that a scrapeable
endpoint is future work, and auth-authz-plan §15 assumes the same missing endpoint. The gate between
the only two phases that matter is not checkable as written. Separately,
`immortal_grpc_plaintext_connections_total{peer}` labels by peer address — unbounded cardinality,
which the alerting plan explicitly warns against. Peer address belongs in the log line, not a label.

**8 — `namespace` is overloaded three ways and disagrees with both sibling plans.**
The word already means the server-wide `IMMORTAL_NAMESPACE` log stamp and a Kubernetes namespace
(§6.2's Issuer is "scoped to the Immortal namespace"; `spiffe://…/ns/<namespace>/…` reads as the k8s
namespace to anyone who knows SPIFFE). This plan adds tenant as a third meaning, then §14 says
`IMMORTAL_NAMESPACE` "keeps its current meaning" while certificate `namespace` means something else —
two meanings for one word inside one config table. Both siblings chose `tenant`
(`alerting-system-plan.md` §6 ships `tenant: String`; auth plan §7/§13 uses `Identity::tenant` and a
Cedar `Tenant` entity).

**9 — §8's matrix is an abstraction over almost no policy.**
Ten rows, six of them ✅/✅/✅. The four that differ are already fully specified as §7.3's
claim-binding checks, and lines 296–302 concede the restriction worth having is per-queue and defer
it to casbin. So §8 introduces a role×method table plus a `(sub, dom, obj, act)` emission contract to
encode "workers register; workers complete their own work." Delete §8, keep §7.3. Note also that
`NotifyV1.task_queues` is `repeated` (`immortal.proto:466`), so one RPC targets N queues and
`obj = queue:<tq>` is not one object per request — another sign the tuple shape is premature.

**10 — `Peer.subject` is a lossy flattened string whose only consumer is a deferred engine.**
§7.1 carries both `Principal` (structured) and `subject: String` built as `"wk_<ns>_<task_queue>"`.
The `_` delimiter is ambiguous the moment a tenant or queue name contains an underscore (`wk_a_b_c`
parses three ways). §7.3 then makes the security check compare *subjects*, so the ownership decision
runs on the ambiguous flattened string rather than the structured value beside it. Drop it and
compare `Principal`.

**11 — blake3 fingerprints can't be cross-checked against any certificate tooling.**
Chosen because "`blake3` is already a dependency", justified as "enough to identify the misconfigured
workload without a packet capture." But certificate fingerprints are SHA-256 everywhere an operator
would look: `openssl x509 -fingerprint -sha256`, cert-manager, `kubectl`, mesh and browser UIs. A
blake3 digest of the DER matches nothing the operator can compute from the certificate in their hand,
which is the field's entire purpose. SHA-256 is already in the graph.

**12 — Altitude: §9.1, §9.2, §10.2 and parts of §18 are implementation notes, not architecture.**
The architectural content is three sentences: install exactly one crypto provider explicitly; a
concatenated CA PEM gives trust overlap for free; the client must dial through a connector that
re-reads material per connect. Around them sit a full `Server::builder()` chain, a `service_fn`
skeleton, the exact `install_default()` snippet, pinned crate versions, a reference to tonic's
internal source file, the cargo-feature implication chain, and `impl Connected for DuplexStream`.
This is version-pinned trivia with a short half-life, and the pins are already drifting
(`arc-swap = "1.9"` where `Cargo.lock` carries 1.7.1 transitively and auth plan §20 asks for `"1"`).
Compare `alerting-system-plan.md`, which stays at models, key layout and integration points.

**13 — §17/§19.8 identify a larger, cheaper hole and still sequence this plan ahead of it.**
The doc states port 3001 serves kill-workflow, delete-history and blob download with
`CorsLayer::very_permissive()` and no authentication, calls it "the larger hole", and in §19.8
concedes "if so, that is more urgent than this plan." It then proposes 20 sections of PKI for the
other port. §19.8 should be answered *before* this plan is scheduled, not listed as decision 8 of 8.

---

## 🟢 Nits

- **14** — §7.3's "a lookup, not new bookkeeping" is not quite right. The running maps key by worker
  *instance* `Uuid`, so the check needs instance → principal and the `workers` map entry must start
  carrying the `Peer`. That is new state, created at registration, with a lifetime question the doc
  puts out of scope in the same table: what happens when the same `instance_id` re-attaches under a
  different certificate during the reclaim race (`worker-protocol.md` §2)?
- **15** — §3 mixes mechanism into goals ("trusts a PEM bundle", "a plaintext and an mTLS listener
  coexist", "shaped so casbin can back it later"). The first three bullets are the real goals.
- **16** — ~25 line-number anchors (`server.rs:1721`, `worker.rs:463`). Accurate today, but
  `src/server.rs`, `src/service.rs`, `src/api/v1/mod.rs` and `src/api/v1/server.rs` are all modified
  in the working tree right now. `alerting-system-plan.md` §13 anchors on symbols for this reason.
- **17** — §12's Redis serial denylist is offered then self-gated ("worth it only if there is a
  concrete need"). In a plan, an option list reads as sanctioned design. State the posture and let the
  denylist be a separate proposal.
- **18** — Three load-bearing library claims are asserted, not verified (`client_ca_root` →
  `add_parsable_certificates`; `peer_certs()` reachable in tonic 0.14; `impl Connected for
  tokio_rustls::server::TlsStream`). §20 step 1 should include a ~20-line spike proving `peer_certs()`
  returns a chain and that a two-certificate bundle verifies leaves from both CAs.
  *(Orchestrator note: Stage 6 independently verified all three against vendored tonic 0.14.9 and they
  hold. The finding stands as a process point — the plan asserted them without a verification step.)*
- **19** — §13 phase 0 "Risk: none" is wrong; standing up a CA and issuance is not zero-risk. More
  generally, eight open decisions, three of which gate everything downstream, indicate the document
  was written past the point where its premises were settled.

---

## What the reviewer kept

§2 "What exists today" is unusually strong and should be kept verbatim; §2.3 is concrete, verifiable
and correct where checked; §16's failure-mode table is useful operator content; §20's first slice is
appropriately scoped and is the only part of the document sized to the problem as understood today.
The honesty of §17 and §19.8 is to the author's credit.

**Recommended shape after resolving Blockers 1–3:** roughly §1–§2 (context), the alternatives
comparison Blocker 2 asks for, §19 (decisions), §20 (first slice), and a short §6.3 SAN grammar —
with §8, §9.3, §11.2, §11.3, §12 and most of §9.1/§9.2/§10.2 deleted or moved to an appendix to be
written when their premises are real.
