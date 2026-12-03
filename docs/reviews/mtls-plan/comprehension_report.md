# Stage 6 — Comprehension Test (re-implementation standard)

**Target:** `docs/mtls-plan.md`, FeatureRange 1–303 (§1–8) and DetailedRange 304–715 (§9–20)
**Reviewer:** `egm-comprehension` (isolated, no conversation history)
**Standard:** `re-implementation-standard.md`
**Date:** 2026-12-03

**Verdict: fails the re-implementation test.** Strong as a *rationale* document — most of its
library-level assertions are verifiably true — but not buildable from itself. Three of its four
load-bearing mechanisms (verified-identity storage, namespace enforcement, handshake observability)
are asserted rather than specified, and two are contradicted by the baseline docs and code it cites.

The reviewer verified against vendored tonic **0.14.9** at
`~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/tonic-0.14.9/`.

---

## 🔴 Blockers

**1 — §8 (lines 301–302): "Cross-namespace dispatch is denied" has no implementable meaning.**
§2.3 item 6 establishes that `namespace` exists nowhere in the system: not in the proto, not
transmitted, and the queue maps at `service.rs:129`/`:143` are keyed by task-queue string alone
(verified: `HashMap<String, VecDeque<...>>`, no namespace component). §4 explicitly defers re-keying.
A dispatch target therefore carries no namespace and the server cannot compute the namespace of the
queue being dispatched to. The stated phase-1 default collapses to a tautology (every peer's own
namespace equals itself) or requires a queue→namespace registry that §4 forbids. §3 and §19 Q4 circle
this without resolving it.

**2 — §7.1 vs §9.2 and §9.4: the `anonymous` Peer is unrepresentable in the type the document defines.**
`Principal` has exactly three variants and `Peer.serial`, `fingerprint`, `not_after` are
non-optional. Both permissive mTLS (`client_auth_optional(true)` → `peer_certs()` returns `None`) and
the plaintext listener are required to produce a `Peer` so "handler code has exactly one code path".
The implementer must invent `Principal::Anonymous`, make three fields optional, *and* invent the
semantics: what does §7.3's "must equal the certificate's task queue" do with no certificate, and
which column of §8 applies? Also `IdentityLayer::new(trust_domain, mode)` with
`mode ∈ {permissive, enforce}` cannot express the plaintext listener's third behaviour.

**3 — §7.3 (lines 266–278): the subject↔worker-instance mapping the completion check depends on does not exist.**
The text claims the maps "already record the owning worker UUID, so the check is a lookup, not new
bookkeeping." Verified: the running maps record a bare `Uuid` (worker *instance id*,
`service.rs:100-107`), and `RegisteredWorker` (`server.rs:544-559`) holds `worker_id`, `task_queue`,
`instance_id`, capacities and `tx` — **no `Peer`, no subject, no certificate data**. Resolving
instance_id → subject requires a new field or registry with a defined population point, lifecycle and
eviction, plus behaviour when the instance is absent. The same missing field blocks §11.3's
`/api/v1/workers` exposure and §13's gate.

**4 — §7.3 (line 268): the re-attach ownership rule contradicts the mechanism re-attach exists for.**
Per `worker-protocol.md` §3.2, re-attach is reconciled **against Redis history**, not in-memory
ownership, precisely because it "survives a server restart without abandoning live work" — after a
restart the in-memory maps are empty (`resurrect()` exists for that, `service.rs:2147`). As written,
every post-restart re-attach is denied under `enforce`. The materials for a correct rule exist but are
never named: `WorkflowHistoryMetadata.owner: Option<WorkerOwner>`, `.worker_id`, `.task_queue`
(`history_metadata.rs:35,45,46`) and `ActivityHistoryMetadata.task_queue` (`:469`).

