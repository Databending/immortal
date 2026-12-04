# Zoom-Out Review — `docs/auth-plan.md`

**Rubric:** simplicity and scope. **Verdict:** markedly better than its predecessor; problems are
concentrated in **sequencing**, not design. 2 blockers, 8 majors, 6 minors.

> Reviewer note: this rubric's adapter had no write tool, so the orchestrator transcribed the report.
> Claims marked **[verified by orchestrator]** were independently re-checked against the source.

## ⬤🔴 Blockers

### B1 — §11 is one monolithic gate, but only one of its seven bullets blocks the §18 slice, and two are breaking changes §16 phase 1's own gate forbids

§11: *"This plan cannot be implemented against the current API... they must land first."* §16 phase 1
gates on *"Existing suite green; no API consumer broken."*

1. **The gate is unsatisfiable by its own content.** Bullet 1 replaces `BlobRef.path` with a typed
   reference — a wire-format change to `GET /history/blob` (`BlobRef { path, encode }`,
   `src/api/v1/server.rs:72-75`, consumed as a raw Redis key at `:158`). Bullet 5 says of
   `/activity/run`: *"Rename it."* Both break consumers by definition.
2. **Six of seven bullets are preconditions of individual §9.2 rows, not of the plan.** Blob typing
   blocks only the two blob rows; the cron id fix only `PATCH /crons/{id}`; the `FetchLogs` decision
   only the `/logs` rows; pagination only `GET /history`. The only thing §18's slice needs is a
   narrow slice of bullet 6 — `kill_workflow` returns `impl IntoResponse` and swallows errors into
   `Json(())` (`src/api/v1/server.rs:118-133`), so a 403 has nowhere to go.
3. **The cost of the misordering is what §3 calls urgent.** Nothing in §3's exposure list is
   protected until a pagination rewrite, a blob redesign, and a still-open product decision
   (§17 Q4) all land.

**Fix:** demote §11 to a per-row precondition column in §9.2. Phase 1 becomes "every handler returns
`Result<_, AppError>`" plus the `update_cron` path/body fix — both non-breaking. Each remaining item
lands immediately before the row it unblocks.

### B2 — §18's first slice lands the chokepoint and a fully-classified `ROUTES` at once, turning the other 28 routes into 500s

§18 item 4 classifies *"every route"*; item 5 wires `authorize` into *"exactly one"* handler; item 6
adds the chokepoint, which §10 defines as converting *"any 2xx still carrying `AuthzPending` into a
500."* **[verified by orchestrator: 29 route registrations in `src/api/v1/mod.rs`.]**

Those three are mutually inconsistent: 28 routes would 500 on first request. The only escape in the
plan is marking them `Unauthenticated`, which §10 defines as an assertion that the route needs no
authorization — false for 28 privileged routes, and it voids the structural guarantee for the whole
migration window (phases 2–5). §18's claim that the remaining 28 *"land as mechanical units"* needs a
third state the plan never names: a per-route `Enforced`/`Pending` flag, chokepoint firing only on
`Enforced`, with a startup log of the `Pending` count. Cheap, but it changes `ROUTES` — the plan's
central mechanism — so it belongs in §10.

Note §16 phase 2's gate (*"Server boots unchanged... chokepoint test green"*) passes under the broken
arrangement, because booting is not serving.

## 🟡 Major

**M1 — §9.4's startup `forbid` analyzer validates policies the plan has decided not to write.** §9.3
ships three permit-shaped roles and no `forbid`; §9.4 rule 2 prefers an absent `permit` over a
`forbid`. The pass needs an AST walker plus a machine-readable model of per-call-site attribute
availability — and the §9.1 contract is prose only, so the cost is understated. **Strictly stronger
and ~one line: refuse to load any policy containing `forbid` in v1.** Keeps rules 1 and 3, makes the
failure mode unreachable rather than analytically checked.

