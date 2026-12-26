# Document structure — `docs/authorization-plan.md` (253 lines)

**Verdict: revise.** The mechanism is coherent, the arithmetic checks out, and every link resolves —
the defects are all in the document's boundaries: an unenforceable supersession, one broken pointer,
one self-resolving pointer, an overloaded §3, three missing standard sections, and an orphaned
position in the document graph.

## 1. Full cross-reference resolution table

### Internal pointers (target → target)

| Line | Pointer | Resolves to | Correct? |
| --- | --- | --- | --- |
| 12 | "tested (§1)" | §1 Where this starts | yes |
| 35 | "§5 below is written so that either drops in" | §5 The decision function | yes |
| 37 | "it also shapes §4" | §4 The action catalog | yes, weakly — the no-resource-entity consequence is argued in §3, not §4 |
| 57 | `const CLASSIFICATION … = &[ /* §4 */ ]` | §4 | yes |
| 73 | "satisfies the action (§5)" | §5 | yes |
| 86 | "engine.io … **§7 covers it separately**" | §7 **The audit record** | **NO — off by one. Target is §8** |
| 91 | "**§9.1** required the id-only destructive routes to read `WorkflowHistoryMetadata`" | target §9 is **Non-goals** and has no §9.1 | **NO — unqualified.** It means `auth-plan.md` §9.1; everywhere else the document writes "`auth-plan.md` §9.2" |
| 112 | "§6 wires the identity into it" | §6 P4 | yes |
| 115 | "outside this layer entirely. §8 keeps that honest" | §8 | resolves, but §8 enumerates the two *known* uncovered planes; it establishes no invariant that keeps future root-router routes honest |
| 120 | "(§3 builds no resources)" | §3, first consequence bullet | yes |
| 157 | "rule 1 of §3 handles it at runtime" | §3 rules, item 1 | yes |
| 189 | "Audit record on every decision (§7)" | §7 | yes |
| 192 | "The socket plane (§8)" | §8 | yes |
| 192 | "**Stated as its own invariant, below.**" | nothing — §7 and §8 contain no named invariant | **NO — dangling.** §8 states a *hole*, explicitly undecided |
| 234 | "Unexpressible; see §2" | §2 | yes |
| 237 | "Real, separate, and not a blocker (§3)" | §3, second consequence bullet | yes |
| 244 | "Verify before P1" | §6 P1 | yes |
| 247 | "Both are inside `AuthLayer`" | §1 (implicit) | resolves only by inference |

Three of nineteen internal pointers are wrong or dangling. No circular references.

### Pointers into `auth-plan.md` — dead vs live

| Target line | Citation | Exists? | Status under the target's own header |
| --- | --- | --- | --- |
| 5 | §9, all of 9.1–9.5 | yes (`### 9.1`–`### 9.5`, lines 181–273) | **declared DEAD** |
| 5 | "the chokepoint paragraph of §10" | yes — line 302, the only such paragraph | **DEAD**, unambiguously identifiable |
| 5–6 | §16, §18 | yes (437, 473) | **DEAD** |
| 9–10 | "the rest stands: §7, §8, §10's three layering constraints, §12, §13" | all exist | declared **LIVE** — see B3, B4 |
| 77 | "§10 proposed an `AuthzPending` marker" | yes, §10 ¶4 | **DEAD** — self-declared. Legitimate as litigation of a rejected design, but the paragraph never says "which this document supersedes" |
| 91 | "§9.1 required the metadata fetch" | yes | **DEAD** — and unqualified |
| 119 | "**`auth-plan.md` §9.2's table carried over**" | yes | **DEAD — and cited as the catalog's provenance.** The clear instance of citing your own superseded text as authority |
| 157 | "(`auth-plan.md` §10 is right about this)" re no router enumeration | yes, §10 ¶3 | **LIVE** — but that same live paragraph mandates `const ROUTES` with the router *folded over it*, which the target replaces. Live text, now contradicted |
| 220 | "§10 is right that a handshake-`auth` read is unreachable" | yes, §10 ¶2 | **LIVE** — correct citation |
| 233 | "unchanged from `auth-plan.md` §5" | yes, §5 multi-tenancy bullet | **LIVE** — correct citation, but §5 is in neither of the header's lists |
| 238 | "Policy reload. Restart to reload, **as before**." | §9.5 (dead) and §5 (live) both say it | **ambiguous** — name §5 |
| 248 | "`auth-plan.md` §10 constraint 3" (CORS on 403) | yes | **LIVE** — correct citation |

