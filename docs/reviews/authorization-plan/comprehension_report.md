# Comprehension (naive reader) — `docs/authorization-plan.md`

Read cold first, then against context. Every source citation in the document that was checked was
**exact** (`history_metadata.rs:142`, `queues.rs:308-373`, the 37 `.route()` registrations, the double
`CorsLayer`); the problems are nearly all in what the document does not say, plus three stale or
contradicted cross-references.

**Verdict: revise.**

## Blockers

### B1 — "tier 1" and "tier 2" are never defined, and the one pointer given is the wrong decision
§1, §6 P3, §8, §9. The only citation anywhere is "decision 0002 D9". The tiers are **D8** of that
file, not D9; a reader who follows the pointer lands on the *parked engine* note and still does not
learn what a tier is. §1 gives tier 1 a config gloss ("admin mode": `disabled` +
`IMMORTAL_AUTH_DISABLED_ROLES=admin`) but tier 2 is never glossed at all, so §8's "tier 2's threat
model has a hole" and §6 P3's "this is what makes tier 2 safe to document" are unresolvable from the
document. **Fix:** cite `decisions/0002-deployment-tiers.md` **D8** and inline one sentence per tier.

### B2 — The central mechanism cannot be typed: three different path prefixes, none of which is what axum yields
§3 says "One `route_layer` on the `/api/v1` router". §10 Q2 says it is **undecided** whether that is
`v1::router()` or the `/api` nest. §10 Q1 says "the design rests on it being `/v1/history/{id}`".
§4's table keys carry **neither** prefix — they are `GET /history`, `GET /history/{id}`. Confirmed
against source: `src/api/mod.rs:11` nests `/v1` and `src/server.rs:240` nests `/api`, so the shipped
tree is `.nest("/api", .nest("/v1", v1::router()))` and the full template is
`/api/v1/history/{id}` — a fourth candidate, and the one §10 Q1 does not list. A reader has four
candidate strings and no instruction.

Worse, §10 Q1's reassurance — "if it resolves differently, the table's keys change and nothing else
does" — is false in the failure mode it anticipates: a middleware on a *nested* router observes the
full flattened template, so a wrong resolution does not re-key the table, it invalidates the plan's
premise about which router owns the prefix. **Fix:** answer Q1 and Q2 before the table is written;
state the prefix convention once, in §4, next to the keys.

### B3 — `Classification::Unauthenticated` is unreachable, unused, and absent from the table that is supposed to contain it
§3 defines the variant and insists it "must be written out; it is never a default"; rule 2 gives it
behaviour. But (a) §4's table has no `Classification` column — the header is `| Method, path | Action |`
— and no `Unauthenticated` row, so the table as rendered cannot be transcribed into
`const CLASSIFICATION: &[(Method, &str, Classification)]` without the reader inventing a `Requires(...)`
wrapper for all 37 entries; (b) the layer is "inside `AuthLayer`" and `AuthLayer` answers 401 to every
credential-less request before the inner service runs (`src/auth/layer.rs:107-116`), so **no request
that reaches this layer can lack an `Identity`** — the variant and the `identity: Option<Identity>`
parameter are both dead by construction in the stated placement. A reader cannot tell whether this is
deliberate future-proofing or an oversight carried from `auth-plan.md` §10. **Fix:** drop the variant
and the `Option`, or name the route that uses it and explain how it gets past `AuthLayer`; and render
§4's column as the `Classification` it is.

### B4 — P5 has no deliverable and no done-criterion, and it contradicts P3
§6: "P5 | The socket plane (§8) | Stated as its own invariant, below." §8 states no invariant — it
states two **undecided** options and then says "Until one lands, tier 2's threat model has a hole
that `/api` authorization does not close". So the final phase is unimplementable as written, while
P3's done-column claims P3 is "what makes tier 2 safe to document". Those cannot both be true.
**Fix:** decide the socket option inside this plan — it is the only undecided thing on the critical
path for the plan's own stated goal — or move P5 out of the phase table and say plainly that tier 2
stays undocumented until a separate document closes it.

### B5 — A reader cannot tell which half of `auth-plan.md` is live, and the target leaves a live paragraph its own §4 contradicts
Three compounding problems:
- `auth-plan.md` itself still reads `**Status:** proposed` (L3) with **no superseded banner and no
  forward link**. Its §9.2 even asserts "This table is the contract. §10 makes it the router's source,
  so it cannot drift." A reader who opens `auth-plan.md` for §7 identity or §12 config — which the
  target says stand — gets no signal that §9/§16/§18 are dead. The split is discoverable only by
  reading `authorization-plan.md` first, which nothing tells them to do.
- The target's carve-outs inside §10 are paragraph-level ("the chokepoint paragraph of §10" / "§10's
  three layering constraints"), but `auth-plan.md` §10's four paragraphs are unlabelled. Matching the
  prose to the paragraph is guesswork.