**5 — §5.7 + §15: handshake-failure attribution is not achievable in phase 1.**
Verified in tonic 0.14.9 `transport/server/io_stream.rs:139-143`: TLS accept errors are consumed
inside tonic's incoming stream and logged at `debug` with no application hook; handshakes are spawned
into an internal `JoinSet`. With `ServerTlsConfig` the server cannot count or classify
`unknown_ca` / `expired` / `no_client_cert` / `bad_eku` / `timeout`, and for a *failed* handshake the
serial and fingerprint are definitionally unavailable. §16 concedes "handshake rejected, opaque alert"
without reconciling it with §15. Either the metric set is phase-2-only, or the document must say how
phase 1 obtains it.

**6 — §15 and §13 (line 551): the metrics substrate does not exist and is not proposed.**
No Prometheus/OpenTelemetry exporter in the repo: `src/metrics.rs` is a sysinfo sampler broadcasting
`IdentifiableMetrics`, and the only counters are a hand-rolled `static LOGGING_METRICS` of
`AtomicU64` (`server.rs:124-181`) surfaced as JSON at `/api/v1/logging/metrics`. §9.1 adds only
`tonic`, `x509-parser`, `arc-swap`. Labeled series with `{reason}`, `{peer}`, `{method,subject}`
require a registry, an exposition endpoint and a crate — all pushed onto the implementer — and the
**phase-3 go/no-go gate** is unmeasurable until they are chosen.

**7 — §4, §7.1, §8, §17: incoherent with the sibling `auth-authz-plan.md`; whoever implements second re-plumbs.**
The sibling plan (same `Status: proposed`) selects **Cedar** (§1, §10, §20), defines `Identity` with
`subject/issuer/tenant/kind/roles/scopes` and `PrincipalKind ∈ {User, Service}` (§7), states that
`JwtPublicBytes` and the `jwt.pem` read **will be removed** (§1, §19 step 1), and in §14 pre-commits
the worker plane to a `SpiffeVerifier` behind the same `Verifier` trait with `PrincipalKind::Worker`,
an `Immortal::Worker` Cedar entity, and actions `RegisterWorker`/`PollTask`/`CompleteTask`. This
document instead builds toward casbin `(sub, dom, obj, act)` with `wk_*`/`sa_*`/`srv_*` string
subjects and a separate `Peer` type, and §17 recommends resurrecting the `jwt.pem` /
`EXTERNAL_AUTH_JWK_URIS` machinery. Two mutually exclusive engines, two identity types for the same
surface, opposite fates for `jwt.pem`. A fresh implementer has no basis to choose, and §19 does not
list this as a decision. Terminology also diverges: this doc says `namespace`, while
`alerting-system-plan.md` §6 and `auth-authz-plan.md` §7/§13 both say `tenant`.

**8 — §8: the `(sub, dom, obj, act)` tuple the matrix is supposed to emit is never defined.**
`subject` and `namespace` are given. `obj` appears exactly once, as a parenthetical on one row
(`obj = queue:<tq>`); `act` never appears. `model.conf` matches `obj` with `keyMatch2` and `act` with
`regexMatch`, so the string shapes are a hard contract on future policy files. The implementer must
invent the whole vocabulary — i.e. invent the artifact §5.1 and §8's closing paragraph claim is the
point of doing the matrix by hand.

---

## 🟡 Major

**9 — §10.2: the document's self-declared "single most important implementation detail" is elided pseudocode.**
The connector body is two comments. Missing: dependencies (`tokio-rustls`, `rustls`, a PEM parser,
`hyper-util` — §10.1 adds only `tonic/tls-ring`); the required response type (verified
`endpoint.rs:658-664`: `C::Response: hyper::rt::Read + rt::Write + Send + Unpin`, so the stream must
be wrapped in `TokioIo`); how `tls_domain`/the URI host becomes a rustls `ServerName`; the error type
and what a failed per-dial load does (fail the dial vs reuse last-good); and whether the three files
are re-read on every dial unconditionally or cached by mtime.

