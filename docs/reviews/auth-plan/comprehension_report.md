# Comprehension Review — `docs/auth-plan.md` (naive reader)

**Rubric:** could a competent Rust engineer who has never seen this codebase implement this?
7 blockers, 15 majors, ~15 minors. Every `§` cross-reference was checked; the verified-correct list
is at the end.

> Reviewer note: this rubric's adapter had no write tool; the orchestrator transcribed the report.
> **[verified]** marks claims the orchestrator independently re-checked against source.

## ⬤🔴 Blockers

### B1 — §9.3's role hierarchy has no implementable mechanism and contradicts §9.1

> §9.3: "Three roles, hierarchical: `admin in operator`, `operator in viewer`. **The hierarchy is
> declared in the policy directory**, not in a separate config surface."
> §9.1: "Entities are built per request from data the call site already holds... **There is no
> entity store.**"

Three gaps compound. (a) §9.1's entity-id list has no `Role` type, yet `in` is an entity-hierarchy
statement. (b) **A Cedar policy file cannot declare entity parentage.**
**[verified in source: `cedar-policy-core-4.15.0/src/ast/entity.rs:533` —
`Entity::new(uid, attrs, indirect_ancestors, parents, tags, extensions)`. Parentage is a field of
the entity, supplied as data at construction. A policy's `in` operator *tests* membership; it cannot
*establish* it.]** So "declared in the policy directory" either means an unnamed non-policy file
(an `entities.json`), or the hierarchy is faked inside policy bodies
(`principal.roles.contains("admin") || ...`). Those are materially different implementations with
different authoring surfaces. (c) §7 gives `roles` as a list of strings and nothing says how that
list becomes a principal's Cedar parents at request time — which is exactly the entity construction
§9.1 says has no store. The schema and loader cannot be written.

### B2 — the per-action attribute contract that §9.4's startup pass validates against is never written down

§9.1 declares that the declarations exist; the document never gives them. §9.2 gives resource
*types* only. So the data structure §9.4's startup pass compares against does not exist, and §14
creates `schema.cedarschema` with no specified content. Relatedly §7 says `email`/`display_name` are
"Deliberately **not** declared in the Cedar schema", implying the others *are* — but the document
never says which of `subject`, `issuer`, `tenant`, `kind`, `roles`, `expires_at` become principal
attributes. The schema is the first file an implementer writes and it is unspecified.

### B3 — §10's chokepoint cannot be implemented from §9.5's mandated signature

> §9.5: `fn authorize(&self, identity: &Identity, action: Action, resource: &ResourceRef, source: Source) -> Result<(), Denied>;`
> §10: "`AuthLayer` inserts an `AuthzPending` marker; **`authorize` replaces it** with
> `AuthzPerformed`; a response middleware converts any 2xx still carrying `AuthzPending` into a 500."

`authorize` receives no request, no `Parts` and no extensions handle, so it cannot replace anything
in request extensions. At least two materially different designs satisfy the prose: an
`Arc<AtomicBool>` inserted by `AuthLayer`, cloned into the handler and read after it returns; or the
handler inserting a marker into the *response* extensions — which breaks "a forgotten `authorize`
call fails closed", since forgetting the insert is the same class of mistake. §9.5 insists "One
function, one signature, used by every call site", so a parameter cannot be quietly added. **This is
the plan's central safety mechanism and §18 step 6 puts it in the first slice.**

### B4 — §9.2's `PATCH /crons/{id}/status` row is impossible as written, and §11 points the opposite way

