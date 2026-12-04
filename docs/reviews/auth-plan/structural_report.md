# Structural Review — `docs/auth-plan.md`

**Rubric:** document structure. 3 blockers, 11 majors, 9 minors.

> Reviewer note: this rubric's adapter had no write tool; the orchestrator transcribed the report.
> **[verified]** marks claims the orchestrator independently re-checked.

## Verified clean

All 34 markdown links resolve. The dead `[model.conf](../model.conf)` link that decision 0001 item 7
flagged **has been fixed** — line 32 now reads `` `model.conf` (a Casbin model) has been **deleted**
per [decision 0001](...) D1 `` with no link. §9's 9.1–9.5 depth is justified (18/26/13/16/13 lines,
each separately cited). Route arithmetic is internally consistent: §2's 29 registrations = §9.2's 17
rows = §18's "remaining 28" after one is wired. **[verified: 29 registrations, catalog complete.]**

## ⬤🔴 Blockers

### B1 — §8 line 170 cites a §5 non-goal that §5 does not contain

> "Rejects a token whose `exp - iat` exceeds a configured maximum, since **§5 accepts no revocation**
> and relies on short lifetimes."

**[verified: `grep -n 'revoc' docs/auth-plan.md` returns exactly one hit — line 170 itself.]** §5's
nine bullets never mention revocation, token lifetime, or logout. So the sole justification for the
max-lifetime check points at nothing, and "no revocation" — a significant limitation given §5 also
rules out any session or credential store — is nowhere declared as a non-goal. `mtls-plan.md` gives
revocation its own section (`## 12. Revocation`). Add the §5 bullet or drop the citation.

### B2 — §14 lists the same README work as both outstanding and already done

Under **Modified:** *"`README.md` (remove the `jwt.pem` step, amend the Casbin todo)"*. Thirty lines
later, under **Already applied on sign-off of decision 0001, so not work this plan still carries:**
*"`README.md` repointed at Cedar and this plan, and its `jwt.pem` section corrected"*.

These are the same two edits. **[verified: both passages are present in §14, and decision 0001's
applied-edits items 1–2 confirm the work is done — `README.md:217` is now
`[ ] Security (Cedar) - see docs/auth-plan.md`.]** §14's **Modified** list is the implementer's work
list; a completed item in it means the first person on this plan redoes finished work or stops to
find out. One entry must go.

### B3 — §11 is a hard gate owned by a document that does not exist, and the plan never says so

> "This plan cannot be implemented against the current API... they must land first —
> `http-port-prerequisites.md` owns them."

