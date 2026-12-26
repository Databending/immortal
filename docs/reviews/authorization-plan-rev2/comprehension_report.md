# Comprehension Report — `docs/authorization-plan.md` revision 2

**Lens:** `egm-comprehension` (naive reader) · **Standard:** `feature-spec-standard.md`
**Target:** `docs/authorization-plan.md` (403 lines, revision 2) · **Verdict:** revise

---

## Headline

Revision 2 is a large genuine improvement — R2, R4 (mostly), R6 and R7 are substantially answered and
the three axum behaviours the mechanism rests on are now **correct and all verified**. But it
reintroduces R1's exact failure mode in the artifact R1 was about (five of 38 table keys do not match
the registered templates), its own P1 gate cannot pass as written, and it replaced self-narration
with review-narration at roughly **1.5× revision 1's rate** — the single worst thing about it for a
fresh reader.

## R1–R8 scorecard

**R1 — Answered in design, broken in the artifact.** §5.1 names `/api/v1/...`, cites the right axum
test, and `app_router` is specified with both call sites. Q1 and Q2 correctly closed rather than
carried. Not closed: §6's table does not spell five of its own keys the way the router registers
them, and §5.1's own impact count is wrong by nearly half. R1 asked for the rows to be written
**once, correctly**; they were rewritten and five are wrong in the fail-closed direction.

**R2 — Closed, with one new defect.** All four sub-asks are done and *correct*: `route_layer` on
`api::router()` does wrap the whole `/v1` nest inescapably; rule 2's pass-through does yield 405 and
`MatchedPath` **is** populated in that case; HEAD→Get normalisation is sound; the "added anywhere, by
anyone" claim is deleted and replaced with a real boundary. New defect: the OPTIONS claim is false in
the harness (Major 7).

**R3 — Partially closed; the naming ask went backwards.** Fixed: `static` + `Copy` `Verb`; `Role`
with `Ord`; set-vs-maximum; unknown-name policy; `AppError::Forbidden` (verified exact,
`src/error/mod.rs:131-138`); file list; module declaration; `lookup` signature; startup-check call
site. Not closed: (a) R3 asked to **reconcile `permits` and `required_role` to one name** — §7 keeps
both, justifies them circularly, and §5.4 introduces a **third**, `authorize`, which §7 never
declares. Three names for one surface is worse than revision 1's two. (b) The `Option<Identity>`
problem is sidestepped, not resolved. (c) No `&str → Role` mapping, though `effective_role` and
`validate_role_names` both need one. (d) Derives given only for `Role`.

**R4 — Answered except ownership.** Closed and well done: "safe to document" deleted; the gate
genuinely moved to `docs/decisions/0002-deployment-tiers.md:77-83`, conditioned on P2 **and** the
socket plane **and** D7, exactly as asked; the third option listed; D7 removed from the phase table;
and §8's "**So, plainly: P1 and P2 restrict mutation. They do not restrict reading**" is the sentence
R4 wanted. P4 removed, so the `auth-plan.md` §5 ordering violation is gone. Not closed: R4 asked for
"an owner, a document name and a real gate." Document name ✓. **Owner ✗** — front matter says
"unassigned", §8 names no one. **Real gate ✗** — P3's done-criterion is "That document's criteria"
where the document does not exist. Blocker 18 is *relocated*, not closed: the gate now points at a
nonexistent file instead of an undecided section.

**R5 — Partially closed.** Rollback column restored; P4 cut; "all 85 tests still pass" replaced
verbatim with the stronger wording; per-row sweep and role-map validation added; D7 removed. Not
closed: "Merge P2 into P1" — the table still has a P1 **and** a P2, and the prose says "P1 and P2 are
merged where revision 1 split them," contradicting the table it sits under (Major 11). Two P1
criteria untestable or self-contradictory (Blockers 3 and 4). P2's rollback does not work (Major 10).

**R6 — The best-closed remedy, and still leaky.** Closed: 18-row table matching `auth-plan.md`'s
actual 18 sections exactly (every heading checked); §6, §10 wholesale, §12's Cedar half, §13 and §14
all added to the superseded set; `auth-plan.md` has a banner and forward link, mutually consistent
with §2; added to 0002's "Decides for" (`:9`) and to `http-port-prerequisites.md` §8 (`:527-530`);
companion register added; "the route fold is abandoned and rule 1 is the price" stated verbatim. Not
closed: three rows blessed **Live** contradict this plan (Blocker 5), §17's "Live, reduced" is
indeterminate, §12 leaves a contradicting audit default live, and two *other* documents still cite
the abandoned fold and chokepoint as live work (Major 8).

