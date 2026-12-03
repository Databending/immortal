# Stage 6 — Comprehension Test

**Target:** `docs/auth-authz-plan.md` (FeatureRange = 1..End; DetailedRange = N/A)
**Reviewer:** `egm-comprehension` (Goldfish, zero-context)
**Standard:** `resources/document_standards/re-implementation-standard.md`
**Verdict:** FAIL

Core question: could a competent engineer who never saw the originating conversation build the same
system from this document alone? No. The single most load-bearing API has three mutually
incompatible signatures, several named types are never defined, the Cedar entity contract
contradicts the "no Redis on the authz path" claim, two of three enforcement mechanisms describe
capabilities that do not exist, and the Socket.IO wiring contradicts the live code.

## Orchestrator verification note

Spot-checked after hand-back. **One reviewer claim is wrong; the rest held.**

- **#33 is wrong on `jsonwebtoken`.** The reviewer states "`jsonwebtoken`'s published line is 9.x, so
  an implementer will hit a resolution failure on the plan's central crate". `cargo info
  jsonwebtoken` reports **12.0.0**. The reviewer is read-only with no network access and was working
  from training data. §20's `jsonwebtoken = "12"` pin is correct and needs no change. The rest of
  #33 (the socketioxide 0.16.2-vs-0.16.3 pin gap and the unverified `HttpExtension`/feature
  assumptions) stands.
- **#26 is correct, and is the most important finding in the review.** Verified directly against
  `cedar-policy-core-4.15.0/src/authorizer.rs:95-160`: `ErrorHandling::Skip` is the only variant, and
  on an evaluation error the authorizer sets `satisfied = false`, routing
  `(false, Effect::Forbid)` into `false_forbids` — **an erroring `forbid` does not apply.** The
  document's claim (§10.3, §10.5) that a missing attribute "evaluates to a denial under Cedar's
  semantics" is wrong in the fail-open direction, and §10.5 ships two `forbid` policies of exactly
  the vulnerable shape.
- Verified correct: `Notification::WorkerAdded(String)` / `WorkerRemoved(Uuid)` carry no task queue
  (`src/server.rs:539-540`), falsifying §12.3's "The notification carries its task queue";
  `logs:unsubscribe` derives `job_id` from client-supplied `FetchLogs` and calls
  `dec_and_maybe_stop` with no check that this socket ever subscribed (`src/ws.rs:631-648`);
  `AppError::Error`'s body has `message`/`error`/`backtrace` and **no** `type` field
  (`src/error/mod.rs:100-117`); the gRPC address is hardcoded `"0.0.0.0:10000"`
  (`src/server.rs:1562`).

## Blockers

1. **The "one decision point" has three incompatible signatures.** §4.2 `authorize(&identity, action, &resource, &context)`; §10.7 `PolicyEngine::authorize(&self, req: &AuthzRequest<'_>)`; §11.3 `state.authz.require(&caller, Action::RunWorkflow, &resource, Source::Http)` taking `&Caller`; §12.1 `authz.require(&identity, …)` taking `&Identity`. `require` is never declared. `AuthzRequest`, `Authorized<A, R>`, `WorkflowFromPath`, `WorkflowRef::from_start_options`, `SystemRef`, `ConnectRejected`, `RoleHierarchy` are all named and never specified.
2. **`Action::KillWorkflow` is used as both a type parameter and a value.** §11.3 writes `Authorized<Action::KillWorkflow, WorkflowFromPath>`; enum variants are not types in Rust. Either `Action` is a module of marker structs (and the value usage is wrong) or an enum (and the type usage does not compile). The choice propagates through every handler.
3. **Cedar entity construction contradicts itself and the schema.** §10.3 promises 4–8 ephemeral entities and "No Redis read is added to the authorization path", handling gaps by omitting attributes — but §10.2 marks `name`/`task_queue`/`tenant` required on `Workflow` and `id`/`workflow_name`/`task_queue`/`tenant` required on `Cron`, while `kill_workflow`, `delete_history` and `update_cron` carry only a path id. Under `ValidationMode::Strict` these cannot build a valid entity without a fetch. Entity-construction failure has no mapped `AppError` variant and no HTTP status. **No entity UID format is given for any type** — `System`'s id is never stated, nor `TaskQueue`'s, `Activity`'s, `Role`'s or `Tenant`'s, and policies are written against those ids.
4. **The route-coverage safety net describes an API axum does not have.** §11.4's test "walks `api::router()`"; `axum::Router` 0.8 exposes no route enumeration. §2's central guarantee is left to the reader to invent.
5. **The Socket.IO wiring is factually wrong about the live code.** §12.1 writes `io.ns("/", …)`; the live namespace is `/api` (`src/server.rs:1681`) — following the document breaks every existing UI client. Worse, §6 and §11.1 assert that an `AuthLayer` on the `/api` subtree "runs for the Socket.IO upgrade request"; it does not. socketioxide's HTTP endpoint is `/socket.io/…` at the router root, and `/api` is the Socket.IO *namespace*, not an HTTP path. The document conflates the two and never states the engine.io path.
6. **§11.1's router sketch contradicts its own prose.** `/healthz` is added before `.layer(AuthLayer)`, and axum's `Router::layer` wraps every route defined so far — so the endpoint commented "unauthenticated by design", which §4.6/§8.4 rely on, is authenticated, and `/api` is authenticated twice. No health endpoint exists in the codebase, and its payload schema is never given though three sections depend on it.
7. **Log-only / enforcement mode is required by the rollout and defined nowhere.** Neither the log-only toggle (§19.1) nor the allowlist var (§19.3) appears in §9, and the semantics are unspecified: what does `Caller` return in log-only mode when no credential was presented? Do `require()` calls become no-ops, by what switch? Step 2 is the operational heart of the plan and is unimplementable as written.
8. **The break-glass procedure contradicts the risk it mitigates.** §21 names the risk as "a wrong policy can deny everyone including admins", then offers `IMMORTAL_AUTH_MODE=disabled` as the remedy "which is why authorization still runs against real policy in that mode". If authorization still runs against the bad policy, disabled mode cannot recover from a bad policy.
9. **"Every Socket.IO event passes through" is not met and nothing catches it.** §10.4 classifies only connect, `logs:subscribe`, `metrics:subscribe` and the `history-update` fan-out. The live namespace also registers `message`, `message-with-ack` and `history-notifications`. §11.4's test is HTTP-only, so the socket surface has no completeness mechanism at all.
10. **The fan-out room algorithm is not derivable.** "Where policy is role-based, the scope key is the principal's role set; where it is task-queue-scoped, the key is the task queue" — there is no way to ask Cedar which it is, and no algorithm, configuration or annotation scheme is given. "Cannot be resolved to a room" is undefined. The premise that notifications carry a task queue is false for `WorkerAdded`/`WorkerRemoved`, and `ActivityHistoryMetadata.task_queue` is `Option<String>`.
11. **`logs:subscribe` has no resource mapping for two of three cases.** `FetchLogs` is `Workflow | Worker(Vec<String>) | TaskQueue(Vec<String>)`, but `ReadWorkflowLogs` `appliesTo` `resource: [Workflow]` only. There is no action or resource for worker- or task-queue-scoped log reads — precisely the cross-workflow read path.
12. **Chain mode is probably unusable as specified.** §8.5 short-circuits on `AuthError::Invalid`, but no rule distinguishes "this credential is not mine" from "mine and bad". A static token handed to `OidcVerifier` is a malformed JWT — `Missing` or `Invalid`? If `Invalid`, the advertised OIDC+CI-static chain can never work. The ordered member list appears in no config surface, and §6's diagram omits `chain` entirely.
13. **The role hierarchy is load-bearing and its format is never given.** §10.3 cites "the `Role` hierarchy from config (`admin in operator`, `operator in viewer`)". §10.5's defaults only work because of it. Which file, which key, what syntax? Nowhere.

## Major

14. `IMMORTAL_AUTH_MODE` is marked required with no default while §19 calls steps 1–2 "safe to land independently" — step 1 would break every existing deployment on upgrade.
15. Multi-issuer config shape is never specified; §7.1 shows a single global `[identity]` block and §9 has scalar issuer/audience vars, with no rule for env-vs-file conflicts.
16. §4.1's "only secret material" claim is contradicted twice: §8.2 requires a production `proxy_secret`, and §8.1's introspection mode requires IdP client credentials — whose endpoint URL, client id/secret, cache TTL and token-hash algorithm are all unspecified.
17. Attribute typing is a two-place change presented as one: any attribute declared in `[identity.attributes]` must *also* be added to the §10.2 Cedar `User` entity or strict validation fails. The type vocabulary is never enumerated. "Mapping is configuration, not code" is therefore misleading.
18. `StaticTokenVerifier`'s secret file format is undefined (format, field binding, hash algorithm — `subtle` is added but no hash crate, though `blake3` exists, and "32 bytes" of what encoding). §18's integration tests depend on it.
19. `ForwardedHeaderVerifier` needs plumbing never mentioned: `trusted_proxies` requires the peer address, which `Parts` does not carry — axum needs `into_make_service_with_connect_info::<SocketAddr>()`, while the live code is plain `axum::serve`. The `proxy_secret` header name and the CIDR list format are also never given.
20. §15's metrics have no exposition path: no registry, no `/metrics` endpoint, no metrics crate in §20, and histogram buckets unspecified. The only existing surface is a hand-rolled `AtomicU64` JSON snapshot.
21. `request_id` in the audit record has no source — `tower-http` is compiled with `features = ["cors"]` only and §20 adds no request-id layer.
22. The policy-reload alert is not expressible in the alerting system it names: closed single-variant enums (`AlertEventKind::ActivityTimedOut`, `AlertSource::Watchdog`, `AlertResource::Activity{…}`) plus a hardcoded rule key. The document also calls the types `AlertEvent`/`AlertRule` rather than `AlertEventV1`.
23. `IMMORTAL_TENANT_MODE=single` is introduced in §13, absent from §9, its other legal values unlisted, and the var holding "the configured tenant" never named — so §13's startup check is unimplementable.
24. **Tenant scoping is inconsistent and the defaults leak across tenants.** §13 says "scoped by `resource in principal.tenant`"; §10.5's admin policy uses `resource.tenant == principal.tenant`; and the operator and viewer policies have **no tenant condition at all** — so operators and viewers are cross-tenant under the shipped defaults, contradicting §2 and §13. `in` and `==` are also different checks, used interchangeably.
25. §10.5's destructive-delete policy does not match its own comment ("and never for a running workflow"): it tests only `principal in Role::"admin"`, with no `resource.status` condition — and per §10.3 those routes don't carry `status` anyway.
26. **The Cedar missing-attribute claim is wrong in the dangerous direction** — see the verification note above. An erroring policy is skipped, so an erroring `forbid` fails open. §10.5 ships two `forbid` policies of that shape.
27. §14's "already in the schema" is half true: `PrincipalKind` has only `User` and `Service`, so the `Worker` variant is not present; `entity Worker` exists but no action applies to it, so it is inert. All actions declare `principal: [User]`, so a `Service` principal is modelled as the `User` entity type — stated nowhere, and confusing against `principal.kind == "Service"`.
28. **"`logs:unsubscribe` needs no check" is false for this implementation.** It calls `dec_and_maybe_stop` with a client-supplied `job_id` and no subscription check, so any connected client can cancel another principal's shared producer task — an authorization-relevant hole under the plan's own §4.7, explicitly waved away.
29. `GET /api/v1/history/blob` → "`Workflow` from blob ref" is not derivable: `BlobRef.path` is caller-controlled and used directly as the storage key, with no documented path-to-workflow mapping and no mention that the parameter is unvalidated.
30. §22.3 and §22.5 are design-blocking, not deferrable — both determine the shape of the §10.6 loader the document otherwise specifies in detail. §22.1 gates §19.4 entirely.
31. `immortal policy check` is cited as a mitigation for the top-listed risk; the crate has only `server` and `worker` bins and §19 never includes building it.
32. Unresolved conflict with two sibling artifacts (`docs/mtls-plan.md`'s `Peer` identity and SPIFFE interceptor; `model.conf`'s Casbin model) — see Stage 5 B1/B2.
33. Dependency versions: **the `jsonwebtoken` half of this finding is wrong** (see verification note). The socketioxide gap stands — §12 depends on `ConnectHandler::with` "present in 0.16.3" and on `HttpExtension` for message parts while `Cargo.toml` pins `0.16.2` with `features = ["state"]`, and §20 lists no bump.
34. §14's startup log promises to state "whether [the gRPC bind] is loopback-only", but the address is hardcoded `0.0.0.0:10000` with no config var, so the answer is a constant `false`.
35. `run_activity` has the identical payload `println!` + `.unwrap()`; the document names only `run_workflow`.
36. §12.4's re-check interval is undefined ("on the same interval" — no interval has been introduced), and the socket close contract is unspecified at the wire level, as is `ConnectRejected`'s payload.

## Nits

37. §7.1 names the file `immortal-auth.toml`; §9 defaults to `/etc/immortal/auth.toml`.
38. `scopes_claim` cites RFC 8693 (token exchange); space-delimited `scope` is RFC 6749 §3.3.
39. The `alg` allowlist includes `PS256` but not `PS384`/`PS512`, `ES256/384` but not `ES512`, with no rationale.
40. The 30 s unknown-`kid` window and the introspection cache TTL are magic numbers absent from §9.
41. §9 omits `IMMORTAL_CORS_ORIGINS` (introduced in §11.1) — no default, format, or unset behaviour.
42. `AttrValue::Bool`/`Long` never appear in §7.1's type vocabulary, so their config spelling is unguessable.
43. `DisabledVerifier` returns `kind = Service` while §10.5's example forbids Service principals on `socketio` — the shipped example makes the dev identity unable to use the socket surface, undercutting §8.4.
44. `README.md:122-125` instructs operators to generate `jwt.pem`; §19.1 removes the read and never lists the README update.
45. §11.3's `kill_workflow` binds `caller: Caller` and never uses it.
46. §15 shows only the `authz.denied` shape; the "every allowed mutation" record has no event name or schema, and `off` behaviour for authentication failures is unreconciled with §8's "always audited".
47. §11.5 claims the new error bodies match "the existing shape", but `AppError::Error`'s body has no `type` field — only the three input-validation variants do.
48. §16's "refuse to start beats a crash-looping 401 wall" reads as a contradiction: refusing to start *is* a crash loop under any supervisor.

## What would make this pass

One authoritative decision-call signature plus definitions of `AuthzRequest`, `require`,
`Authorized` and the `*Ref` types; a resolved entity contract (UID format per type, which attributes
are required, which routes must fetch metadata, what happens when construction fails); the config
file's full schema (role hierarchy, chain members, per-issuer blocks, static-token file, attribute
types, tenancy, CORS, enforcement mode); a `Missing`-vs-`Invalid` rule; a real mechanism for the
route-coverage test and a parallel one for socket events; a derivable fan-out algorithm that handles
notifications with no task queue; corrected Socket.IO facts and a router sketch matching its prose;
resolution of §22.3/§22.5 and the §21 break-glass contradiction; and agreement between the §10.2
schema, the §10.5 policies and their own comments on tenant scoping.