**M2 — §11's cursor pagination is justified by a principal that does not exist in this version, and is larger than stated.** §9.3 gives `viewer` *"every read action"* and §5 says *"all three may read
everything"*, so the derived task-queue set is always "all" and no post-filtering occurs.
**[verified by orchestrator: pagination is offset-based and implemented in Lua —
`Script::new(include_str!("lua/get_all_workflows.lua"))` with `.arg(offset).arg(limit)` over a Redis
index key, `src/history_metadata.rs:253-306`. `get_all` does accept `task_queues` (`:308-317`), so
that half of the plan's claim is correct.]** Converting to cursor pagination rewrites the Lua script
and the index ordering contract — a storage-layer change sitting in a phase whose rollback reads
*"Revert; independent of auth."* **Fix:** cut it; move it to whichever document enables queue-scoped
read policy.

**M3 — `IMMORTAL_POLICY_BYPASS` is redundant with a remedy the plan already guarantees.** §9.5 says
restart to reload; §16 phase 5's rollback is already *"Restore the wildcard policy."* Both need a
restart and deployment-level access. The bypass buys nothing while costing a mutual-exclusion check,
a health field, and the most dangerous foot-gun in a 15-variable surface. Cut it; document
"swap in `99-breakglass.cedar` and restart."

**M4 — `DisabledVerifier` is the shipped default and the plan never says what `Identity` it emits.**
§12 defaults `IMMORTAL_AUTH_MODE` to `disabled`. Subject, tenant and especially `roles` are
unspecified. If it emits `admin`, the default configuration is "every anonymous caller is an
administrator" and §4's fail-closed goal is violated by the default; if it emits no roles, §9.3
denies everything and §8's claim that *"policy bugs surface in development"* is false. Also: §16
defends phase 4 as introducing *"no synthetic anonymous identity"*, but `DisabledVerifier` is exactly
that, laundered through the trait. State the emitted principal explicitly.

**M5 — audit is §3's second-ranked property and has neither a test nor a sink.** §13 defers the sink
(*"`tracing` to stdout"*); §15 lists no audit test; yet §18 claims the slice exercises *"audit"*.
§16 phase 4's gate — *"A full business week of audit showing every principal and action"* — cannot be
evaluated against unsinked stdout. Add one assertion (a denial emits an `immortal::audit` event with
expected fields) and name phase 4's collection mechanism, or demote audit from §3's ranking.

**M6 — §16 phase 6 duplicates phase 3, and its rollback does not work.** If `AuthLayer` covers
`/socket.io/*` from installation (§10 constraint 1), Socket.IO *authentication* happens in phase 3 by
construction, so phase 6's *"Revert the connect middleware"* cannot roll it back. More usefully:
every existing socket client breaks at **phase 3**, not 6 — including the pure-WebSocket clients §10
declares unsupported. Surface that in phase 3's gate; collapse phase 6's `UseEventStream` into phase
5. Six phases become five.

**M7 — a socket authenticated once at upgrade, with no revocation, is an unbounded-lifetime
credential.** §8 makes short token lifetimes the entire revocation story; §5 removes per-event authz.
A connection checked once at the HTTP upgrade then streams indefinitely, so a departed employee's
socket keeps receiving every workflow's logs long after their token expires. Removing per-event authz
is right; the missing piece is cheap — disconnect at `Identity.expires_at`. Phase 6's gate already
anticipates the symptom (*"no token-expiry churn"*) without specifying the mechanism causing it.

**M8 — §4's 100 µs budget has no instrument and a documented exception.** §4 says *"measured rather
than asserted"*; §13 says there is no histogram support and lists only outcome counters; §15 lists no
benchmark; and §9.1 deliberately adds a Redis read. Either scope it to verification plus Cedar
evaluation with one `criterion` bench, or cut the bullet — no decision in the plan turns on it.

## 🟢 Minor

- **m1** — §14 creates `GET /api/v1/auth/metrics`, inside the path `ROUTES` is folded from, but §9.2
  ("the contract") does not classify it. Add the row or drop the endpoint.
- **m2** — §9.2's combined `PATCH /crons/{id}`, `/{id}/status` row is wrong for the second route.
  **[verified by orchestrator: `update_cron` takes `Path(_cron_id)` and discards it
  (`src/api/v1/cron.rs:49-59`); `update_cron_status` takes `Path(cron_id)` and USES it, with a
  `Json<CronStatus>` body carrying no id (`:61-71`).]** So that route's resource comes from the path,
  needs no §11 fix, and is not a bypass. Split the row.
- **m3** — §10 constraints 1 and 2 are redundant; given constraint 2, one global `AuthLayer` applied
  after `nest("/api")` and after the socketioxide layer covers both paths exactly once.
- **m4** — `IMMORTAL_AUTH_TENANT_CLAIM` is a knob with zero behaviour in this version; hardcode the
  claim name until enforcement arrives.
- **m5** — §9.2's `/blob/download` should be `/history/blob/download`; §10 makes this table the
  literal source of `ROUTES`.
- **m6** — §18 depends on an unlisted refactor bigger than §15 implies. **[verified by orchestrator:
  `KubeClient::try_default().await?` then `CronManager::new(kube_client)` at `src/server.rs:1609-1610`;
  `ImmortalService` holds `cron_manager`, and `AppState` holds `immortal_service`.]** It is not a
  "test constructor" — it requires `CronManager` to be constructible without a kube client, or
  `cron_manager` to become optional on a core struct. §18 item 7 cannot exist without it; make it
  item 0.

## Checked and found sound — do not re-litigate

§2's code claims where checked (`pub_key`/`jwt.pem` `.expect("no file found")` at
`src/server.rs:510-522`; two `CorsLayer`s at `:1680`/`:1697`; `/api` namespace at `:1691`; 29 route
registrations; empty undeclared `src/middleware/`). §14's note that `AppError::Error`'s body has no
`type` field (`src/error/mod.rs:95-118`). §11 bullets 1, 2 (for `update_cron` only), 5, 6, 7 all
accurate, including `run_workflow`/`run_activity` printing the whole body and `.unwrap()`ing
(`src/api/v1/run.rs:12-20, 33-41`). §9.5's rejection of the extractor-based variant, §10's rejection
of a router-walking test, §16 phase 4 as a shadow-mode replacement, and §14's deletion of the three
echo handlers are correct simplifications. No finding touches D1–D4.
