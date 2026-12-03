# Stage 5 — Initial Zoom Out Review

**Target:** `docs/auth-authz-plan.md` (1032 lines, full file)
**Reviewer:** `egm-zoom-out` (Goldfish, zero-context)
**Standard:** `resources/document_standards/zoom-out-standard.md`
**Verdict:** does not pass

Passes §0 Context Sufficiency (clear objective, disciplined Non-goals). Fails §1 Project Alignment,
§2 Simplicity/YAGNI, §3 Altitude, §4 Leverage Existing.

Core objection: a ~1000-line, 8-dependency, 2-module-tree, 4-verifier, policy-language-introducing
design for a service with no authentication at all — reached without noticing that the repository
already contains a recorded decision to use a different policy engine.

## Orchestrator verification note

The reviewer's factual claims were spot-checked against the live tree after hand-back. **All claims
checked were correct.** Two were things the orchestrator's own exploration had missed:

- `model.conf` exists at the repository root (910 bytes, dated 2026-01-15). The orchestrator's
  opening `find` was filtered to `*.rs` and never saw it.
- `docs/mtls-plan.md` exists (39 KB, written 10:09 today, 14 minutes before `auth-authz-plan.md`).
  The orchestrator's `ls docs/` ran before that file landed and its session-start git snapshot
  predates it.

Verified directly: `model.conf` content as quoted; `README.md:217` = `[ ] Security (Casbin)`;
`README.md:122-125` documents generating `jwt.pem` "for security"; `README.md:27` states the ~10MiB
lightweight goal; `EXTERNAL_AUTH_JWK_URIS` is present in `.env`; `io.ns("/api", on_connect)` at
`src/server.rs:1681`; `mod middleware` appears nowhere in the crate; `start_workflow_internal`
returns `Result<String, Status>`; `arc-swap 1.7.1`, `async-trait 0.1.89`, `ipnet 2.11.0`,
`reqwest 0.12.24` and `subtle 2.6.1` are **already in `Cargo.lock`**; `FetchLogs` has three
variants; the fan-out task is spawned on a 0→1 refcount transition with a locally-created
`CancellationToken` that is never signalled.

## Blockers

### B1. A policy-engine decision already exists in the repo, and the plan neither reuses nor refutes it

**Scope:** §10.1, §20, §5

`model.conf` is a complete Casbin RBAC-with-domains model already written against this exact domain:

```
r = sub, dom, obj, act      # sub = usr_*, sa_*, wk_*;  dom = tenant/namespace
                            # obj = "workflow:wf_123", "queue:high", "run:run_789"
m = g(r.sub, p.sub, r.dom) && (p.dom == r.dom || p.dom == "*")
    && keyMatch2(r.obj, p.obj) && regexMatch(r.act, p.act)
```

`README.md:217` lists `[ ] Security (Casbin)`. `docs/mtls-plan.md` is built around it: §7.1 defines
`Peer.subject` as "casbin `sub`" and `Peer.namespace` as "casbin `dom`"; §8 says "Tightening
per-queue grants waits for casbin."

The auth plan mentions Casbin zero times. §10.1's justification argues Cedar against "a role enum or
a hand-rolled matcher" — a straw man, not the alternative the project already chose. Cedar vs. Casbin
must become an explicit argued decision in §5, including the cost of deleting `model.conf` and
amending `README.md` and `mtls-plan.md`. Note `casbin-rs` is a much smaller dependency than
`cedar-policy` plus its parser, against README's stated ~10MiB goal.

### B2. Direct architectural collision with `docs/mtls-plan.md`

**Scope:** §7, §13, §14

Two plans written 14 minutes apart propose two incompatible identity models for the same server:

| | auth-authz-plan | mtls-plan |
|---|---|---|
| Module | `src/auth/identity.rs` | `src/identity/mod.rs` |
| Type | `Identity { subject, issuer, tenant, kind, roles, scopes, … }` | `Peer { principal, subject, namespace, serial, fingerprint, not_after }` |
| Scope dimension | `tenant: String` | `namespace: String` (= casbin `dom`) |
| Subject format | raw provider `sub` | `usr_*` / `sa_*` / `wk_*` |
| Engine | Cedar | Casbin |