### Markdown links on disk — all resolve

`auth-plan.md`; `reviews/auth-plan/consolidated_review_report.md`; `decisions/0002-deployment-tiers.md`;
`../src/api/mod.rs` (`router_with_auth` at `:22`); `../src/api/v1/mod.rs` (`router()` at `:13`);
`../src/auth/mod.rs` ×2; `../src/server.rs`; `../src/tls.rs`; `../src/history_metadata.rs` ×2.

Line anchors are exact: `history_metadata.rs#L142` is precisely the `unwrap_or("default")` line
(142–145); `queues.rs#L308` is `get_queues`.

Counts verified: `src/api/v1/mod.rs` has exactly **37** `.route()` registrations; §4's table is
**25 rows / 37 method+path pairs / 21 distinct actions** — "21 actions over 37 routes" is
arithmetically faithful.

## Blockers

**B1 — The supersession is not a partition, so it is not machine-checkable (lines 5–10).**
The header kills §9/§10-chokepoint/§16/§18, then says "The rest of `auth-plan.md` stands: §7, §8,
§10's three layering constraints, §12, §13." Five named sections out of eighteen. `auth-plan.md`
§§1–6, §11, §14, §15, §17 and the remainder of §10 fall in neither list. A reader cannot determine
their status, and three of them are now actively wrong (B4, B10). *Fix:* make the header a complete
per-section disposition table — `§ | status (superseded / stands / amended by) | by what`. Eighteen
rows. Nothing else makes this checkable.

**B2 — `auth-plan.md` carries no forward marker, and nothing in the repo references this document.**
`grep -r authorization-plan` returns zero hits: not `auth-plan.md`, not decision 0002 (whose header
still reads "**Decides for:** `docs/auth-plan.md` §9 and §16"), not `http-port-prerequisites.md` §8
("Relationship to the other documents"), not `README.md`. The target is unreachable from every entry
point, while `auth-plan.md` §9/§16/§18 read as live, reviewed, current design. The house convention
for exactly this exists and was applied before: decision 0001's sign-off item 3 gave `mtls-plan.md`
"a status banner marking §4, §7.1's `subject` field and §8 void … and pointing at this record".
*Fix:* (a) a status banner atop `auth-plan.md` naming the four dead sections and pointing here; (b) a
line in decision 0002's "Decides for"; (c) a row in `http-port-prerequisites.md` §8.

**B3 — The header declares §10's three layering constraints live; §3 and §8 contradict constraint 1.**
Constraint 1: "`AuthLayer` must cover `/api/*` **and** the engine.io HTTP path `/socket.io/*` … must
be layered once each." §1 says the layer runs on `/api` only; §3's RC1 table says `/socket.io` "never
reaches this layer"; §8 presents layering `/socket.io` as *one of two undecided options*. So the
header blesses as standing a constraint the body treats as an open question. *Fix:* move constraint 1
into the superseded set and state that §8 now owns it, or amend the constraint in `auth-plan.md`.

**B4 — "§12 configuration" and "§13 observability" cannot stand as written.**
§12's variable list includes `IMMORTAL_POLICY_DIR`, `IMMORTAL_AUTHZ_AUDIT`, `IMMORTAL_POLICY_BYPASS`
and startup refusals keyed on schema validation and the §9.4 `forbid` pass — all dead with §9. It also
asserts "Every variable this plan references appears in that list", which decision 0002 already
falsifies. §13 specifies a Cedar-shaped audit record (resource, source, policy ids), a
"policy-validation failures" counter, a route `GET /api/v1/auth/metrics` that §4's closed 37-route
table does not classify, and an `IMMORTAL_AUTHZ_AUDIT` default of `denials` only — which contradicts
§7 ("one per decision") and §6 P2. *Fix:* supersede §13 and the Cedar half of §12 explicitly.

