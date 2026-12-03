# Stage 9 — Implementation Readiness Test

**Target:** `docs/mtls-plan.md`, DetailedRange lines 304–715 (§9–20)
**Reviewers:** `egm-implementation-readiness`, `egm-codebase-details`, `egm-style` (isolated, parallel)
**Standards:** `implementation-readiness-standard.md` (readiness, codebase-details); persona rubric (style)
**Date:** 2026-12-03

This range had never been seen by a critic before this stage — Stage 7's three reviewers were all
scoped to lines 1–303.

**Verdict: fails.** The readiness reviewer: "a design rationale, not an executable plan." Exactly one
part of the range (§20) is decomposed into orderable units, and one of its seven units has a completion
condition.

The codebase-details reviewer verified against vendored tonic **0.14.6**, cross-checked in **0.14.9**.
`Cargo.toml` requests 0.14.2 and `Cargo.lock` resolves 0.14.2, but 0.14.2's source is not in the local
registry — noted as a version-sensitivity caveat, not a defect.

---

# A. Executability (`egm-implementation-readiness`)

## 🔴 IR-B1 — There is no work breakdown

§9–§12 are narrative design. §13's rows are *operational states*, not units of work — "`enforce`:
identity layer denies; `client_auth_optional(false)`" is a configuration change presuming the code
exists. §20 is the only ordered task list and scopes itself to a first slice.

These deliverables appear in no step and no phase, with no file and no completion condition:

- the dual-listener restructuring of `src/server.rs` (never named in the range). `main` currently
  *ends* with `Server::builder()…serve(addr).await?` (`server.rs:1721-1730`), so §20 step 4's
  "plaintext listener untouched" is false at the code level: a second listener means rewriting that
  tail into a spawn/join and replacing the hardcoded `addr` at `:1562`
- the `IdentityLayer` itself — §9.2 and §20 step 4 use the type; only `src/identity/mod.rs` (`Peer`,
  `Principal`) is given a file, and the tower `Layer`/`Service` impl has no module
- §7.3's re-attach and completion ownership checks, and the `RegisteredWorker`-carries-identity change
  they require
- §8's authorization matrix
- §11.3's stream termination, client ⅔ recycle, and the `/api/v1/workers` additions
- §14's startup validation (four fail-loud cases, no function or call site named)
- §15's counters and `AlertEvent` producers
- §10.3's `immortal-lib` client change and `src/client.rs`
- the three or four `Cargo.toml` edits, and the `cargo tree -i aws-lc-rs` CI check

An engineer finishing §20 step 7 has no next instruction, and every §13 phase from 3 onward is a
deployment action whose code has no preceding task.

## 🔴 IR-B2 — §20 steps 1–2 and all of §18 have nowhere to live

Verified: no `[lib]` target and no `src/lib.rs` (`Cargo.toml:67-79` declares only `[[bin]] server` and
`[[bin]] worker`); no `tests/` directory anywhere; no `[dev-dependencies]` in any of the four manifests;
`tokio` features are `rt-multi-thread, macros, sync, time, fs` — **no `test-util`**, which §18's
"paused Tokio clock" bullet requires.

Consequences: a `tests/` file is a separate crate linking against the package's *library* target, so
with none it can see neither `Peer`, `Principal`, `IdentityLayer` nor `ImmortalService` — §18's
Handshake, Binding, Mode, Rotation, CA-overlap and Expiry cases and §20 step 7 have no compilable home.
§20 step 1 puts fixtures "in a `tests/` helper" while step 2 requires `src/identity/mod.rs` unit-tested
against them, and unit tests in `src/` cannot import from `tests/`. Which of step 1 or step 2 comes
first depends on a structural choice the plan leaves to the implementer. Every existing test in the
repo is an inline `#[cfg(test)] mod` inside a bin crate.

## 🔴 IR-B3 — §18's integration tests require starting the server in-process, which is not possible as the code stands

`main` (`server.rs:1535-1733`), before reaching `Server::builder()`: sets three process-global
`OnceLock`s (`:1539-1547`, a second call returns `Err`); initializes Sentry and a global tracing
subscriber; builds a Redis pool with `.unwrap()` and calls `history.sync_workflow_index().await?`
(reachable Redis mandatory); calls `KubeClient::try_default().await?` (fails without kubeconfig or
in-cluster SA); binds hardcoded `0.0.0.0:3001` and `0.0.0.0:10000`.

So "an integration test over loopback TCP: real worker, real certificates" needs a server bootstrap
extracted into a callable, port-parameterized, dependency-injectable function — a refactor comparable
in size to the rest of the first slice, in no step and no phase. The plan also never says what the test
does about Redis and Kubernetes.

Client side: `Worker::new` ends with
`tracing::subscriber::set_global_default(subscriber).expect(...)` (`worker.rs:458-459`). Cargo runs all
tests of a target in **one** process, so the second `Worker::new` in the suite panics. §18 needs many
workers. Either the suite splits across many `tests/*.rs` targets (and the plan says so), or
`Worker::new` stops installing a global subscriber — a public SDK behaviour change belonging in §10.1.