`mtls-plan.md:241` states "`usr_*` stays reserved for the human identities that arrive with the
HTTP-port plan" — it has already allocated a seam for *this* document, and this document does not use
it. `mtls-plan.md §17` describes this plan's scope directly and prescribes "JWT verification using
the `jwt.pem` / `EXTERNAL_AUTH_JWK_URIS` machinery that is already configured and unused". This plan
instead deletes that machinery (§19.1) without reference, and calls it "dead weight" while
`README.md:122` documents generating it.

§14 compounds it by sketching `SpiffeVerifier` / mTLS / `PrincipalKind::Worker` as "the seam for the
next version" when a 700-line mTLS plan for exactly that sits in the same directory. One document
must become subordinate to the other before either is implementable.

`tenant` is also a *third* name for a scope the codebase calls `IMMORTAL_NAMESPACE`
(`src/server.rs:417`) and `model.conf` calls `dom`.

### B3. Scope: this is four or five plans in one document

**Scope:** whole document

For a surface with zero auth today, the document commits in one unit to: two module trees; a
`Verifier` trait with four implementations plus a chain combinator plus RFC 7662 introspection plus
multi-issuer support; a claim-mapping configuration DSL; a new policy language with schema, validator,
hot reload and content fingerprinting; a tenancy model; a Socket.IO fan-out rework including a latent
bug fix; a metrics subsystem that does not exist yet; an audit log; a new CLI subcommand; and seven
test suites.

§2's provider list reads as a product requirement for an internal control plane that, per §22 Q1, may
have no working OIDC client at all. Building a provider-abstraction framework before the first
provider exists is the textbook YAGNI case.

Minimal slice that removes the actual risk: `AuthLayer` + one JWKS verifier + `Identity` + a single
`require(caller, action, resource)` call site, three roles, applied to `/api/v1/*`, plus the CORS fix
and the `println!`/`unwrap` fix. Everything else becomes separate documents gated on that landing.

## Major

- **M1.** Four verifiers, chain combinator, introspection and multi-issuer are speculative. `OidcVerifier` covers every provider named in §2. `StaticTokenVerifier` is conceded by §8.3 to resemble the built-in credential §3 declares a non-goal — scope it to tests or drop it.
- **M2.** Tenancy is built now for a migration §3 and §13 both say is not happening. Cost is not one field: a `Tenant` entity parenting every resource, a required `tenant` attribute on seven entities, tenant-scoped default policies, a `tenant_claim`, and an `IMMORTAL_TENANT_MODE` startup check. Keep `tenant` on `Identity` for the audit record; drop the rest.
- **M3.** §15's metrics assume a subsystem that does not exist. `src/metrics.rs` holds only `IdentifiableMetrics`. The established pattern is `AtomicU64` + a `Serialize` snapshot on a JSON route (`LoggingMetrics`, `AlertingMetrics`). Labelled counters, histograms and gauges cannot be expressed in it, and no exporter crate appears in §20.
- **M4.** §10.6's alerting integration assumes extensibility `src/alerting/mod.rs` lacks: one variant each in `AlertEventKind`, `AlertSource`, `AlertResource`, `AlertSeverity`, and a hardcoded fingerprint. A counter plus `tracing::error!` is the whole requirement.
- **M5.** §10.2 and §10.3 contradict each other. Almost every resource attribute is **required** in the schema, but §10.3 relies on omitting attributes and promises "No Redis read is added to the authorization path". `kill_workflow` has only a `Path<Uuid>`, and §10.5's `resource.tenant == principal.tenant` needs `resource.tenant` on *every* decision. Resolve at design level.
- **M6.** The completeness guarantee does not cover Socket.IO. §11.4's test walks `api::router()` only. §10.4 misses three live handlers (`message`, `message-with-ack`, `history-notifications`), so "every existing surface maps to exactly one action" is false as written. (The HTTP half of the table is complete and accurate across all 26 routes.)
- **M7.** `logs:subscribe` cannot be authorized as "`Workflow` from the request". `FetchLogs::Worker` drives `get_workflows(Some(1000), …)` **inside** the 400 ms poll loop, streaming logs for a set recomputed every tick. One subscribe-time check cannot cover it. `metrics-back` has the same gap. `FetchLogs::TaskQueue` is a no-op arm today — likely cheaper to delete than model.
- **M8.** `/history/blob` and `/blob/download` take `BlobRef { path }` straight into `get_blob_raw` with no validation — an arbitrary Redis-key read. Deriving a trustworthy `Workflow` id from an operator-supplied key is the hardest mapping in the table and the most likely place for the check to be bypassed. Needs a structural fix (typed `(workflow_id, field)` reference), not a table row.
- **M9.** `/api/v1/activity/run` dispatches a **Call**, not an Activity: `Json<CallVersion>` → `start_activity_internal` → `CallOptions` on `call_queue`, with no activity name. Real activities start on the gRPC plane, which §3 defers. So `entity Activity` / `action RunActivity` model something no covered surface instantiates, and "`Activity` from body" is factually wrong.
- **M10.** §19's log-only mode is an undesigned second path through the decision point: it needs a bypass in the layer *and* every `require()` site *and* the `Caller` extractor, contradicting §4.2. The plan already contains a zero-new-code equivalent — full enforcement with a wildcard `permit` policy and `IMMORTAL_AUTHZ_AUDIT=all`.
- **M11.** §11.1's router sketch is wrong twice and hides a fact. (1) `/healthz` is added *before* the outer `.layer(AuthLayer)`, so in axum it **is** behind auth — yet §8.4/§16 depend on it being open, and no health route exists today. (2) `AuthLayer` appears twice, so every `/api` request is verified twice, contradicting §17. (3) The outer layer is only needed because socketioxide serves `/socket.io/*` outside the `/api` subtree — never stated, and the whole reason the layering is awkward.
- **M12.** §12.3 builds two routing mechanisms where one would do, with a room key that depends on how the operator wrote their policy — a coupling that will not survive the first custom policy. §17 says Cedar is single-digit microseconds; build only the per-socket check.
- **M13.** §22 Q1 gates roughly a third of the document (all of §12, §19.4, the socket tests). Resolve or split before costing.

