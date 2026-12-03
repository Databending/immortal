# Consolidated Review — `docs/mtls-plan.md`

**Pipeline:** EGM Goldfish review, consolidated mode. Stages 5 → 9, nine isolated reviewers.
**Target:** `docs/mtls-plan.md` (715 lines). FeatureRange 1–303 (§1–8), DetailedRange 304–715 (§9–20).
**Date:** 2026-12-03
**Stage reports:** [zoom_out](zoom_out_report.md) · [comprehension](comprehension_report.md) ·
[critic](critic_report.md) · [intermediate_zoom_out](intermediate_zoom_out_report.md) ·
[implementation_readiness](implementation_readiness_report.md)

---

## Verdict

**Withdraw and replace.** ~75 findings, 20 blocker-level after deduplication. Every stage failed the
document against its standard: the comprehension test ("fails the re-implementation test"), the design
critic ("does not pass the feature-spec standard"), the structural reviewer (three mandatory sections
missing), the readiness reviewer ("a design rationale, not an executable plan"), and both style passes.

The document is not weak where it is detailed. Its tonic and rustls analysis was independently verified
by two reviewers and is largely correct — see [Verified correct](#verified-correct). It fails on
premises, on cross-document coherence, and on being executable. The single fact that decides the matter:
**`docs/auth-authz-plan.md` already owns the identity and authorization problem this document
re-invents**, and that file did not exist in `docs/` when this plan was written.

Do not discard the content. Roughly 40% is verified and reusable, and §2/§2.3 is the clearest security
writing in the repo.

---

## Root causes

**RC-1 — There is no decided identity architecture for Immortal, and two documents are each trying to
establish one as a side effect of shipping a feature.** ~14 findings. Located *above* this document;
cannot be fixed inside it. Found independently by all four reviewers that could see both files.

**RC-2 — The central mechanism was never competed, so the document's mass is set by two unargued
premises** (mTLS-as-identity; the 24-hour leaf). ~8 findings, but they control the length: §9.3, §10.2,
§11.3, §12, §13 phase 5 and §16's orphaned-work row exist only to survive the second premise. RC-2 is
downstream of RC-1 — resolving RC-1 forces it.

**RC-3 — Resolution is allocated by the author's confidence, not by what the plan has to decide.**
~34 findings, the largest cluster, and independent of the other two: it would reproduce in any rewrite.
Where tonic/rustls knowledge was strong the document drops to crate versions and code snippets; where
Immortal's own semantics had to be *invented* it stays at prose. **The document is most precise exactly
where precision was cheapest.**

---

## Blockers

Deduplicated across stages. Traceability in the [matrix](#traceability-matrix).

### B1 — The plan duplicates and contradicts `docs/auth-authz-plan.md`

That plan defines `Identity` in `src/auth/identity.rs` with `subject`/`issuer`/`tenant`/`PrincipalKind`,
an `Arc<dyn Verifier>` trait, and **one** decision point `authorize()` backed by **Cedar**. Its §14
reserves the gRPC worker plane for exactly this work: "mTLS as an alternative verifier … a
`SpiffeVerifier` reading the peer certificate fits the trait without touching the request path", with
`PrincipalKind::Worker` and an `Immortal::Worker` Cedar entity **already in its schema**, actions
`RegisterWorker`/`PollTask`/`CompleteTask` scoped by task queue.

| Dimension | `mtls-plan.md` | `auth-authz-plan.md` |
|---|---|---|
| Policy engine | casbin (`model.conf`) | Cedar |
| Identity type | `Peer` / `Principal`, `src/identity/mod.rs` | `Identity` / `PrincipalKind`, `src/auth/identity.rs` |
| Subject form | `wk_*` / `sa_*` / `srv_*` strings | Cedar entity UIDs |
| Tenancy field | `namespace` | `tenant` |
| `jwt.pem` | §17 extends it | §1 removes it as "dead weight" |
| Service mesh | §6.2 "explicitly rejected" | §14 "a mesh usually provides worker identity already" |

`mtls-plan.md` contains **zero** mentions of `Cedar` or `auth-authz-plan.md` (verified). Two decision
points over one `ImmortalService` is permanent, not a phasing artefact: the REST handlers call the same
service methods in-process, so §8's matrix would govern only gRPC arrivals. The plan's own goal — "keep
the authorization decision in one place" — is violated before a line is written.

### B2 — The keystone premise is false, and it is what licensed skipping mechanism-level alternatives

§1: "mTLS is *the* prerequisite for authorization." §2.3: "the certificate is the only place where
`task_queue` and `namespace` can be made non-forgeable without inventing a token system first."

Authorization requires *authentication*; mTLS is one mechanism. A credential carrying a stable workload
identity plus a server-side grant table makes `task_queue` equally non-forgeable without putting an
application routing key in an X.509 extension. And the token system is not hypothetical — the sibling
plan is building it. §6.2's "Alternatives considered" compares five ways to do the thing already chosen;
three real alternatives are never evaluated, and the one macro-alternative addressed (mesh sidecars) is
rejected on a claim that is wrong as stated, since Linkerd and Istio both surface peer identity via
XFCC and the sibling plan already specifies the trusted-proxy machinery that makes it safe.

### B3 — The expected terminal state of v1 is full PKI cost, encryption on one hop of three, and nothing enforced

Not the pessimistic case — the expected one, visible only by composing four findings. The real deltas
over "NetworkPolicy + fix port 3001" are: transport encryption on one hop of three (Redis and S3 stay
plaintext), exclusion of unauthenticated outsiders, queue-binding at registration, and pool-granular
completion ownership. The last two exist only in `enforce`, which is phase 3, which is gated on a metric
that does not exist (B10), and §16 names "`permissive` left on indefinitely" as the plan's real risk
with "put a deadline on it" as its only mitigation.

**This is the sentence the approval decision should turn on.**

### B4 — Holes 2 and 3 are not closable by peer identity at all

`Peer.subject` is `wk_<ns>_<task_queue>`, so every worker in a pool shares one identity — §7.3's checks
are pool-granular, not instance-granular. And `worker-protocol.md` documents four cases where a
completion for work absent from the running maps is legitimately **accepted**: superseded runs (§3.2),
stale non-latest results (§8.3), at-least-once duplicates (§10), and watchdog-finalized activities
(`service.rs:1133-1186`). Combine them: a forged completion from any pool member, or for any run the
server has already finalized, passes every check in §7.3.

§7.3's unqualified "Closes hole 2" and "Closes hole 3" are **false**.

Verified independently: `activity_run_id` is `Uuid::new_v4()` (`service.rs:1864`), completions match on
it (`:574`, `:796`), and superseded runs are explicitly "treated as idempotent OK". So exploitation
needs an unguessable run id, obtainable only via hole 1 or the unauthenticated REST history API — which
puts port 3001 on the critical path of this plan's own threat model.

What *would* close them at instance granularity is a **per-run capability** minted at dispatch and
required on completion: ~50 lines, no CA, no SAN grammar, no IdP.

### B5 — "Cross-namespace dispatch is denied" is unimplementable, and the prose promises isolation it cannot deliver

Queues have no namespace: `workflow_queue`/`activity_queue` (`service.rs:129`, `:143`) are keyed by
task-queue string alone, and §4 declares re-keying a non-goal. A dispatch request carries no target
namespace, so the rule evaluates as "caller's namespace == caller's namespace."

Worse than vacuous — it is a **silent cross-tenant leak**: a service account in ns A calling
`StartWorkflow` for queue `build` is matched against a *ns B* worker registered for `build`, and ns B's
worker receives ns A's payloads. §2.3 hole 6 is not closed; it is made more dangerous, because §3 and §4
assert the server "will reject cross-namespace claims", which an operator reads as isolation.

### B6 — §10.2's per-dial connector cannot dial an `https://` URL

The central client-side mechanism does not work as written. `connect_with_connector` wraps the custom
connector in tonic's own `Connector`, which (compiled whenever `_tls-any` is on, which `tls-ring`
enables) checks `uri.scheme_str() == Some("https")` and, with no `ClientTlsConfig`, returns
`HttpsUriWithoutTlsSupport` — *"Connecting to HTTPS without TLS enabled"* — **after** the custom
connector has completed a successful TLS handshake. Verified at `connector.rs:55-69`. Setting
`ClientTlsConfig` instead double-wraps TLS and defeats per-dial reload.

§10.1 requires `https://` ("an `https://` URL with no certificate paths is a configuration error") and
§13's rollback is "the old `IMMORTAL_URL`", so `https://` is the form the plan's own rules imply. Fix:
either keep `http://` and state that the scheme no longer indicates transport security, or enable only
`tonic/tls-connect-info` in the SDK (which does not enable `_tls-any`, so the guard compiles out) and
have the SDK enable rustls' `ring` itself.

### B7 — §9.1's crypto-provider mitigation does not resolve, and the obvious fix creates the condition it exists to prevent

`rustls` is not a direct dependency of any crate (it arrives via `kube` → `hyper-rustls`), and tonic
re-exports only `CertificateDer`. So `rustls::crypto::ring::default_provider()` does not compile, and
§9.1's dependency block does not add it.

Adding `rustls = "0.23"` pulls **aws-lc-rs**: verified in `rustls-0.23.46/Cargo.toml`,
`default = ["aws_lc_rs", …]` and `prefer-post-quantum = ["aws_lc_rs"]`. That breaks the one-provider
invariant, **fails the `cargo tree -i aws-lc-rs` check §9.1 itself prescribes**, and needs cmake and a C
toolchain the CI image does not install. Required form:
`rustls = { version = "0.23", default-features = false, features = ["ring", "std", "tls12", "logging"] }`,
plus `tokio-rustls` pinned to `0.26` to match tonic's instance — a different major means
`impl Connected for TlsStream` does not apply and `serve_with_incoming` will not accept the stream. The
install also belongs in test processes, not just `main`.

### B8 — §9.3's owned acceptor omits ALPN, and silently breaks every connection

tonic's acceptor does `config.alpn_protocols.push(b"h2")`. The §9.3 pseudocode does not. Without it h2
negotiation fails and every worker sees a transport error, which the SDK classifies as **retryable** —
producing the "infinite silent reconnect loop, not an error" failure §16 warns about for a different
cause. Phase 2 must also restate `ignore_client_order`, the TCP settings that `serve_with_incoming`
discards by documented design, and a replacement for the handshake timeout that `ServerTlsConfig`
provided.

### B9 — Enforce-mode denials destroy work rather than rejecting it

`Worker::is_terminal_outbox_error` treats `PermissionDenied` **and** `Unauthenticated` as terminal
(`worker.rs:1336-1349`), after which the outbox **drops the item** (`:1292-1305`, with the in-code
comment "Dropping a result is not free -- the workflow re-runs at a new epoch"). Verified.

So a claim-binding false positive in `enforce` permanently loses the completion and leaks the capacity
slot, and a denial during a rotation gap fails live workflows instead of retrying. §13's phase-3 risk
cell ("Any missed worker fails") understates this badly. Denial codes must be chosen deliberately, and
§18 must assert the SDK-side disposition.

### B10 — Handshake observability is impossible in phase 1, and the phase-3 gate is transitively blocked on another plan's fourth milestone

TLS accept errors are consumed inside tonic's incoming stream and logged at `debug` with no application
hook (`io_stream.rs:115-119`); handshakes go into an **unbounded** `JoinSet`, so §18's "accept-loop
concurrency limit" does not exist. With `ServerTlsConfig` the server cannot classify
`unknown_ca`/`expired`/`no_client_cert`/`bad_eku`/`timeout`, and for a failed handshake the serial and
fingerprint are definitionally unavailable.

Nor is there a metrics substrate: `src/metrics.rs` is a sysinfo sampler, the only counters are a
hand-rolled `static LOGGING_METRICS` of `AtomicU64`, and §9.1 adds no exporter crate. And the gate
between phases 2 and 3 — the only phase that enforces anything — needs
`immortal_grpc_plaintext_connections_total`, whose substrate is **`alerting-system-plan.md`'s Phase 3**
("Add standard metrics and readiness endpoints", line 379), itself gated behind that plan's Phases 0–2.
Verified.

So phases 0–2 can land and stall in `permissive` indefinitely. This is what promotes §16's "real risk"
from a discipline problem to a structural one.

### B11 — The verified-identity store does not exist, and the re-attach rule contradicts the mechanism re-attach exists for

§7.3 claims the maps "already record the owning worker UUID, so the check is a lookup, not new
bookkeeping." They record a bare instance `Uuid`; `RegisteredWorker` (`server.rs:544-559`) holds no
`Peer`, no subject, no certificate data. A new field with a defined population point, lifecycle and
unknown-instance behaviour is required — and it also blocks §11.3's `/api/v1/workers` exposure and
§13's gate.

Separately, re-attach is reconciled **against Redis history**, not in-memory ownership, precisely so it
survives a server restart (`resurrect()` exists for that). As written, **every post-restart re-attach is
denied under `enforce`.** The materials for a correct rule exist and are never named:
`WorkflowHistoryMetadata.owner`, `.worker_id`, `.task_queue` (`history_metadata.rs:35,45,46`).

### B12 — The anonymous peer is unrepresentable in the types the document defines

`Principal` has three variants; `serial`, `fingerprint` and `not_after` are non-optional. Both
permissive mTLS and the plaintext listener must produce a `Peer` so "handler code has exactly one code
path". The implementer must invent `Principal::Anonymous`, make three fields optional, and invent the
semantics — what §7.3's checks do with no certificate, which §8 column applies, and what namespace it
gets (the server's is a fail-open; empty makes every row undefined). `IdentityLayer::new(trust_domain,
mode)` also cannot express the plaintext listener's third behaviour.

A useful positive: a plaintext connection carries `TcpConnectInfo` while a cert-less TLS connection
carries `TlsConnectInfo<TcpConnectInfo>` with `certs: None`, so the two cases *are* distinguishable by
extension type — the honest shape is `Option<Peer>`, not a synthetic variant every rule must handle.

### B13 — The prescribed tests have nowhere to compile

Verified: no `[lib]` target, no `src/lib.rs`, no `tests/` directory in any crate, no
`[dev-dependencies]` in any of the four manifests, `rcgen` absent from `Cargo.lock`, no `cargo test` in
CI, and `tokio` without `test-util` — which §18's "paused Tokio clock" requires. A `tests/` file links
against a *library* target, so with none it can see neither `Peer` nor `ImmortalService`. §20 step 1 puts
fixtures in `tests/` while step 2 unit-tests `src/identity/mod.rs` against them, which cannot import
from `tests/`. Introducing a `[lib]` means restructuring a 1,700-line bin that owns `main`,
`RegisteredWorker`, the `Immortal` impl and the metrics statics.

### B14 — The server cannot be started in-process, so §20's acceptance test cannot run

`main` sets three process-global `OnceLock`s, initializes Sentry and a global tracing subscriber,
requires a reachable Redis, calls `KubeClient::try_default()`, and binds two hardcoded addresses — all
before `Server::builder()`. The loopback integration test needs an extracted, port-parameterized,
dependency-injectable bootstrap: a refactor comparable to the rest of the first slice, in no step.

And `Worker::new` ends with `set_global_default(subscriber).expect(...)`, so the **second** `Worker::new`
in a test process panics. §18 needs many workers.

### B15 — There is no work breakdown

§13's rows are operational states, not units of work; §20 is a first-slice spike. Between them, these
have no step, no file and no completion condition: the dual-listener restructuring of `src/server.rs`
(never named — and `main` currently *ends* with `serve(addr).await?`, so §20's "plaintext listener
untouched" is false at the code level); the `IdentityLayer` itself; §7.3's re-attach and completion
checks; §8's matrix; §11.3 entirely; §14's startup validation; §15's counters; §10.3's `immortal-lib`
change; the `Cargo.toml` edits; and the CI check. An engineer finishing §20 step 7 has no next
instruction.

### B16 — Three mandatory sections are missing from the feature spec

Architecture, Alternatives Considered, and Risks & Limits. **Both siblings have all three**, each
opening its architecture section with a `text`-fenced component diagram — including the
`AuthLayer → Verifier → Identity → PolicyEngine` flow that §7.2 parallels. The §6.2 table is scoped to
*issuance*, and the one genuine transport-level alternative (a mesh) is buried as a row in it. The
document is missing its skeleton, not its detail.

### B17 — The `(sub, dom, obj, act)` tuple §8 exists to emit is never defined

`obj` appears once as a parenthetical; `act` never. `model.conf` matches `obj` with `keyMatch2` and
`act` with `regexMatch`, so these string shapes are a hard contract on future policy files. Since
"shaped so the tuple is derivable" is the stated justification for hand-rolling a matrix instead of
adopting a policy engine, the derivation must be in the document. Note also `NotifyV1.task_queues` is
`repeated`, so one RPC targets N queues and `obj = queue:<tq>` is not one object per request.

### B18 — The threat model names no attacker and no network boundary, and the pair of plans defers to each other

Every hole is framed as "any process that can reach port 10000", and whether such a process exists is
left to §19.8 — which concedes that if port 3001 is externally reachable, "that is more urgent than this
plan". Meanwhile `auth-authz-plan.md` §3/§14 calls the gRPC plane "fully privileged" and
"unauthenticated today", defers it, and makes network isolation a hard requirement.

**The symmetry is the finding: each document's acceptance of its own gap is licensed by the other, so
reading both yields no owner for either hole.** The one fact that would break the tie — current exposure
of ports 10000/3001/6669 — is asked as an open question by all three plans and answered by none. It is
answerable in an afternoon with no code.

### B19 — The 24-hour leaf is an unexamined premise that generates four subsystems

Justified as replacing revocation, which §12 then declares out of scope. cert-manager's default posture
is 90 days at ⅔ renewal, already applied to the server leaf. At 90 days the mid-stream-expiry subsystem,
the max-stream-age knob, and the urgency of the hot-reload acceptor all disappear.

### B20 — Two of the document's own rankings contradict its own tables

§13's Risk column rates phase 1 "none" — the phase that switches on `permissive` — twelve lines before
§16 calls `permissive` left on indefinitely "the real risk in this plan" (verified). And §11.3's "a path
that already works and is already tested by every server restart" is true only of the reconnect half: the
new behaviour is re-dialling *after the on-disk leaf has been replaced*, which is the exact combination
§16 row 6 says breaks, and which §18 lists as a test that does not yet exist. The rollout table is what
a reviewer approves against.

---

## Majors, grouped

**Design of the identity model** — `task_queue` in the SAN couples certificate issuance to application
routing (a new queue becomes a `Certificate`; a worker serving two queues is unrepresentable; renaming a
queue is a PKI migration), while §8 simultaneously treats the queue as a *grant*. The "mechanical SPIRE
migration" claim is probably false: SPIRE IDs come from registration entries keyed on attestor
selectors, its canonical k8s form collides semantically with the proposed path, SVIDs arrive over the
Workload API with ~1h TTLs and are **not files on disk** — so the per-dial-reload-from-disk design does
not carry over. `Peer.subject` is a lossy flattened string whose `_` delimiter is ambiguous and whose
only consumer is a deferred engine. blake3 fingerprints cannot be reproduced with `openssl`,
cert-manager or SPIRE. `namespace` is overloaded three ways where both siblings chose `tenant`.

**PKI operations** — The recommended cert-manager CA issuer keeps the CA key in a Kubernetes Secret,
inside the cluster whose workloads are §2.3's attacker; nothing is said about key custody, who operates
the CA, or the compromise playbook. The revocation strategy is not in force during the phases that first
enforce, and the serial denylist is self-gated on "a concrete need" when §2.3 *is* the need. CA overlap
works, but `add_parsable_certificates` **silently skips** unusable anchors, so §11.2's "wait for
propagation" has nothing to observe. No key algorithm is specified anywhere — cert-manager defaults to
RSA-2048, roughly an order of magnitude more expensive per handshake than ECDSA P-256, in a design whose
own §18 calls mass reconnect routine. No path is given for out-of-cluster workers to reach the port with
the certificate intact (mTLS needs L4 passthrough). The server-as-its-own-client is accommodated rather
than removed, and pays for it five times.

**Client and SDK** — The SDK dependency list is five crates short (`tower`, `hyper-util`, `hyper`,
`tokio-rustls`, `rustls`, plus an x509 parser for the ⅔ recycle). The custom connector forfeits
`SO_KEEPALIVE` — applied only in `http_connector()` — defeating the one setting `worker.rs:460-462` says
matters most. "All `None` by default so existing workers compile unchanged" is false for a
`derive_builder` struct: `build()` fails at **runtime** without `#[builder(default)]`. Env fallback is
unimplemented in kind, and its resolution point is undefined. The self-dial's `immortal-lib` is never
touched, has no TLS feature and no connector hook, and `cron.rs` moves one `Arc<Mutex<Client>>` into
every job closure — so rotation is never picked up there. Its `.unwrap()` panics inside the spawned
watcher task, outside the guard that would catch it, killing cron for the process lifetime.

**Operational posture** — `permissive` is not observe-only (an expired, unknown-CA or `serverAuth`-only
leaf still fails the handshake), it is the **default** for brand-new deployments, and §16's mitigation is
a deadline rather than a mechanism. Phase 3 is a process restart that nothing says is a restart, which
drops every stream and triggers a fleet-wide reconnect storm at the moment the server starts rejecting.
Phase 2's and phase 5's preconditions live in repositories this plan cannot change and neither is
verifiable. §15 matches neither the alerting *plan* nor the alerting *code* now in the tree (which has no
severity field on the event, one `AlertEventKind`, one `AlertSource`, and an `AlertResource` with no
shape that fits a peer or a certificate). Two metric labels are unbounded-cardinality, which the
alerting plan explicitly rules out.

**Cost and correctness** — "Parsing exactly once per request" is the wrong unit: workers hold one
connection and issue unary RPCs on it, so the layer x509-parses on every activity dispatch. No latency
budget, where the sibling plan states "<100 µs". Per-connection memoisation *is* feasible — the layered
service is cloned per connection. §18 does not test five of §16's eight failure rows, including the
malformed-PEM reload the plan states as a hard requirement, out-of-order CA removal, and — critically —
the **allow** direction in enforce mode, so a regression that denies legitimate stale completions passes
the suite while leaking capacity slots. The mid-stream-expiry test cannot work as prescribed, because
`tokio::time::pause()` does not move `chrono::Utc::now()`. The rotation test has no lever for its central
action. There is no CI test job at all.

**Documentation hygiene** — "Phase 1/2" names three different pairs of things across §9, §12, §13 and
§20, in a document whose safety case *is* phase ordering. Settled and unsettled decisions are
indistinguishable: §6 reads as decided while §19 lists issuance, trust-domain scoping and the SAN scheme
as open — and three of those eight gate the first slice, so the plan is not startable under the
Zero-Decision Rule. The six numbered holes have no complete disposition, and hole 4's RPC list omits
`StartActivity`, `CallAsync` and `Sleep`. ~45 style findings, concentrated in the sections that *rate*
rather than *specify*; every one is removable without losing a fact.

---

## Resolved conflicts

The stages proposed incompatible fixes in five places. Stage 8 adjudicated; recorded here so the
replacement does not reopen them.

| # | Conflict | Resolution |
|---|---|---|
| C1 | Stage 6 wants six **additions** (longer); Stage 5 wants six **deletions** (shorter); Stage 7 deletes the document | Stage 7's direction, executed with Stage 5's deletions. Stage 6's items 5–6 become acceptance criteria on the surviving transport sections; items 1–4 go moot once identity moves to its owner. Stage 6's list looked expensive because it was costing out a model that should not live here. |
| C2 | Delete `permissive` (S5) vs default to `enforce` (S7) vs fully specify `Principal::Anonymous` (S6) | **Delete.** The dual listener already *is* the migration mechanism. Decisive argument is Stage 6's own: `client_auth_optional(true)` is not observe-only, so permissive does not deliver the safety it is justified by. Keep `Option<Peer>` for the plaintext listener. |
| C3 | 90-day leaves (S5) vs `MAX_STREAM_AGE` off with short leaves (S7) — both collide with "short lifetimes replace revocation" | **90-day leaves + serial denylist promoted to phase 1 + `MAX_STREAM_AGE` off.** Unstated cost neither side priced: long leaves make CA rotation quarter-long and remove the only emergency eviction. The denylist evicts one identity in seconds instead of rotating the whole fleet. Keep the per-dial connector regardless — drop its urgency, not its mechanism. |
| C4 | Take `task_queue` out of the SAN (S5, S7) vs the policy layer that would replace it does not exist (S6, S7) | **Out of the certificate, into a server-side workload→queues allowlist file.** ~30 lines; closes hole 1 in v1; decouples queue topology from PKI; survives the SPIRE objection; is the natural precursor to the `Worker in [TaskQueue]` relation already in the sibling's Cedar schema. |
| C5 | Ownership check against Redis history (S6) vs no Redis on the hot path (S6, S7) | **In-memory first**, and accept the check is advisory on the paths `worker-protocol.md` deliberately permits — which is what exposes B4. |

---

## Verified correct

Checked against vendored tonic 0.14.6 and cross-checked in 0.14.9 by two independent reviewers. **Do not
re-litigate.**

- `tls-ring` → `_tls-any` → `tls-connect-info`, with `tls-aws-lc` mutually exclusive.
- tonic builds its rustls config with the **no-provider** `ServerConfig::builder()` overload, so the
  latent-panic diagnosis is real and the explicit-install mitigation is the right shape (see B7 for how
  to actually declare it). The graph today has exactly one provider: rustls 0.23.35 → `ring`, no
  `aws-lc-rs` in the lock.
- `client_ca_root` → `RootCertStore::add_parsable_certificates`, so a concatenated multi-CA PEM works —
  §11.2's overlap mechanism is sound, with the silent-skip caveat.
- `client_auth_optional(true)` → `allow_unauthenticated()`; cert-less client connects, `peer_certs()`
  returns `None`.
- `peer_certs()` via `TlsConnectInfo<TcpConnectInfo>`, reachable from a user `.layer()` because that
  layer wraps `Routes` *inside* the per-connection `ConnectInfoLayer`.
- `impl Connected for TlsStream<T> where T: Connected` makes §9.3's claim about the owned acceptor
  preserving `TlsConnectInfo` correct; `impl Connected for DuplexStream` has `ConnectInfo = ()`, so
  §18's transport note is right.
- §10.2's **diagnosis** is exactly right: the `Channel` is built once at `worker.rs:463`, cloned into
  every handle at `:900`, and the reconnect loop reuses it — so a `ClientTlsConfig` set at construction
  is frozen for the process lifetime. `connect_with_connector` returns `Channel`, so the client type and
  its clones are untouched. (The mechanism still needs B6 fixed.)
- All §9.2 snippet signatures, and the builder ordering, compile.
- §16's DNS-SAN row: a missing SAN really does present as a silent infinite reconnect.
- Every sampled code citation resolves correctly: `server.rs:1697`, `:1721`, `:510`, `:417`;
  `service.rs:129`, `:143`; `cron.rs:188`; `worker.rs:463`, `:885`; `immortal.proto:295`; `model.conf`.
- **Two non-problems worth recording:** tonic's key loader accepts PKCS#1, PKCS#8 and SEC1, so a
  cert-manager default RSA key loads without conversion. And `arc-swap = "1.9"` is fine — the lock's
  1.7.1 is a transitive `^1` and unifies.

---

## Findings rejected or corrected by the orchestrator

Reviewers are not authoritative. Three findings did not survive checking:

1. **Stage 7 structural, out-of-range observation** — claimed the citation of `alerting-system-plan.md`
   §16 was wrong. §16 *is* "Decisions to confirm before Phase 2" and its question 3 is the
   deployment-boundary question cited. **Rejected; no change.**
2. **Stage 5 Major 12, `arc-swap` version drift** — Stage 9's codebase reviewer checked and found `"1.9"`
   correct, since the lock's 1.7.1 is a transitive `^1`. **Corrected.**
3. **Stage 6 Major 20 / Stage 5 Major 11 framing of §12's CRL reason** — the conclusion holds, but the
   stated reason ("the builder is not reachable from outside the crate") is wrong:
   `WebPkiClientVerifier::builder` is public rustls API. What is missing is a *hook* in tonic's
   `ServerTlsConfig`, still absent in 0.14.9. **Reason corrected, conclusion kept.**

Also worth noting: `worker-protocol.md:1128`'s anchor for the error classifier is stale — the function is
at `worker.rs:1351`.

---

## Recommended path, in dependency order

**R1 — `docs/decisions/0001-worker-plane-identity.md`, ~1 page.** Decides once, for the repo: one
identity type and one owner; one policy engine (and either delete `model.conf` or amend
`README.md:217`); one word for the scope dimension (`tenant` — currently four names across three
documents and the running code); the fate of `jwt.pem` and `README.md:122-126`. The inputs are already
written. **Nothing else proceeds until this exists.**

**R2 — A one-page statement of current network exposure.** Factual, no code: what reaches ports 10000,
3001 and 6669 today, from where, under the production manifests. Determines the priority order of all
three plans. An afternoon's work, and the highest-leverage action available.

**R3 — Two bug-fix PRs, now, independent of every plan.** The crypto-provider install (a latent panic in
the tree today — declared per B7, and in test processes too) and `cron.rs:192`'s `.unwrap()`. Plus the
free items: narrow the gRPC bind off `0.0.0.0`, add a NetworkPolicy, document the boundary. Currently
buried at §9.1 and §10.3 of a five-phase plan.

**R4 — A small metrics-exposition plan,** extracted from `alerting-system-plan.md` Phase 3. Three plans
depend on it and it is small.

**R5 — `docs/worker-plane-transport.md`, ~250 lines, transport only.** Keep §2 verbatim; §2.3 with
per-hole traceability and the run-id annotations; §6 with CA key custody, ECDSA P-256, the downgraded
SPIFFE claim and the SAN minus `task_queue`; §9.1–§9.2 as *constraints* not snippets; §9.4 with real
orchestration; §10 as constraints; §11.2; §13; §14; §16; §18's fixture list; §20. Delete or relocate
§7.1's `Peer`, §8 entirely, §12's posture, §15, and §17.

Two items from this review belong in R5's first section rather than being lost: the **per-run
capability** (B4) as the first row of the alternatives comparison, and the **workload→queues allowlist**
(C4) as the mechanism that closes hole 1.

---

## Traceability matrix

| Consolidated | Stage 5 | Stage 6 | Stage 7 | Stage 8 | Stage 9 |
|---|---|---|---|---|---|
| B1 identity duplication | B1 | B7 | design B2, struct S4 | RC-1 | — |
| B2 keystone premise / alternatives | B2 | — | design B1, struct S2 | RC-2 | — |
| B3 expected terminal state | M7 | B6 | design counter-arg | Q4-(e) | — |
| B4 holes 2–3 not closable | — | M17 | design M4 | C5, N3 | — |
| B5 cross-namespace unimplementable | — | B1 | design B3 | — | — |
| B6 connector cannot dial https | — | — | — | — | CD-B1 |
| B7 provider / aws-lc-rs | — | M13 | — | — | IR-B4, CD-B2 |
| B8 ALPN omitted | — | M11 | — | — | CD-B4 |
| B9 denials destroy work | — | — | — | — | CD-M1 |
| B10 observability + gate blocked | M7 | B5, B6 | — | N1, Q4-(b) | IR-M8, CD-M8 |
| B11 identity store / re-attach | #14 | B3, B4 | design M4 | C5 | CD-M9 |
| B12 anonymous peer | M6 | B2 | design M8 | C2 | CD-N9 |
| B13 tests nowhere to compile | — | — | — | — | IR-B2, CD-B3 |
| B14 server not startable in-process | — | — | — | — | IR-B3 |
| B15 no work breakdown | — | M24 | — | — | IR-B1 |
| B16 mandatory sections missing | #15 | — | struct S1, S2, S3 | Q2 | — |
| B17 tuple undefined | M9 | B8 | design M9 | RC-3 | — |
| B18 threat model / mutual deferral | M13 | — | design B4 | N2, Q4-(a),(c) | — |
| B19 24-hour leaf premise | B3 | — | design M5, M6 | C3 | — |
| B20 self-contradicting rankings | #19 | — | style Y6 | — | ST-B1, ST-B2 |

Majors and nits are traced in their own stage reports; the grouped Majors section above preserves each
one's substance.