**R7 — Closed, with one weak argument.** `ReadQueueDepth` split — **verified correct in every
particular**. `CancelQueued`/`PurgeQueue` resolved. `Unauthenticated` deleted. `/auth/metrics`
classified; `/healthz`/`/readyz` placed outside. The enum is kept and *argued*, satisfying the letter
of R7 — but the argument answers a different objection than the one raised (Major 11 of the zoom-out
lens).

**R8 — Not closed. Regressed.** Done: §3's RC1 table gone (§4's alternatives table is a better
replacement); §1/§4/§11 added; §5 subsections numbered; date/Audience/owner in front matter; the
three audit field lists collapsed into §10 with `tenant` present. **Not done, and inverted:** R8
asked to delete six self-narrating passages. Revision 2 contains roughly **fifteen** review-narrating
passages (header ¶2; §1's closing; §2's opening; §5.1 twice; §5.3's withdrawal; §6 four times; §7's
closing; §8's entire first paragraph; §9 three times; §10's closing paragraph) in 403 lines — ~3.7
per 100 lines against revision 1's ~2.4.

---

## Blockers

### Blocker 1 — Five of §6's 38 keys do not match the registered route templates, and the design is fail-closed
**Scope:** §6 rows 34–38 (lines 236-237).

`MatchedPath` is the registered template **verbatim, parameter names included**
(`axum-0.8.7/src/routing/path_router.rs:388-399` sets it from `node.route_id_to_path`).

| § row | Table spells | `src/api/v1/mod.rs` registers |
|---|---|---|
| 34 | `POST /queues/{tq}/pause` | `/queues/{task_queue}/pause` (`:45`) |
| 35 | `POST /queues/{tq}/resume` | `/queues/{task_queue}/resume` (`:46`) |
| 36 | `PATCH /queues/{tq}/workflow-order` | `/queues/{task_queue}/workflow-order` (`:47-50`) |
| 37 | `DELETE /queued-workflows/{id}` | `/queued-workflows/{workflow_id}` (`:51-54`) |
| 38 | `DELETE /queued-activities/{id}/{aid}` | `/queued-activities/{workflow_id}/{activity_id}` (`:55-58`) |

§7 declares `static CLASSIFICATION: &[(Verb, &str, Action)] = &[ /* §6 */ ]` — §6 **is** the literal
key list. Keyed as printed, these five routes hit rule 1: 403 plus an `error`-level audit record,
permanently, for all three roles. That is RC1's failure mode at 13% of the API. The previous review
verified revision 1's table matched "character-for-character … (`{id}`, `{task_queue}`,
`{workflow_id}`, `{activity_id}`)" and said it "should survive the revision intact". §6 claims the
table was "verified by diffing both directions"; that diff evidently compared route *coverage*, not
key *equality*.

### Blocker 2 — P1's headline gate cannot pass, because row 15 is not a route
**Scope:** §6 (206-209), §9 P1 (346), §9 P2 (347).

§9 P1 requires "a per-row `oneshot` sweep asserts **all 38 rows**". Row 15, `GET /auth/metrics`, is
not registered anywhere — `grep` for `auth/metrics` in `src/` returns nothing, it is absent from
`src/api/v1/mod.rs`, §5.4's file list does not create it, and no phase creates it. A `oneshot`
against it answers 404, so the sweep fails on row 15 on its first run. P2's criterion ("permitted the
rest", which includes 15) has the same problem. Add Blocker 1's five rows and **six of 38 rows cannot
pass the gate**.

### Blocker 3 — Two adjacent P1 criteria contradict each other and §5.3
**Scope:** §9 P1 (346), §5.3 (155).

"an unknown path under `/api/v1` answers 403; an unmatched path answers 404." These cannot both be
checked, because §5.3 itself says "An unmatched path never reaches the layer, so 404 is preserved by
construction" — verified (`path_router.rs:418` returns `Err` to the fallback before the endpoint).
`/api/v1/no-such-route` is 404, and `tests/http_routes.rs:82` already asserts exactly that. Rule 1
can only fire for a path that **is registered but absent from `CLASSIFICATION`**, which no test can
produce without deliberately adding an unclassified route — and the plan does not say to. As written,
a P1 implementer will write a test asserting 403 on an unknown URL, watch it return 404, and have no
way to tell from this document whether the mechanism or the criterion is wrong.

