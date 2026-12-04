# Immortal mTLS Plan

**Status:** superseded in part. Failed review (`reviews/mtls-plan/`); to be replaced by
`worker-plane-transport.md`. Read with `decisions/0001-worker-plane-identity.md`.

> **Void under decision D1 (Cedar, 2026-12-03):** §4's casbin non-goal, §7.1's `subject: String`
> field, and **§8 in its entirety**. Those exist only to make Casbin's `(sub, dom, obj, act)` tuple
> derivable from `model.conf`, which is deleted. Authorization for the worker plane belongs in the
> Cedar schema owned by `auth-plan.md`; this document owns transport only (D4). §2 and §2.3 were
> verified by four reviewers and carry forward unchanged.
>
> **Void under decision D3 (2026-12-03):** this document's `namespace` is the tenancy axis; the
> decided word is **`tenant`**, and `namespace` is reserved for the Kubernetes namespace. The
> replacement must not inherit `namespace` for tenancy. Note §2.3's hole 6 and §14's
> `IMMORTAL_NAMESPACE` row are *correct as written* — they describe the k8s namespace.

**Audience:** maintainers of the Immortal server, the Rust worker SDK, and the deployment
infrastructure that runs both.

## 1. Purpose

Immortal currently has **no transport security and no authentication on any surface**. This plan
adds mutual TLS to the gRPC control plane so that:

1. Worker ↔ server traffic is encrypted and both ends are authenticated.
2. The server learns a **verified** identity for every peer, instead of trusting the identity the
   peer asserts in its first protocol frame.
3. That verified identity becomes the `sub` and `dom` inputs to the authorization model already
   sketched in `model.conf` (deleted), which is written but unused.

mTLS is the prerequisite for authorization. Encryption is the smaller half of the win; the larger
half is that `task_queue` and `namespace` stop being self-asserted strings.

## 2. What exists today

### 2.1 Listeners

| Port | Stack | Transport | Auth |
|---|---|---|---|
| `0.0.0.0:10000` | tonic, `immortal.Immortal` | plaintext h2c | none |
| `0.0.0.0:3001` | axum REST + Socket.IO | plaintext h1 | none |
| `0.0.0.0:6669` | `tokio-console` (opt-in) | plaintext | none |