## 🔴 IR-B4 — §9.1's provider-install mitigation is not executable, and the obvious fix breaks CI and defeats the check the same section prescribes

Converges with CD-B2; recorded once in the consolidated report. Readiness-specific additions:

- The install is placed in `main` only, so **tests do not get it.** Every `#[tokio::test]` in §18 that
  performs a handshake runs in a process where no provider was installed.
- "both `main` functions" is ambiguous: the repo has three `#[tokio::main]`s — `server.rs:1535`,
  `worker.rs:14`, and `client.rs:26`, the last a commented-out bin that §10.3 nonetheless assigns work
  to.
- `.gitlab-ci.yml:44-45` installs only `pkg-config libssl-dev git make protobuf-compiler`, so
  `aws-lc-sys` (which needs cmake and a C toolchain) would not build there.

## 🟡 Major — executability

**IR-M1 — §13 phase 3 is a process restart, and nothing says so.** In phase 1 the TLS config is built
once by `ServerTlsConfig` at startup. Flipping `IMMORTAL_MTLS_MODE` to `enforce` *and*
`client_auth_optional(false)` is a listener rebuild, i.e. a restart — while §5.3 describes enforcement
as "a config flag so a rollout can observe before it blocks", which reads as a runtime toggle. The
restart simultaneously drops every long-lived stream, orphan-marks their work, and triggers the
fleet-wide reconnect storm §18 names — at the exact moment the server starts rejecting. Phase 3 needs a
statement that mode is startup-only, a restart procedure, and a rollback step (the table gives one only
for phase 2).

**IR-M2 — Phase 2's and phase 5's preconditions live in repositories this plan cannot change, and
neither is verifiable.** §10.1 states downstream worker crates build the SDK independently, so "workers
redeployed with certificates" requires each worker repo to bump its dependency — a work item with no
step, no version, and no release action anywhere (the SDK is a path dependency here; nothing says how
external consumers obtain the TLS-capable version). Phase 5's gate — "per-dial reload must already be
deployed" — is unverifiable: the registration protocol carries no SDK version or TLS-capability field,
and `/api/v1/workers` is the only candidate surface and is itself unscheduled. §13 calls this the
plan's hardest ordering constraint and provides no mechanism to check it.

**IR-M3 — §20's steps have no completion conditions, and the one assertion given is unobservable.**
Step 1 names three leaves while §18 needs nine fixtures, and specifies no key algorithm or validity
window, so the fixtures are not reproducible. Step 2 says "unit-tested against good and bad fixtures"
without naming which. Step 4 says "log-only mode" without saying what it emits or what done looks like.
Step 5 ships the piece the document calls its most important implementation detail **with zero
verification**, because the slice contains no rotation test. Step 7's second assertion — "a certificate
claiming the wrong task queue is logged as a mismatch" — is not mechanically checkable: in log-only mode
the RPC succeeds, the repo has no tracing test-subscriber harness, and §15's counters are not in the
slice. Needs an observable: a counter the test reads, or a response metadata key (which would also
resolve the unnamed "stable reason code").

**IR-M4 — §18's mid-stream-expiry test cannot work as prescribed.** `tokio::time::pause()` does not
move `chrono::Utc::now()`, so a stream-age/`not_after` comparison written against `DateTime<Utc>` is
unaffected by the paused clock. Paused time is also hostile to the real `TcpListener` §18's own
transport note mandates. No injectable clock is provided in §7/§11.3 and no short-`notAfter` fixture
path, so the only workable version is a fixture expiring seconds out plus real sleeps — a different test
from the one specified. And `IMMORTAL_MTLS_MAX_STREAM_AGE` has no value grammar, so the test cannot
configure the behaviour it asserts.

**IR-M5 — §18's rotation test has no mechanism for its central action.** "Force a reconnect" has no
lever: the SDK's reconnect is a private `loop { main_thread3(...); sleep(1s) }` (`worker.rs:885-890`)
with no public API to drop or recycle the channel. The only trigger is server-side stream termination —
§11.3's feature, deferred out of the first slice. "Assert the worker re-registers with the new serial"
requires the serial to be observable (unscheduled). "Assert existing connections survive" requires the
phase-2 hot-swap acceptor. The bullet reads as independent; it is gated on three other work items, and
§18 states no ordering between its bullets.

**IR-M6 — §18 does not test the failures the plan itself says are the likely ones.**

| §16 failure row | Covered by §18? |
|---|---|
| Client leaf lacks `clientAuth` | yes (fixture) |
| Both rustls backends | no test; the prescribed CI check has no job (IR-M7) |
| Server leaf missing dialed DNS SAN | **no test**, and the log line it prescribes is an unscheduled change to the SDK's error classifier |
| CA rotated out of order | **no test** — the CA-overlap bullet proves only that a two-CA bundle accepts both, never that removing a CA while leaves are outstanding fails, which is the mistake §11.2's ordering exists to prevent |
| Leaf expires mid-stream | partially; the prescribed form doesn't work (IR-M4) |
| Leaf shortened before §10.2 ships | not testable; mitigation is phase ordering with no verification |
| `permissive` left on indefinitely | not testable by design |
| Malformed PEM in secret volume | **no test**, although §9.3 states it as a hard requirement |