**The root cause is vocabulary:** §5.3 uses "path absent" for *table*-absence and "unmatched path"
for *router*-absence; §9 adds "unknown path" as a third term and uses it for the first sense.

### Blocker 4 — "a role one step below" is undefined for 18 of the 38 rows
**Scope:** §9 P1 (346).

For the viewer-level rows there is no role one step below — §7 says `effective_role()` returns
`Option<Role>` and `None` denies everything, but the criterion does not say to use `None`, and §5.4
does not add a role-less or viewer-level verifier fixture to `src/testing.rs` (which today ships only
`admin_verifier()`, `:86-89`). The fixture is cheap and feasible — `DisabledVerifier::new("default",
roles)` behind `test_router_with_verifier` (`:100-106`) — but P1's single most important criterion
depends on an artifact the file list omits. "each as a permitted role" is also ambiguous: admin
satisfies every row, so a sweep run only as admin passes trivially.

### Blocker 5 — Three sections §2 blesses as **Live** contradict this plan
**Scope:** §2 rows 1, 4, 15. The exact defect R6 existed to kill, reappearing in new rows.

- **Row 1, §1 Purpose, "Live."** `auth-plan.md:22-23`: "authorization asks **Cedar** whether that
  caller may perform this action on this **resource**." Both halves contradicted by §5.5 ("builds no
  resource") and by 0002 D9's parking. A reader who follows §2 to §1 reads Cedar-with-resources as
  live doctrine.