**10 — §10.2: the snippet silently discards the TCP keepalive the code it replaces exists to provide.**
Verified: `Endpoint::connect_with_connector` calls `self.connector(c)` (`endpoint.rs:594-600`), which
passes only the TLS config. `tcp_keepalive` / `tcp_keepalive_interval` / `tcp_keepalive_retries` /
`tcp_nodelay` are applied **only** in `http_connector()` (`endpoint.rs:612-622`), which a custom
connector bypasses. So `.tcp_keepalive(Some(20s))` becomes a no-op. This undercuts the comment at
`worker.rs:460-462` ("Keepalive matters more here than anywhere: this is one bidi stream held open for
days") and §9.2's instruction to keep keepalives exactly as they are. The custom connector must set
`SO_KEEPALIVE` itself; the document does not say so.

**11 — §9.3: the owned acceptor loses server-side TCP configuration and the handshake timeout.**
Verified: `serve_with_incoming`'s doc comment (`transport/server/mod.rs:1102`) is "This method
**discards any provided `Server` TCP configuration**", so `.tcp_keepalive(...)` is dropped in phase 2
(HTTP/2 keepalives survive; TCP does not). `IMMORTAL_TLS_HANDSHAKE_TIMEOUT` is implemented in phase 1
by `ServerTlsConfig::timeout` (`server/tls.rs:102`, `service/tls.rs:95-100`) and has **no** stated
phase-2 mechanism. The pseudocode also reads as handshake-inline-in-accept-loop; tonic's built-in path
spawns each handshake into a `JoinSet` (`io_stream.rs:116-129`), and §18's mass-reconnect load case is
exactly when serializing handshakes would hurt. Handshake-error disposition is unstated.

**12 — §9.1/§10.1: `immortal-lib` is omitted entirely, yet it owns the client the self-dial uses.**
`cron.rs:187-193` calls `immortal_lib::Client::connect(IMMORTAL_URL)`; that type is
`immortal-lib/src/lib.rs:28-40`, holding `ImmortalClient<Channel>` built with no TLS path, in a crate
whose `tonic` dependency has no TLS feature. §10.3 discusses the self-dial's identity and `.unwrap()`
but never says `immortal-lib` needs a TLS feature, a new constructor, or the §10.2 connector.
`src/client.rs` has the same dependency.

**13 — §9.1: the crypto-provider mitigation covers only this repo's two binaries.**
§10.1 states downstream worker crates build independently; those binaries have their own `main` and
hit the same `get_default_or_install_from_crate_features()` panic, with no mechanism proposed (lazy
install inside `Worker::new`, a documented requirement, or an exported helper). The "exactly one
provider" analysis is server-scoped — `ring` arrives via `kube-client`→`hyper-rustls` and `kube` is a
server-only dependency; `immortal-worker-lib` has no rustls today, so `tls-ring` introduces the
provider there for the first time, and `cargo tree -i aws-lc-rs` in this workspace says nothing about
a consumer's graph.

**14 — §7.2: the layer's contract is asserted, not specified.**
Unstated: the layer's service types and where it sits (verified it *can* work — tonic applies the user
layer as `L: Layer<Routes>` inside the per-connection `ConnectInfoLayer`, `server/mod.rs:1284-1290`);
how a tower layer emits a gRPC error at all (it must build a trailers-only `http::Response`, e.g. via
`Status::into_http`) rather than "return `Status::unauthenticated`"; and above all the **"stable
reason code"** — no value list, no transport location (metadata key? status message prefix?), no
mapping to the `{reason}` labels §15 enumerates. A worker SDK cannot program against an unnamed code.

**15 — §9.2 + §13: "permissive" is defined only for the certificate-less case.**
With `client_auth_optional(true)` rustls builds the verifier with `allow_unauthenticated()` (verified
`service/tls.rs:64-69`) — a client presenting **no** certificate connects, but a client presenting an
expired, unknown-CA or `serverAuth`-only certificate still fails the handshake. "Permissive" is
therefore not observe-only, which is how §13 phase 1 ("Risk: none") and §16's "deployed, nothing
enforced" row read. A rollout team discovers this with the first mis-issued leaf.

