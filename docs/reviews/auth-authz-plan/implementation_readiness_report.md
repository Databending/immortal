# Stage 9 — Implementation Readiness

**Target:** `docs/auth-authz-plan.md` (no implementation-plan header; DetailedRange = whole file)
**Reviewers:** `egm-implementation-readiness`, `egm-codebase-details` (Goldfish, zero-context, parallel)
**Standard:** `resources/document_standards/implementation-readiness-standard.md`
**Verdict:** FAIL — both reviewers independently

**Deviation from the prescribed reviewer set:** the stage normally also runs `egm-style`. It ran in
Stage 7 against the identical range with no revision in between, so a second pass would have been
pure duplication. Skipped deliberately.

## Orchestrator verification note

**One correction in the document's favour.** Stages 6 and 7 both flagged that §12.1 cites
`ConnectHandler::with` as "present in 0.16.3" while `Cargo.toml` pins `socketioxide = "0.16.2"`.
`Cargo.lock` resolves **0.16.3** — the manifest string is a caret requirement, so the document's
claim matches the build. That concern is withdrawn. `egm-codebase-details` caught this and also
corroborated the rest of the §12 mechanism against the 0.18.9 source on disk: `HttpExtension<T>` is
defined outside the `#[cfg(feature = "extensions")]` block and implements `FromConnectParts`,
`FromDisconnectParts` **and** `FromMessageParts`; `ConnectHandler::with` exists; `TryData<T>`
implements `FromConnectParts`. The 0.16.3 source is not in the local cache, so this is corroborating
rather than conclusive — but §12's mechanism is in better shape than Stage 6/7 implied.

**Crate claims that remain unverified** (no network access in the reviewers; recorded so nobody
asserts otherwise from memory): `cedar-policy` 4.15's existence and its `Schema::from_cedarschema_file`
/ `PolicySet::from_str` / `Validator` / `Request::new` / `Decision` APIs; `jsonwebtoken` 12;
`jwks` 0.8. The orchestrator separately confirmed `cedar-policy 4.15.0` and `jsonwebtoken 12.0.0`
exist via `cargo info`/`cargo search`, and read the Cedar authorizer source directly for the
fail-open finding in the Stage 6 report.

**Verified absent from `Cargo.lock`:** `cedar-policy`, `jsonwebtoken`, `jwks`, `openidconnect`,
`casbin`, `toml`, every metrics crate, `rsa`, `p256`, `wiremock`. **Verified already present:**
`arc-swap 1.7.1`, `async-trait 0.1.89`, `ipnet 2.11.0`, `subtle 2.6.1`, `reqwest 0.12.24`.

Verified by the orchestrator on spot-check: `get_file_as_byte_vec` does `.expect("no file found")`,
so the server **panics at boot** today if `jwt.pem` is missing; `Cargo.toml` has no
`[dev-dependencies]`, no `toml`, no `clap`, no metrics crate, and there is no `tests/` directory;
`KubeClient::try_default()` at `src/server.rs:1599` feeds `CronManager::new`, so `AppState`
construction needs a working kubeconfig; `update_cron` takes `Path(_cron_id)` and mutates `cron.id`
from the body; all four cron mutation routes return `AnyhowError`; `src/api/mod.rs` nests `/v1`, with
the `/api` prefix added at `src/server.rs:1683`.

## Blockers

### R1. The enforcement toggle — the backbone of §19 phases 1–3 — is entirely unspecified, and its semantics are self-contradictory

