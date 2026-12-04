# Orchestrator verification notes — `auth-plan.md`

Checks run directly by the review orchestrator, not by a Goldfish reviewer. These exist because the
EGM rubric agents have only `Read`/`Grep`/`Glob` — they cannot run `cargo tree`, reach crates.io, or
read a crate's source. Every claim below was executed, not reasoned about.

## Verified CORRECT — do not re-litigate

| § | Claim | Evidence |
|---|---|---|
| §2 | "29 route registrations" | `grep -c '\.route('` on `src/api/v1/mod.rs` = **29** exactly. |
| §9.2 | The action catalog is the contract | **Complete.** All 29 registered routes map to a catalog row; no catalog row names a route that does not exist. Enumerated and diffed by hand. |
| §14 | `[dev-dependencies]` does not exist in `Cargo.toml` | Only `[dependencies]`, at line 9. |
| §14 | `arc-swap`, `async-trait`, `ipnet`, `subtle`, `reqwest` already in `Cargo.lock` | 1.7.1, 0.1.89, 2.11.0, 2.6.1, 0.12.24 respectively. |
| §14 | `rust-s3`'s HTTP client is `reqwest 0.12.24` | `cargo tree -i reqwest` → `rust-s3 v0.37.2`, `sentry v0.46.0`. Version exact. |
| §14 | `reqwest` already carries `native-tls`, so a `rustls-tls`-only stack is unachievable | `cargo tree -i native-tls` → `native-tls v0.2.14` under `reqwest`, `hyper-tls`, `tokio-native-tls`, `attohttpc`, `sentry`. |
| §14 | `cedar-policy` 4.15, `jsonwebtoken` 12, `toml` are genuinely new | Absent from `Cargo.lock`. Both versions are the current `max_stable_version` on crates.io (cedar-policy 4.15.0, jsonwebtoken 12.0.0), so the plan is pinning current, not stale. |
| §9.4 | Cedar skips a policy whose condition errors; `satisfied = false` | **Confirmed in source.** `cedar-policy-core-4.15.0/src/authorizer.rs:56` declares `enum ErrorHandling { #[default] Skip }`; line 136 is `ErrorHandling::Skip => false`. Doc comment: "The decision will be as if the erroring policy did not exist." |

## Corrections and strengthenings

**§9.4 understates its own case — fail-open is not configurable.** The plan presents `Skip` as the
behaviour Cedar happens to have. In 4.15.0 `ErrorHandling` is a **private** enum (`enum`, not
`pub enum`) with exactly one variant, held in a private `Authorizer::error_handling` field. There is
no public API to select a fail-closed mode and no second variant to select. The upstream comment says
other modes "were debated during development" and the enum is kept only as a hook for adding them
later.

Consequence for the plan: §9.4's three rules plus the startup `forbid` pass are not the *preferred*
mitigation, they are the **only** mitigation. That raises the startup pass from good practice to
load-bearing, and it should be stated that way — an implementer who reads §9.4 as describing a
default might reasonably go looking for the knob that turns it off. There is none.

**§14 under-attributes `native-tls`.** The plan pins the problem on `rust-s3`. `sentry v0.46.0`
depends on `reqwest` *and* `native-tls` independently. So the feature-unification argument holds even
if `rust-s3` were dropped or re-featured — the plan's conclusion is more robust than its stated
reason. Worth fixing so nobody "solves" it by touching `rust-s3` alone.

**§9.2 path notation.** The row reads `GET /history/blob`, `/blob/download`. The registered path is
`/history/blob/download` (`src/api/v1/mod.rs:23`), not `/blob/download`. The abbreviation is
readable in context but this table is declared to be the router's source, so it should carry exact
paths.

## New finding — 🟡 §9.1's "one Redis read" is wrong, and it collides with §4's latency budget

§9.1 accepts a cost it has measured incorrectly:

> "the destructive id-only routes must fetch `WorkflowHistoryMetadata` before authorizing. That is
> **one Redis read** on `DELETE /workflow/kill/{id}` and `DELETE /history/{id}`"

`WorkflowHistoryMetadata::get_opt` (`src/history_metadata.rs:53`) is not one read:

1. `HGETALL` on the workflow meta key — `src/history_metadata.rs:59`.
2. **`LRANGE` on the activities list key — `src/history_metadata.rs:120`, which is OUTSIDE the
   `if full` block at line 124 and therefore unconditional.**