**16 — §15: the alerting integration supplies none of the fields the alerting plan requires.**
Per `alerting-system-plan.md` §6–§7 a producer must emit
`AlertEventV1 { event_id, occurred_at, observed_at, source, kind, severity_hint, tenant, resource,
summary, attributes }`, and a rule needs `event_kind, severity, filters, threshold, window_seconds,
cooldown_seconds, auto_resolve_seconds, destination_ids`. This document gives four event names and
prose: "rate above threshold over 5 minutes" has no threshold; `tls_cert_expiring` is a periodic
evaluation, not a code-path fact, and no emitter or interval is named; no `AlertEventKind` variants,
`AlertResource` shapes, attribute keys or dedupe fields are proposed. It also names the type
`AlertEvent` where the sibling's type is `AlertEventV1`, and does not say what happens to §15 if the
alerting plan does not land.

**17 — §7.3 vs `worker-protocol.md` §3.2/§8.3/§10: the completion ownership check collides with deliberately-accepted stale completions.**
The baseline documents three cases where a completion arrives for work not in the running maps and is
nonetheless accepted: a superseded activity run whose "eventual result is accepted but the run is no
longer authoritative" (§3.2), stale results for non-latest runs (§8.3), and at-least-once duplicates
(§10). The watchdog also finalizes an activity server-side after 3 escalations
(`service.rs:1133-1186`), after which the entry is gone. Under "must be present in `running_*` and
owned by…", those legitimate completions become `PermissionDenied` — and per `worker-protocol.md` §5 a
result that never lands leaks a capacity slot. The document specifies only "log and allow under
permissive"; the enforce-mode outcome for each case is undefined.

**18 — §11.3: the stream-expiry mechanism is named but not described.**
Unstated: how the server closes the stream (drop the `tx`? return `Err(Status)`? which code?), what
the worker observes and whether its transport-error classifier treats it as retryable
(`worker.rs:1351` classifies by message substring), and whether the 10-second orphan requeue
(`worker-protocol.md` §7.3, `service.rs:1017`) fires before the worker re-attaches — i.e. whether
"in-flight work intact" is actually the behaviour. `IMMORTAL_MTLS_MAX_STREAM_AGE` has no value grammar:
a duration, the sentinel `notAfter`, and "never" cannot all be expressed by the table's default. The
client-side "recycle at ⅔ of remaining validity" requires the SDK to parse its own leaf — an x509
parser in `immortal-worker-lib`, absent from §10.1.

**19 — §6.3: there is no grammar, though §18 says to unit-test one.**
Three example URIs with angle-bracket placeholders. Undefined: permitted charset and length for
`<namespace>` and `<name>`; case sensitivity; percent-encoding (SPIFFE permits it); whether a
non-Immortal URI SAN may coexist; and the precedence between rule 1 (trust-domain mismatch) and rule 2
(multiple Immortal URI SANs) — which matters because §15 distinguishes `bad_trust_domain` from
`multiple_sans` as distinct metric reasons, so evaluation order is observable. The `/`-ban's
enforcement point is also unspecified (RegisterWorker only, or also `StartActivity` targets and cron
specs?), as is the fate of a deployment already using `/` in a queue name.

**20 — §7.1: `serial` and `fingerprint` encodings are unspecified contracts.**
`serial: String` is logged, shown to operators, and compared against §12's Redis denylist of "revoked
certificate serials" — so hex vs decimal, colon separators, case and leading zeros are a
cross-component contract. `fingerprint` is "blake3 of the leaf DER, truncated" with no truncation
length. Separately, operators and `openssl x509 -fingerprint` produce SHA-256; blake3 cannot be
reproduced with standard PKI tooling, weakening §5.7's stated purpose. The choice is justified only by
"already a dependency".

**21 — §14 + §6.3: two sources of truth for the server's own namespace, with no precedence rule.**
`IMMORTAL_NAMESPACE` (default `"default"`, `server.rs:417`) is said to supply the server's `srv_<ns>`
subject, while §7.2 derives every `Peer` — including the self-dial's — from the certificate's URI SAN.
Mismatch behaviour is undefined and §14's startup-validation list omits the check. Unstated
consequence: with `srv_<ns>` plus §8's same-namespace default, cron-launched workflows can only target
queues in the server's own namespace.