## Nits

1. §12.1 — the namespace is `/api`, not `/` (`src/server.rs:1681`).
2. §12.1/§12.2 — `socketioxide` is pinned `0.16.2` but the doc cites 0.16.3 for `ConnectHandler::with`, and asserts `HttpExtension<T>` works for message parts. All of §12 rests on both; worth a spike.
3. §20 — misleading in both directions: `reqwest`, `arc-swap`, `async-trait`, `ipnet` and `subtle` are **already** in `Cargo.lock`, and both `native-tls`+`openssl` and `rustls` are already in the graph, so specifying `rustls-tls` only risks a third TLS configuration.
4. §10.6/§22 Q5 — hot reload is designed while §22 Q5 admits nobody knows where policy will live. Restart-to-reload deletes the fingerprint, interval task, failure counter and M4's coupling in one stroke.
5. §21 — `immortal policy check` is a new CLI surface in neither §19 nor §20; the upstream `cedar` CLI already does dry-run authorization.
6. §11.3 — the illustrative handler would not compile: `start_workflow_internal` returns `Result<String, Status>` and `AppError` has no `From<tonic::Status>`.
7. §12.3 — the existing fan-out is characterized too generously. Spawned on a 0→1 refcount transition, it captures the *first* socket's `SocketRef`, creates a `CancellationToken` that is never signalled, and is decremented only inside `on_disconnect`'s `for job_id in set` loop — so a socket with no subscriptions never decrements and the count can drift into multiple spawned tasks. The rework is larger than one `select!` fix.
8. §1 — `src/middleware/mod.rs` is empty *and* never declared, so it is not compiled. Delete the file and directory in §19.1.
9. §19.1 — removing `jwt.pem` invalidates `README.md:122-126`; add the README edit (with `README.md:217` per B1).
10. §10.2 — the entity attribute is `"name"` but the codebase says `workflow_type` everywhere. Align to codebase vocabulary.
11. §11.3/§19.5 — `run_activity` has the identical `println!` + `.unwrap()` pair; the plan names only `run_workflow`.
12. §13 — the types are `AlertEventV1`/`AlertInstanceV1`; there is no `AlertRule` type.

## Claims verified correct

`src/api/mod.rs` has no auth layer; `src/middleware/mod.rs` is empty; `AppState.pub_key` is read
nowhere; the Socket.IO namespace accepts every connection; `CorsLayer` is duplicated
(`very_permissive` at 1670, `permissive` at 1687); `IMMORTAL_NAMESPACE` exists at `server.rs:417`;
`run_workflow` logs the whole request and unwraps; `tenant` defaults to `"default"` on the alerting
types and is hardcoded in the S3 prefixes; the list/detail routes already fetch metadata;
`history-update` is joined unconditionally and broadcast to the whole room; the §10.4 HTTP table is
complete across all 26 routes.