**B5 — §6 orders the phases so that P4 violates live, non-superseded text.**
`auth-plan.md` §5 (LIVE) states, in bold: "**It becomes one the moment a queue-scoped policy is
written, so queue-scoped policy must not be enabled until `ws-authz-plan.md` lands.**" §6 schedules
queue scoping as **P4** and the socket plane as **P5**, and `ws-authz-plan.md` still does not exist.
Either the ordering is wrong or that §5 bullet must be superseded and the reasoning restated. Right
now the document ships a phase order its own predecessor forbids.

**B6 — §4's table keys match neither candidate in §10.**
§3 says "The key is (method, axum path template)". §10 Q1 says "The design rests on it being
`/v1/history/{id}`". Q2 says the `v1::router()` option "keeps the table's keys free of the `/api`
prefix" — free of `/api`, not of `/v1`. Every row in §4 is written `/history/{id}` with **no prefix at
all**. The table as rendered is a key set for neither placement option.

**B7 — Broken pointer, line 86: "§7 covers it separately" must be "§8".** §7 is the audit record. As
written it sends the reader looking for socket-plane handling in a section about log fields — and the
sentence is load-bearing, because it is the only thing standing between RC1 defect 4 and this design.

**B8 — Self-resolving pointer, line 91: bare "§9.1".** The target's §9 is Non-goals with no
subsections. Qualify as "`auth-plan.md` §9.1", consistent with lines 119, 157, 220, 233, 248.

**B9 — Three mandatory areas of the feature-spec standard have no home.**
- **Goals:** absent. §9 is "Non-goals" with no counterpart; the goal exists only as the last clause of
  §1. The standard requires "Goals & Non-Goals".
- **Alternatives Considered:** absent as a section. The only alternative litigated is the
  predecessor's own `AuthzPending` design, inside an H3 of §3. §2 *declines* to decide
  engine-vs-table; §8 names "Two options, undecided"; §5 argues against a config file in one
  paragraph. The standard's Alternatives Rule is a stated fail condition. Compare `auth-plan.md` §6, a
  five-row alternatives table — the house pattern exists and was dropped.
- **Risks & Mitigations:** absent as a section; the content is spread over §3's "What it cannot do",
  §8, §9 and §10.

**B10 — The mechanism this document specifies is rejected by two live rows of `auth-plan.md` §6.**
§6 (LIVE by omission) contains: "**A role enum in Rust** | … Rejected because every rule change
becomes a deploy" — exactly the target's §5 — and "**Authorization as a tower layer** | Rejected: the
resource for most routes comes from a path parameter … which a layer cannot see without re-parsing the
request" — exactly the target's §3. The target's §2 and §3 supply the rebuttal (no resource entity is
needed at all), but they never say §6 is void. A reader who starts at `auth-plan.md` finds the new
design pre-rejected on the record.

## Majors

- **M1 — §3 carries four kinds of content and is a third of the document (lines 44–115, 72 lines):**
  (i) the mechanism, code block and rules; (ii) predecessor litigation — the RC1 defect table;
  (iii) limitations — "What it cannot do, stated plainly"; (iv) two bullets about work the
  supersession removes. Four owners' worth of material in one section. Compounding it: §3 is the only
  section with H3s, and they are **unnumbered**, breaking the house convention (`auth-plan.md`
  `### 9.1`–`### 9.5`; `http-port-prerequisites.md` `### 2.1`–`### 2.8`). Unnumbered H3s are also
  uncitable, which is why §9's non-goal points at "(§3)" when it means §3's second consequence bullet.
- **M2 — One concept, three homes, repeatedly.** *Per-resource/owner rules are inexpressible:* §2 → §3
  "What it cannot do" → §9 bullet 2. *The socket plane:* §3's RC1 row → §6 P5 → §8 ¶1, plus decision
  0002's consequence bullet. *The four `queues.rs` handlers:* §3 bullet 2 → §9 bullet 4. *axum exposes
  no route enumeration:* §4's startup-check paragraph → §9 bullet 5, plus live `auth-plan.md` §10 ¶3.
  §9's non-goal list is largely a restatement of §3's limitations and §8's uncovered planes.
