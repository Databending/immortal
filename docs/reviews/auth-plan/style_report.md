# Style Review — `docs/auth-plan.md`

**Rubric:** technical writing, against the house reference `docs/alerting-system-plan.md`.
3 blockers, 15 majors, 11 grouped minors.

**Overall:** dense, evidence-cited, mostly in house voice. Two systemic problems: it narrates its
own candour and litigates its predecessor where neither helps an implementer; and several normative
statements are scattered in forms that contradict each other. **The contradictions, not the prose
texture, are what would break an implementation.**

> Reviewer note: this rubric's adapter had no write tool; the orchestrator transcribed the report.
> **[verified]** marks claims the orchestrator independently re-checked.

## ⬤🔴 Blockers

### B1 — §12's startup check contradicts §16 phase 2's gate; the server cannot boot

§12: *"Startup refuses to proceed when: ...the bind address is non-loopback without
`IMMORTAL_TLS_TERMINATED_AT_INGRESS=true`."* §16 phase 2: *"Server boots unchanged with no new
config."* **[verified: `src/server.rs:1707` binds `0.0.0.0:3001`.]** The two cannot both be
implemented.

**Replacement for §12:** "...or the §9.4 `forbid` pass fails. **When `IMMORTAL_AUTH_MODE=oidc`,**
startup additionally refuses a non-loopback bind without `IMMORTAL_TLS_TERMINATED_AT_INGRESS=true`;
under `disabled` it logs the same condition at `warn` and continues, so phase 2 lands without new
config." And in §5's TLS bullet, append "once `IMMORTAL_AUTH_MODE=oidc`."

### B2 — §7's `forbid` prohibition cites a §9.4 rule that does not exist and a check that cannot detect it