Also untested: §14's four startup-validation failures; the dual listener actually serving the same
service on both addresses; the cron **self-dial over TLS** — the only non-SDK client, and the one
needing the dual-EKU leaf the plan calls the most common first-run failure; and, critically, **the
*allow* direction of §7.3 in enforce mode.** §18's binding bullet tests three denials only, so a
regression that denies the legitimate stale / duplicate / watchdog-finalized completions passes the
suite silently while leaking worker capacity slots.

**IR-M7 — There is no test job in CI, so none of §18 would ever run.** `.gitlab-ci.yml` has a `build`
job running `cargo +nightly build --bin server --release` and a buildah `deploy`. No `cargo test`, no
clippy, no fmt; the `worker` bin is not even built. The plan needs a step adding a test stage and a
statement that the suite builds under the same `--cfg tokio_unstable` nightly flags. Without it, §9.1's
`cargo tree -i aws-lc-rs` guard against the panic it spends a paragraph on is never enforced.

**IR-M8 — §15's counters and §13's gate are specified as requirements and implemented by no step.**
Separate from the substrate question: no step in §20 and no phase in §13 produces
`immortal_grpc_plaintext_connections_total`, yet it is the sole quantitative entry condition for the
only phase that changes the security posture. "Flat at zero for a full worker deployment cycle" does not
say how long that is, who measures it, or where it is read.

**IR-M9 — §10.1's "all `None` by default so existing workers compile unchanged" is not true for this
builder.** `WorkerConfig` is `derive_builder::Builder` with struct-level `#[builder(setter(into))]` and
`#[non_exhaustive]` (`worker.rs:1909-1912`). Fields without `#[builder(default)]` make `build()` return
`UninitializedField` **at runtime**, so four new `Option<String>` fields break every existing worker
unless each carries `#[builder(default)]` — which the plan does not say. With `setter(into)` the
generated setter takes `impl Into<Option<String>>`, a public API shape the table does not describe. Also
undefined: where the `IMMORTAL_TLS_*` fallbacks resolve, what precedence an explicit field has, and
whether the *paths* are re-resolved per dial as the files are.

**IR-M10 — §20 step 5 changes the dial path for all workers and never says what the plaintext path does
afterwards.** Whether non-TLS workers go through the custom connector too (one code path, but then they
lose the TCP keepalive that `http_connector` alone applies) or keep `endpoint.connect()` (two code
paths) is an architecture choice with a behavioural consequence on the setting the SDK's own comment
calls the most important in the file.

**IR-M11 — §9.3's phase 2 is one bullet and a four-line diagram for replacing tonic's accept path.** No
file, no accept-loop location, no handshake-concurrency model, no disposition for a failed handshake, no
mechanism for `IMMORTAL_TLS_HANDSHAKE_TIMEOUT` after `ServerTlsConfig` goes away. Readiness-specific:
§9.3's reload task and §12's periodically-reloaded CRL are two writers of the same
`ArcSwap<ServerConfig>` with no stated interaction, and §13 phase 5 ships the owned acceptor, hot reload
**and** the cut to 24-hour leaves as one row — so the phase has no intermediate checkpoint and cannot be
partially rolled back.

## 🟢 Nits — executability

- **IR-N1** — `arc-swap` is used only by §9.3 (phase 2) but pinned in the phase-1 dependency block.
- **IR-N2** — §9.2's snippet passes a `SocketAddr` while §14 makes the address an optionally-unset env
  string; who parses and validates it, and where "unset" becomes "no TLS listener", is unstated.
- **IR-N3** — §18's Load bullet has no target number, tool, or pass condition.
- **IR-N4** — "both `main`s" is ambiguous; three `#[tokio::main]`s exist.
- **IR-N5** — §19 is titled "Decisions to confirm before implementation", but at least three of the
  eight gate §20's *first slice*: 19.2 fixes the value step 2's parser validates and step 1's fixtures
  encode; 19.3 *is* the grammar step 2 implements; 19.1 decides whether step 1's `rcgen` helper is also
  the production path. §19 should mark which decisions block the first slice. As written the plan is not
  startable under the Zero-Decision Rule.
- **IR-N6** — §15's four alert events name no emitter location or evaluation interval, and `src/alerting/`
  is untracked, so a step depending on it carries an unstated cross-plan scheduling dependency.

---

# B. Technical verification (`egm-codebase-details`)

## 🔴 CD-B1 — The per-dial connector cannot dial an `https://` URL, which is the URL form the plan's own rules imply

**The most consequential finding in the review.** §10.2 dials through
`endpoint.connect_with_connector(service_fn(…))` doing TLS inside the closure. §10.1 states "An
`https://` URL with no certificate paths is a configuration error, not a fallback to server-only TLS",
and §13 phase 2's rollback is "the old `IMMORTAL_URL`" — so TLS workers point at `https://`.

But `connect_with_connector` wraps the *custom* connector in tonic's own `Connector`
(`endpoint.rs:586-602` → `Endpoint::connector`, which passes `self.tls`, here `None`). In
`Connector::call`, compiled whenever `_tls-any` is on — which `tls-ring` enables:

```rust
let is_https = uri.scheme_str() == Some("https");
…
if is_https {
    return if let Some(tls) = tls { … } else { Err(HttpsUriWithoutTlsSupport(()).into()) };
}
```

`connector.rs:50-78` in 0.14.6; identical at 0.14.9 `connector.rs:74-101`. Display text: *"Connecting
to HTTPS without TLS enabled"*.

So with `features = ["tls-ring"]` + an `https://` URL + a custom connector and no `ClientTlsConfig`,
**every dial fails at connect time** — after the custom connector has already completed a successful
TLS handshake. Setting `ClientTlsConfig` instead makes tonic wrap the custom connector's output in a
*second* TLS layer and defeats per-dial reload.

> *Orchestrator verification:* confirmed at `connector.rs:55-69` and the `Display` impl at `:86-89`.

**The plan must pick one and write it down:** (a) keep the URL scheme `http://` for TLS workers and
state that the scheme no longer indicates transport security — which breaks §10.1's https-as-signal rule
and §13's rollback story; or (b) enable only `tonic/tls-connect-info` in the SDK, which does **not**
enable `_tls-any` (`Cargo.toml:130` — `tls-connect-info = ["dep:tokio-rustls"]`) and so compiles the
guard out, but enables no provider feature on tokio-rustls, so the SDK must enable rustls' `ring`
itself.

## 🔴 CD-B2 — §9.1's dependency block omits `rustls` and `tokio-rustls`, and the obvious way to add `rustls` re-creates the exact panic §9.1 exists to prevent

tonic re-exports **only** `CertificateDer` (`transport/mod.rs:113`) — not `rustls`, not `tokio_rustls`.
So §9.1's `rustls::crypto::ring::default_provider().install_default()` and §9.3's `ServerConfig` /
`TlsAcceptor` all require `rustls` and `tokio-rustls` as **direct dependencies**, and neither is listed
anywhere in the document.

`rustls` 0.23 default features are `["aws_lc_rs", "logging", "prefer-post-quantum", "std", "tls12"]`,
and `prefer-post-quantum` also implies `aws_lc_rs`. So `rustls = "0.23"` pulls **aws-lc-rs** into the
graph, breaking the "exactly one provider" invariant of §5.6 and §9.1 and failing the
`cargo tree -i aws-lc-rs` CI gate the same section proposes.

> *Orchestrator verification:* confirmed in `rustls-0.23.46/Cargo.toml` — `default = ["aws_lc_rs", …]`
> and `prefer-post-quantum = ["aws_lc_rs"]`.

Required form, which the plan must state:
`rustls = { version = "0.23", default-features = false, features = ["ring", "std", "tls12", "logging"] }`
and `tokio-rustls = { version = "0.26", default-features = false, features = ["ring", "tls12", "logging"] }`.

**Semver coupling for §9.3:** `impl Connected for tokio_rustls::server::TlsStream<T>` is implemented for
**tonic's** tokio-rustls instance (tonic requires `tokio-rustls 0.26.1`). A different major in the app
means the impl does not apply and `serve_with_incoming` will not accept the stream. The plan must pin
`0.26`. Two rustls versions would also mean two provider registries, and `install_default()` on the
wrong one silently does nothing — the exact failure mode §9.1 exists to prevent.

## 🔴 CD-B3 — The tests as specified cannot be placed anywhere

Converges with IR-B2. Additional verification: `rcgen` is absent from `Cargo.lock`; the root
`Cargo.toml` has no `[dev-dependencies]` section at all; and introducing a `[lib]` target means
restructuring a 1,700-line bin that currently owns `main`, `RegisteredWorker`, the `Immortal` trait impl
and the `LOGGING_METRICS` statics.

## 🔴 CD-B4 — §9.3's hand-rolled `ServerConfig` omits ALPN, which silently breaks every connection

tonic's own acceptor does `config.alpn_protocols.push(ALPN_H2)` where `ALPN_H2 = b"h2"`
(`server/service/tls.rs:58`, `transport/service/tls.rs:8`). §9.3's pseudocode builds a `ServerConfig`
and hands the `TlsStream` to `serve_with_incoming` with no mention of `alpn_protocols`. Without it, h2
ALPN negotiation fails and every worker sees a transport error — which
`Worker::is_retryable_rpc_error` classifies as **retryable** (`worker.rs:1351-1366`), producing exactly
the "infinite silent reconnect loop, not an error" failure §16 warns about for a different cause.
Phase 2 must also restate `alpn_protocols` and `ignore_client_order` alongside the lost TCP settings
and the absent handshake-timeout equivalent.

## 🟡 Major — technical

**CD-M1 — The chosen status codes make an enforce-mode denial *destroy* work, not reject it.**
`Worker::is_terminal_outbox_error` treats `PermissionDenied` **and** `Unauthenticated` as terminal
(`worker.rs:1336-1349`), and the outbox then **drops the item** (`worker.rs:1292-1305`, with the in-code
comment "Dropping a result is not free -- the workflow re-runs at a new epoch -- but it is recoverable").
On the request paths a non-retryable status surfaces to workflow code as an activity failure
(`worker.rs:1438`, `workflow.rs:177`). So an enforce-mode claim-binding false positive **permanently
loses the completion** and leaks the capacity slot, and a denial during a rotation gap fails live
workflows rather than retrying. §13's phase-3 risk cell ("Any missed worker fails") is understated. The
plan must choose denial codes deliberately — e.g. `Unavailable`/`Internal` for transient identity gaps —
or change the SDK classifier, and §18's Mode and Binding tests must assert the SDK-side disposition.