- **Row 4, §4 Goals, "Live; §1 above extends it."** It does not extend it, it **replaces** it.
  `auth-plan.md:58-63` sets three goals this plan abandons: "not as Rust conditionals" (§7 is a Rust
  `match`); "structurally, not by convention" (§5.3 explicitly abandons that and calls rule 1 "the
  price paid instead"); "under 100 µs … measured rather than asserted" (nothing measures anything).
- **Row 15, §15 Testing, "Live; §9 extends it."** Four of §15's seven bullets are dead: the
  **Chokepoint** bullet (`:441`, which §2 row 10 says is "replaced"), the **Structural** bullet
  (`:442`, which names `ROUTES` and the deleted `Unauthenticated` marker), the **Policy** bullet
  (`:434-435`), and §15's `AppState` harness note (resolved by `http-port-prerequisites.md` 2.1).

Also: row 5 marks §5 Live, but §5's socket bullet asserts "**The upgrade is authenticated (§10)** and
connect requires a coarse `UseEventStream`" — §10 is superseded wholesale, the upgrade is not
authenticated (§8 says so), and `UseEventStream` is not among §6's 23 actions. Live §5's gRPC bullet
also assigns this document ownership of "`RegisterWorker`, `PollTask` and `CompleteTask` actions,
`PrincipalKind::Worker`, and the workload → task-queue allowlist" — none are in the catalog,
`PrincipalKind` in code has only `User`/`Service` (`src/auth/mod.rs:29-32`), and §6's table is
closed, so by rule 1 any route for them is 403 on arrival. §2 does not say who owns worker-plane
policy now.

### Blocker 6 — §6's payload line, the one decision flagged for sign-off, rests on a false premise
**Scope:** §6 (249-256); §8 (322).

The claim: "`GET /history/{id}` returns `args` as `BlobRef`s and stays viewer; fetching the blob
becomes operator." **`BlobRef` carries the content inline.**

- `get_wf_history` calls `WorkflowHistoryMetadata::get_opt(.., full = true)`
  (`src/api/v1/server.rs:292`).
- `get_opt` builds each arg with `get_blob_ref(con, workflow_args_key(..), **None**, Some(meta))`
  (`src/history_metadata.rs:155-162`), and the output the same way (`:171-178`).
- `get_blob_ref`'s `max_size` defaults to **100 000** when passed `None`, and for any blob at or
  under that size returns `loaded: true, data: Some(data)` (`src/history.rs:1045`, `:1058-1066`).
- `BlobRef` derives `Serialize` with no skip on `data` (`src/history.rs:1166-1175`).

So a **viewer** gets the caller's workflow arguments and outputs, as bytes, in the body of row 7, for
every payload under 100 KB — the same data `run_workflow` deliberately refuses to log
(`src/api/v1/run.rs:13`, verified verbatim). It is worse on row 6: `get_history` → `get_all` →
`get_opt` per id (`src/history_metadata.rs:411`), up to 100 workflows per request, args and outputs
inline each time. `ReadWorkflowPayload` therefore protects only payloads **above** 100 KB, and the
stated rationale — "which made `viewer` mean 'may read workflow payloads' by accident" — still
describes revision 2's own assignment. **The decision submitted for sign-off cannot be signed off on
the evidence given.** (This also softens §8's "they do not restrict reading" into something closer to
literal truth than §6 intends.)

---

## Majors

**Major 7 — §5.2's OPTIONS claim is false under the harness `app_router` specifies.** §5.2 (139-140),
§5.3 (144). In production both `CorsLayer`s sit outside the nest (`src/server.rs:257`, `:260`). But
§5.1's `app_router` is `Router::new().nest("/api", router_with_auth(auth))` with **no CORS**, and
`src/testing.rs` builds the harness from it, so in every test OPTIONS does reach the layer. This is
the harness/production divergence §5.1 exists to abolish, reintroduced one subsection later.

Worse, it exposes an unspecified case: `Verb` is a closed enum and §5.3's three rules are exhaustive
over `(Verb, path)` only. The document never says what the layer does with `PUT`, `OPTIONS`, `TRACE`,
`CONNECT`. Pass-through is the right answer (axum's `MethodRouter` answers 405 for all of them;
`method_routing.rs:1157-1174`), but an implementer has to guess, and guessing "403" reintroduces the
amplifier §10 claims rule 2 removed.

**Major 8 — Two other documents still cite the abandoned fold and chokepoint as live work.**
- `0002:100-102`, D9's parked note: "The engine-independent work — the `Action` catalog, **the route
  fold**, the **`authorize()` chokepoint**, the audit record — is the same either way." §5.3 abandons
  the fold and §2 row 10 says the chokepoint "is replaced." Revision 2 edited D8 and not D9.
- `http-port-prerequisites.md:481-486` still justifies leaving the four run-route aliases alone
  *because* the fold makes an unprotected alias impossible by construction. The new paragraph at
  `:527-530` does not correct it. (Exposure is closed in practice — §6 classifies all four aliases as
  rows 1–4 — but the stated reason is a dead mechanism.)
- `http-port-prerequisites.md:527` says the plan "now owns `auth-plan.md` **§9 and §16**", which
  understates §2's actual scope (§6, §9, §10, §12's half, §13's half, §14, §16, §18).
- 0002's "Tier 3 work that does not exist" lists "**Startup validation of `IMMORTAL_AUTH_ROLE_MAP`
  targets against the known role set**" (`:204-206`). §7 and §9 P1 make exactly that a P1/tier-1
  requirement. Unreconciled in both directions.

**Major 9 — `validate_role_names` covers one of the two variables that feed `Identity.roles`.** §7
(302-306), §9 P1. §7's diagnosis is correct and verified: `RoleMap::parse` accepts any non-empty
target (`src/auth/mod.rs:144-153`), so `IMMORTAL_AUTH_ROLE_MAP=staff=viewR` parses and boots. But
`IMMORTAL_AUTH_DISABLED_ROLES` is `split_roles` of a wholly unvalidated string
(`src/auth/config.rs:98`) and §7 never mentions it; P1's criterion says only "a **role-map** target".
Since `disabled` mode is tier 1 and tier 1 is the only tier shipping today, the unchecked variable is
the one that matters most right now.

Compounding: §3 asserts "Tier 1 … **every caller admin** … is live" as though unconditional.
`IMMORTAL_AUTH_DISABLED_ROLES` **defaults to none** (`src/auth/config.rs:28`, `:98`). A tier-1
deployment that did not set it boots legally today, reaches every route, and goes to **403 on all 38**
the moment P1 lands. §7 defines the behaviour but §3, §9 and §11 never warn anyone, and no P1
criterion covers it.

**Major 10 — P2's rollback does not do what it says.** §9 P2 (347). `IMMORTAL_AUTH_DISABLED_ROLES` is
read **only** in `AuthMode::Disabled` (`src/auth/config.rs:95-99`). P2 runs `oidc`. The actual
rollback is `IMMORTAL_AUTH_MODE=disabled`, which also stops verifying tokens — a materially larger
action that the Rollback column misrepresents as a one-variable change.

**Major 11 — "P1 and P2 are merged" is printed under a table containing a P1 and a P2.** §9 (350).
What actually happened is that *revision 1's* P1 and P2 became this P1, and revision 1's P3 became
this P2. A reader who never saw revision 1 reads the sentence against a table with both and concludes
the table is stale. Review-narration producing a self-contradiction in the only section an
implementer sequences work from.

**Major 12 — §6's `PurgeQueue` composition argument names the wrong enumeration source, which breaks
its own remedy.** §6 (258-261). The conclusion is defensible and purge's effect is reproducible by
iteration (`purge_queue` at `src/api/v1/queues.rs:361-372`; `cancel_queued_workflow` `:396`). But §6
says the composition needs "`CancelQueued` **and `ReadQueuedWork`**" — both operator — and then
offers the remedy "It would become one if **queued-work enumeration were restricted**." Enumeration
is already available at **viewer**: row 32, `GET /queues/{task_queue}` → `ReadQueues` → viewer,
returns `QueuedWorkflow { workflow_id, .. }` and `QueuedActivity { activity_id, workflow_id, .. }` —
precisely the ids cancellation addresses (`src/api/v1/queues.rs:44-71`, `:254-305`, `:330-334`). The
stated remedy is incomplete by its own table: restoring the boundary would require moving row 32 too.

**Major 13 — §14's non-"Created" content is voided without re-homing, including the two routes §5.2
and §6 depend on.** §2 row 14; §5.2 (134); §6 (208-209); §5.4. §14 also contains `GET /healthz`,
`/readyz` and `/api/v1/auth/metrics` **handlers**, a **Deleted** list (`src/middleware/`, `jwt.pem`,
three Socket.IO echo handlers), and a **Dependencies** section. §5.4 re-homes none of it.
- §5.2 mandates "Health and readiness routes register **after** all layers" and §6 says they "are
  root-level, outside this layer" — neither route exists in the repo and nothing in this plan creates
  them.
- §6 cites them as "from **live** `auth-plan.md` §14" **in the same breath that §2 marks §14
  superseded.** A direct contradiction between §2 and §6, one page apart.
- `jwt.pem` is still live: `AppState.pub_key` is loaded at `src/server.rs:266` and stubbed at
  `src/testing.rs:75`. The two echo handlers are still live at `src/ws.rs:523-534`, inside the plane
  §8 declares anonymous.

**Major 14 — §12 leaves a contradicting audit default live.** §2 row 12; §10. Row 12 reads "Live
**except its policy-directory and `ValidationMode` half**". `auth-plan.md:359` also lists
`IMMORTAL_AUTHZ_AUDIT` (`denials` | `all`), whose documented default is `denials` (`:386`) —
contradicting §10's "**One record per decision**". It is not part of the policy-directory half, so by
§2's own carve-out it stays live. `IMMORTAL_POLICY_BYPASS` (`:365-368`) has the same problem under a
charitable reading and a worse one under a strict reading: it is specified as a break-glass against
"a policy that locks out every admin", and there is no policy, no bypass, and no statement that the
break-glass is gone. Blocker 25 is only half closed.

---

## Nits

**15 — §5.1's own impact count is wrong.** "**Six** `.uri(` values" (§5.1:116; §5.4 "six URIs").
There are **ten** `.uri(` call sites and **eleven** `/v1` path strings:
`tests/http_routes.rs:37, 64, 82, 103, 152, 175` (two literals in one array), `211, 239, 264, 289`.
Two doc comments at `:52` and `:54` also go stale. The previous review said nine; the true figure is
eleven. A reader who treats six as the budget stops before finishing.

**16 — small residual inaccuracies.**
- §5.5:199: "`WorkflowHistoryMetadata::owner` **is a** `WorkerOwner { worker_id, instance_id }`" — it
  is `Option<WorkerOwner>` (`src/history_metadata.rs:35`). The previous review flagged exactly this;
  not fixed. Conclusion unaffected.
- §5.3 blames drop glue for `const` failing and then specifies `static` anyway. With a `Copy` `Verb`
  the drop glue is gone, so `const` would now work. Harmless, but the stated reason no longer applies
  to the chosen form.
- §3 says 85 tests; 0002 says 83 (`:176-177`). Different commits, but the two documents sit in the
  same register and disagree.
- `BlobRef.path` is the raw Redis key despite the in-source comment claiming otherwise
  (`src/history.rs:1168` vs `:1050`), so §6's "returns `args` as `BlobRef`s" hands a viewer the
  keyspace layout too.

---

## Load-bearing claims verified TRUE (recorded so nobody re-checks them)

1. **§5.1, the key.** `nest` flattens (`path_router.rs:206-244`); `MatchedPath` set once from
   `node.route_id_to_path` before dispatch (`:388-399`); the cited test exists verbatim at
   `matched_path.rs:280-297` asserting `"/{a}/{b}"`. `Cargo.lock` carries 0.7.9 and 0.8.7; `immortal`
   declares `axum = 0.8.4` (`Cargo.toml:39`) and 0.7.9 arrives via `tonic 0.12.3`
   (`Cargo.lock:4551-4558`), which does not touch this router. `app_router` does make harness and
   production produce identical `MatchedPath`.
2. **§5.2, placement.** `route_layer` maps over `self.routes` as they stand (`path_router.rs:326-333`),
   and `api::router()`'s routes are already flattened from `v1::router()` by the time it is called —
   so a route appended at the end of `v1::router()`'s chain **is** covered. Revision 1's equivalent
   claim was false; **this one is true.** The panic guard at `:319-324` will not fire.
3. **§5.3 rule 2.** `MatchedPath` is inserted *before* the endpoint is invoked (`:392-399`), and
   method matching happens inside `MethodRouter::call_with_state` (`method_routing.rs:1120-1175`) —
   so it **is** populated on a method mismatch, pass-through does reach the 405 fallback, and no
   bypass is reintroduced.
4. **§5.3, 404 by construction.** `path_router.rs:418` returns `Err((req, state))` on
   `MatchError::NotFound`, handing off to the fallback before any endpoint; `route_layer` leaves the
   fallback untouched.
5. **§5.3, HEAD.** `call!(req, HEAD, get)` at `method_routing.rs:1158` dispatches HEAD to the `get`
   endpoint **without rewriting the method**; `get_accepts_head` at `:1385-1390` confirms. No catalog
   route registers an explicit `head()`, so layer-level normalisation is sufficient.
6. **§5.3/§7, the `Copy` `Verb`.** A fieldless `Copy` enum plus `&'static str` plus a fieldless
   `Action` has no drop glue, so the array promotes and `static CLASSIFICATION` compiles.
7. **§6, the `ReadQueueDepth` split.** Fully verified. `/workflow-queue` serialises
   `ClientStartWorkflowOptionsV1` (`src/api/v1/server.rs:708-730` via `src/service.rs:133-146`),
   `input` at `immortal.proto:198` (the `:195` citation points at the message declaration — right).
   `/activity-queue` serialises `RequestStartActivityOptionsV1` with `activity_input` (`:732-752`;
   proto `:210-213`). `/running-calls` and `/running-activities` return
   `RunningProperties<CallProperties>` and `RunningProperties<ActivityProperties>` (`:778-810`,
   `src/service.rs:61-97`), and neither `T` carries a payload (`src/worker_state.rs:53-79`). **So
   `ReadRunningWork` at viewer and `ReadQueuedWork` at operator are both correct** — the single
   best-evidenced change in revision 2.
8. **§6, 23 actions / role coherence.** All 37 registrations appear (modulo Blocker 1's five
   spellings); 38 method+path pairs; 23 distinct actions, each with exactly one role. **`admin` does
   hold exactly one action.** Viewer 11, operator 11. §9 P2's denial list (routes 1–5, 8–10, 21, 22,
   27–30, 33–38 = 20 rows) is **exactly** the non-viewer set.