§7: *"They may appear in `permit` conditions, never as the guard of a `forbid` (§9.4)."* §9.4's three
rules say nothing about token-sourced values; rule 2 is only a preference. And the startup pass tests
attributes "not guaranteed by §9.1" — but §9.1 governs **resource** attributes, while token claims on
the principal *are* guaranteed by the verifier, so they pass. The §7 prohibition is unenforced while
the cross-reference implies enforcement. Three strengths ("never", "prefer", "not guaranteed by
§9.1") for one rule.

**Replacement — add §9.4 rule 4:** "No `forbid` may be guarded on a principal attribute sourced from
a token claim (`roles`, `kind`, `tenant`). Those values are self-asserted by the provider, and a
skipped `forbid` does not prohibit. Express such prohibitions as an absent `permit`." **And amend the
startup pass** to refuse any `forbid` that either "(a) reads a resource attribute not guaranteed by
§9.1 at every call site of the actions it scopes, or (b) reads any principal attribute other than the
entity id and the group hierarchy."

### B3 — §10 constraint 1 gives a reason constraint 2 has already eliminated, leaving two incompatible router shapes

*"must be layered once each — not once globally, which would authenticate the health routes and
verify `/api` twice."* Two defects: a global layer does not verify `/api` twice unless you *also*
layer `/api` (the clause describes mixing both strategies), and the only stated objection — health
routes — is exactly what constraint 2 already solves. The reader cannot tell which router to build.

**Replacement:** "`AuthLayer` must cover two disjoint path sets: `/api/*`, and the engine.io HTTP path
`/socket.io/*`, which sits at the router root rather than under `/api`. Apply it to each sub-router
separately. Do not apply it globally with `Router::layer` on the merged router: a global layer would
also wrap any future root-level route, and applying it both globally and per-sub-router verifies
every `/api` request twice."

## 🟡 Major (with the rewrite each needs)

- **M1** — §9.2's `/logs` row uses a `Worker` resource §9.1 never defines and §5 defers. Rewrite the
  cell to gate it on §17.4 and name `Immortal::Worker::"{instance_id}"` only if it survives.
- **M2** — §9.1's "returns an error" is readable as 403 or 500, and the choice is load-bearing: a 403
  reports a policy decision never made and contaminates §16 phase 5's denial-rate gate. **Rewrite:**
  "A handler that cannot supply the full set returns **500 with an audit record, never 403** and
  never a Cedar call with the attribute omitted." Then delete "This is the correctness-critical rule
  in this plan" — a subjective ranking that also collides with the document's other sense of "rule".
- **M3** — §12's "loudly logged" where §8 gives an exact cadence ("warns at startup and every 60 s").
  **Rewrite:** "the server logs at `error` on startup and every 60 s, reports the bypass from
  `/healthz`, and refuses to start if `IMMORTAL_AUTH_MODE=disabled` is also set."
- **M4** — §4's 100 µs goal is unmeasurable under §13. **Rewrite:** "established by a `criterion`
  bench over `verify` plus `authorize` on the §18 route, run in CI. §13's counters cannot measure
  latency, and this plan adds no histogram."
- **M5** — §16 phase 4's gate is near-unfalsifiable: under a wildcard `permit` with no `forbid`, the
  only possible denials are §9.4 rule 3 diagnostics failures, so "no denial that should have been an
  allow" is satisfied by default. **Rewrite:** "Five consecutive working days of `audit=all` in which
  every row of §9.2 appears at least once, every distinct `cedar_id` observed maps to a non-empty
  role set, and `authz_denied` is zero."
- **M6** — five instances of narrating its own frankness: "Consequence, stated plainly", "Consequence
  to accept explicitly", "Three constraints, stated rather than sketched, because the superseded
  plan's router snippet got all three wrong", "are not claimed to be", "could only have proven...
  anyway". The house reference states requirements and stops. Each has a shorter replacement.
- **M7** — litigating history. **Three passages earn their place and should stay:** §5's "already in
  the schema" correction (decision 0001 flags that defect as real and unowned), §9.5's
  `Authorized<Action::KillWorkflow, _>` note (a concrete compile-level trap), and §10's "walks the
  router" note (warns off a plausible test that cannot be written). **Four should go:** §7's tenant
  bullet buries its operative content behind the history of an earlier draft of *this same
  document*; §5's "Several were the sole source of a review blocker" is unactionable without the dead
  document; §9.3's policy-comment requirement stands alone without the anecdote; §7's D2 parenthetical
  litigates the decision record's internal drafting.
- **M8** — §5's deferral pointer loops and misroutes two items (reload → §9.5, shadow → §16).
- **M9** — §12's six-line middot run of fourteen variables carries a completeness claim checkable
  only by eye. **Rewrite as a table:** `Variable | Required when | Default`, and drop the claim — a
  table makes it visible instead of asserted.
- **M10** — §6's "the failure mode most likely to cause an outage here" is an unranked guess when
  concrete evidence sits one file away. **Rewrite:** "The repo has already produced the failure this
  catches: `model.conf` sat committed and unreferenced while two plans specified different engines."
- **M11** — §6's gateway row hedges ("worth keeping as a complement") where every other row rejects
  cleanly. **Rewrite** to reject and add "Gateway rules remain available to operators as defence in
  depth; this plan specifies none and depends on none."
- **M12** — §14 ends in an unassigned instruction. **Rewrite** to decide it ("the JWKS client uses
  `native-tls`") and add the question to §17 if it is genuinely open.
- **M13** — §7's opening is a subjectless fragment that §16 later quotes as a named invariant.
  **Rewrite:** "Only a `Verifier` implementation constructs an `Identity`. No other code path may
  build one, and no field may come from request-controlled data read outside a verifier."
- **M14** — §9.4's "Three rules follow" collides with "access rules" in §4 and §6. **Rewrite:**
  "Three authoring constraints follow."
- **M15** — the request path is never shown whole; it is distributed across §8, §9.5, §10 and §13.
  The house reference solves exactly this with a ten-line `text` fence. **Add one to §10** showing
  CorsLayer → AuthLayer (verify, `Identity` into extensions, `AuthzPending`) → handler (entity
  construction, metadata fetch) → `authorize` → `AuthzPerformed` → response middleware (2xx +
  `AuthzPending` → 500) → response.

## 🟢 Minor, grouped

**N1 one actor, four names** — `caller` and `principal` used interchangeably, including in adjacent
rows of one table (phase 3's "Every known caller", phase 4's "every principal"). Standardise on
`principal` for the authorization subject. Related: §7 names the field `subject`, defines `cedar_id`
as `"{issuer}|{subject}"`, and §9.1 writes the same id as `"{issuer}|{sub}"` — use
`Immortal::User::"{cedar_id}"` so there is one construction.
**N2** §3's "destructive operations" → "destructive actions" (`Action` is an enum).
**N3** §13's "Tokens, credentials and workflow payloads" — a token *is* the credential here.
**N4** §2's unqualified "namespace" reads as the tenancy axis after §7 reserves it → "the Socket.IO
namespace is `/api`".
**N5** citation-format drift: full-path basename, bare basename, and no line at all coexist
(`[metrics.rs](../src/metrics.rs)` beside `[server.rs:124-183]` in one cell). Normalise, and give
`metrics.rs` a line. Two §2 rows cite no file.
**N6** jargon: "altitude" twice plus "workstream" in the status header; "config surface"; "house
pattern" (names them two clauses later anyway); "before touching breadth".
**N7** subjective judgments to replace with measurable ones: "cleaner than classifying them",
"mechanical, independently reviewable units", "safe and useless", "nothing else is".
**N8** over-long sentences burying the operative clause — §5's gRPC bullet is 13 lines with the
requirement ("port 10000 must be unreachable from outside the cluster") in the fifth sentence; lead
with it. §5's multi-tenancy bullet is one 60-word sentence; split at "so". §17.6 has a comma splice.
**N9** tally-keeping: §17.6's "Three separate plans have now asked it independently."
**N10** §12's "phase 1" should be "phase 2".
**N11** §6's Casbin row duplicates §14's applied-edits list with a hard-to-parse slash stack.