- §10's **third** paragraph ("The completeness guarantee is structural, not tested") is **not** listed
  as superseded, and it mandates `const ROUTES: &[RouteClass]` with `v1::router()` **built by folding
  over it**. The target's §4 replaces that with a separate const table plus runtime denial, and never
  says the fold is abandoned. Decision 0002 D9's parked note also still lists "the route fold" among
  the engine-independent work. So the live text and the new plan specify two different routers.

**Fix:** supersede §10 wholesale (restating the three constraints here, corrected — see M7) or number
its paragraphs; add a banner + forward link at the top of `auth-plan.md`; and state in §4 that the
fold is abandoned, that the table is therefore drift-prone, and that rule 1 is the price paid.

## Majors

- **M1 — "RC1 through RC4" vs "four defects (RC1)": a naive reader will conflate them.** L6 names
  "RC1 through RC4"; §3 says "Review found four defects (RC1)" and the table column is headed "RC1
  defect" with four rows. A fresh reader reads those four rows *as* RC1–RC4. They are not: they are
  blockers 1–4 of the report, all nested under RC1, and the report has **five** root causes. RC5 is
  never mentioned, although §1's shipped `src/testing.rs` + `tests/` plausibly answers it — the reader
  cannot tell. On fairness of the four one-liners: rows 2 and 4 are faithful; **row 1** compresses
  "the signature takes no request/`Parts`, so the marker must be shared-mutable, which *forces a
  parameter onto `authorize`*" down to "cannot reach request extensions", losing the actual defect;
  **row 3** drops the sharpest half — that `let _ = authorize(...)` compiles, silences `#[must_use]`,
  flips the marker and returns 2xx.
- **M2 — "Nothing is passed through extensions" is false and contradicts §1.** `AuthLayer` puts the
  `Identity` into request extensions (`src/auth/layer.rs:109`) and the `Identity` extractor reads it
  back (`:123-133`); the proposed `authorize`'s own `identity` parameter can only come from there. The
  true claim is narrower: no *decision marker* is passed through extensions, and nothing is read back
  out *after the handler runs*. As written, the rebuttal reads as a factual error on the first thing
  the reader can check.
- **M3 — §5 is not a writable specification of the role table.** I walked all 21 actions. Coverage
  **is** complete and non-overlapping — viewer 11, operator +8, admin +2 = 21, nothing unassigned —
  but only under two inferences the document never states: that "the cron mutations" is exactly
  `{CreateCron, UpdateCron, DeleteCron}`, and that "every `Read*`, `List*` action" is a
  **name-prefix** rule. A prefix rule in prose cannot be checked against a `match`: the next action
  named `DescribeX`/`GetX`/`ExportX` falls outside it, and renaming an action silently changes its
  authorization. Three further undeterminables: **(a) there is no `Role` type** — `Identity.roles` is
  a `BTreeSet<String>` and the only accessor is `has_role(&str)` (`src/auth/mod.rs:59,117`); §5 gives
  a prose order but no `&str → rank` mapping, **no rule for an identity holding `{"admin"}` without
  `{"viewer"}`** (which the shipped `RoleMap` produces, test at `auth/mod.rs:340`), and no rule for an
  empty role set or a string outside the three. **(b) `permits` vs `required_role`** — §6 P1 lands
  "`Action`, `required_role`, `CLASSIFICATION`" but §5 declares only `permits`. Two names, one
  function, no relation given. **(c) "The hierarchy lives here and nowhere else" overstates** —
  `RoleMap::parse` accepts any target string (`auth/mod.rs:134-156`); decision 0002 lists startup
  validation of role-map targets as work that **does not exist**, and notes a typo is
  indistinguishable from having no role, which is exactly P3's test surface.
- **M4 — "§8 keeps that honest" does not hold.** §3's third bullet raises a route "registered
  *outside* `v1::router()` — on the root router, beside the `/api` nest" and defers to §8; §8 covers
  only `/socket.io` and gRPC. Verified: `src/server.rs:239-247` registers **no** root routes, and there
  is **no HTTP health or readiness route anywhere in `src/`**. So the hazard §3 names is real and
  currently uninstantiated, and the obvious first root route is a health endpoint — which
  `auth-plan.md` §10 constraint 2, declared **live** by this document's header, actively instructs the
  reader to register after the layers, i.e. outside the chokepoint, silently open rather than denied.
- **M5 — stale cross-reference.** §3 table row 4: "engine.io … never reaches this layer. **§7 covers
  it separately.**" §7 is "The audit record"; the socket plane is **§8**. A reader chasing the one
  unprotected plane lands on audit field lists. Reads exactly like a renumbering artefact.