**22 — §7.3 vs existing SDK state: `WorkerConfig.namespace` has no stated fate.**
The field exists (`worker.rs:1914`) and is threaded into workflow contexts (`worker.rs:916`).
"Namespace: taken from the certificate only. Not added to the proto." leaves undefined whether the
config field is kept, ignored, validated against the certificate, or removed, and what a worker whose
config namespace differs from its certificate namespace does. For a builder-driven public config this
is an API decision.

**23 — §11.3 + §13: new `/api/v1/workers` output has no schema.**
The handler builds a flat DTO from `RegisteredWorker` (`api/v1/server.rs:413-441`). Field names, types
and serialization for "stream age", "`not_after`" and "verified subject" are unspecified, as is their
value for a worker admitted on the plaintext listener or anonymously. The standard treats output
schemas as mandatory.

**24 — §9.4: dual-listener orchestration is left to the implementer.**
Today `main` ends with a single `Server::builder()…serve(addr).await?` (`server.rs:1721-1730`), `addr`
is hardcoded (`:1562`), and `svc` is constructed once (`:1635`). Unspecified: how two listeners run
concurrently (spawn/join/select), whether a failure on one aborts the process, whether `svc` is cloned
or rebuilt, what happens if both addresses are disabled, the empty-string-vs-unset semantics of "set
empty to disable", and whether both listeners share one `IdentityLayer` (whose §9.2 signature cannot
express the plaintext mode — Blocker 2).

**25 — §12: the serial denylist is proposed with no cost or caching contract.**
"A Redis set of revoked certificate serials, checked in the identity layer" places a Redis round trip
on every request on the hot `StartActivity`/completion path, with no TTL, local cache, refresh interval
or failure-open/closed rule.

**26 — Whole document: no performance section or latency budget, despite adding per-request work.**
§5.2 mandates that "certificate parsing happens exactly once per request", i.e. x509-parsing the leaf
DER on every unary RPC over a shared connection, with no per-connection memoization proposed and no
budget stated. House convention is explicit: `auth-authz-plan.md` §17 gives per-component microsecond
budgets and names its one linear hot path. §18's load bullet sets no target, and its phrase "any
accept-loop concurrency limit" presumes a limit that is neither configured today nor proposed.

**27 — §17: overstates the HTTP-port machinery, and would mislead an implementer.**
Verified: `jwt.pem` is read into an unused `JwtPublicBytes` byte vector (`server.rs:510-522`, consumed
only into `AppState` at `:1693`), and `EXTERNAL_AUTH_JWK_URIS` appears **nowhere** in tracked source —
only in `docs/`. There is no JWKS fetcher, no verifier, no key cache. Describing it as "the JWT/JWK
machinery already half-present" and "already configured and unused" invites an implementer to wire up
something that does not exist, and the sibling plan deletes the one artifact that does. The claim that
`EXTERNAL_AUTH_JWK_URIS` "is set in `.env`" is also unverifiable to a fresh reader, since `.env` is not
in the repository.

---

## 🟢 Nits

- §4 / §2.1 — "should not be exposed; document that." Where, and by whom? No deliverable.
- §8 — the matrix reads as exhaustive but omits `ImmortalServerless.Run` (`immortal.proto:520`). Dead
  per `worker-protocol.md` §12; one line saying so would close it. All eleven `Immortal` RPCs *are*
  covered (verified against `immortal.proto:498-517`).
- §9.1 / §7.2 — versions are pinned in the snippet but the inspected minor is never named.
  `Cargo.toml:10` has tonic 0.14.2; the behaviours cited were verified in 0.14.9. Say which minor was
  read, since §9.1's whole argument rests on tonic internals.
- §7.1 — `not_after: DateTime<Utc>` from `x509-parser`: the ASN1Time→chrono conversion, and what to do
  with an unrepresentable `notAfter`, are unstated.
- §6.3 / §10.3 — "DNS SANs for every name clients dial" and "the `localhost` default must become the
  Service DNS name": the names are never enumerated and `IMMORTAL_URL`'s new production value is never
  given.