- **M3 — The §6 phase table is not uniform and not every gate is falsifiable.** First column has no
  header; `auth-plan.md` §16 named all four of its columns. The **Rollback** column is gone, while the
  lead sentence claims "Each phase is independently shippable" — the stronger claim, with the column
  that evidenced it removed. **P5 has no gate.** **P3's gate** ends in a consequence, not a test.
  **P2's gate** lists "action, route, decision, issuer and subject" while §7 specifies "action,
  method, matched path, decision, issuer, subject, and the roles the decision used" — the gate omits
  method, roles and `display_name`. A gate that does not test its own spec.
- **M4 — The §4 table is not a faithful rendering of the const it claims to specify.** The const key
  is `(Method, &str, Classification)` — three fields; the table has **two** columns and no
  `Classification`. Consequently the `Unauthenticated` variant, which §3 insists "must be written
  out", has **zero** rows, and the document never says the catalog contains no unauthenticated
  routes. The header reads "Method, path" (singular) over cells holding two full pairs, with the
  **comma serving both as the intra-pair and inter-pair separator**; only the backticks disambiguate.
  Row count is never stated: a reader counting gets 25; the claims are 21 and 37. All three numbers
  are correct (verified) but the document gives no way to check the one a reader can actually count.
- **M5 — §4's provenance statement under-counts the diff.** Also changed, silently: `GET /workers`,
  `/task-queues` split into two rows; `ReadQueueDepth`'s four paths split across two rows;
  `/blob/download` corrected to `/history/blob/download`; and — materially — the **`socket connect` →
  `UseEventStream` → `System` row deleted**. That row was the only catalog entry covering the socket
  plane, and its deletion is what makes §8's hole a hole.
- **M6 — §10's open questions are outside the house's decision machinery.** `docs/decisions/` carries
  numbered records with Status, Date, "Decides for:", D-numbers, "Still open", and an "Edits applied
  on sign-off" list. §10 has four questions with no D-numbers, no owner, no register entry, and a due
  phase on only Q1. There is no `0003-*.md`. Q4 is already owned twice, so the target restates rather
  than cites, and links neither record. Q2 and Q3 are decisions, not facts.
- **M7 — "Depends on: nothing unbuilt." is not a dependency statement (line 12).** §10 Q1 must be
  verified *before* P1; §10 Q3 requires the duplicate `CorsLayer` collapsed (verified:
  `server.rs:227` and `:244`) "before this is relied on" — unbuilt code; §6 instructs that D7 be
  answered in parallel and says it "can void the plan's value"; §5's whole shape depends on D9
  remaining parked. *Fix:* split into "Depends on (code): none" / "Blocked on: §10 Q1 before P1; §10
  Q3 before any 403 is browser-visible; 0001 D7 in parallel; 0002 D9 parked".
- **M8 — Front matter is thinner than every comparable document.** The target has Status / Supersedes /
  Depends on. `auth-plan.md`: Status / **Audience** / Supersedes. `http-port-prerequisites.md`: Status
  **with a date** / Audience / Scope / a normative-pointer line / a §0 state-of-work table. Decisions
  0001 and 0002: Status / **Date** / **Decides for**. Missing here: a date (the only plan-shaped
  document without one), Audience, an owner, and any review-history line — notable because the
  predecessor's failure *is* this document's premise.
- **M9 — Nine of the review's twenty-six blockers are left unassigned, three on sections declared
  standing.** The header justifies the supersession as "RC1 through RC4 … none of which was ever
  addressed". The report's blocker table also carries items 18–26, of which **22**, **23** and **24**
  land on `auth-plan.md` §8, §14 and §12 — two of which this document declares live. RC5 is also
  unmentioned: three companion documents are still absent (`ws-authz-plan.md`, `ws-fanout-fix.md`,
  `worker-plane-transport.md`, all confirmed missing), and the **companion-document register** asked
  for in R5 does not exist here either. §8 creates an undecided plane with no owning document and no
  name for one.
- **M10 — The catalog is closed against today's 37 routes while the only other live document schedules
  three more.** `auth-plan.md` §14 (LIVE by omission) creates `GET /healthz`, `/readyz` and
  `/api/v1/auth/metrics`, and §13 (declared standing) specifies the last one. Under rule 1,
  `/api/v1/auth/metrics` is denied on arrival; `/healthz` and `/readyz` are the natural users of the
  `Unauthenticated` arm that no row uses. §4's "none missing, none invented" is true today and stale
  the moment §14 lands.