- **M6 — cross-references into `auth-plan.md` that the header does not classify, plus an unexplained
  delta.** §9's "unchanged from `auth-plan.md` §5" — the header's standing list omits §5, so the
  reader cannot tell if the tenant non-goal is live doctrine or dead text. §3 cites "§9.1" and §4
  cites "§9.2's table carried over" as the source of live material, while the header declares *all* of
  §9 superseded, with no "for historical reference" marker. And the §9.2 delta is stated
  incompletely: the target also **silently drops §9.2's `socket connect | UseEventStream | System`
  row** — the only action in the predecessor's catalog covering the socket plane, and the one
  `http-port-prerequisites.md` §2.7 was written against.
- **M7 — §8 declares a constraint live and then contradicts it.** The header says "§10's three
  layering constraints" stand. Constraint 1 is that the layer "must cover `/api/*` **and** the
  engine.io HTTP path `/socket.io/*`". §8 then says `/socket.io` passes through no verifier, offers
  two undecided options, and one of them (authenticate in socketioxide's connect handler) **rejects
  constraint 1 outright**. §10's adjacent "Browser credential delivery" paragraph is likewise voided
  by §8's own observation — and it is in a paragraph the header calls live.
- **M8 — `http-port-prerequisites.md` is never cited, though the plan leans on three of its items.**
  Zero occurrences of the filename. Yet §3's `Scope::narrow`/`EffectiveQueues` bullet and §6 P4 are
  its **item 2.5**; "the four `queues.rs` handlers that cannot return an error" is its **item 2.2** —
  which is also where `AppError::Forbidden`, the status this whole layer returns, comes from; and the
  socket-room narrowing §8 depends on is its **item 2.7**. That document's status line is "all items
  implemented 2026-12-04, **uncommitted**". So §1's "Depends on: nothing unbuilt" is true only against
  an uncommitted tree, and the reader is given no way to discover that.

## Nits

- **N1 — "85 tests pass" is not a usable gate.** §1 and §6 P1. Decision 0002, dated the same day, says
  83. Any commit that adds a test fails the gate as literally written, and P1 must add tests (the
  done-column specifies three). Use "the full suite passes and no previously passing test changes
  behaviour"; keep the count as provenance only.
- **N2 — §4's two numbers hold; credit, with one clarification needed.** Counted from the table as
  printed: **37** method+path pairs and **21** distinct actions, matching `src/api/v1/mod.rs` exactly.
  But 37 registrations is **33 distinct paths** — `/history/{id}`, `/crons`, `/crons/{id}` and
  `/queues/{task_queue}` each appear twice with different methods. A reader verifying "none missing,
  none invented" by counting paths rather than `.route()` calls gets 33 and thinks the table is wrong.
- **N3 — `POST /logs` and `POST /logs/v2` map to `ReadWorkflowLogs`,** so §5 grants `viewer` a POST.
  Correct, but it reads as an error on first pass, and §4 pauses to justify `PurgeQueue` while leaving
  this unremarked.
- **N4 — the `get_opt` claim is correct but stated in a way that reads as a contradiction.** Verified:
  no `Ok(None)` on the success path, `task_queue` defaulted at `src/history_metadata.rs:142-145`,
  `status` defaulted to `Running` at `:128-133`. Two reader problems: "never returns `None`" against a
  signature of `Result<Option<Self>>` reads as wrong until you open the file — say "its `Option` is
  always `Some` on the success path"; and the consequence is shown, not stated — the point is that
  fetch-then-authorize would authorize a **made-up id** against `task_queue = "default"`, letting a
  caller reach a scope they do not hold by inventing an id.
- **N5 — §2's "No resource in Immortal records whose it is"** is load-bearing, bolded, and stated once
  without pointing at D9's identical paragraph. It is faithful; a pointer lets the reader confirm.
- **N6 — un-parking D9 has a stated trigger the target omits.** D9 says: "Revisit when either
  `started_by` or a resource-level `tenant` exists in the data layer."
- **N7 — "inside `AuthLayer`"** is ambiguous between "within the span of the router `AuthLayer` wraps"
  (meant) and "inside the `AuthLayer` type".
- **N8 — §6's phase table has an unlabelled first column**, and P2's done-criterion is a negative no
  test can establish ("and no token, and no `email`"). Restate as: the record is built from a fixed
  field list that does not include them.
- **N9 — "engine.io is served at `/socket.io`"** is asserted repeatedly and configured nowhere a
  reader can see: `src/server.rs:229-237` builds the layer with no explicit path, and the next line is
  `io.ns("/api", on_connect)`. A reader grepping to verify the claim finds `"/api"` and may conclude
  the socket plane *is* inside the nest.
- **N10 — P1's done-criterion assumes a fixture that does not exist.** `src/testing.rs` exposes only
  `admin_verifier()`, `test_router()`, `test_router_with_verifier()`. P1 must add a viewer helper; say
  so, since "all 85 tests still pass" otherwise reads as "P1 adds no tests".