9. **§7, the role map.** `RoleMap::parse` accepts any non-empty target (`src/auth/mod.rs:144-153`)
   and drops unmapped provider groups (`:159-166`, test at `:327-336`). §7's diagnosis and its
   withdrawal of revision 1's claim are both correct.
10. **§8, the socket plane.** `io.ns("/api", on_connect)` at `src/server.rs:254`; the SocketIo layer
    wraps the whole router outside the nest (`:256-262`); `on_connect` authenticates nothing and
    discards the handshake payload (`src/ws.rs:499-511`); `history:subscribe` `:551`,
    `logs:subscribe` `:626`, `metrics:subscribe` `:715` are all anonymous. Whether those three cover
    exactly `ListWorkflows`/`ReadWorkflowHistory`/`ReadWorkflowLogs`/`ReadMetrics` is a judgment call
    rather than a fact — `history:subscribe` streams notifications about history, not `GET /history`'s
    body — but the substance holds, and §8 **is** now genuinely a precondition in tone and in the
    0002 D8 gate. Only the owner and the gate are missing.
11. **§5.4's 403.** `AppError::Forbidden` → 403 with exactly
    `{"type":"Forbidden","message":"Forbidden"}` (`src/error/mod.rs:44`, `:131-138`).
12. **§5.5's bare-`Json` handlers.** `get_queues:308`, `pause_queue:337`, `resume_queue:349`,
    `purge_queue:361`; the `:308` citation is exact and revision 1's over-wide `308-373` range is
    fixed.