**[verified: all four companion documents are MISSING — `docs/http-port-prerequisites.md`,
`docs/ws-authz-plan.md`, `docs/ws-fanout-fix.md`, `docs/worker-plane-transport.md`.]** Only the
transport document is hedged honestly ("They land here when the transport document lands"), and only
because decision 0001 D4 names it. The other three are asserted in the present indicative ("owns
them", "belongs in") with no indication the owner is vapour.

Since §11 + §16 phase 1 make `http-port-prerequisites.md` **the critical path for the entire plan**,
a reader following phase 1 → §11 → that filename hits a dead end with no signal that they are the
one who has to write it. The structural fix is a section the document lacks entirely: a
**companion-document register** (name, status, what it owns, which §16 phase it blocks). §14 "Files"
is the natural home and lists none of the four as Created.

## 🟡 Major

- **M1 — §5 is a 47-line catch-all that cannot be read front to back.** Longest section in the
  document, forward-referencing §9.3, §10, §12, §13 and §15 from position 5 of 18, and carrying
  content belonging to three other sections: threat-model content (the sharpest risk statement in
  the document — "port 10000 must be unreachable... which makes HTTP authorization decorative in a
  deployment that exposes it" — sits in the non-goals while §3 hands the reasoning forward),
  current-state content with source links (`service.rs:129`, `:143`), and ownership content
  restating decision 0001 D4 in prose.
- **M2 — §5's "§13 and §15 explain what replaces each" is misdirected for two of five items.** Hot
  policy reload is explained in **§9.5** (which points back to §5, closing a loop with no answer in
  it); shadow mode is explained in **§16**. Cite §9.5, §13, §15 and §16.
- **M3 — §12 is a middot run-on where the house style is a table.** `mtls-plan.md` §14 is an
  eleven-row table (Variable | Default | Applies to | Meaning). §12 states a default for exactly one
  of fifteen variables, a value domain for two, and nothing for the other twelve. The claim "Every
  variable this plan references appears in that list" is a completeness check the format makes
  unverifiable at a glance — which is precisely what a table would deliver.
- **M4 — §14 is four sections under one heading** — file paths, HTTP endpoints (not files), handler
  deletions carrying a design rationale, an already-applied changelog, and a Dependencies block —
  and it strands an open decision: "state which stack the JWKS client uses" is an unassigned
  question with a deployment consequence, and §17 does not contain it. Compare §11's "Decide whether
  they survive", which *was* lifted into §17 as item 4.
- **M5 — §10 and §11 use unnumbered bold run-in headings, then get cited as if atomic.** §9.2 cites
  bare "(§11)" **five times**, each meaning one bullet of seven. §5's "(§10)" means constraint 1
  only; §6's means §10's fourth block only. Number them §10.1–§10.4 and §11.1–§11.7; §9 already
  proves the document can do this.
- **M6 — startup validation is authored in four places** (§9.4, §9.5, §12, §18) with §12 the only
  complete list, and it re-specifies rather than cites. Related: `mtls-plan.md` has a
  `## 16. Failure modes`; this plan has none, and JWKS-unreachable-at-startup vs at-refresh, provider
  outage, clock skew and mid-session expiry are scattered or absent. §16 phase 3's gate says "no
  token-expiry churn" while nothing specifies what the server does on mid-session expiry.
- **M7 — §11 sits eleventh but is the document's first work item**, and §15 hides an unlisted
  prerequisite of exactly §11's kind: the `AppState`/`KubeClient::try_default()` seam, declared
  "part of this work, not an assumption" but absent from §11, absent from §16's phases, and
  unassigned to an owning document. "Part of this work" without a phase is unschedulable.
- **M8 — §9.2 breaks its own one-row-one-action contract.** `| GET /workers, /task-queues |
  ReadWorkers, ListTaskQueues | System |` is two routes with **two different actions** in one row,
  no stated pairing. **[verified: both routes exist, `src/api/v1/mod.rs:31,38`.]** §10 says `ROUTES`
  holds `{ method, path, action: Option<Action> }` — one action per path — so the row cannot be
  transcribed without guessing, and §15's "one request per §9.2 row" under-counts by one test. Split
  it. Secondary: `GET /crons` is a collection route given a singular `Cron` resource, where
  `GET /history` was given `System` for the same reason; the Resource column cannot express
  "collection".
- **M9 — no design-principles section and no request-path overview**, both present in the house
  reference (`alerting-system-plan.md` §4 and §5). Five load-bearing invariants live in five
  different homes. Nowhere is credential → `AuthLayer` → extensions → handler → entity →
  `authorize()` → `AuthzPerformed` → response middleware → audit shown as one picture.
- **M10 — §4's latency goal is orphaned.** "measured rather than asserted" has no instrument: §13
  rules out histograms, §15 has no benchmark, §16 has no latency gate.
- **M11 — §3's closing priority list is §4's content, and neither section is cited by anything
  else.** §9.3's role split, §16's phase ordering and §18's slice selection are each argued on their
  own terms; the three-priority ranking that would justify all three is never invoked.

## 🟢 Minor

§9 has no lead-in sentence (the only numbered-subsection section, and the most-cited). §2's "Where"
column mixes links, a bare filename, a shell command (`grep healthz\|fn health → 0 hits`) and an
em-dash. §16's table cells carry paragraph prose where the house reference uses `### Phase N`, and
two trailing paragraphs already spill rationale out of the table. §9.2's last row, "socket connect",
is not a route in a table headed **Routes**, and §15's per-row integration rule cannot apply to it.
The health/readiness endpoints are referenced by five sections and specified by none — two consumers
assert a field in a payload the document never defines, and the auth-mode/bypass flags they expose
are a pre-auth information disclosure nobody notes. **§4's "multi-tenancy later is a keyspace
migration" contradicts §5's "the Redis keyspace is untouched... re-keying those maps"** — and
decision 0001 D3 backs §5, so §4 names the wrong future work. §9.5 re-specifies §12's startup
contract (`ValidationMode::Strict` appears only in §9.5 while §12 reads as authoritative). The
decision-0001 consequences are stated three times (§2, §6, §14), with §14's copy the most complete
and verified accurate. §6's Casbin cell is a seven-line four-topic essay beside one-to-three-line
rows.