> *Orchestrator verification:* confirmed at both sites, including the comment.

**CD-M2 — §15 does not match the alerting code that now exists in the tree.** `src/alerting/mod.rs`
(untracked but present, wired at `server.rs:1603`) defines `AlertEventV1` with **no severity field on
the event** (severity is derived at write time and passed positionally); `AlertEventKind` with exactly
one variant, `ActivityTimedOut`; `AlertSource` with one variant, `Watchdog`; `AlertResource` with one
variant, `Activity { workflow_id, activity_id, run_id }` — **no shape fits a peer, certificate or
connection**; `AlertSeverity` with one variant, `Critical`; and a single hard-coded rule key with a
`blake3(rule_key:tenant:identity)` dedupe key. There is no rule registry, no threshold and no window
machinery. §15 names the type `AlertEvent` (real type `AlertEventV1`), proposes conditions like "rate
above threshold over 5 minutes", and specifies none of the new variants, the rule key per event, the
severity, or where a periodic cert-expiry evaluator runs. It also says `namespace` where the implemented
field is `tenant`.

**CD-M3 — The SDK dependency list is five crates short.** `immortal-worker-lib/Cargo.toml` has no
`tower`, `hyper-util`, `hyper`, `tokio-rustls`, `rustls`, `rustls-pemfile` or x509 parser. §10.2's
snippet uses `tower::service_fn` (tonic does not re-export it) and must wrap the stream in
`hyper_util::rt::TokioIo`, because `connect_with_connector` requires
`C::Response: hyper::rt::Read + rt::Write + Send + Unpin`. §11.3's client-side ⅔ recycle additionally
needs an x509 parser in the SDK.

**CD-M4 — "all `None` by default" needs a mechanism.** Converges with IR-M9. Addition: the attribute has
precedent in the same struct — `#[builder(setter(into, strip_option), default)]` at
`worker.rs:2080-2092`. The §10.1 table also gives no types (`Option<PathBuf>` vs `Option<String>`, which
matters because `setter(into)` is struct-wide). And "env fallback" is unimplemented in kind: the SDK
reads env only for `IMMORTAL_LOG` and `SERVERLESS_MODE`; `url` is read by the *caller*.

**CD-M5 — The self-dial has the same frozen-identity problem, in a crate the plan never touches.**
`immortal-lib/Cargo.toml:9` has no TLS feature, and `Client::connect` goes through
`ImmortalClient::connect(addr)` (`immortal-lib/src/lib.rs:28-40`) with no connector hook at all.
`cron.rs:187-193` builds one `Client` per `reconcile` and then **moves `Arc<Mutex<Client>>` into every
installed job closure**, so an unchanged cron keeps the `Channel` created by the reconcile that
installed it for as long as the ConfigMap is unchanged — making §11.1's "rotation is picked up at the
next reconnect" false for the self-dial. With 24-hour leaves the self-dial is the first thing that
breaks. Also: once *any* crate here enables `tls-ring`, feature unification turns on `_tls-any` for the
shared tonic instance, so `IMMORTAL_URL=https://…` begins failing for `immortal-lib` too (CD-B1), where
today the scheme is silently ignored and the dial is cleartext — a behaviour change worth naming in §13.
And the `.unwrap()` at `cron.rs:192` panics **inside the spawned watcher task**, so the
`if let Err(e) = …reconcile()` guard at `cron.rs:360-366` does not catch it: a certificate problem kills
cron for the life of the process, not just one loop.

**CD-M6 — §12's stated reason is wrong, though the conclusion holds.** §12 says
`WebPkiClientVerifier::builder` "is not reachable from outside the crate." It is rustls' own public API
and is perfectly reachable. What is unreachable is a *hook* for injecting a verifier into tonic's
`ServerTlsConfig` (`server/tls.rs:8-15` — six private fields, no verifier slot). Verified still true in
0.14.9: tonic added a **client-side** custom-verifier path (`Endpoint::tls_config_with_verifier`) but
there is no server-side equivalent. Restate as "`ServerTlsConfig` exposes no hook for a custom
client-certificate verifier (still true in 0.14.9), so CRLs require owning the acceptor."

**CD-M7 — The identity layer has no home and no stated trait obligations.** `Server::add_service`
requires `L: Clone`, and `Router::serve` requires `L: Layer<Routes> + Clone` with
`L::Service: Service<…> + Clone + Send + 'static`. So `IdentityLayer` **and** its service must be
`Clone`, and the layer cannot "return `Status::unauthenticated`" — it must emit a trailers-only
`http::Response`. No file is named for the layer. `src/middleware/mod.rs` exists, is **empty**, and is
**not declared in any crate root** (`server.rs:103-117` omits it), so it is not even compiled today —
the obvious home, and an unmade decision. §20 must also say to add `pub mod identity;`. And because the
root package has no `[lib]`, `src/identity` lives in the `server` **bin** crate and is importable by
nothing else in the workspace — so `immortal-lib`, `immortal-worker-lib` and the `worker` bin cannot
reuse `Peer`, `Principal` or the SAN grammar, and §11.3's client-side recycle implies a second
implementation of it.