- §11.3 — "a path that already works and is already tested by every server restart" glosses
  `worker-protocol.md` §2's reconnect hazard (`InvalidArgument: Instance ID already registered` inside
  the de-registration window). §7.3 defers the `instance_id` race explicitly; §11.3 should
  cross-reference it rather than imply the path is clean.
- §13 / §19 Q7 — the rollout table has no owners and no dates, and §16 names "permissive left on
  indefinitely" as the real risk whose only mitigation is a deadline the document declines to set.
- §14 — `IMMORTAL_GRPC_ADDR` default `0.0.0.0:10000` reads as describing current behaviour; it is a new
  variable replacing a hardcoded literal (`server.rs:1562`).

---

## What checks out (not worth re-litigating)

The riskiest library claims were verified against vendored tonic 0.14.9 and **hold**:

- `tls-ring` → `_tls-any` → `tls-connect-info` (`Cargo.toml:73-78, 132, 138-141`), with `tls-aws-lc`
  as the mutually exclusive alternative. §9.1 is correct.
- tonic builds its rustls `ServerConfig` with the no-provider `ServerConfig::builder()` overload
  (`server/service/tls.rs:57`), so the explicit `install_default()` mitigation fixes a real latent
  panic.
- `client_ca_root` → `RootCertStore::add_parsable_certificates` (`service/tls.rs:63`), so a
  concatenated multi-CA PEM does work — §11.2's CA-overlap mechanism is sound.
- `client_auth_optional(true)` → `WebPkiClientVerifier::builder(..).allow_unauthenticated()`
  (`service/tls.rs:64-69`).
- `peer_certs()` via `TlsConnectInfo<TcpConnectInfo>` in request extensions (`request.rs:285-290`,
  `server/conn.rs:129-178`), reachable from a user `.layer()` because that layer wraps `Routes`
  *inside* the per-connection `ConnectInfoLayer` (`server/mod.rs:1284-1290`).
- `impl Connected for tokio::io::DuplexStream` has `ConnectInfo = ()` (`conn.rs:123-127`) — §18's
  transport note is right — and `impl Connected for TlsStream<T> where T: Connected`
  (`conn.rs:129-146`) makes §9.3's claim about the owned acceptor preserving `TlsConnectInfo` correct.
- Every sampled code citation resolves correctly: `server.rs:1697`, `:1721`, `:510`, `:417`;
  `service.rs:129`, `:143`; `cron.rs:188`; `worker.rs:463`, `:885`; `immortal.proto:295`; and
  `model.conf`'s `usr_*`/`sa_*`/`wk_*` with no casbin in `Cargo.toml`.

---

## Smallest set of additions that would make it buildable

1. Decide Cedar-vs-casbin and the fate of `jwt.pem` jointly with `auth-authz-plan.md`; rewrite
   §7.1/§8/§17 against the winner (Blockers 7, 8).
2. Add `Principal::Anonymous`, make the cert-derived `Peer` fields optional, and give every §7.3 check
   and §8 row an explicit anonymous-peer outcome (Blocker 2).
3. Specify the verified-identity store: `Peer` (or subject + `not_after` + serial) on
   `RegisteredWorker`, populated at registration, with lifecycle and unknown-instance behaviour — then
   re-express §7.3's re-attach and completion checks against *history* ownership, with a stated outcome
   for the stale, duplicate and watchdog-finalized cases (Blockers 3, 4; Major 17).
4. Either specify how a queue acquires a namespace in phase 1, or restate §8's default as "namespace is
   recorded, not enforced, until the maps are re-keyed" (Blocker 1).
5. State the observability substrate (exporter crate, registry, endpoint) and move the
   handshake-failure metrics to phase 2 with an explicit note that phase 1 cannot classify them; pick a
   different phase-3 gate or define how the plaintext counter is exposed (Blockers 5, 6).
6. Write out the client connector in full — dependencies, `TokioIo` wrapping, `ServerName` derivation,
   `SO_KEEPALIVE`, per-dial failure handling — and add the corresponding `immortal-lib` changes for the
   self-dial (Majors 9, 10, 12).
