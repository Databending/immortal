# 0002 — Deployment tiers, and what each one is allowed to require

**Status:** proposed. D8 and D10 need sign-off. **D9 is parked** — see the note under it; the
engine choice is deferred and tier 1 ships without one. **Answers D5** from
[decision 0001](0001-worker-plane-identity.md).

**Date:** 2026-12-04

**Decides for:** `docs/auth-plan.md` §9 and §16, `docs/authorization-plan.md` (whose tier-2 gate
is D8's, below, not its own), the UI repository, `.gitlab-ci.yml`, and the `Dockerfile`.

## Why this record exists

Immortal is self-hosted. Two questions were being answered implicitly and differently in different
documents: what a deployment is allowed to require, and therefore what authorization can assume is
present. `auth-plan.md` §9 assumes a mounted policy directory; a deployment target that forbids
mounted configuration makes that assumption unimplementable rather than merely inconvenient. The
tiers have to be settled before §9 is written, not after.

Redis — in practice Dragonfly, since `src/lua/get_all_workflows.lua` carries a `--!df` directive —
is present in every tier and is not in question. "No database" below means **no SQL database**.

---

## D8 — Three deployment tiers

| | Infrastructure | `IMMORTAL_AUTH_MODE` | Users live in | UI build |
| --- | --- | --- | --- | --- |
| **1 · Basic** | Redis | `disabled` | nowhere — every caller is admin | static |
| **2 · Own issuer** | Redis | `oidc` → the operator's IdP | the operator's IdP | static |
| **3 · Advanced** | Redis **+ SQL** | `oidc` → bundled Better Auth | Immortal's own store | Node |

**The load-bearing point: a SQL database is the price of owning the users, not the price of
authentication.** Tier 2 has real tokens, real issuer verification and real roles with no database,
because it borrows a user store the operator already runs. Tier 3 is a feature tier — own users,
own management UI, migrations — not the only way to be secure. An earlier framing had two tiers,
"no auth" and "auth plus a database", which made security conditional on new infrastructure.

Tiers 1 and 2 are the **same artifacts** with different configuration. Tier 3 changes the UI build
target and adds two components.

### What each tier requires

**Tier 1.** `IMMORTAL_AUTH_MODE=disabled` and `IMMORTAL_AUTH_DISABLED_ROLES=admin`. No issuer, no
tokens, no policy files, no login screen. `DisabledVerifier` synthesizes one identity per request
with the issuer `immortal:auth-disabled`, which is deliberately not a URL so an audit record can
never be mistaken for a verified login. Its roles default to **none**; tier 1 is the case that opts
in to `admin` explicitly, so the bypass is visible in configuration rather than implied by the mode.

**Tier 2.** `IMMORTAL_AUTH_MODE=oidc`, plus `IMMORTAL_OIDC_ISSUER`, `IMMORTAL_OIDC_AUDIENCE`, and
the claim names the operator's provider actually uses — `IMMORTAL_AUTH_ROLES_CLAIM`,
`IMMORTAL_AUTH_KIND_CLAIM`, `IMMORTAL_AUTH_TENANT_CLAIM` — mapped through
`IMMORTAL_AUTH_ROLE_MAP`. No provider agrees on these names: GitLab emits `groups`, Entra `roles`,
Auth0 a namespaced URI, Keycloak the nested `realm_access.roles`. The static UI performs
Authorization Code + PKCE, so no client secret is built into it.

**Tier 3.** Tier 2's configuration pointed at a bundled Better Auth service, plus a SQL database
(SQLite on a volume is sufficient; Postgres if it is already run) and its migrations. Better Auth
ships no admin UI, so the management screens are Immortal's own work in either case — bundling does
not buy them.

### Consequences

- **Tier 1 is complete and installed as of 2026-12-04.** `AuthLayer` runs on the `/api` router,
  composed in `api::router_with_auth`, which `main` and the route tests both go through. Nothing
  calls `authorize()` in any tier. Tier 1 is the tier where that arrival is behaviourally a no-op —
  every caller already holds `admin` — which makes it the safest tier to land an engine in first.
- **Until `authorize()` exists, tier 2 is not safe to turn on.** With authentication installed and
  no authorization, any caller holding a valid token from the configured issuer can reach every
  route, destructive ones included. That is correct in tier 1, where admin is the point, and wrong
  in tier 2, where the IdP's whole user directory would gain it. The full condition for
  recommending tier 2 is the gate bullet below.
- **Two planes are still outside the layer.** engine.io is served at `/socket.io`, registered
  outside the `/api` nest, so websocket traffic — which streams history and logs — passes through
  no verifier. The gRPC worker plane on 10000 has only mTLS, which is decision 0001's D7. Neither
  is a regression; both were unauthenticated before. Neither is closed by admin mode.
- **The tier-2 recommendation is gated, and this is where the gate lives.** Tier 2 becomes the
  documented default for self-hosted operators who have an IdP only once *both* hold: the
  authorization layer of [`authorization-plan.md`](../authorization-plan.md) has shipped through its
  P2, **and** the socket plane is closed (that plan's §8) — because until it is, `/socket.io` serves
  history, logs and metrics to anyone who can open a connection, whatever their role — **and** D7
  below is answered, because anything reaching port 10000 performs the same mutations unauthorized.
  Until then tier 2 is a configuration that works, not a configuration to recommend.
- Tier 3 carries two stores with independent failure modes: workflow state in Redis, identity in
  SQL. A restore has to consider both, and a user restored without their workflows — or the reverse
  — is a state neither store validates.
- `auth-plan.md` §16's rollout phases are tier 3's rollout. Tiers 1 and 2 need their own, shorter
  one.

---

## D9 — One authorization engine, with the default policy baked into the binary

> **Parked 2026-12-04.** Whether that engine is Cedar or plain role-checking is deferred; tier 1
> needs no decision function at all, so nothing is blocked by leaving it open. The question is
> live because the attribute space turns out to be nearly empty: `WorkflowHistoryMetadata::owner`
> is a `WorkerOwner { worker_id, instance_id }` — the worker that ran the workflow, not the user
> who started it — so **no resource in Immortal records whose it is**. Owner-scoped policy is
> unexpressible at any price, and the only attribute relating a principal to a resource is
> `task_queue`, which role-plus-scope handles natively. The engine-independent work — the `Action`
> catalog, the route fold, the `authorize()` chokepoint, the audit record — is the same either way,
> so deferring costs nothing structurally. Revisit when either `started_by` or a resource-level
> `tenant` exists in the data layer. Everything below is the un-parked proposal, kept for when
> it is.

Cedar, in every tier. The tier difference is **which roles the verifier assigns**, not which
decision mechanism runs.

| Tier | Roles come from | Policy source |
| --- | --- | --- |
| 1 · Basic | `DisabledVerifier`, every caller holds `admin` | baked in |
| 2 · Own issuer | provider claims via `IMMORTAL_AUTH_ROLE_MAP` | baked in, mount to override |
| 3 · Advanced | Better Auth claims via the same map | baked in, mount to override |

The schema and the default policy set are compiled in with `include_str!`. A mounted directory is
an **override** for operators who want custom policy, not a requirement for anybody. So tier 1
runs the real engine with no configuration, no mount and no database.

**An earlier draft of this record proposed three implementations behind a trait** — `AdminOnly`,
a Rust `RoleTable`, then Cedar — on the premise that tier 1 could not ship Cedar because Cedar
needs mounted configuration. That premise was wrong: it is only true if the policy is mounted.
The interim `RoleTable` was also throwaway by construction, and worse, it would have created two
definitions of what `operator` may do — a Rust match for tier 2 and policy files for tier 3 —
which can drift apart silently. That is the same dual-surface defect this record rejects for the
role hierarchy.

There is no trait. One `authorize()` over one engine. Extracting an interface from a working
implementation is cheap if a second engine is ever wanted; predicting the right seam in advance is
not.

### Consequences

- **Tier 1 exercises the authorization path tier 2 depends on.** Under the three-implementation
  design, tier 1 would have been testing code that tier 2 never runs. This is the same reason both
  UI builds run `IMMORTAL_AUTH_MODE=oidc` in D8: one tested path beats two that are supposed to
  agree.
- **Tier 2 is on the critical path for `auth-plan.md` §9.** It cannot ship until the schema, the
  policy set, the entity builders and the loader exist. Tier 1 can ship before any of it, because
  with every caller holding `admin` the baked policy permits everything.
- **Compile-time exhaustiveness is lost and must be replaced.** A Rust match refuses to build when
  an `Action` has no row; Cedar merely denies. Startup must therefore refuse to boot unless every
  `Action` variant is named by at least one loaded policy. Without it, adding a route makes it
  unreachable in production with no error anywhere.
- **The spike must confirm that `cedar-policy` 4.15 parses a schema and a `PolicySet` from `&str`,
  not only from a path.** The whole baked-in approach rests on it, and the crate is not present in
  this checkout, so it is unverified. Confirm before anything else in §9 is written.
- Decision 0001's **D6 — where policy lives** — is answered for the default case: in the binary.
  It remains open only for the override mechanism, which is tier 2 and 3 configuration.

## D10 — The UI is one codebase with two build targets

A static export for tiers 1 and 2; a Node build for tier 3 with Better Auth mounted. Not two
repositories and not two codebases.

- **CI builds both on every commit.** The failure mode is silent otherwise: someone imports the
  Better Auth *server* instance into a shared module, the Node build stays green, and the static
  export breaks for whoever deploys tier 1 next.
- **The issuer and client id are read at runtime, not baked in.** One static artifact has to serve
  operators with different issuers, so it fetches a `config.json` at boot or has values substituted
  into the container at start. Baking them in forces a rebuild per operator.
- **Tier 1 needs a no-identity path through the UI**, not a fake login: no login screen, management
  screens hidden. That is conditional rendering, but it is real surface and it should be designed
  rather than discovered.

### This answers decision 0001's D5

D5 asked whether the UI has, or can get, an OIDC client. **It gets one**: Authorization Code +
PKCE in the static build, which needs no client secret and so does not compromise a static
artifact. Tiers 2 and 3 both use it; only the issuer differs. D5 is no longer a gate on the auth
plan.

---

## Already true in code

Nothing below needs building. Verified at 83 passing tests
(`RUSTFLAGS="--cfg tokio_unstable" cargo +nightly test --lib --bins --tests`).

- `IMMORTAL_AUTH_MODE` has **no default**; an unset value is a startup error
  ([auth/config.rs](../../src/auth/config.rs)). A deployment cannot run unauthenticated by
  forgetting to configure it.
- `DisabledVerifier`, `OidcVerifier` and `StaticTokenVerifier` behind one `Verifier` trait
  ([auth/mod.rs](../../src/auth/mod.rs)).
- `OidcVerifier`: JWKS with timed refresh, keys retained across provider outages, exact issuer,
  audience containment, leeway, a token-lifetime ceiling, an asymmetric-only algorithm allowlist
  including EdDSA, and symmetric keys dropped at JWKS parse time.
- Configurable claim names with dotted-path lookup for nested claims, exact key taking precedence
  ([auth/oidc.rs](../../src/auth/oidc.rs)).
- `RoleMap`, strict: an unmapped provider group grants nothing.
- `AuthLayer`, which puts a verified `Identity` into request extensions and answers 401 or 503
  ([auth/layer.rs](../../src/auth/layer.rs)). **Installed** on `/api` via
  [`api::router_with_auth`](../../src/api/mod.rs), the single composition point `main` and the
  route tests share, so the layer cannot be dropped from production without failing
  `the_shipped_router_authenticates_before_dispatch`.

## Tier 3 work that does not exist

- The Better Auth service, its SQL schema and its migrations.
- The management UI.
- `jwt: { audience: "immortal" }` on the Better Auth side. Its default sets `iss` and `aud` both to
  the base URL, which makes Immortal's audience check vacuous — and if Better Auth's OAuth Provider
  plugin is ever enabled, a *session* token would satisfy a check that only looks at signature,
  issuer and audience.
- Startup validation of `IMMORTAL_AUTH_ROLE_MAP` targets against the known role set. A typo yields a
  principal whose role no policy mentions, which at runtime is indistinguishable from having no
  role.

## Still open

1. **Does tier 2 support more than one issuer at once?** `OidcConfig` holds a single exact issuer.
   One per deployment is assumed; a deployment federating two IdPs is not supported and should be
   either ruled out here or designed.
2. **SQLite or Postgres as tier 3's documented default.** SQLite removes a component; Postgres is
   what an operator running one already has.
3. **Decision 0001's D7** — what actually reaches ports 3001, 10000 and 6669 under the production
   manifests. Unchanged by this record and still the highest-leverage unanswered question: anything
   reaching 10000 performs the same mutations tier 2 and 3 authorize on 3001.

## Non-goals

- Replacing Redis, or making it optional. The data layer uses hashes, lists, streams and
  server-side Lua.
- Tier 1 with policy files. If an operator wants policy, they want tier 2.
- A fake logged-in user in tier 1. Every caller is admin; the UI should say so rather than invent an
  identity.