13. **§6's `run.rs:13` citation.** Verbatim: "The body is deliberately not logged at any level."
14. **§2's row count.** `auth-plan.md` has exactly 18 numbered sections and every row's title
    matches. The banner at `auth-plan.md:5-10` and §2 are mutually consistent. **0002 D8's gate
    bullet** (`:77-83`) says what §8 says it says.

**One claim I could not verify and report as unverified:** §6's "verified by diffing both
directions." Blocker 1 shows the diff did not compare key strings, so whatever was run does not
support the assurance the sentence gives.

---

## My lens: reading this with no memory of revision 1

This is the finding I was asked for and it is the document's biggest remaining problem. **Revision 2
did not remove self-narration; it swapped the subject.** Revision 1 narrated itself; revision 2
narrates its review. For a reader who has never seen revision 1 — which is every future reader,
including the unassigned implementer — that is strictly worse, because revision 1's self-narration
was at least about *this* document.

**What a fresh reader actually does with these.** Take §5.3's "Revision 1 claimed 'a route added
anywhere, by anyone, is dead until classified'; that was false and is withdrawn." The two sentences
before it already state the real boundary completely. The withdrawal adds a claim the reader has
never seen, asserts it is false, and leaves them wondering whether some *other* document still says
it (one does — `src/auth/layer.rs:14` carries the same warning in-source, and the plan never mentions
that). Same shape in §7 and §10's closing paragraph. In each case the information content is the
clause *before* the withdrawal; deleting the withdrawal loses nothing.