**CD-M8 — Phase-1 handshake observability is worse than "opaque", and the "accept-loop concurrency
limit" does not exist.** Each TLS handshake is `tasks.spawn(...)`ed into an **unbounded** `JoinSet`
(`io_stream.rs:95-103`), and accept failures are swallowed with
`tracing::debug!(error = %e, "tls accept error")` with no application hook (`:115-119`). So §18's
"confirm … any accept-loop concurrency limit holds up" presumes a limit that neither exists nor is
proposed — a handshake storm is unbounded concurrency — and in phase 1 the only route to
`immortal_grpc_tls_handshake_failures_total{reason}` is scraping tonic's own debug logs.

**CD-M9 — The `/api/v1/workers` change touches two types, one unnamed, and one new field already
exists.** `get_workers` maps `RegisteredWorker` field-by-field into a **separate `Worker` DTO**
(`api/v1/server.rs:413-441`), so exposing `not_after` / verified subject requires changing
`RegisteredWorker` (`server.rs:544-559`, all-private fields, no peer data) **and** the DTO **and** the
handler; the plan names none of the three. Note "stream age" needs **no new field**:
`RegisteredWorker.registered_on: DateTime<Utc>` (`server.rs:546`) exists and is already in the DTO.

**CD-M10 — The bundle claim is right, but its silent-drop semantics make "wait for propagation"
unverifiable.** `convert_certificate_to_pki_types` collects all PEM blocks and fails the whole config on
a decode error, but `RootCertStore::add_parsable_certificates` **silently skips** entries it cannot turn
into trust anchors, and tonic discards the (valid, invalid) counts. A bundle whose newly-appended CA is
PEM-valid but unusable as an anchor therefore starts the server cleanly with the *old* CA only. §11.2
step 1 ("wait for propagation") has nothing to observe, and the failure surfaces one step later as the
mass handshake failure §16 attributes to out-of-order rotation. The plan should require a test handshake
against the new CA as the step-1 gate, and log the parsed root count at startup.

## 🟢 Nits — technical

- **CD-N1** — `Request::peer_certs()` is gated `#[cfg(all(feature = "server", feature = "_tls-any"))]`,
  not on `tls-connect-info`; `TlsConnectInfo` and `impl Connected for TlsStream` are gated on
  `tls-connect-info`. §9.1's chain is right *for `peer_certs()`*, but §7.2's layer must read
  `TlsConnectInfo` directly — in a tower layer the request is an `http::Request`, so the inherent
  `tonic::Request::peer_certs()` is unavailable, and §7.2 step 1 conflates the two. For the layer,
  `tls-connect-info` alone suffices — which is the feature combination that sidesteps CD-B1.
- **CD-N2** — `Peer` must be `Clone + Send + Sync + 'static` to go into `http::Extensions`; §7.1 derives
  nothing. The flow is otherwise sound (`Request::from_http_parts` moves extensions wholesale). But
  `register_worker` does `let mut stream = request.into_inner();` as its **first** statement
  (`server.rs:797`), discarding extensions — the handler must read the `Peer` before that line, and no
  section says so.
- **CD-N3** — §10.2 replaces `Channel::from_shared` (`worker.rs:463`), not `Endpoint::from_shared`;
  `Endpoint` is not imported in that file. The snippet's other method names and arities check out
  exactly.
- **CD-N4** — Version sensitivity: all verification is 0.14.6 cross-checked in 0.14.9; 0.14.2 is not
  vendored. `Endpoint::tls_config_with_verifier` may not exist in 0.14.2. Also **two tonics are in the
  lock**: 0.12.3 arrives only via `console-api`/`console-subscriber` with no TLS features, so it does not
  affect the single-provider analysis — say so, or a reader will panic at `cargo tree`.
- **CD-N5** — **`arc-swap = "1.9"` is fine, contra Stage 5 Major 12**: the lock's 1.7.1 is a transitive
  `^1`, so `^1.9` unifies to a single 1.9.x. `x509-parser = "0.17"` also holds — 0.17.0's only crypto dep
  is optional `ring` behind the non-default `verify` feature, so "pure Rust, no OpenSSL bindings" is
  correct. It does pull `nom 7`, `der-parser 10`, `asn1-rs 0.7` and `time 0.3`; its dates are
  `time`-based, so §7.1's `DateTime<Utc>` needs a stated conversion.
- **CD-N6** — `TlsAcceptor::from(config.load_full())` is correct. But `serve_with_incoming` takes a
  `Stream<Item = Result<IO, IE>>`, not an accept loop, so the pseudocode needs a stream adapter, and the
  handshake must be driven concurrently with accepts or mass reconnect serialises.