The gRPC listener is built at [server.rs:1721](../src/server.rs#L1721) with keepalive options and
no TLS. The HTTP listener is bound at [server.rs:1697](../src/server.rs#L1697) with
`CorsLayer::very_permissive()` and `CorsLayer::permissive()` layered on top, and no auth extractor
on any route in [api/v1/mod.rs](../src/api/v1/mod.rs).

`AppState` carries a `pub_key: JwtPublicBytes` loaded from `jwt.pem`
([server.rs:510](../src/server.rs#L510)) that **nothing ever reads**. `EXTERNAL_AUTH_JWK_URIS` is
set in `.env` and referenced nowhere in the source. `model.conf` (deleted) defines a casbin
RBAC-with-domains model over subjects shaped `usr_*`, `sa_*`, `wk_*` — no casbin dependency is in
`Cargo.toml`.

So: the intent to have identity exists in the repo; the mechanism does not.

### 2.2 Clients that dial the gRPC port

| Dialer | Site | URL source |
|---|---|---|
| Rust worker SDK | [worker.rs:463](../immortal-worker-lib/src/models/worker.rs#L463) | `WorkerConfig.url`, from `IMMORTAL_URL` |
| Server's own cron manager | [cron.rs:188](../src/cron.rs#L188) | `IMMORTAL_URL`, default `http://localhost:10000` |
| Example client binary | [client.rs:27](../src/client.rs#L27) | hardcoded `http://localhost:10000` |

The cron manager means **the server is also a client of itself** and needs a client identity of its
own.

### 2.3 The specific holes mTLS closes

These are not hypothetical; they follow directly from the registration flow in
[worker-protocol.md §2–3](worker-protocol.md).

1. **Task-queue impersonation.** `RegisterImmortalWorkerV1.task_queue` is a free-form string
   ([immortal.proto:295](../immortal-lib/proto/immortal.proto#L295)). Any process that can reach
   port 10000 can register as a worker for `builder.postgres`, receive its dispatched activities,
   and read their inputs. Dispatch matches on that string alone.
2. **Work theft via re-attach.** The re-attach flow (worker-protocol.md §3.2) lets a registering
   worker claim `running_workflows` / `running_activities`. An attacker claims in-flight work and
   the server hands over ownership.
3. **Forged completions.** `CompletedActivity` / `CompletedWorkflow` / `CompletedCall` are unary
   RPCs with no ownership check against the registered worker set. Anyone can complete anyone's
   activity with an arbitrary result, including a forged `Failed` result that drives retry
   behaviour.
4. **Unauthenticated workflow start.** `StartWorkflow` / `ExecuteWorkflow` / `Call` / `Notify` are
   open RPC, so reaching the port is equivalent to arbitrary code execution on any worker pool.
5. **Plaintext payloads.** Workflow and activity inputs, outputs, and all worker log events
   (`LogEvent`, which carries application log messages and metadata) traverse the network in the
   clear.
6. **No namespace at all.** `namespace` does not appear in `immortal.proto`. `WorkerConfig.namespace`
   is set by the SDK and never transmitted. `IMMORTAL_NAMESPACE` is a server-wide env var used only
   to stamp archived log envelopes ([server.rs:417](../src/server.rs#L417)). The queue maps in
   [service.rs:129](../src/service.rs#L129) and [service.rs:143](../src/service.rs#L143) are keyed
   by task queue alone, so two tenants sharing a queue name share a queue.

Items 1–3 are the reason to do this work. The certificate is the only place where `task_queue` and
`namespace` can be made non-forgeable without inventing a token system first.

## 3. Goals

- Encrypt and mutually authenticate all `immortal.Immortal` gRPC traffic.
- Derive a verified `Peer` identity from the client certificate and attach it to every request.
- Reject any registration, completion, or dispatch request whose protocol-level claims contradict
  the certificate.
- Introduce verified `namespace` as a first-class field, carried by the certificate rather than the
  wire protocol.
- Support certificate rotation without dropping the long-lived `RegisterWorker` streams more often
  than the rotation period requires, and without a server restart.
- Support CA rotation (overlapping trust) so the CA can be replaced without a flag day.
- Roll out incrementally: a plaintext and an mTLS listener coexist until every worker has moved.
- Keep the authorization decision in one place, shaped so casbin can back it later without
  re-plumbing call sites.
- Fail closed once enforcement is on, and make every handshake rejection observable.

## 4. Non-goals for the first version

- **TLS on the HTTP/Socket.IO port (3001).** Browsers cannot present client certificates usefully,
  and the UI needs a human identity, not a machine one. That port needs ingress-terminated TLS plus
  the JWT/JWK machinery already half-present (`jwt.pem`, `EXTERNAL_AUTH_JWK_URIS`). It is a separate
  plan; see §17.
- **Casbin.** Phase 1 ships a hand-written method/role matrix (§8). It must be shaped so the
  `(sub, dom, obj, act)` tuple from `model.conf` (deleted) is derivable, but the policy
  engine itself is deferred.
- **Full multi-tenancy.** The certificate will carry a verified namespace, and the server will
  reject cross-namespace claims, but re-keying the queue maps and Redis history by namespace is
  separate, larger work.
- **Redis TLS.** The pool is built from a `redis://` URL
  ([server.rs:1568](../src/server.rs#L1568)). Worth doing, unrelated to this plan.
- **CRL / OCSP.** tonic does not expose rustls' CRL support (§12). Revocation is handled by short
  certificate lifetimes.
- **SPIFFE/SPIRE.** The SAN scheme borrows SPIFFE's URI shape so a future migration is mechanical,
  but running a SPIRE deployment is not proposed.
- **Encrypting the `tokio-console` port.** It is opt-in and should not be exposed; document that.

## 5. Design principles

1. **The certificate is the identity.** Protocol fields that duplicate it (`task_queue`) are
   validated against it, never trusted over it.
2. **One extraction point.** Certificate parsing happens exactly once per request, in a tower
   layer. Handlers read a typed `Peer` from request extensions and never touch certificates.
3. **Fail closed, after a permissive phase.** Enforcement is a config flag so a rollout can observe
   before it blocks, but the end state rejects unauthenticated peers at the TLS layer.
4. **Rotation is normal operation, not an incident.** Both ends reload material from disk without a
   restart. A worker that holds a stream for weeks must survive a 24-hour certificate.
5. **Trust overlaps during rotation.** The server trusts a PEM *bundle* of CAs, not a single CA, so
   old and new CAs are valid simultaneously.
6. **No new crypto backend.** The dependency graph already contains rustls 0.23 + ring via
   `kube-client`/`hyper-rustls`. Use `tonic/tls-ring` and keep exactly one provider (§9.1).
7. **Every rejection is attributable.** A handshake or authorization failure logs the peer address,
   certificate serial, fingerprint, and the reason — enough to identify the misconfigured workload
   without a packet capture.

## 6. PKI and trust domain

### 6.1 Topology

One CA per Immortal deployment (per cluster, per environment). The CA signs two kinds of leaf:

```
immortal-ca (root, or intermediate under an existing org root)
├── server leaf   — serverAuth + clientAuth EKU   (the server; clientAuth for its own self-dial)
└── peer leaves   — clientAuth EKU                (workers, service accounts)
```

The server leaf needs **both** EKUs: `serverAuth` to terminate worker connections, `clientAuth`
because the cron manager dials the gRPC port as a client ([cron.rs:188](../src/cron.rs#L188)).
rustls' `WebPkiClientVerifier` requires `clientAuth` on client leaves and will reject a
`serverAuth`-only certificate — that is the single most common first-run failure.

### 6.2 Issuance

**Recommendation: cert-manager.** Immortal already runs on Kubernetes (it holds a `kube::Client` and
reconciles cron resources through the API), so cert-manager is the lowest-friction option: a
`Certificate` resource per workload, rotation handled by the controller, material delivered as a
projected secret volume. A dedicated `Issuer` of kind CA backed by an `immortal-ca` secret, scoped
to the Immortal namespace.

Alternatives considered:

| Option | Why not first |
|---|---|
| SPIRE | Correct long-term answer for workload attestation and the natural home for the SAN scheme below, but it is an operational system of its own. Adopt once mTLS is proven. |
| Vault PKI | Good if Vault is already run. Adds a runtime dependency on the issuance path. |
| Manual `openssl`/`rcgen` | Fine for development fixtures and for non-Kubernetes workers. Not for production rotation. |
| Service mesh (Linkerd/Istio) sidecars | Gets encryption for free but leaves the server with no in-process identity — the authorization half of this plan becomes impossible without reading mesh-specific headers. Explicitly rejected: the point is the `Peer`, not the tunnel. |

Workers that run outside the cluster need certificates issued some other way; their lifetime should
be measured in days, not years, and they should use the `sa_` subject form.

### 6.3 Leaf contents

Identity lives in a **URI SAN**, SPIFFE-shaped. CN is ignored entirely — it is deprecated for
identity, unstructured, and length-limited.

| Role | URI SAN | Also required |
|---|---|---|
| Worker | `spiffe://<trust-domain>/ns/<namespace>/worker/<task-queue>` | `clientAuth` EKU |
| Service account (workflow starter) | `spiffe://<trust-domain>/ns/<namespace>/sa/<name>` | `clientAuth` EKU |
| Server | `spiffe://<trust-domain>/ns/<namespace>/server` | `serverAuth` + `clientAuth` EKU; DNS SANs for every name clients dial |

Rules:

- `<trust-domain>` must equal the configured `IMMORTAL_TRUST_DOMAIN` or the peer is rejected. This
  prevents a certificate from a different Immortal deployment, signed by a CA that was added to the
  bundle during a migration, from being accepted.
- Exactly one Immortal URI SAN. Multiple means ambiguous identity: reject.
- A task queue name containing `/` cannot be encoded; reject such names at registration (they are
  already a bad idea, since the task queue is a Redis key component).
- The server's DNS SANs must cover the dialed name. Note `IMMORTAL_URL` defaults to
  `http://localhost:10000`, so the server leaf needs `localhost` as a DNS SAN for the self-dial, or
  the self-dial must be reconfigured to the Service DNS name. Prefer the latter and keep `localhost`
  out of production certificates.

### 6.4 Lifetimes

| Material | Lifetime | Rotate at |
|---|---|---|
| CA | 5 years | manual, with overlap (§11.2) |
| Server leaf | 90 days | ⅔ of lifetime (cert-manager default) |
| Worker / SA leaf, in cluster | 24 hours | ⅔ of lifetime |
| Worker leaf, outside cluster | 7 days | operator-driven |

Short leaf lifetimes are what replaces revocation (§12). 24 hours is only viable because of the
rotation design in §11 — do not shorten leaf lifetimes before that lands.

## 7. Verified identity

### 7.1 Types

A new `src/identity/mod.rs` (server) owns the model:

```rust
pub enum Principal {
    Worker  { namespace: String, task_queue: String },
    Service { namespace: String, name: String },
    Server  { namespace: String },
}

pub struct Peer {
    pub principal: Principal,
    /// casbin `sub`: "wk_<ns>_<task_queue>" | "sa_<ns>_<name>" | "srv_<ns>"
    pub subject: String,
    /// casbin `dom`
    pub namespace: String,
    pub serial: String,
    /// blake3 of the leaf DER, truncated — `blake3` is already a dependency
    pub fingerprint: String,
    pub not_after: DateTime<Utc>,
}
```

The `subject` / `namespace` prefixes line up with `model.conf` (deleted)'s `usr_*`, `sa_*`,
`wk_*` convention so the eventual casbin request is `(peer.subject, peer.namespace, obj, act)` with
nothing to recompute. `usr_*` stays reserved for the human identities that arrive with the HTTP-port
plan.

### 7.2 Extraction

A tower layer on the gRPC stack, not an interceptor on each method:

1. Read `TlsConnectInfo<TcpConnectInfo>` from request extensions and call `peer_certs()`. This is
   available because tonic's TLS features imply `tls-connect-info`
   (`Request::peer_certs()`, tonic 0.14).
2. Take the leaf (index 0), parse with `x509-parser` (pure Rust, no OpenSSL bindings; 0.17 is the
   current release), extract URI SANs and `notAfter`.
3. Match the URI against the §6.3 grammar, check the trust domain, build `Peer`.
4. Insert `Peer` into request extensions. On failure, return `Status::unauthenticated` with a
   stable reason code and log the serial, fingerprint, and peer address.

Note on streams: `RegisterWorker` is a bidirectional stream, so the `Peer` is captured once at
stream open and is **not** re-checked as frames arrive. A certificate that expires mid-stream does
not terminate the stream — see §11.3.

### 7.3 Binding protocol claims to the certificate

This is where the holes in §2.3 actually close.

| Claim | Check |
|---|---|
| `RegisterImmortalWorkerV1.task_queue` | Must equal the certificate's task queue. Mismatch ⇒ `PermissionDenied`. Closes hole 1. |
| `running_workflows` / `running_activities` re-attach claims | Each claimed item must currently be owned by a worker whose `Peer.subject` equals this peer's, i.e. same namespace and task queue. Closes hole 2. |
| `CompletedActivity` / `CompletedWorkflow` / `CompletedCall` | The identified run must be present in `running_activities` / `running_workflows` and owned by a worker instance whose subject matches. Closes hole 3. |
| `instance_id` | Still a self-asserted UUID, and still subject to the reclaim race in worker-protocol.md §2. mTLS narrows the blast radius to one subject but does not fix that race; out of scope. |
| `namespace` | Taken from the certificate only. Not added to the proto. |

The completion check is the one that touches real server logic — the maps at
[service.rs:129](../src/service.rs#L129) and the running-work maps in `ImmortalService` already
record the owning worker UUID, so the check is a lookup, not new bookkeeping. It should be written
to **log and allow** under `IMMORTAL_MTLS_MODE=permissive` and deny under `enforce`, because a
mismatch here would silently break a live deployment during the migration window.

## 8. Authorization matrix

Phase 1 is a static table, evaluated after `Peer` extraction.

| RPC | Worker | Service account | Server | Notes |
|---|---|---|---|---|
| `RegisterWorker` | ✅ | ❌ | ❌ | task queue must match cert |
| `StartActivity` | ✅ | ✅ | ✅ | target queue is a *grant* (`obj = queue:<tq>`), not identity |
| `CompletedActivity` | ✅ | ❌ | ❌ | ownership check |
| `CompletedWorkflow` | ✅ | ❌ | ❌ | ownership check |
| `CompletedCall` | ✅ | ❌ | ❌ | ownership check |
| `StartWorkflow` | ✅ | ✅ | ✅ | workers start child workflows |
| `ExecuteWorkflow` | ✅ | ✅ | ✅ | |
| `Call` / `CallAsync` | ✅ | ✅ | ✅ | |
| `Notify` | ✅ | ✅ | ✅ | |
| `Sleep` | ✅ | ✅ | ✅ | stub; worker-protocol.md §12 |

Workers need the client-facing RPCs because workflow code calls activities and child workflows
through the same `ImmortalClient`. The useful restriction for a worker is therefore not *which*
RPCs but *which queues* it may dispatch to — and that is a policy question, which is exactly why
the matrix should emit `(sub, dom, obj, act)` and leave the decision replaceable.

Default for phase 1: any authenticated peer in namespace `N` may dispatch to any queue in namespace
`N`. Cross-namespace dispatch is denied. Tightening per-queue grants waits for casbin.

## 9. Server implementation

### 9.1 Dependencies and the crypto provider

```toml
tonic = { version = "0.14.2", features = ["zstd", "tls-ring"] }
x509-parser = "0.17"
arc-swap = "1.9"
```

`tls-ring` enables `_tls-any`, which enables `tls-connect-info`, which is what makes
`peer_certs()` exist. `tls-aws-lc` is the alternative and **must not** also be enabled.

The hazard: tonic builds its rustls config with `ServerConfig::builder()`
(tonic 0.14 `transport/server/service/tls.rs`), the no-provider overload, which resolves through
`CryptoProvider::get_default_or_install_from_crate_features()`. That **panics at runtime** if
rustls has both backend features enabled or neither. The graph currently has exactly one
(`ring`, via `kube-client` → `hyper-rustls`), so it works today and would break the first time any
dependency pulls `aws-lc-rs`.

Mitigation, as the first statement in both `main` functions:

```rust
rustls::crypto::ring::default_provider()
    .install_default()
    .expect("rustls crypto provider already installed");
```

Installing explicitly turns a latent panic deep inside the first handshake into a deterministic
startup failure, and pins the choice. Add a `cargo tree -i aws-lc-rs` check to CI.

### 9.2 Phase 1: tonic's built-in config

```rust
let tls = ServerTlsConfig::new()
    .identity(Identity::from_pem(&server_cert_pem, &server_key_pem))
    .client_ca_root(Certificate::from_pem(&ca_bundle_pem))  // bundle: see below
    .client_auth_optional(mode == Mode::Permissive)
    .timeout(Duration::from_secs(10));                      // slowloris guard

Server::builder()
    .tls_config(tls)?
    .http2_keepalive_interval(Some(Duration::from_secs(20)))
    .http2_keepalive_timeout(Some(Duration::from_secs(10)))
    .tcp_keepalive(Some(Duration::from_secs(20)))
    .layer(IdentityLayer::new(trust_domain, mode))
    .add_service(svc)
    .serve(mtls_addr)
    .await?;
```

Two things worth knowing about this API:

- `client_ca_root` takes a single `Certificate`, but internally calls
  `RootCertStore::add_parsable_certificates`, so **a concatenated multi-certificate PEM works**.
  That is the mechanism for CA overlap in §11.2.
- `client_auth_optional(true)` builds the verifier with `allow_unauthenticated()`, so a
  certificate-less client connects and `peer_certs()` returns `None`. That is the permissive mode:
  the layer logs the anonymous connection and lets it through.

Keep the keepalive settings exactly as they are. The comment at
[server.rs:1722](../src/server.rs#L1722) explains why they exist, and TLS does not change the
half-open-connection problem.

### 9.3 Phase 2: own the acceptor

Phase 1 cannot reload the server's own certificate — `tls_config` builds one `ServerConfig` at
startup. With 90-day server leaves that is survivable via pod restart; it is still worth replacing,
and the same change unlocks CRLs and custom verification.

tonic supports it: `Server::serve_with_incoming(incoming)` accepts a stream of IO, and tonic
implements `Connected for tokio_rustls::server::TlsStream<T> where T: Connected`, producing exactly
the same `TlsConnectInfo` — so `peer_certs()` keeps working with a hand-rolled acceptor and nothing
in §7.2 changes.

```
TcpListener
  → accept loop
  → TlsAcceptor::from(config.load_full())   // ArcSwap<ServerConfig>, hot-swapped
  → tokio_rustls::server::TlsStream
  → Server::builder().serve_with_incoming(...)
```

A reload task watches the certificate directory (inotify, or a 60-second poll — a projected secret
volume updates in place and inotify on Kubernetes secret mounts is unreliable enough to warrant the
poll as a backstop), rebuilds the `ServerConfig`, and stores it. Existing connections keep the old
config; new handshakes get the new one. A failed rebuild logs and keeps the previous config — a
malformed secret must never take the listener down.

Do phase 1 first. It is a ~20-line change that proves the PKI, the SAN scheme, the layer, and the
rollout mechanics. Phase 2 is a contained swap afterwards.

### 9.4 Dual listener

Both listeners run the same `ImmortalServer` service during migration:

| Env | Default | Meaning |
|---|---|---|
| `IMMORTAL_GRPC_ADDR` | `0.0.0.0:10000` | plaintext; set empty to disable |
| `IMMORTAL_GRPC_TLS_ADDR` | *(unset)* | mTLS listener; unset disables TLS entirely |

Needed because the `RegisterWorker` streams are long-lived and worker deployments roll
independently of the server. A single listener that flips to requiring TLS breaks every worker at
once.

The plaintext listener must synthesize an `anonymous` `Peer` so handler code has exactly one code
path, and must log a rate-limited warning naming the peer address so operators can find
not-yet-migrated workers.

## 10. Client implementation

### 10.1 Worker SDK

`immortal-worker-lib` must declare the TLS feature itself — downstream worker crates build it
independently, and feature unification inside this repo's build does not help them:

```toml
tonic = { version = "0.14", features = ["tls-ring"] }
```

`WorkerConfig` gains optional fields, all `None` by default so existing workers compile unchanged:

| Field | Env fallback | Meaning |
|---|---|---|
| `tls_ca_path` | `IMMORTAL_TLS_CA` | CA bundle to verify the server |
| `tls_cert_path` | `IMMORTAL_TLS_CERT` | client leaf |
| `tls_key_path` | `IMMORTAL_TLS_KEY` | client key |
| `tls_domain` | `IMMORTAL_TLS_DOMAIN` | override the verified server name |

An `https://` URL with no certificate paths is a configuration error, not a fallback to server-only
TLS — fail at `Worker::new`.

### 10.2 The rotation problem on the client

[worker.rs:463](../immortal-worker-lib/src/models/worker.rs#L463) builds the `Channel` **once** in
`Worker::new`, and `self.client` is cloned into every workflow and activity handle. The reconnect
loop at [worker.rs:885](../immortal-worker-lib/src/models/worker.rs#L885) re-runs `main_thread3`
against that same `Channel`, relying on tonic's internal lazy reconnect.

Consequence: a `ClientTlsConfig` set at construction is **frozen for the process lifetime**. With a
24-hour certificate, a worker that runs for a week presents an expired certificate on its next
reconnect and never recovers. Rebuilding the `Channel` is not a fix, because it is cloned into
dozens of live handles.

Solution — dial through a connector that reloads from disk on every connect:

```rust
let endpoint = Endpoint::from_shared(config.url.clone())?
    .http2_keep_alive_interval(Duration::from_secs(20))
    .keep_alive_timeout(Duration::from_secs(10))
    .keep_alive_while_idle(true)
    .tcp_keepalive(Some(Duration::from_secs(20)));

let channel = endpoint
    .connect_with_connector(tower::service_fn(move |uri: Uri| {
        let paths = paths.clone();
        async move {
            // read cert/key/CA from disk HERE, per dial
            let connector = build_tls_connector(&paths)?;
            // TCP connect, then TLS handshake
        }
    }))
    .await?;
```

`Channel`'s type does not change, so `self.client: ImmortalClient<Channel>` and every clone of it
are untouched. Each reconnect picks up whatever is on disk. This is the single most important
implementation detail in this plan — without it, short-lived certificates and long-lived workers
are mutually exclusive.

`connect_with_connector_lazy` is the better choice for startup resilience (no failure if the server
is down at boot), but note it changes current behaviour: `Worker::new` presently fails fast on an
unreachable server, and some deployments may depend on that.

### 10.3 Server self-dial and example client

The cron manager at [cron.rs:188](../src/cron.rs#L188) uses `Client::connect(IMMORTAL_URL)` and
`.unwrap()`. It gets the server's own leaf as a client identity and the `srv_<ns>` subject. The
`localhost` default must become the Service DNS name so the server leaf does not need a `localhost`
SAN. The `.unwrap()` should go at the same time — a certificate problem there currently panics a
reconcile loop.

[client.rs](../src/client.rs) is an example binary (commented out of `Cargo.toml`); update it to
read the same env vars so it stays a usable reference.

## 11. Rotation

### 11.1 Leaf rotation

- **Server:** phase 1 requires a pod restart; phase 2 hot-swaps (§9.3).
- **Client:** per-dial reload (§10.2) means rotation is picked up at the next reconnect, with no
  restart.

### 11.2 CA rotation

Overlapping trust, using the bundle property from §9.2:

1. Add the new CA's certificate to every trust bundle — server's `client_ca_root`, every client's
   CA file — while leaves are still issued by the old CA. Wait for propagation.
2. Switch issuance to the new CA. Leaves roll over naturally within one leaf lifetime (24 hours for
   in-cluster workers).
3. Remove the old CA from the bundles.

Each step is independently reversible. Never step 2 before step 1 completes everywhere.

### 11.3 Expiry mid-stream

A `RegisterWorker` stream can outlive the certificate that opened it: rustls does not re-verify, and
§7.2 captures the `Peer` once. For a 24-hour leaf and a week-long worker, the stream is
authenticated by a certificate that expired days ago.

Two mitigations, both cheap:

- **Server:** record `Peer.not_after`. A configurable `IMMORTAL_MTLS_MAX_STREAM_AGE` (default:
  terminate at `not_after`) closes the stream when the authenticating certificate expires. The
  worker's existing reconnect loop re-dials within a second, reloads the certificate from disk, and
  re-attaches — a path that already works and is already tested by every server restart.
- **Client:** proactively recycle the stream at ⅔ of the certificate's remaining validity, so the
  reconnect happens on the worker's schedule instead of as a server-initiated error.

Expose stream age and the authenticating certificate's `not_after` on the `/api/v1/workers`
endpoint — an operator needs to see which workers are running on stale credentials.

## 12. Revocation

tonic's `ServerTlsConfig` does not expose rustls' CRL support — `WebPkiClientVerifier::builder` is
called without `with_crls` and the builder is not reachable from outside the crate. So:

- **Phase 1:** no revocation. 24-hour leaves bound the exposure. Emergency response is CA rotation
  (§11.2), compressed and accepted as disruptive.
- **Phase 2:** the owned acceptor (§9.3) builds `WebPkiClientVerifier` directly, so `with_crls` and
  a periodically-reloaded CRL become available. This is a second reason phase 2 is worth doing.
- **Application-level denylist:** a Redis set of revoked certificate serials, checked in the
  identity layer. Crude, but it works in phase 1, needs no PKI changes, and revokes within seconds
  rather than within a leaf lifetime. Worth it only if there is a concrete need.

## 13. Rollout

| Phase | Server | Workers | Risk |
|---|---|---|---|
| 0 | CA + issuance stood up; no code changes | — | none |
| 1 | mTLS listener added alongside plaintext; `permissive`; identity layer logs only | — | none; plaintext path untouched |
| 2 | — | Workers redeployed with certificates, pointed at the TLS port, one pool at a time | per-pool; rollback is the old `IMMORTAL_URL` |
| 3 | `enforce`: identity layer denies; `client_auth_optional(false)`; claim-binding checks deny | — | Any missed worker fails. §15 metrics must show zero plaintext connections first. |
| 4 | Plaintext listener removed | — | none if phase 3 was clean |
| 5 | Owned acceptor, hot reload, leaf lifetimes shortened to 24h | Per-dial reload must already be deployed | Shortening leaves before §10.2 ships breaks long-running workers |

Gate between 2 and 3: `immortal_grpc_plaintext_connections_total` flat at zero for a full worker
deployment cycle, and every entry in `/api/v1/workers` showing a verified subject.

Do not shorten certificate lifetimes until phase 5. The ordering matters: §10.2 (per-dial reload)
must be in the field before 24-hour leaves, or workers that happen to hold a stream across an
expiry will fail to reconnect and their in-flight work will orphan.

## 14. Configuration

| Variable | Default | Applies to | Meaning |
|---|---|---|---|
| `IMMORTAL_GRPC_ADDR` | `0.0.0.0:10000` | server | plaintext listener; empty disables |
| `IMMORTAL_GRPC_TLS_ADDR` | unset | server | mTLS listener; unset disables TLS |
| `IMMORTAL_MTLS_MODE` | `permissive` | server | `permissive` \| `enforce` |
| `IMMORTAL_TRUST_DOMAIN` | required when TLS on | both | SPIFFE trust domain; mismatch ⇒ reject |
| `IMMORTAL_TLS_CERT` | — | both | leaf PEM path |
| `IMMORTAL_TLS_KEY` | — | both | key PEM path |
| `IMMORTAL_TLS_CA` | — | both | CA bundle PEM path (concatenated for overlap) |
| `IMMORTAL_TLS_DOMAIN` | from URL | client | override verified server name |
| `IMMORTAL_TLS_HANDSHAKE_TIMEOUT` | `10s` | server | slowloris guard |
| `IMMORTAL_TLS_RELOAD_INTERVAL` | `60s` | server (phase 2) | certificate reload poll |
| `IMMORTAL_MTLS_MAX_STREAM_AGE` | cert `notAfter` | server | stream expiry policy |

`IMMORTAL_NAMESPACE` keeps its current meaning (the server's own namespace, used for log archive
envelopes and for the server's `srv_<ns>` subject). Peer namespaces come from certificates only.

Validate all of it at startup and fail loudly: TLS enabled with an unreadable key, a leaf whose URI
SAN does not parse, a server leaf missing `clientAuth` while the self-dial is configured, `enforce`
with no CA bundle. A misconfigured TLS listener that silently accepts nothing is the worst outcome.

## 15. Observability

Counters and gauges, exported alongside the existing metrics stream:

- `immortal_grpc_tls_handshake_failures_total{reason}` — `unknown_ca`, `expired`, `no_client_cert`,
  `bad_eku`, `timeout`
- `immortal_grpc_plaintext_connections_total{peer}` — the phase-3 gate
- `immortal_grpc_identity_rejections_total{reason}` — `no_san`, `bad_trust_domain`, `multiple_sans`,
  `claim_mismatch`
- `immortal_grpc_authz_denials_total{method,subject}`
- `immortal_tls_cert_not_after_seconds{role}` — server leaf expiry, for alerting
- `immortal_tls_cert_reload_total{result}` — phase 2

Log, at `warn`, every handshake and identity rejection with peer address, serial, blake3
fingerprint, and reason. Never log private key material or full certificate bytes.

**Alerting integration.** [alerting-system-plan.md](alerting-system-plan.md) is in flight and
`src/alerting/` exists. Certificate expiry and handshake-failure spikes are textbook durable
operator conditions and should become `AlertEvent` producers rather than metrics nobody watches:

| Event | Condition |
|---|---|
| `tls_cert_expiring` | server leaf `notAfter` within 14 days |
| `tls_handshake_failures` | rate above threshold over 5 minutes |
| `grpc_plaintext_connection` | any, once in `enforce` |
| `worker_claim_mismatch` | a registration or completion contradicted its certificate — likely an attack or a serious misconfiguration |

The last one is the highest-value alert in this plan. It fires exactly when someone is doing the
thing §2.3 describes.

## 16. Failure modes

| Failure | Symptom | Diagnosis |
|---|---|---|
| Client leaf lacks `clientAuth` EKU | handshake rejected, opaque alert | most common first-run error; check the EKU before anything else |
| Both rustls backends in the graph | panic on first handshake, or at startup with §9.1's explicit install | `cargo tree -i aws-lc-rs` |
| Server leaf missing the dialed DNS SAN | `UNAVAILABLE` / transport error, looks like the server is down | worker SDK classifies transport errors as retryable ([worker.rs:1351](../immortal-worker-lib/src/models/worker.rs#L1351)), so this presents as an infinite silent reconnect loop, not an error. Needs its own log line. |
| CA rotated out of order (step 2 before 1) | mass handshake failure | §11.2 ordering |
| Leaf expires mid-stream, no §11.3 handling | worker appears registered but is authenticated by an expired certificate | expose `not_after` on `/api/v1/workers` |
| Leaf shortened to 24h before §10.2 ships | workers fail to reconnect after ~24h uptime; in-flight work orphans | phase ordering in §13 |
| `permissive` left on indefinitely | mTLS deployed, nothing enforced, false sense of security | the phase-3 gate exists to prevent this; put a deadline on it |
| Secret volume updated with a malformed PEM | phase 2 reload fails | keep the previous config, alert, never drop the listener |

The second-to-last row is the real risk in this plan. Permissive mode is necessary for a safe
rollout and is also where this kind of work tends to stop.

## 17. The HTTP and Socket.IO port

Out of scope, stated explicitly because it is the larger hole.

Port 3001 serves every administrative route in [api/v1/mod.rs](../src/api/v1/mod.rs) — kill a
workflow, delete history, download log blobs, read every workflow's inputs and outputs — with
`CorsLayer::very_permissive()` and no authentication of any kind. mTLS does not fix it: the consumer
is a browser, and the identity needed is a human (`usr_*`), not a workload.

That port needs, separately:

1. Ingress-terminated TLS (one-way), which is likely already true in production.
2. JWT verification using the `jwt.pem` / `EXTERNAL_AUTH_JWK_URIS` machinery that is already
   configured and unused, producing a `usr_*` subject.
3. A real CORS policy.
4. Optional client certificates for machine callers, reusing the `sa_*` identity from this plan.

Until then the deployment boundary is the only control — the same question
[alerting-system-plan.md §16](alerting-system-plan.md) asks. Until item 2 exists, port 3001 must not
be reachable from outside the cluster. Worth confirming that it currently isn't.

## 18. Testing

- **Fixtures.** Generate a CA and leaves with `rcgen` in a `tests/` helper: valid worker, valid SA,
  valid server, wrong trust domain, no URI SAN, two URI SANs, `serverAuth`-only EKU, expired,
  signed by an unknown CA. Not checked-in PEM files — they expire and then CI fails on a date.
- **Transport note.** `impl Connected for DuplexStream` has `ConnectInfo = ()`, so in-process
  duplex transports carry **no** TLS connect info and `peer_certs()` returns `None`. Integration
  tests must use a real `TcpListener` on loopback.
- **Unit:** URI SAN parsing against the §6.3 grammar, every fixture, including the malformed ones.
- **Handshake:** each bad fixture is rejected; each good one yields the expected `Peer`.
- **Binding:** register with a task queue that contradicts the certificate ⇒ `PermissionDenied`;
  re-attach claiming another subject's work ⇒ denied; complete another worker's activity ⇒ denied.
  Each of these is a regression test for a hole in §2.3.
- **Mode:** `permissive` admits a certificate-less client with an anonymous `Peer` and logs it;
  `enforce` rejects at handshake.
- **Rotation:** replace the leaf on disk, force a reconnect, assert the worker re-registers with the
  new serial without a restart. Replace the server's material, assert new handshakes use it and
  existing connections survive.
- **CA overlap:** a two-CA bundle accepts leaves from both.
- **Expiry mid-stream:** with a paused Tokio clock, a stream past `not_after` is closed and the
  worker re-attaches with its in-flight work intact.
- **Load:** handshake cost on mass worker reconnect (a server restart reconnects every worker at
  once, so this is a routine event, not a stress case). Confirm the handshake timeout and any
  accept-loop concurrency limit hold up.

## 19. Decisions to confirm before implementation

1. **Issuance:** cert-manager, as recommended? If workers run outside Kubernetes, how do they get
   leaves, and what lifetime is operationally realistic for them?
2. **Trust domain naming:** one CA and trust domain per cluster, per environment, or per
   deployment? This decides whether a staging worker can connect to production (it must not).
3. **SAN scheme:** SPIFFE URI SAN as proposed, or a simpler scheme? SPIFFE costs nothing now and
   buys a mechanical SPIRE migration later.
4. **Namespace:** should the certificate's namespace start gating the queue maps in
   [service.rs:129](../src/service.rs#L129) immediately, or only be recorded and enforced in
   claim-binding until the maps are re-keyed? Recording first is lower risk; gating first is the
   actual isolation.
5. **Phase 2 timing:** server certificate hot reload now, or accept restart-on-rotation for 90-day
   leaves and revisit? Phase 2 is also the only route to CRLs.
6. **Revocation:** are short leaves sufficient, or is a serial denylist needed in phase 1?
7. **Enforcement deadline:** what date does `permissive` end? Without one, §16's second-to-last row
   is the outcome.
8. **Port 3001:** is it currently reachable from outside the cluster? If so, that is more urgent
   than this plan.

## 20. Recommended first slice

Prove the whole path end to end with one worker, before touching rotation, phase 2, or the
authorization matrix:

1. `rcgen` test helper producing a CA, a server leaf, and one worker leaf with the §6.3 URI SAN.
2. `src/identity/mod.rs`: `Peer`, `Principal`, URI SAN parsing, unit-tested against good and bad
   fixtures.
3. Explicit `rustls::crypto::ring` provider install in both `main`s (§9.1).
4. Second gRPC listener on `IMMORTAL_GRPC_TLS_ADDR` with `ServerTlsConfig`, `client_auth_optional(true)`,
   plus the identity layer in log-only mode. Plaintext listener untouched.
5. Worker SDK: optional TLS config, dialing through `connect_with_connector` with per-dial reload
   (§10.2) from the start — it is not harder than the one-shot version and it is the piece that
   everything else depends on.
6. One claim-binding check, `RegisterWorker`'s task queue against the certificate, in log-only mode.
7. An integration test over loopback TCP: real worker, real certificates, assert the registration
   succeeds with the expected `Peer` and that a certificate claiming the wrong task queue is logged
   as a mismatch.

That slice exercises the PKI, the SAN grammar, the identity layer, the dual listener, the client
connector, and one binding check, while remaining non-breaking in production throughout. Rotation
(§11), the full matrix (§8), the owned acceptor (§9.3), and enforcement (§13 phase 3) each build on
it without rework.