None of `log-only`, `enforcement`, or the per-route allowlist appears in §9, which is presented as the
complete config surface. Worse, the semantics cannot be made to work as written: §11.1 has `AuthLayer`
short-circuit with 401, and §11.2's `Caller` rejects when no `Identity` is present. So in log-only mode
an unauthenticated caller either still gets a 401 — making phase 2 breaking and its stated value
unobtainable — or is admitted with a synthetic anonymous `Identity`, which §7's own doc comment
forbids ("Produced only by a `Verifier`. Never constructed from request-controlled data outside a
verifier") and which no verifier in §8 produces. The plan picks neither.

Recommendation: add `IMMORTAL_AUTH_ENFORCE` (`shadow` | `enforce`, default `shadow`) to §9 and state
end-to-end semantics, including a named `ShadowVerifier` that produces the anonymous identity so §7's
invariant holds, with every audit event carrying `enforced: false`. Decide whether the per-route
allowlist exists at all — §19.3's own next sentence argues against it.

### R2. Phase 1, claimed "safe to land independently," breaks every existing deployment

`IMMORTAL_AUTH_MODE` is required with no default, and §9 makes a missing required variable a startup
failure. Phase 1 lands config loading, so every existing deployment fails to boot until an operator
sets a new variable — in the phase the document calls safe to land independently. The house pattern
does the opposite: `log_archive_config()` defaults archival to opt-in `false` precisely so rollout is
an explicit operational decision.

Also: phase 1 removes a read that currently `.expect("no file found")`s on a missing `jwt.pem`. That
is a **fix for a live startup landmine**, not the removal of dead weight, and the plan should say so —
alongside the `README.md:122-126` edit and the `.gitignore` entry.

### R3. The route coverage test cannot be implemented, and it is the plan's only mechanism for a stated goal

`axum::Router` 0.8 exposes no route enumeration — the `matchit` table is private and there is no
iterator. §11.4's test is unbuildable, and it is the sole realization of §2's "a new route cannot
silently ship unprotected".

Recommendation (the best constructive proposal in this stage): **invert the dependency so the table is
the router.** Specify `const ROUTES: &[RouteClass]` where `RouteClass { method, path, action:
Option<Action> }`, and build `v1::router()` by folding over it. Completeness becomes structural rather
than tested, and the test only asserts that no entry is `None` without an explicit `Unauthenticated`
marker. That is a stronger property than the document claimed and could not deliver.

### R4. The entire test tier is unbuildable, and §20 lists no dev-dependencies

Four independent obstacles, none acknowledged: `Cargo.toml` has **no `[dev-dependencies]` section at
all** and there is no `tests/` directory (every existing test is an in-module unit test); the headline
integration test needs an `AppState`, which needs a live Redis **and** a working kubeconfig via
`KubeClient::try_default()`; the Socket.IO and fan-out tests need a client crate and a way to inject
two distinct identities into two handshakes; and the verifier tests need a key-generation crate and a
JWKS HTTP stub. None is named. The mtls plan does this correctly — it names `rcgen` and insists on
generated-not-checked-in fixtures "they expire and then CI fails on a date."

### R5. The config file is TOML and there is no TOML parser

§7.1 specifies the whole claim-mapping surface as TOML; `toml` appears nowhere in `Cargo.lock` and §20
adds no config crate. (`serde_yaml` is present via `kube`, but the plan specifies TOML.) The
implementer must pick a config crate — a Zero-Decision Rule violation.

### R6. §15's metric suite has no implementation substrate

§15 says "alongside the existing `src/metrics.rs`", which is only a `sysinfo` sampler broadcasting
`IdentifiableMetrics`. There is no registry, no counter type, no label support, no histogram, and no
`/metrics` endpoint. The two existing counter patterns are both `AtomicU64` plus a `Serialize`
snapshot on a JSON route, and neither supports §15's labels or its two `_seconds` histograms. This is
load-bearing: `immortal_policy_reload_failures_total` is the trigger for §10.6's alert, and a count of
shadow-mode denials is the only sane gate for the phase-2→3 transition.

Recommendation: either follow the house pattern (atomic structs plus `GET /api/v1/auth/metrics`,
dropping the histograms or replacing them with a running max/count) or add `metrics` +
`metrics-exporter-prometheus` and schedule the endpoint and its exclusion from `AuthLayer`. Add a
`mode`/`enforced` label to the decisions counter or the phase-3 gate cannot be computed.

### R7. The alerting integration is not buildable, and the work is never scheduled

Confirmed in detail: the type is `AlertEventV1` (not `AlertEvent`); **there is no `AlertRule` type in
`src/` at all**; `AlertEventKind`, `AlertSource` and `AlertResource` each have exactly one variant;
`fingerprint()` hardcodes `ACTIVITY_TIMEOUT_RULE_KEY` for every event; and `tenant` is a hardcoded
`"default"` in the constructor, not a serde default. A policy-reload failure has no workflow, activity
or run. Emitting one needs new variants in three closed enums plus a fingerprint refactor — assumed
away in a parenthetical and repeated twice more in §16. `alerting-system-plan.md` §14 also defers
"Add tenant scoping and authorization" to its own Phase 4, so the dependency is bidirectional and
undeclared.

### R8. No health endpoint exists, yet four sections depend on one

`grep` for `healthz|/health|fn health` across `src/` returns one stale comment. §4.6's safety property,
§8's `VerifierHealth` readiness probe (a type never defined), §11.1's "mounted outside it" and §16 all
depend on an endpoint that must be newly built, with no path, payload or router placement specified
and no line in §19.

### R9. The Cedar schema's required attributes are unpopulatable on the destructive routes

`Workflow` declares `name`, `task_queue` and `tenant` as **required**; `kill_workflow` and
`delete_history` receive nothing but a `Path<Uuid>`. §10.3's "the entity simply omits it" reasoning
applies only to optional attributes — omitting a required one is a schema-conformance failure at
construction time. The plan must either mark them optional (and accept that every task-queue-scoped
policy silently denies on these routes) or mandate a metadata fetch before authorizing. It picks
neither, and §10.3's closing sentence covers only the list and detail routes.

**Consequence: §10.5's flagship motivating policy — `team_ids.contains(resource.task_queue)` for
`RunWorkflow`/`KillWorkflow` — cannot evaluate to Allow on `KillWorkflow` as specified. The document's
primary justification for choosing Cedar does not work against the routes it targets.**

### R10. `update_cron` ignores the path id, so authorizing on it is a bypass by construction

```rust
pub async fn update_cron(State(state): State<AppState>, Path(_cron_id): Path<Uuid>, Json(cron): Json<CronSpec>)
```
The path id is discarded; the mutation targets `cron.id` from the body. §10.4 specifies "`UpdateCron` |
`Cron` from id". Authorizing the path id while mutating the body's target is an authorization bypass.
The plan must either derive the resource from the body or require the handler to reject a mismatch.

Separately, the `Cron` entity cannot be built for two of three job kinds: `CronJob::Call` has a
`call_type` and no workflow name, and `CronJob::Notification` has `task_queues: Vec<String>` used as
**regex patterns**, not a single queue. Neither populates the required attributes.

### R11. Error mapping cannot reach 6 of the 29 routes

`create_cron`, `update_cron`, `update_cron_status` and `delete_cron` all return
`Result<Json<()>, AnyhowError>`, whose `IntoResponse` is an unconditional 500; `get_crons`/`get_cron`
return bare `impl IntoResponse`. None can produce a 401/403 with the specified body without a
signature change the plan never lists. §11.5's claim that the new bodies match "the existing shape" is
also wrong: `AppError::Error` emits `{"message"}` with no `type` field, and in `APP_ENV=DEV` it leaks
`error` and `backtrace`.

### R12. Three of the plan's Rust samples cannot compile

- `start_workflow_internal` returns `Result<String, tonic::Status>`; the sample `?`s it into
  `Result<_, AppError>`, and there is no `From<tonic::Status> for AppError` — the blanket
  `impl<E: Into<anyhow::Error>>` is **commented out** in `src/error/mod.rs`.
- `kill_workflow` returns `anyhow::Result<()>`, which does not implement `IntoResponse`.
- `Authorized<Action::KillWorkflow, WorkflowFromPath>` uses an enum variant as a generic type
  argument, while the next sample passes `Action::RunWorkflow` as a value. This needs a marker-ZST
  per action, a const generic, or a trait with an associated const — an unmade design decision in the
  one mechanism §11.3 presents as the declarative default.

### R13. `/api/v1/activity/run` enqueues a *call*, and there is no entity for calls

The body is `Json<CallVersion>`; `start_activity_internal` pushes `CallOptions { call_type, input,
task_queue }` onto `call_queue`. There is no activity name, no workflow id, no activity dispatch. The
only resource-shaped data is `call_type` + `task_queue`. "Call" is a first-class concept here —
`call_queue`, `running_calls`, `_registered_calls`, a `/running-calls` route, an unrouted
`get_call_queue` — and the policy model omits it entirely.

### R14. `FetchLogs` has three variants and the log actions model one

`FetchLogs::Worker(ids)` resolves up to **1000 workflows** from history inside the producer loop and
streams all their logs; `FetchLogs::TaskQueue` is currently a no-op arm. The single highest-value read
surface has two unmodelled request shapes, one fanning out across arbitrarily many workflows, with no
action, no resource and no decision rule. An implementer cannot write this without inventing the
policy model.

### R15. `/history/blob` authorization is inseparable from input validation, and the plan is silent

`params.path` goes straight into `GET <key>` with no prefix check. Legitimate keys embed the workflow
id, so a parse is *possible* — but the plan states no grammar, no rejection rule, and no requirement
that the key be re-derived from the parsed id rather than used verbatim. As written an implementer can
satisfy the plan by parsing an id out of the string and then reading whatever key the caller sent.

## Major

- **R16. §19 has no gates, no definition of done, and no rollback for any phase.** Six prose items. The most important transition — observe → enforce, where a wrong policy locks the operator out of their own control plane — has no gate at all, though the plan has the raw material for one. `mtls-plan.md` §13 is a Phase/Server/Workers/Risk table with a numeric gate and a named rollback. Recommendation: convert §19 to that shape, with minimum gates at each boundary.
- **R17. No "Recommended first slice," and phase 1 is an unsplittable mega-phase with no sizing.** Both siblings end with a numbered vertical slice. §19 step 1 bundles two module trees, five verifier implementations, `AuthLayer`, `PolicyEngine` with reload, the schema, the default policies, TOML plus 13 env vars, error variants and the whole metrics subsystem — then admits it is "where most of the code is" without splitting. **The document contains no estimate, size or effort signal of any kind.** A defensible slice: `Identity` + `StaticTokenVerifier` + `AuthLayer` in shadow mode + `PolicyEngine` with the starter policies + classification for exactly **one** route (`DELETE /workflow/kill/{id}`) + one integration test asserting 401/403/success.
- **R18. CORS is scheduled in two phases, and the allowlist lands *after* enforcement.** §11.1 says "as part of this change"; §19 step 5 schedules it after step 4 turns on Socket.IO enforcement. So origins are first restricted after the UI has been made dependent on credentialed requests — two breaking changes separated by a phase boundary with no gate. If the allowlist misses the UI's real origin, the failure arrives when auth is already enforced.
- **R19. The Socket.IO wiring does not match the code it modifies.** Namespace is `/api`, not `/`. `auth_connect` takes a socketioxide `State<Arc<PolicyEngine>>`, which resolves only for types registered via `SocketIo::builder().with_state(...)` — the builder registers five today and the plan never schedules adding the engine. §6 says `AuthLayer` "runs for the Socket.IO upgrade request" without stating that the engine.io path is the crate default `/socket.io`, outside `/api` — which decides where the layer must be mounted and which origins CORS must cover. And `on_connect` already takes `Data<OwnedValue>`, which decodes the handshake payload and skips the handler on failure, so a client connecting with no `auth` may already get a connected-but-inert socket — directly relevant to §12.1's fallback and unmentioned.
- **R20. Socket.IO has no coverage gate and three handlers are unclassified.** `message`, `message-with-ack` and `history-notifications` have no action, no resource and no mention. They look like echo/debug leftovers — if so, "delete them" is a cleaner answer than classifying them. Either way §10.4's "every existing surface" claim is false and nothing in CI would catch a future eighth handler.
- **R21. §12.3's description of the existing fan-out task is wrong in mechanism.** The `select!` arms are `cancel_child.cancelled()` and a 400 ms `sleep`; **`rx.recv().await` sits inside the sleep arm's body**, not in a `select!` arm. An implementer looking for a `recv` arm will not find one. The observable effect is roughly as described, but the stated mechanism is not the code. The task is also spawned on a 0→1 refcount transition, captures the *first* socket's `SocketRef`, creates a `CancellationToken` stored nowhere so it can never be cancelled, and is decremented once per job id the socket held — so the count is unsound and a second task can be spawned. "Keep the single consumer task — one subscriber per process is the right shape" rests on a reading the code does not support. Reuse the plan misses: the `SocketIo` handle from `build_layer()` is the intended server-side broadcast handle and is already bound as `io`.
- **R22. §20's dependency accounting is wrong in a way that matters.** Five of the eight additions are already in the graph; only `cedar-policy`, `jsonwebtoken` and `jwks` are genuinely new. And `rust-s3`'s HTTP client **is** `reqwest 0.12.24`, which `sentry` also depends on — so there is nothing to consolidate and nothing heavyweight to add. More consequentially, the resolved `reqwest` already carries `native-tls`/`hyper-tls`/`tokio-native-tls`; Cargo **unions** features, so specifying `rustls-tls` "only" is unachievable and the build would carry both TLS stacks. The plan must say which stack the JWKS client uses.
- **R23. The `TaskQueue` and `Worker` entities are dead.** No action in §10.4 has `TaskQueue` as a resource, so seven routes — including `GET /workflows/{task_queue}`, which receives the queue in the path — flatten to `System` and discard it. The "a team may operate only the task queues it owns" capability advertised as the reason for Cedar is inexpressible for the registry and queue-depth routes.
- **R24. `AppState` and socketioxide state changes are never specified.** §11.3 writes `state.authz` while §11.1 leaves `AppState` unchanged; the plan says to remove `pub_key` but never to add `authz: Arc<PolicyEngine>`, and never addresses the vestigial `without_validation_arguments: ()`.
- **R25. §8.2's `trusted_proxies` check cannot see the peer address.** It requires `ConnectInfo<SocketAddr>`, which requires `into_make_service_with_connect_info::<SocketAddr>()`; `src/server.rs:1699` is plain `axum::serve(listener, app)`. Unscheduled, and in a mode whose entire security model is "trust the peer", an unavailable peer address fails open unless the implementer notices. The mtls plan gets the analogous point exactly right for gRPC.
- **R26. §12.4's expiry sweep has no interval and no mechanism.** "The same interval" has no antecedent. Iterating connected sockets with their identities needs either the `extensions` feature (not enabled, not in §20 — and §12.1 specifically touts that `HttpExtension` works without it) or a side map. Neither is specified, and the sweep is a no-op for the forwarded, static and disabled verifiers.
- **R27. Documentation work four sections require is scheduled in one clause.** §14, §10.3, §21 and the whole of §9 all require docs; §19 step 5 schedules only the gRPC isolation note. `alerting-system-plan.md` §14 schedules runbooks per rule.
- **R28. §22's open questions are under-gated.** Q1 compromises **phase 2**, not just phase 4 — the observe phase's value is seeing which principals hit which routes, and the UI is the dominant caller. Q3 and Q5 are live design decisions (Q5 determines whether reload is a directory scan or a remote fetch, i.e. the implementation of a phase-1 component). Q2 and Q4 are answered inline and belong in §5.
- **R29. Handler signature churn across ~29 handlers is unscheduled**, and **the plan has no file-change list anywhere** — the standard's first named requirement. §10.4 is a route table, not a file/handler table, and it never says which of §11.3's two shapes each route uses.

## Nits

- §1's "`src/api/mod.rs` nests `/api/v1/*`" — it nests `/v1`; the `/api` prefix is added at `src/server.rs:1683`. The substantive claim (no auth layer) is correct.
- §1's `jwt.pem` claim is **fully verified**, including that nothing reads `pub_key`. §19.1 should name `README.md:122-126` and the `.gitignore` entry.
- `mod middleware` appears nowhere in the crate's module list, so the file is not compiled and the directory is dead. Adding `src/auth/` and `src/authz/` also needs `pub mod` declarations — and `src/worker.rs` is a second binary with its own module list.
- §10.2's `Workflow."name"` is `workflow_type` everywhere in the proto and `WorkflowHistoryMetadata`.
- §10.4/§17's "worth revisiting if a deployment lists tens of thousands of rows per page" is moot: `get_history` hardcodes `Some(100)` and `HistoryFilter` has no `limit` field, so page size is fixed.
- §8's `&http::request::Parts`: the graph has both `http 1.4.0` and `http 0.2.12`; say these are the types re-exported by axum 0.8.
- §8.3's static-token hash is unspecified — `blake3` is already a dependency and is defensible for a high-entropy pre-shared secret; a password KDF would be wrong here.
- `strum::Display` on `PrincipalKind` is presumably how `"Service"` reaches Cedar's `"kind": String`; worth stating, since a rename silently breaks §10.5's forbid with no compile error.
- §11.2's `Caller` extractor is one of the few samples that would compile, though the existing `AppState` impl also bounds `S: Debug`.
- §15's `request_id` has no source: `tower-http` is declared with `features = ["cors"]` only and no request-id or trace layer is installed anywhere.
- §14's "the startup log states the gRPC bind address" is new work — today there is only `info!("Immortal Server Started")`.
- The §10.4 HTTP table was diffed against all 29 registrations a third time and is complete; the unrouted `get_call_queue` is correctly absent.

## Smallest set of changes that would reach a pass

Both reviewers converged on substantially the same list: define the enforcement toggle and shadow
semantics; rewrite §19 as a Phase/Change/Gate/Rollback table and add a Recommended first slice;
respecify the coverage test as a `const ROUTES` table the router is built from, plus the socket
equivalent; **add a Files created/modified/deleted section** — the standard's first requirement and
entirely absent; add `[dev-dependencies]` and a Fixtures-and-harness subsection naming the `AppState`
test path; add `toml`, resolve the `jwks`/`reqwest`/TLS-stack choices, and pick a metrics approach;
define the ~12 named-but-undefined types and settle on one authorization entry point; schedule the
alerting extension or downgrade it to counter-plus-log; schedule `/healthz` and define
`VerifierHealth`; and make the operator and viewer policies tenant-scoped with the same expression
§13 uses.