- **CD-N7** — `.timeout(10s)` guards only the rustls handshake; a peer that completes the handshake and
  then sends nothing is unaffected, so "slowloris guard" overstates it. Also
  `ServerTlsConfig::tls_acceptor()` does `self.identity.as_ref().unwrap()` (`server/tls.rs:87`) — a
  config built without `.identity(...)` **panics**, rather than producing the loud startup failure §14
  promises.
- **CD-N8** — `client_auth_optional` "has effect only if CA certificate is set"; with no CA the verifier
  is `with_no_client_auth()` and `peer_certs()` is always `None`. So `IMMORTAL_TLS_CA` is required in
  **permissive** mode too, not only with `enforce` as §14's validation list implies.
- **CD-N9** — Useful positives: a plaintext connection carries `TcpConnectInfo`; a cert-less TLS
  connection carries `TlsConnectInfo<TcpConnectInfo>` with `certs: None`. The layer can distinguish
  "plaintext" from "anonymous on the TLS listener" by extension *type*, so §9.4's single-code-path
  requirement and a separate anonymous-TLS counter are both implementable. **And per-connection
  memoisation of the `Peer` is feasible:** the user layer is applied once at serve time and
  `MakeSvc::call` clones the layered service per connection, so per-clone state is per-connection state
  — which is the fix for the per-RPC parsing cost.
- **CD-N10** — The two `main`s that matter are `server.rs:1534` and `worker.rs:13`; `client.rs` is
  commented out of `Cargo.toml:77-79`.

## Verified correct — do not re-litigate

Checked against vendored tonic 0.14.6 plus the working tree:

- `tls-ring → _tls-any → tls-connect-info`, with `tls-aws-lc` mutually exclusive.
- tonic builds its rustls config with the **no-provider** `ServerConfig::builder()` overload
  (`server/service/tls.rs:33`) — the latent-panic argument and the explicit-install mitigation are sound.
  The graph today has exactly one provider (rustls 0.23.35 → `ring`, no `aws-lc-rs` package in the lock).
- `client_ca_root` → `RootCertStore::add_parsable_certificates`, so a concatenated multi-certificate PEM
  works. §11.2's overlap mechanism is sound (with CD-M10's caveat).
- `client_auth_optional(true)` → `allow_unauthenticated()` → cert-less client connects and
  `peer_certs()` returns `None`.
- All §9.2 snippet signatures match, and `?` on `tls_config` works because `main` returns
  `Box<dyn std::error::Error>`. The builder ordering (`.layer()` on `Server`, then `add_service`, then
  `serve`) compiles.
- **Bonus non-problem:** tonic's key loader is `PrivateKeyDer::from_pem_reader`, which accepts PKCS#1,
  PKCS#8 and SEC1 — so a cert-manager default (PKCS#1 RSA) key loads without conversion. Worth adding to
  §6.2/§14.
- `serve_with_incoming` exists and `impl Connected for TlsStream<T> where T: Connected` yields the same
  `TlsConnectInfo`, so §9.3's "nothing in §7.2 changes" is correct.
  `impl Connected for DuplexStream` has `ConnectInfo = ()`, so §18's transport note is correct.
- The user `.layer()` really does see the connect info: the layered service sits **inside**
  `ConnectInfoLayer`.
- §10.2's diagnosis is exactly right: the `Channel` is built once at `worker.rs:463-468`, the client is
  cloned per handle at `:900`, and the reconnect loop re-runs `main_thread3` against the same `self`.
  `connect_with_connector` returns `Channel`, so `ImmortalClient<Channel>` and its clones are untouched.
  `connect_with_connector_lazy` exists and the fail-fast warning is correct.
- §16's DNS-SAN row is accurate: a missing SAN really does present as a silent infinite reconnect.
- `cron.rs:187-193`, `IMMORTAL_NAMESPACE` at `server.rs:417`, the `service.rs:129`/`:143` queue keys, the
  bare-`Uuid` running maps, and the `/api/v1/workers` route are all as the document states.

---

# C. Style (`egm-style`, lines 304–715)

**Verdict: changes required.** §9–§12 are mostly clean and technical. From §13 onward the author starts
rating his own work: five sections end on a sentence whose job is to tell the reader which part matters
most. Two of those rankings contradict the document's own tables.

## 🔴 ST-B1 — Line 520: a reassurance that contradicts §16 and §18

> "…re-attaches — **a path that already works and is already tested by every server restart**."

Three compounding problems: "already … already" is literal repetition; "tested by every server restart"
presents production traffic as test coverage, while §18 lists mid-stream expiry as a test that does not
yet exist; and the claim is true only of the reconnect half. The new behaviour is re-dialling *after the
certificate on disk has been replaced*, which is the exact combination §16 row 6 says breaks. A reader
deciding whether §11.3's server-initiated termination is safe reads "already works" and stops.

## 🔴 ST-B2 — Lines 544–548: the Risk column says "none" for the phase that introduces the document's largest stated risk

§16 says "`permissive` left on indefinitely … is the real risk in this plan," and §14 makes `permissive`
the default. Phase 1 is where `permissive` is switched on. The table rates that phase "none." An
unprovable absolute would be a Major on its own; one the same document refutes twelve lines later is a
blocker, because the rollout table is what a reviewer approves against. "none" also rates three
different things across its three cells.