§9.2 authorizes `Cron` **"from the body's `id`"**; §11 says the row "is a bypass" unless a mismatch
is rejected — which only makes sense if the **path** id is authoritative. **[verified:
`src/api/v1/cron.rs:61-71` — `update_cron_status` is `Path(cron_id): Path<Uuid>,
Json(status): Json<CronStatus>`; its body is a status value with **no `id` field**, so "from the
body's `id`" has nothing to read.]** The implementer must also be told the ordering: is a path/body
mismatch a 400 *before* `authorize` — leaking a validation result to an unauthorized caller — or
after?

### B5 — §12's startup check contradicts §16 phase 2's gate and rollback

§12's non-loopback/TLS check is stated unconditionally, not scoped to `IMMORTAL_AUTH_MODE=oidc`.
**[verified: `src/server.rs:1707` binds `0.0.0.0:3001` — non-loopback.]** §16 phase 2's gate is
"Server boots unchanged with **no new config**" and its rollback "no config required". If the check
ships in phase 2, every existing deployment stops booting until a new env var is set — exactly what
the gate promises cannot happen. §14 also puts "startup checks" in the phase-2 `server.rs` list.

### B6 — §12's configuration list is incomplete where it claims completeness

§12 asserts "**Every variable this plan references appears in that list.**" But §7 says `kind` is
"from a configurable claim" and `roles` are "mapped from provider claims", and there is **no
variable for the `kind` claim name and none for the roles claim name** — only
`IMMORTAL_AUTH_TENANT_CLAIM`. `IMMORTAL_AUTH_ROLE_MAP` is "the only path from a provider claim to an
Immortal role" and its format is never given: env-inline or a path to the TOML the same paragraph
implies? `IMMORTAL_AUTH_CONFIG` appears in the list **and nowhere else in the document** — if it is
a TOML file, is the role map inside it or separate, and which wins? The config loader is phase-2
work and cannot be written.

### B7 — phase 1 is owned by a document that does not exist, and two of its bullets have no specified outcome

**[verified: `docs/http-port-prerequisites.md`, `docs/ws-authz-plan.md`, `docs/ws-fanout-fix.md`
and `docs/worker-plane-transport.md` are all MISSING.]** So the entire first phase — which the plan
calls a hard precondition — exists only as seven bullets here, and those bullets leave decisions
open: the typed blob reference has no wire shape ("a typed `(workflow_id, field)` reference" — query
params? path? field names?), and `/activity/run`'s rename has **no target name**, even though §9.2 is
"the contract" that §10 turns into `ROUTES`, so the router source would still carry the old path.

## 🟡 Major

- **M1** — §5's "§13 and §15 explain what replaces each" misroutes two of five: shadow mode is in
  **§16**, hot reload in **§9.5** — which points back to §5, closing a circle with no answer in it.
- **M2** — §9.2's blob row says `/blob/download`; the registered path is `/history/blob/download`
  (`src/api/v1/mod.rs:23`). Since §10 makes this table the router's source, a path typo becomes a
  mis-registered route — the exact failure the structural guarantee is meant to preclude.
- **M3** — §10 constraint 1 vs §16 phase 6: if `/socket.io/*` is layered when the layer is built
  (phase 2/3), every handshake is challenged from phase 3 and the UI breaks three phases before
  phase 6's gate can be evaluated. "I would implement this wrong with 50% probability."
- **M4** — §10's `const ROUTES` fold cannot carry handlers: `RouteClass` has no handler member and
  axum handlers are generic over their extractor tuple, so a `const` slice cannot hold them. The
  fold needs a macro, or runtime-built boxed `MethodRouter`s (not `const`), or a name discriminant —
  materially different in ergonomics and in what §15's structural test can assert. Also unstated:
  what stops a contributor calling `.route()` directly beside the fold, which is the only thing
  making this "structurally, not by convention".
- **M5** — `GET /api/v1/auth/metrics` (§13, §14) sits under `/api/*` with no §9.2 row. Left
  unclassified it is served, carries `AuthzPending`, and returns 500 by §10's own invariant. Nothing
  says the `Unauthenticated` marker suppresses the insert or exempts the route from the 2xx→500
  conversion, so it is unclear how **any** `None` route survives.
- **M6** — §9.2's "`task_queues` filter derived from the principal" has no source: nothing in §7 or
  §9.3 associates a principal with queues, and §5 forbids queue-scoped policy in v1.
  **[verified: `src/api/v1/server.rs:236-238` — `task_queues` is **already a caller-supplied query
  filter**.]** The document never says whether the derived set replaces, intersects, or validates
  against the caller's. Replace vs intersect are opposite security outcomes.
- **M7** — `ResourceRef` and `Source` appear in the only mandated signature and are never defined.
  Is `ResourceRef` a pre-built Cedar `Entity` or a typed enum the engine converts? That choice
  decides whether §9.1's contract is enforced at the call site or in the engine. `Source` is defined
  nowhere. And `&self` — of what? §9.5 never names the type it is a method on.
- **M8** — "Call" is load-bearing (`RunCall`, the §11 rename, the `TaskQueue` resource) and never
  defined. One sentence would do.
- **M9** — §9.2's `/logs` row names a `Worker` resource type absent from §9.1's entity list, which
  §5 defers to a document that does not exist. If §17.4 resolves to "they survive", the implementer
  must invent an entity type, id form and attributes consistent with an unwritten document.
- **M10** — §4's 100 µs goal is declared measurable then made unmeasurable by §13; no benchmark in
  §15, no latency gate in §16.
- **M11** — §13's default `denials` mode "records denials and allowed mutations", but §9.2 has no
  mutation column and `Action` is only "an enum of values". `is_mutation` must be derived from
  somewhere unnamed — HTTP method, a hand-kept match, or an action-name prefix. §3 makes "an audit
  record for every mutation" a top-three property, so a miscategorisation loses it.
- **M12** — §8 opens "one shipped implementation" then specifies **three** (`OidcVerifier`,
  `DisabledVerifier`, `StaticTokenVerifier`), and §5's non-goal omits `DisabledVerifier` even though
  §12 makes `disabled` the default and §16 phase 2 ships it. Also: §18 step 1 builds the first slice
  on `StaticTokenVerifier` while §12's mode enum is `oidc | disabled` only — how is it selected?
- **M13** — §14 leaves the 401/403 body shape as "define their own shape", but §10 depends on the UI
  distinguishing re-authenticate from forbidden, and §13 constrains it ("Policy ids... never to the
  response body") without saying what *does* go in. Also unexplained: why both `Unauthenticated` and
  `InvalidCredential`, and how `AuthError` and `Denied` map onto the three variants.
- **M14** — §14 ends in an instruction to the reader ("state which stack the JWKS client uses") that
  is a real decision absent from §17, and "a JWKS fetcher" names no crate while every other
  dependency is pinned.
- **M15** — token expiry on long-lived connections is unspecified. `Identity` carries `expires_at`
  and §10 authenticates the upgrade once; nothing says whether the stream is dropped at
  `expires_at`. §7 states the no-recheck rule explicitly for gRPC `Peer` and is silent for
  Socket.IO, while phase 6's gate cites "no token-expiry churn" as if a policy existed.

## 🟢 Minor

§12's "this plan's phase 1" is off by one — the mode default matters for phase **2**. "The health
endpoint" is singular where §14 creates two, and neither's payload is defined. Policy/schema loading
is unspecified: `IMMORTAL_POLICY_DIR` has no default, the schema's location is unstated, and the
`00-` prefix implies an ordering convention Cedar does not need. §9.1's
`Immortal::System::"{tenant}"` never says whose tenant. `kind` has no Cedar home — §9.1's only
principal type is `Immortal::User`, so a `Service` apparently gets entity type `User`. §9.4 cites
`cedar-policy-core` while §14 depends on `cedar-policy`, so the behaviour cannot be verified against
the public API the plan permits. `EXTERNAL_AUTH_JWK_URIS` is never retired. §8's JWKS details have
two readings (discovery vs explicit URL precedence; `iat`-absent tokens). §15's 403 case is
impossible for ~20 read routes under §9.3, since `viewer` can read everything — the test needs a
role-less principal the document never names. `src/api/v1/mod.rs:14-20` marks `/run/workflow` and
`/run/activity` `// DEPRECATE`; §9.2 pairs them without saying whether both get `ROUTES` entries.
§15's "one request per §9.2 row" (17 rows) leaves ~12 of 29 routes untested. §4's "through identity
and policy" overpromises against §9.3's "no `tenant` condition". `without_validation_arguments` is
**[verified real: `src/state/mod.rs:17`, `pub without_validation_arguments: ()`]** but unexplained.
§17.1 and §17.3 silently duplicate D5 and D6 while §17.6 is labelled as D7.

## Verified-correct cross-references

§3→§5 · §5→§10 · §5→§9.3 · §5→§12 · §6→§9.3 · §6→§10 · §7→§9.4 · §9.2→§11 ×5 · §9.4→§9.1 ·
§12→§9.4 · §16→§17 · §18→§9.3/§9.4. §6's claim that `mtls-plan.md`'s `usr_*` reservation is
superseded matches `docs/mtls-plan.md:253`. §2's `model.conf` row is now link-free.