3. Conditional output-blob reads above it (`src/history_metadata.rs:112`).
4. With `full = true`: an `ActivityHistoryMetadata::get_opt` per activity id, **serially, in a
   `for` loop** (`src/history_metadata.rs:128-136`), each of which is itself an `EXISTS` plus an
   `HGETALL` (`src/history_metadata.rs:511`, `:515`).

So the floor is **two** round trips, not one, and with `full = true` it is `2 + 2N` for `N`
activities, issued sequentially.

> **Corrected after the codebase-details rubric reported, and re-verified: I understated this.**
> The per-argument blob reads at `src/history_metadata.rs:92-102` and the output read at `:109-117`
> are **also unconditional**, and each `get_blob_ref` (`src/history.rs:1040`) is `EXISTS` + `STRLEN`
> + a `GET` that loads **up to `max_size`, default 100_000 bytes** (`:1046`, `:1059`). So a
> two-argument workflow is ~**11** round trips and **deserializes up to 100 KB of workflow input and
> output into the authorization path** — which also collides with §13's rule that payloads never
> appear in audit. The floor of 2 holds only when `args_metadata` is absent.

**Why this is more than a pedantic correction:** `full = true` is the established convention at
**7 of 9** call sites, including the only HTTP one (`src/api/v1/server.rs:210`). An implementer
following local convention will write `get_opt(.., true)` and silently put a `2 + 2N` sequential
Redis walk in front of an authorization decision.

**Interaction with §4.** §4 budgets "under 100 µs of fixed cost per request, measured rather than
asserted." §9.1's fetch is not in that budget and the plan never says so. One loopback Redis round
trip is already on the order of the whole budget. Two readings are possible — the budget covers
verification plus policy evaluation only, or it covers everything auth adds — and they differ by
orders of magnitude on exactly the routes §9.1 singles out.

**Fix, which is cheap:** the authorization entity needs only attributes carried in the `HGETALL`
(owner, tenant, task_queue, workflow_type, status). So (a) specify `full = false` explicitly at
authorization call sites, (b) state that §4's budget covers verification and policy evaluation and
that entity-construction fetches are bounded separately, and ideally (c) add a metadata-only
accessor that skips the unconditional `LRANGE` too, since authorization never needs the activity
list. Without (c) the plan is still correct, just two reads instead of one.

## Confirmed correct, bearing on §18's first slice

- `kill_workflow` holds only `State` + `Path<Uuid>` (`src/api/v1/server.rs:118-121`) — §9.1 CORRECT.
- It swallows both error arms into a 200 `Json(())` (`src/api/v1/server.rs:128-132`) and returns
  `impl IntoResponse`, not `Result<_, AppError>` — §11 CORRECT. **A 403 genuinely has nowhere to go
  through this handler today**, so §18 step 5 cannot be done before the §11 signature conversion.
  §18 is already honest about this ("After §11 lands"), so this is a confirmation, not a defect.
- `WorkflowHistoryMetadata::get_opt` already exists, so the §9.1 fetch is reuse, not new code.

## New finding — 🟡 §16 phase 1's gate cannot detect what §11 is most likely to break

§16 phase 1 ships the §11 prerequisites and gates on:

> "Existing suite green; no API consumer broken"

The existing suite is **17 test functions** in the whole crate, and there is **no `tests/`
directory**:

| File | `#[test]` / `#[tokio::test]` |
|---|---|
| `src/log_archiver.rs` | 7 |
| `src/alerting/test.rs` | 3 |
| `src/server.rs` | 3 |
| `src/history.rs` | 3 |
| `src/api/v1/server.rs` | **1** |

One test touches the API layer, and none drives a route end to end. Meanwhile §11 proposes to
replace `BlobRef.path` with a typed reference, change `update_cron`'s id handling, add cursor
pagination to `get_history`, convert four cron routes off `AnyhowError`, and change `kill_workflow`'s
return type. Every one of those is an API-shape change to a route with no test over it.

So "existing suite green" is close to vacuous as a gate for this phase, and "no API consumer broken"
is unfalsifiable until the API consumers are enumerated — which no document in the repo does. The UI
is one; §17.1 does not establish whether there are others.

**Fix:** state that each §11 prerequisite lands with route-level tests for the behaviour it changes,
and that `http-port-prerequisites.md` owns creating the `tests/` tree and the `[dev-dependencies]`
section (§14 already notes neither exists). Otherwise phase 2 inherits the §11 regressions and they
surface as auth bugs.

Note this does not contradict §15, which specifies good tests for the *auth* work. The gap is that
§11 — which the plan says must land **first** — has no test requirement attached to it at all.