**§8's first paragraph is the worst case.** Five lines (312-315) of pure review-narration before a
single fact about the socket plane. The design content begins at "engine.io is served at
`/socket.io`". A fresh reader who needs to understand the socket plane reads a litigation of a
document they cannot see, then learns the plane is anonymous. Delete the paragraph and nothing is
lost. **The one place provenance genuinely earns its place is §4**, where the rebuttals are attached
to *quoted* text from a document the reader can open and whose status §2 has already established.
That is the pattern the other fourteen passages should follow or be cut to.

### Terms a fresh reader meets with no definition and no link

- **The authorization layer has no name.** The central artifact of a 403-line plan, referred to as
  "this layer" (§5.2 ×2, §5.3, §8), "the layer" (§5.5 ×2, §9, §10), "the `route_layer`" (§5.4) and
  "the layer" again in §11 — while `AuthLayer`, which it is *not*, is named in §3, §5.4 and §8. §8's
  "it passes through neither `AuthLayer` nor this layer" is the only sentence that distinguishes
  them, and it is on line 318. §5.4's "Created" list names seven functions and no layer type.
- **The mechanism's input is never named.** §5.1 is titled "The lookup key" and says the layer
  "observes the outer router's prefix" — it never says it reads `MatchedPath`, which appears in this
  document only inside a file path. §7 declares `lookup(verb: Verb, path: &str)` with no statement of
  where `path` comes from. §10's audit field is `matched_path`, introduced with no antecedent. **The
  document never states how the layer obtains either the path or the identity**, and therefore never
  states that this layer must sit *inside* `AuthLayer` so `Identity` is already in extensions — the
  load-bearing ordering constraint of the whole design. §5.2 says "`route_layer` on `api::router()`,
  inside `router_with_auth`", from which the order is inferable; §5.1's code block shows `app_router`
  and not `router_with_auth`, so the one composition that actually matters is the one not written
  down. For "whoever implements P1", those are the first two lines of code.
- **`viewer`, `operator`, `admin` are never defined.** First load-bearing use is §6's table at line
  215. §7 declares `enum Role { Viewer, Operator, Admin } // Ord is the hierarchy` at line 283 —
  after, and requiring the reader to know that `derive(Ord)` follows declaration order. Nowhere does
  the document say what the three roles *mean*. The only prose definition that ever existed was
  `auth-plan.md` §9.3, which §2 row 9 marks **superseded entirely**. Revision 2 deleted the only
  gloss and did not replace it, so a fresh reader must reverse-engineer three role semantics from a
  38-row table. The only semantic sentence in the document is incidental: §6's "`admin` means 'may
  destroy history' and nothing else."
- **"tier 2" is never defined.** First load-bearing use at line 75, and the gating argument in §8, §9
  P3 and §11 all turn on it. Tier 1 **is** glossed inline at line 71 — "(0002 D8: Redis only,
  `disabled` mode, every caller admin)" — and it **cites D8, not D9**, so blocker 33 is half fixed.
  Tier 2 deserves the same clause.