> *Orchestrator verification:* confirmed — phase 0 "none", phase 1 "none; plaintext path untouched",
> phase 4 "none if phase 3 was clean".

## 🟡 Major — style

**ST-M1 — "Phase 1" / "Phase 2" name three different pairs of things inside this range.** Recurrence of
the Stage 7 structural finding, now with more axes. §9.2/§9.3 use phase 1 = built-in config, phase 2 =
owned acceptor; §12 repeats that pairing; §13's table makes phase 2 = *workers redeployed* and the owned
acceptor = phase 5; §11.1 uses the §9 sense; §20 says "before touching rotation, **phase 2**, or the
authorization matrix" with no way to tell which. §12's "a second reason phase 2 is worth doing" is
unreadable without guessing. Fix: retitle the subsections "Built-in `ServerTlsConfig`" and "Owned
acceptor", refer to them by name everywhere, and let numbered phases mean §13's table only.

**ST-M3 — The §10.2 snippet shows one connector, the prose recommends the other, §20 names the first
again.** The code calls `connect_with_connector`; line 474 says `connect_with_connector_lazy` "is the
better choice"; §20 item 5 goes back to the eager one. An implementer following §20 writes the variant
§10.2 argued against. *(Orchestrator verification: confirmed at lines 458, 474, 704.)*

**ST-M4 — Line 475 "behaviour" is the confirmed UK/US recurrence.** Independently verified by the
reviewer: `alerting-system-plan.md` (3×) and `logging-progress-archive-spec.md` (12×) use "behavior";
`mtls-plan.md` lines 71 and 475 are the only "behaviour" in `docs/`.

Remaining majors, each with a concrete replacement in the reviewer's report: **ST-M2** line 471 "the
single most important implementation detail in this plan" and line 705 "not harder than the one-shot
version" (self-ranking); **ST-M5** line 608 "the highest-value alert in this plan" plus "the thing §2.3
describes" (unmeasurable, and a positional reference that breaks when a row is added); **ST-M6** line 597
"in flight", "textbook", "rather than metrics nobody watches" (jargon, asserted consensus, and a jab at
an unnamed party); **ST-M7** line 624 "the second-to-last row is the real risk" and "where this kind of
work tends to stop" (positional reference plus industry folklore); **ST-M8** §16's "Diagnosis" column
governs three different kinds of cell — diagnostic steps, fixes, and one policy wish; **ST-M9** line 615
"most common first-run error" ranks against a population that does not exist, and drifts in wording from
line 154's version of the same claim; **ST-M10** line 536 "Crude, but…" and "Worth it only if there is a
concrete need" (quality judgment, and a gate with no observable trigger); **ST-M11** line 669 the load
test has no pass condition, breaking §18's own pattern where every other bullet ends in a checkable
outcome; **ST-M12** line 370 "survivable", "worth replacing", "unlocks"; **ST-M13** line 577 "fail
loudly" and "the worst outcome"; **ST-M14** "log-only mode" is a third value of a two-valued setting —
§14 defines `permissive | enforce`, §13 says "permissive; identity layer logs only", §20 says "log-only
mode" twice, the second applying it to the claim-binding check, which is a separate decision point.

## 🟢 Nits — style

29 items, including: line 314's "which … which … is what makes … exist"; line 324's ambiguous "both
`main` functions"; line 332's "deep inside"; line 355's "Two things worth knowing"; line 364's
delegation of the keepalive reason to a code comment; line 377's third name for the owned acceptor;
line 379's untagged ASCII fence (recurrence); line 388's hedged inotify claim; line 393's unbacked
"~20-line change"; line 445's "dozens of live handles" where line 439's "every workflow and activity
handle" is stronger; line 507's verbless "Never step 2 before step 1"; line 515's "both cheap"; §12's
bullet labels mixing a timeline with a mechanism; line 554's "the ordering matters" lead-in; lines 587
and 590's unbounded-cardinality labels, which the alerting plan explicitly rules out; line 591's `{role}`
label implying more roles than are exported; line 606's speculation in a column of testable predicates;
line 621's "false sense of security"; lines 629–646's five intensifiers and the §19.8 duplication; line
650's fifth spelling of the service-account role; line 679's "costs nothing now" / "buys" / "mechanical"
(which design M3 holds to be false); line 693's heading, which does not match the sibling's
"Recommended first implementation slice" though all other headings do; line 713's "without rework";
six more mid-sentence bolds; "leaves" as a plural noun reading as a verb; and three surface forms for
the mTLS listener.

**Not flagged:** §9.1's hazard paragraph (317–322) — "the best-written passage in the range"; §9.2's two
API observations; §11.2's three-step CA rotation; §14's configuration table; §18's fixture and transport
bullets; §19's question list; the `/api/v1/workers` exposure sentences.

**The reviewer's cross-range note:** severity concentrates in the sections that *rate* rather than
*specify*, and every one of those sentences is removable without losing a fact. The single
highest-leverage edit in the range is not prose at all — it is fixing "phase" (ST-M1), because four
sections silently disagree about what phase 2 is, and §13's ordering argument is the plan's safety case.
