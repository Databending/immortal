# 0001 — Worker-plane identity, scope vocabulary, and plan ownership

**Status:** D1 decided. D4 accepted. **D2 resolved against this record's own recommendation** (see
below). **D3 decided: `tenant`.** Signed off 2026-12-03.
**Date:** 2026-12-03
**Decides for:** `docs/auth-plan.md`, `docs/mtls-plan.md`, and the code both describe.

> **Superseding input, read after this record was drafted.** `docs/auth-plan.md` exists and
> supersedes `auth-authz-plan.md`, which failed its own review. It already settles several questions
> below and takes the **opposite position on D2 and D3**, with arguments. Where it is better argued,
> it wins and this record says so. What it already settles: D4 (its §5 — "the gRPC worker plane:
> `mtls-plan.md` owns it"); the `issuer|sub` entity id (its §7's `cedar_id`); and the full
> consequence list for retiring Casbin (its §6).

## Why this record exists

Two proposed plans — `auth-authz-plan.md` (1032 lines) and `mtls-plan.md` (715 lines) — were each
written without reading the other, and each established an identity model as a side effect of shipping
a feature. Both were independently reviewed and both were told to be **replaced, not revised**
([auth](../reviews/auth-authz-plan/consolidated_review_report.md),
[mtls](../reviews/mtls-plan/consolidated_review_report.md)). Sixteen reviewers converged on the same
root cause: the governing decisions were never framed as decisions.

These are not code questions. Each one invalidates document content downstream, and each is cheap to
settle now and expensive to settle in Rust. Nothing further should be written against either plan until
D2–D4 are signed off.

---

## D1 — Policy engine: **Cedar**

**Decided 2026-12-03.** Taken after the auth review recommended Casbin. The engine question is closed.

Consequences that are now obligations, not open questions:

1. **Retire `model.conf` explicitly** — delete the file, amend `README.md:217` (`[ ] Security (Casbin)`).
   Leaving it inert is what let two plans specify different engines without anyone noticing.
2. **`mtls-plan.md` §4, §7.1 and §8 are void.** They exist only to feed Casbin's `(sub, dom, obj, act)`
   tuple: §4's "shaped so casbin can back it later", §7.1's `subject: String` built as
   `"wk_<ns>_<task_queue>"`, and §8's entire role × RPC matrix. Roughly a third of that document is
   already dead as a result of this decision, independent of anything its review found.
3. Cedar's own `namespace` keyword must be disambiguated from the tenancy axis wherever both appear —
   see D3.

---

## D2 — One identity model: **`Identity`, with mTLS as a `SpiffeVerifier`**

### The conflict

| | `auth-authz-plan.md` | `mtls-plan.md` |
|---|---|---|
| Type | `Identity` | `Peer` |
| Module | `src/auth/identity.rs` | `src/identity/mod.rs` |
| Principal enum | `PrincipalKind { User, Service }` | `Principal { Worker, Service, Server }` |
| Subject | `subject: String` (provider `sub`) | `subject: String` (`wk_<ns>_<tq>`, for Casbin) |
| Decision point | `authorize()`, `src/authz/engine.rs` | a static matrix in §8 |

Two types and two decision points for one `ImmortalService`. The REST handlers call the same service
methods in-process, so `mtls-plan.md` §8 would have governed only callers arriving over gRPC.

### Proposal

**`Identity` wins. `Peer` is deleted. mTLS becomes one `Verifier` implementation among several.**

Rationale, in order of weight:

1. **D1 forces it.** `Identity` / `Verifier` / `authorize()` is the only model written against Cedar.
   `Peer`'s distinguishing feature — a flattened `subject` string — exists solely to feed Casbin's
   `sub`, which D1 voided. Cedar wants entity UIDs with typed attributes, not prefixed strings.
2. **The trait already anticipates this.** `Verifier::verify(&self, parts: &http::request::Parts)`
   takes request parts rather than a token string, and the plan's own note says the signature is
   deliberate because "a future mTLS verifier needs the peer certificate from connection extensions"
   (§8).
3. **It is verified feasible.** tonic places `TlsConnectInfo<TcpConnectInfo>` in request extensions,
   and a user `.layer()` is applied *inside* the per-connection `ConnectInfoLayer` — so a tower layer
   over tonic's `Routes` can read the peer certificate chain. Checked against vendored tonic 0.14.6 and
   cross-checked in 0.14.9 by two independent reviewers.
4. **The Cedar schema is already shaped for it.** `entity Worker in [TaskQueue, Tenant]` exists
   (`auth-authz-plan.md:398`) with `identity`, `task_queue` and `tenant` attributes. That is the
   "task queue as a grant, not as identity" shape both reviews independently recommended — already
   written down.

### Resolved against the above — `auth-plan.md` §7 wins

The live document keeps both types, deliberately:

> "`Identity` is human and service identity on the HTTP port; `Peer` is workload identity on the gRPC
> port. They are distinct types with distinct lifecycles — `Peer` is per-stream from
> `TlsConnectInfo` and deliberately not re-checked per frame, which does not fit a per-request
> `Verifier`. Both eventually produce a Cedar principal; neither wraps the other."

**That argument is better than the recommendation above, and it is accepted.** `Verifier::verify`
takes `&http::request::Parts` and runs per request; worker identity is established once per stream.
This review found that lifecycle difference twice on its own — Stage 6 as mid-stream expiry, Stage 9
as "the efficient unit is once per connection, not once per request" — and then the recommendation
above ignored it in favour of type unification.

What the sixteen reviewers' "two identity types" finding actually requires is **one policy engine and
one decision point**. D1 and `authorize()` deliver that. It does not require one struct. The
convergence point is the Cedar principal, not the Rust type.

**So `Peer` survives**, scoped to the gRPC plane and owned by the transport document. §7.1 of
`mtls-plan.md` is void only in its Casbin-shaped `subject: String` field, not in its existence.

### Work this still creates

- Add `PrincipalKind::Worker`.
- **Add the worker actions to the Cedar schema.** `auth-authz-plan.md` §14 states that
  `RegisterWorker`, `PollTask` and `CompleteTask` are "already in the schema (§10.2)". They are not —
  the *entity* is there, the actions are not declared anywhere in the document. This is a real work
  item that currently looks finished.
- Entity id must be `issuer|sub` (or a hash of the pair), not `sub` alone, which collides across
  issuers.
- `src/middleware/mod.rs` exists, is 0 bytes, and is never declared as a module, so it is not compiled.
  It is the obvious home for the layer; say so or delete it.

### What survives from `mtls-plan.md`

§6.3's SAN grammar becomes the *input* to `SpiffeVerifier` rather than an identity model of its own —
and per that review's C4, the task queue comes **out** of the certificate and into a server-side
workload → queues allowlist, which is what the `Worker in [TaskQueue]` relation above expects.

### What this does not fix

Recorded so it is not mistaken for closed: with a workload-granular identity, the completion-ownership
and re-attach checks remain **pool-granular**. Every worker in a pool shares one identity, and
`worker-protocol.md` deliberately accepts completions for work absent from the running maps
(superseded runs §3.2, stale non-latest results §8.3, at-least-once duplicates §10, and
watchdog-finalized activities). So `mtls-plan.md` §7.3's "Closes hole 2 / Closes hole 3" is false under
any identity model. Closing them at instance granularity needs a **per-run capability** minted at
dispatch — ~50 lines, no CA, no PKI — and belongs in the transport document's alternatives section.

---

## D3 — One word for the scope dimension: **`tenant`**

### The conflict

Four names for one axis, and as of commit `ea25c41` **both candidates are live in committed code**:

| Name | Where it is now |
|---|---|
| `tenant` | `src/alerting/mod.rs` — `AlertEventV1.tenant`, `pub tenant: String` ×2, 7 occurrences, **0** `namespace`. Cedar schema: `entity TaskQueue in [Tenant]`, `entity Worker { "tenant": Tenant }` |
| `namespace` | `src/server.rs:417` — `IMMORTAL_NAMESPACE` stamped into every archived log envelope. `WorkerConfig.namespace` (`worker.rs:1914`), which is never transmitted. `mtls-plan.md` throughout |
| `dom` | `model.conf` — void under D1 |
| k8s namespace | `K8S_NAMESPACE`, the cron ConfigMap, cert-manager `Issuer` scoping, SPIFFE's `/ns/` segment |

> The auth review states that "`namespace` is the only candidate already present in all three." That
> predates this commit: `src/alerting/mod.rs` is now committed code using `tenant` exclusively.

### Proposal

**`tenant` for the authorization and data scope. `namespace` reserved for Kubernetes.**

The decisive argument is the fourth row. `namespace` already means Kubernetes namespace everywhere this
system is deployed, and SPIFFE's `/ns/<...>` segment reads as a Kubernetes namespace to anyone who knows
SPIFFE. Overloading it for tenancy guarantees confusion at exactly the boundary where both appear — a
cert-manager `Issuer` scoped to a k8s namespace, issuing a leaf whose `/ns/` segment means something
else. `tenant` has no such collision, and it is the word the Cedar schema and the alerting code already
use.

### Decided 2026-12-03 — `tenant`

`auth-plan.md` §7 argued the opposite ("the scope axis is called `namespace` everywhere", matching
`IMMORTAL_NAMESPACE`, with Cedar's own `namespace` keyword disambiguated by a schema note).
Overruled: `namespace` is too easily confused with the Kubernetes namespace, which is what it already
means everywhere this system is deployed.

**No schema migration is required, and none should be done.** The cost this record previously
attributed to the rename does not exist, because the two fields are not the same concept:

| Field | Keeps its name | Why |
|---|---|---|
| `ArchiveLogEnvelope.namespace` (`schema_version: 1`, persisted to Redis and S3) | yes | Populated from `IMMORTAL_NAMESPACE` — it records the **Kubernetes namespace the server ran in**, not a tenancy scope. Already correctly named under this decision. |
| `IMMORTAL_NAMESPACE` (env var) | yes | Same reason. It simply is not the tenancy input. |
| `AlertEventV1.tenant` (`src/alerting/mod.rs`, committed) | yes | Already `tenant`. No change. |

So the decision costs nothing in committed code. What changes is prose in the plans: `auth-plan.md`
§7's identity bullet, §4's goal, §5's multi-tenancy non-goal, §9's `Immortal::System::"{namespace}"`
entity id and its "no `namespace` condition" note, and §13's audit field list. Its §2 reference to the
Socket.IO namespace (`/api`) is a different concept and stays.

One loose end in code, inert either way: `WorkerConfig.namespace` (`worker.rs:1914`) is set by the SDK
and never transmitted. It becomes `tenant` whenever the worker plane starts carrying one, and until
then it is dead.

### What this does not decide

Whether tenancy is *enforced*. `mtls-plan.md` §8 claimed "cross-namespace dispatch is denied", which is
unimplementable today: `workflow_queue` and `activity_queue` (`service.rs:129`, `:143`) are keyed by
task-queue string alone, so a dispatch request carries no tenant to compare against — and the failure
is a silent cross-tenant one, not a denial. Until those maps are re-keyed to `(tenant, task_queue)`,
the tenant is **recorded, not enforced**, and both plans must say so in those words.

---

## D4 — Which document owns which port

### Proposal

| Owner | Scope |
|---|---|
| `auth-authz-plan.md`'s replacement | Port **3001** (HTTP + Socket.IO). Plus the shared substrate for both planes: `Identity`, the `Verifier` trait, `authorize()`, the Cedar schema, and policy loading. |
| `mtls-plan.md`'s replacement (`docs/worker-plane-transport.md`) | Port **10000** *transport only*: PKI, trust domain, certificate contents, the TLS listener, rotation, and the `SpiffeVerifier` that turns a peer certificate into an `Identity`. |
| Neither, separately | Worker-plane **policy** — the three Cedar actions and the workload → queues allowlist. Lands in the shared schema, written by whichever plan gets there first. |

Each document states this ownership explicitly, in its own non-goals, with a link to the other. The
current mutual-deferral — `mtls-plan.md` §17 calls port 3001 "the larger hole" and defers it, while
`auth-authz-plan.md` §14 calls the gRPC plane "fully privileged" and defers *that* — means reading
either one leaves no owner for either hole.

Both plans must also stop reinventing shared components: each independently specifies an
`ArcSwap`-plus-poll hot-reloaded config with identical failure semantics (`mtls-plan.md` §9.3,
`auth-authz-plan.md` §10.6) and a tower layer that parses a credential once into request extensions
(§7.2, §11.1). One of each should exist.

---

## Still open, and not decidable here

**D7 — the threat model, and the ordering of this work.** Three plans independently ask what currently
reaches ports 10000, 3001 and 6669, from where, under the production manifests
(`mtls-plan.md` §19.8, `auth-authz-plan.md` §14/§21, `alerting-system-plan.md` §16 Q3). None answers it.
It is a fact about the deployment, not a design choice, and it decides whether the worker plane or port
3001 goes first — port 3001 currently serves kill-workflow, delete-history and read-every-payload with
`CorsLayer::very_permissive()` and no authentication. Both reviews name this the highest-leverage
unassigned item in the repo, and it needs no code.

**D5 — does the UI have, or can it get, an OIDC client?** A gate on the whole auth plan, not on its
phase 4.

**D6 — where does policy live?** ConfigMap, image, or S3. Decides whether reload is a directory scan, a
remote fetch, or does not exist.

---

## Edits applied on sign-off (2026-12-03)

1. ✅ `model.conf` deleted (tracked, so recoverable; referenced by no code or build file).
   `README.md:217` now reads `[ ] Security (Cedar) - see docs/auth-plan.md`.
2. ✅ `README.md:122-126` now states that `jwt.pem` is required only because the load `.expect()`s,
   that nothing reads the key, and that `auth-plan.md` removes both.
3. ✅ `mtls-plan.md` carries a status banner marking §4's casbin non-goal, §7.1's `subject` field and
   §8 void under D1, and pointing at this record and `worker-plane-transport.md`. Its four dead links
   to the deleted `model.conf` were delinked. §2/§2.3 untouched — four reviewers verified them.
4. ✅ `auth-authz-plan.md` marked superseded by `auth-plan.md`, kept for the review trail.

## Held, not applied

5. ⏸ **`auth-authz-plan.md` schema edits** (`PrincipalKind::Worker`, the three worker actions, the
   §14 correction) — moot against a superseded document. They belong in `auth-plan.md`'s Cedar schema
   or the transport document. **Note the §14 defect is real and now unowned:** `RegisterWorker`,
   `PollTask` and `CompleteTask` are claimed to be "already in the schema" and are declared nowhere.
6. 🔄 **The vocabulary rename** — D3 decided (`tenant`); no code change needed, and the prose changes
   land in `auth-plan.md`, which belongs to peer session *Immortal pluggable auth with Cedar policies*.
   Sent to that session rather than patched from here, so it applies them with full context.
7. ⏸ **`auth-plan.md` was not touched at all.** It is untracked and may be mid-edit. One dead link to
   fix there when convenient: `[model.conf](../model.conf)` at its line 32.