- **M11 — §7's field list contradicts §9 and live §13.** §9 bullet 1: "`Identity.tenant` is **recorded
  and audited**". §7's enumeration has no `tenant`. Live §13 lists subject, issuer, **tenant**, kind,
  roles, action, resource, source, policy ids, outcome. So the document both claims tenant is audited
  and specifies a record without it.
- **M12 — `src/auth/authorize.rs` (line 49) versus live `auth-plan.md` §14**, which creates
  `src/authz/{mod,engine,action,entity,routes}.rs`. The target has no Files section, so the module
  layout exists only as a code-block comment, and the live predecessor's Files list points elsewhere.

## Nits

- **N1 — Link discipline is inconsistent.** The header links `auth-plan.md`, the review report and
  decision 0002. The body then references "Decision 0002 D9" (33), "D9" (167), "decision 0001's D7"
  (198, 228) and "decision 0001" (252) as plain text. Every other house document links decision
  records on each mention.
- **N2 — The `---` rule at line 14.** Decisions 0001/0002 use one after front matter; `auth-plan.md`
  and `http-port-prerequisites.md` do not. Pick one.
- **N3 — Test counts disagree across the house.** Target: "85 tests". Decision 0002: "83". 
  `http-port-prerequisites.md` §0: "40 pass". None with a commit anchor except the target's `cffe301`.
- **N4 — §3's `queues.rs` citation range is one handler too wide (line 97).** The four named handlers
  are at 308, 337, 349 and 361 and do return bare `Json`, but the range `308–373` also contains
  `get_queue` at 319, which returns `Result<Json<TaskQueueDetail>, AppError>` — the counterexample to
  the sentence. Cite the four line numbers.
- **N5 — §6's closing paragraph is not a phase (lines 198–200).** "Answer decision 0001's D7 in
  parallel, not after" is a dependency instruction sitting under "## 6. Phases", and it reappears as
  §10 Q4. One home.
- **N6 — §9's "as before" (line 238)** resolves equally to dead §9.5 and live §5. Name §5.
- **N7 — Three section titles for adjacent concepts.** §2 "What this plan deliberately does not
  decide", §9 "Non-goals", §10 "Open questions". A reader cannot predict which of the three a given
  exclusion lives in — and the owner-scoping fact lives in all three.

## Answers to the specific questions

1. Complete table above. Three internal defects: **line 86's "§7" should be "§8"**, the bare
   **"§9.1"**, and **P5's dangling "invariant, below"**. All other internal pointers resolve.
2. Table above. The structurally damaging one is **§4 deriving the action catalog from `auth-plan.md`
   §9.2, which the header kills wholesale**. Live citations (§5, §10 ¶2, §10 constraint 3) are
   correct. All relative links and both line anchors resolve on disk.
3. **No.** The named sections exist and "the chokepoint paragraph of §10" is uniquely identifiable
   (one paragraph, line 302). But the supersession is not checkable because the complement is
   undefined (B1), `auth-plan.md` carries no reverse marker (B2), and three of the five sections
   blessed as standing are contradicted by this document's own body (B3, B4, B10).
4. **No.** §3 carries four kinds of content (M1) and §9 triplicates §3's limits and §8's planes (M2).
   Goals, Alternatives and Risks have no sections at all (B9).
5. **Not as rendered.** Two columns for a three-field const, no `Classification`, an unused enum arm,
   comma doing double duty, and keys missing the prefix §10 Q1 predicts (B6, M4). The arithmetic is
   sound; the stated provenance is inaccurate (M5).
6. **Not uniform, and P5 has no gate** (M3).
7. **Not tracked.** No D-numbers, no owner, no register, no `0003`; Q4 duplicates an item two decision
   records already own; Q2 and Q3 are decisions the house convention puts in a record. Decision
   0002's "Decides for" should now name this document.
8. **"Depends on: nothing unbuilt." is not a real dependency statement** (M7), and the front matter is
   missing a date, Audience, owner and review status against the house banners (M8).
9. Heading hierarchy is legal — H1, then H2 §1–§10 with no gaps, two H3s under §3, no skipped levels,
   no malformed tables, no unclosed code fences, both fences language-tagged. The defects are that
   **§3's H3s are unnumbered** against a house convention of numbered subsections (M1), and that the
   **document itself is orphaned** (B2).