- **Dead vocabulary introduced only to be buried.** §6 announces that
  "`Classification::Unauthenticated` is deleted" — but `Classification` does not exist anywhere else
  in revision 2 (§7 declares `Verb`, `Role`, `Action` and `Lookup`). A fresh reader is told a variant
  of a type this document never declares has been removed. Same for `ReadQueueDepth`, which appears
  only in the sentence announcing its own split, and for §5.1's "revision 1's second open question —
  which placement keeps the keys free of the `/api` prefix," which names two candidate placements the
  reader has never been shown, then withdraws them; §5.2 then presents its placement decision with
  **no alternatives listed at all**, so the reader cannot tell what was ever in contention.

### Can §2's table alone tell the reader the status of every part of `auth-plan.md`?

No, for two reasons. First, three "Live" rows contradict this plan and one depends on a
wholesale-superseded section (Blocker 5). Second, row 17 reads "Live, **reduced** — D1 is reopened by
0002 D9" and never says reduced *to what*: of §17's six items, item 1 is answered by 0002 D10/D5,
item 3 is dead with §9/§12's policy half, item 4 is resolved by `http-port-prerequisites.md` 2.6, and
item 6 is D7, which §8 says is removed. Two items survive and the reader cannot tell which. A table
whose preamble boasts "Revision 1 … left 13 of 18 unclassified" should not leave a row indeterminate.

### Is §6 readable as a specification without §7?

Almost — and the sentence meant to assure the reader of that is the thing that confuses them. "The
`Role` column is the whole of §7's table; the two are one surface, printed once" (line 211)
forward-references a table §7 does not contain: §7 has a code block and prose, no table. The claim is
also loose rather than false — role is a function of action, so the 38-row `Role` column is 23 facts
printed 38 times, and the table's shape permits two rows with the same `Action` to disagree on `Role`
(they don't; checked). §6 **is** usable alone for classification; it is not usable alone for
*meaning*, because the role semantics live nowhere.

### Does the reader learn what the system does today vs what it will do?

§3 is short, accurate and does the job for the HTTP plane — with one hole: "every caller admin" is
presented as a property of tier 1 when it is a property of one environment variable that defaults to
none (Major 9). A reader cannot tell from §3 that a conforming tier-1 deployment today may have no
roles at all.

### Can an unassigned implementer start from this document?

Not from a standing start. They would have to invent: the layer's name and type; how it reads
`MatchedPath` and `Identity`; the composition order of the two layers; the `&str → Role` parse; what
happens on a method outside `Verb`; what happens if `Identity` is absent; what `authorize` is (named
in §5.4, never declared); what "a role one step below viewer" means; whether `/healthz`, `/readyz`
and `/auth/metrics` are theirs to create; and which of P1's two mutually contradictory 403/404
criteria is correct. **Six of those are Zero-Decision gaps in the strict sense:** the document names
the artifact and does not specify it.

---

## Suggested minimum before this can pass

1. Rewrite §6 rows 34–38 with the registered parameter names, and state in §6 that the table is the
   literal `&str` and must match `src/api/v1/mod.rs` character for character.
2. Decide and state whether P1 creates `/auth/metrics`, `/healthz` and `/readyz`, or whether the
   sweep excludes row 15.
3. Replace P1's "unknown path … 403" criterion with the registered-but-unclassified case, and fix
   the three-way "path absent"/"unknown path"/"unmatched path" vocabulary collision.
4. Define "a role one step below" for viewer rows, and add the viewer/operator/role-less verifier
   fixtures to §5.4's file list.
5. Re-dispose §2 rows 1, 4, 5, 15 and 17; say who owns worker-plane policy; resolve
   `IMMORTAL_AUTHZ_AUDIT` and `IMMORTAL_POLICY_BYPASS`.
6. Re-argue or withdraw the payload line against `get_blob_ref`'s 100 KB inline threshold — this one
   changes the role table.
7. Name the layer; state that it reads `MatchedPath` and `Identity` from extensions; show
   `router_with_auth`'s composition, not just `app_router`'s; define the three roles in one sentence
   each; gloss tier 2.
8. Delete the ~fourteen review-narrating passages, keeping §4's pattern. Start with §8's first
   paragraph, §5.1's second withdrawal, §7's last sentence, §9's "P1 and P2 are merged", and §10's
   last paragraph — none of the five loses information.
