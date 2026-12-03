# Stage 8 — Intermediate Zoom Out

**Target:** `docs/mtls-plan.md`, full file (1–715)
**Reviewer:** `egm-zoom-out` (isolated), synthesis pass over Stages 5–7
**Date:** 2026-12-03

**Verdict: withdraw and replace.** Not a close call.

> Process notes from the reviewer: (1) the Stage 7 report landed mid-run — absent on first read,
> present on second; it was read in full, so this synthesis is complete. (2) Stage 7's three critics
> were all scoped to lines 1–303, so **lines 304–715 (57% of the document) had never been seen by a
> critic** when this pass ran. Stage 9 covers that range.

---

## Q1 — Do the findings compose into one root cause?

**Three.** The first two are causally linked; the third is independent. ~75 findings, ~20 blocker-level.

### RC-1 — There is no decided identity architecture for Immortal, and two documents are each trying to establish one as a side effect of shipping a feature

Located *above* the document; cannot be fixed inside it. All four reviewers found it independently
(Stage 5 B1, Stage 6 B7, Stage 7 B2/S4, and the auth-authz plan's own Stage 5 review). Stage 7 S4 has
the sharpest evidence: the string `Cedar` appears **zero** times in a 715-line document whose sibling
selects Cedar for the same surface. ~14 findings.

Stage 7 B2 supplies what makes this terminal rather than cosmetic: two decision points over one
`ImmortalService` is a permanent defect, because the REST handlers call the same service methods
in-process, so §8's matrix governs only gRPC arrivals. The plan's own line-98 goal — "keep the
authorization decision in one place" — is violated by the sibling's existence before a line is written.

### RC-2 — The central mechanism was never competed, so the document's mass is set by two unargued premises

Premise one: mTLS-as-identity (line 19, "mTLS is *the* prerequisite for authorization"; lines 83–84,
"the only place where `task_queue` and `namespace` can be made non-forgeable"). Stage 7 B1 establishes
the second claim is false, and §6.2 compares five ways to do the thing already chosen. Premise two: the
24-hour leaf, which Stage 5 B3 shows generates four subsystems for a requirement §12 explicitly drops.

~8 findings, but they **control the document's length**: §9.3, §10.2, §11.3, §12, §13 phase 5 and
§16's orphaned-work row exist only to survive premise two.

RC-2 is downstream of RC-1. If the sibling plan owns `Identity` and the `Verifier` trait, mTLS
automatically becomes one verifier among several and the comparison Stage 7 B1 demands happens
structurally rather than as an added section. **Resolving RC-1 forces RC-2.**

### RC-3 — Resolution is allocated by the author's confidence, not by what the plan has to decide

Independent of the other two, and would reproduce in any rewrite. Where tonic/rustls knowledge is
strong, the document drops to crate versions, internal source paths and `install_default()` snippets
(Stage 5 #12). Where Immortal's own semantics must be *invented*, it stays at prose:

- `obj` appears once as a parenthetical and `act` never (Stage 6 B8, Stage 7 M9)
- how a queue acquires a namespace is unanswerable (Stage 6 B1, Stage 7 B3)
- where verified identity is stored is asserted as "a lookup, not new bookkeeping" and is not
  (Stage 6 B3, Stage 7 M4)
- the metrics substrate is named and does not exist (Stage 6 B6)

~34 findings — the largest cluster, and the reason Stage 6 failed the re-implementation test while
praising the library analysis. **The document is most precise exactly where precision was cheapest.**

### Residual good engineering (~12 findings) — carry forward regardless

blake3-vs-SHA-256; the unbounded `{peer}` label; `SO_KEEPALIVE` lost by the custom connector;
`immortal-lib` omitted; the downstream crypto-provider gap; CA key custody; RSA-2048 vs ECDSA P-256.
These are the document's value.

---

## Q2 — Salvageable, or withdraw and replace?

**Withdraw and replace.** Three reasons, each individually sufficient:

1. **The keystone premise is false** (Stage 7 B1). When line 19 and lines 83–84 go, §6.2's framing,
   §7's existence and §8 entirely lose their justification. You do not revise around a false keystone.
2. **Three mandatory sections are missing from the first 303 lines** — Architecture, Alternatives
   Considered, Risks & Limits (Stage 7 S1/S2/S3) — and both siblings have all three, each opening with
   a `text`-fenced component diagram. The document is missing its skeleton, not its detail.
3. **Stage 7's own recommended end state is not this document.** The design critic lands on "mTLS as
   the worker-plane verifier *under the sibling plan's architecture*, sequenced after or alongside the
   3001 work, with the task queue as a policy grant rather than a SAN component." That is a chapter of
   `auth-authz-plan.md` plus a transport note. Revising 715 lines into it is more work than writing it.

**Do not discard the content.** ~40% is verified and reusable, and §2/§2.3 is the most valuable
security artifact in `docs/` right now.

### Replacement scope, in dependency order

**R1 — `docs/decisions/0001-worker-plane-identity.md`, ~1 page.** Decides once, for the whole repo:
one identity type and one owner (`Identity` + `Verifier` per the sibling, or `Peer` — but one); one
policy engine (Cedar or casbin, and either way delete `model.conf` or amend `README.md:217`); one word
for the scope dimension (`tenant` — currently `namespace` / `tenant` / `dom` / `IMMORTAL_NAMESPACE`,
four names across three documents and the running code); the fate of `jwt.pem` and
`README.md:122-126`. Inputs already written: Stage 5 B1's contradiction table and Stage 7 B2.
**Nothing else proceeds until this exists.**

**R2 — A one-page statement of current network exposure.** Factual, no code: what reaches ports 10000,
3001 and 6669 today, from where, under the actual production manifests. Asked as an open question by
all three plans independently and answered by none. It determines the priority order of all three.
See Q4-(a).

**R3 — Two bug-fix PRs, shipped now, independent of every plan.**
(i) `rustls::crypto::ring::default_provider().install_default()` as the first statement in both
`main`s — Stage 6 verified tonic builds its `ServerConfig` with the no-provider overload, so this is a
real latent panic in the tree today; three lines, no mTLS required.
(ii) `src/cron.rs:187-193`'s `.unwrap()`, which panics a 5-second reconcile loop.
Plus Stage 7 N2's free items: narrow the gRPC bind off `0.0.0.0`, add a NetworkPolicy, document the
boundary. These are currently buried at §9.1 and §10.3 of a five-phase plan and will ship a quarter
late for no reason.

**R4 — A small metrics-exposition plan**, extracted from `alerting-system-plan.md` §14 Phase 3. See
Q4-(b).

**R5 — `docs/worker-plane-transport.md`, ~250 lines, scoped to transport only.**
*Keep:* §2 verbatim; §2.3 with Stage 7 S7's per-hole traceability rows and B4's run-id annotations; §6
PKI/trust-domain (with M1's CA key custody, M14's ECDSA P-256, M3's downgraded SPIFFE claim, M2's SAN
minus `task_queue`); §9.1–§9.2 as *constraints* not snippets; §9.4 dual listener (per Stage 6 M24, say
how two listeners are orchestrated); §10 as constraints (per-dial reload; a custom connector forfeits
tonic's TCP config and must reapply `SO_KEEPALIVE`; both `immortal-lib` and `immortal-worker-lib` need
a TLS path); §11.2 CA overlap (mechanism verified sound); §13; §14; §16; §18's fixture list; §20.
*Delete or relocate:* §7.1's `Peer`/`subject` → R1's winner; **§8 entirely** → the authorization owner;
§12's posture → decided, see C3; §15 → R4 and the alerting plan; §17 → the sibling's scope, keep one
cross-reference sentence.

---

## Q3 — Conflicting findings, and which side the reviewer takes

### C1 — The headline conflict: the three stages' remedies point in three directions

Stage 6's "smallest set of additions that would make it buildable" is six **additive** items and makes
the document substantially *longer*. Stage 5's recommended shape **deletes** §8, §9.3, §11.2, §11.3,
§12 and most of §9.1/§9.2/§10.2, making it *shorter*. Stage 7's design critic ends at a position that
deletes it *as a document*. All three cannot be taken.

**Pick:** Stage 7's direction, executed with Stage 5's deletions, with Stage 6's additions demoted to
acceptance criteria on the surviving transport sections only. Stage 6's items 5 and 6 (observability
substrate; the connector's real dependencies) become requirements on R5. Items 1–4 (Cedar-vs-casbin,
`Principal::Anonymous`, the verified-identity store, namespace enforcement) go moot once identity moves
to R1's owner. This also explains why Stage 6's list looked so expensive: **it was costing out the full
specification of a model that should not live in this document at all.**

### C2 — `permissive` mode

Stage 5 M6 says delete it; Stage 7 M8 says default to `enforce`; Stage 6 B2 says specify
`Principal::Anonymous`, make three `Peer` fields optional, and give every check and matrix row an
anonymous outcome.

**Pick delete.** The dual listener already *is* the migration mechanism, and §13 phase 2 already
migrates one pool at a time — the migration unit is "repoint a pool at the TLS port," so the TLS
listener can require client certificates from day one. **Stage 6's own M15 is the decisive argument:**
`client_auth_optional(true)` is not observe-only, because an expired, unknown-CA or `serverAuth`-only
leaf still fails the handshake. Permissive mode does not deliver the safety it is justified by, and it
costs an optional-auth verifier path, a mode flag threaded through the identity layer and every
claim-binding check, a mode dimension in the §18 matrix, Stage 7 M8's fail-open-namespace question, and
§16's self-identified "real risk in this plan."

Residual, stated so it is not lost: the plaintext listener still needs a representation for "no
verified identity." The honest shape is `Option<Peer>` in request extensions with certificate-bound
operations rejected on that listener — not a synthetic `Principal::Anonymous` that every matrix row
must carry a rule for.

Note the asymmetry Stage 7 did not draw: the sibling's log-only mode has a zero-new-code equivalent
(full enforcement plus a wildcard `permit` policy). This plan has no such escape *because* it has no
policy engine. One more argument for subordination over a parallel stack.

### C3 — The leaf-lifetime trilemma, which nobody priced

Stage 5 B3 says lengthen leaves to 90/30 days and delete four subsystems. Stage 7 M5 says default
`IMMORTAL_MTLS_MAX_STREAM_AGE` to none and keep leaves at days. Both collide with §4.4/§6.4/§12 ("short
lifetimes replace revocation") and with §11.2, whose CA rotation relies on leaves rolling over within
one lifetime.

**The cost neither side stated:** lengthening leaves makes CA rotation a quarter-long operation and
removes the only emergency-eviction mechanism the document has.

**Pick: 90-day leaves + the serial denylist promoted from optional to phase-1 (Stage 7 M6) +
`MAX_STREAM_AGE` defaulted off (Stage 7 M5).** Strictly simpler than 24-hour leaves plus per-dial-reload
urgency plus mid-stream expiry plus a max-stream-age knob plus client ⅔ recycling plus the phase-5
ordering constraint — *and it gives a better emergency response*: seconds and one identity, versus a
full-fleet CA rotation or a quarter's wait. §12 must stop offering the denylist as a self-gated option
("worth it only if there is a concrete need") — §2.3 **is** the concrete need.

**Keep the per-dial connector (§10.2) regardless:** cheap, correct at any lifetime, and it is what makes
90-day rotation a non-event. Drop its urgency, not its mechanism.

### C4 — `task_queue` in the SAN

Stage 5 M4, Stage 7 M2 and Stage 7 M3 all say take it out. But Stage 6 B1/B8 and Stage 7 B3/M9 show the
policy layer that would replace it does not exist and its vocabulary is undefined. Taken together:
remove it from the certificate and v1 has nothing left to close hole 1 with — the plan's headline claim.

**Pick: out of the certificate, into a server-side workload→queues allowlist file** (env-pointed TOML
or ConfigMap, keyed by workload identity). ~30 lines. It closes hole 1 in v1; it decouples queue
topology from PKI, so all four of Stage 7 M2's consequences vanish; it survives M3's SPIRE objection,
because SPIRE cannot express `/worker/<task-queue>` without one registration entry per queue; it is the
natural precursor to the `Worker in [TaskQueue]` relation already in the sibling's Cedar schema; and it
dissolves Stage 7 S6's "rule in the wrong lifecycle stage," since the `/`-ban exists only to protect
the URI encoding. It also reveals §8's `(sub, dom, obj, act)` tuple for what it is: **a premature
encoding of a ten-line config file.**

### C5 — Where the ownership check reads from, and a consequence nobody drew

Stage 6 fix-item-3 says re-express §7.3's checks against *history* ownership (in Redis). Stage 6
M25/M26 and Stage 7 M10 say no Redis on the hot path and no latency budget. The completion path is hot.
Cannot both. **Pick in-memory first, and accept the check is advisory on the paths
`worker-protocol.md` deliberately permits.**

The consequence — the reviewer's own, and the most decision-relevant item in the report:

> **Hole 3 is not closable by peer identity at all.**

Stage 7 M4 shows `Peer.subject` is `wk_<ns>_<task_queue>`, so every worker in a pool shares one
identity — the checks are pool-granular, not instance-granular. Stage 6 M17 shows four cases where a
completion for work absent from the running maps is legitimately *accepted* (superseded runs, stale
non-latest results, at-least-once duplicates, watchdog-finalized activities). Combine them: **a forged
completion from any pool member, or for any run the server has already finalized, passes every check in
§7.3.** §7.3's unqualified "Closes hole 3" is false, and so is "Closes hole 2."

What *would* close them at instance granularity is a **per-run capability** — a server-issued token
minted at dispatch and required on completion. ~50 lines, no CA, no SAN grammar, no IdP, no rotation
subsystem. That belongs in the alternatives section Stage 7 B1 demands, and on the holes the document
calls "the reason to do this work" it beats mTLS outright.

---

## Q4 — What all three prior stages missed

Stage 7 B4 and its closing counter-argument got partway to sequencing, and the reviewer endorses that.
Four things remain that are invisible from inside a single document.

**(a) The shared upstream fact is unassigned.** Current network exposure of ports 10000/3001/6669 is
asked as an open question by `mtls-plan.md` §19.8, `auth-authz-plan.md` §14 and §21, and
`alerting-system-plan.md` §16 Q3 — three documents, three independent reviews, each treating it as
*that document's* question. It is one question, answerable in an afternoon with no code, and it
determines the priority order of all three plans and the value of this one. **The highest-leverage
action available right now is not a document edit.**

**(b) A real cross-plan dependency nobody traced.** §13's gate between phases 2 and 3 — the only phase
that enforces anything — requires `immortal_grpc_plaintext_connections_total`. Stage 5 M7 and Stage 6
B6 both said "the substrate doesn't exist and isn't in scope." Neither noticed it *is* in scope:
`alerting-system-plan.md` §14 **Phase 3** says "Add standard metrics and readiness endpoints," gated
behind alerting Phases 0–2. So **mtls-plan's enforcement phase is transitively blocked on the fourth
milestone of a different five-phase plan.** This changes the remedy from "pick a different gate" to
"extract the exposition endpoint into its own small early piece of work" — three plans depend on it and
it is small.

> *Orchestrator verification:* confirmed. `alerting-system-plan.md:318` defers a standard metrics
> endpoint to "a subsequent observability milestone"; `:375` is "### Phase 3: queue and subsystem
> collectors" and `:379` is "Add standard metrics and readiness endpoints."

**(c) Mutual deferral.** `mtls-plan.md` §17 calls port 3001 "the larger hole," defers it, and in §19.8
concedes it is "more urgent than this plan." `auth-authz-plan.md` §3 and §14 call the gRPC plane "fully
privileged" and "unauthenticated today," defer it, and make network isolation "a **requirement**, not a
recommendation." Stage 7 B4 caught one direction. **The symmetry is the finding: each document's
acceptance of its own gap is licensed by the other document, so reading both yields no owner for either
hole.** The pair's net risk posture is worse than either document implies, and a reader of either comes
away believing the bigger problem is handled over there.

**(d) Three plans are independently reinventing the same substrate.** §9.3 specifies
`ArcSwap<ServerConfig>` + a 60-second poll + reload metrics + "a failed rebuild keeps the previous
config." `auth-authz-plan.md` §10.6 specifies `ArcSwap<LoadedPolicies>` + a 30-second interval + a
blake3 content fingerprint + "keep the previous set" + a failure counter + an alert. Same component,
same failure semantics, written twice, in two documents in the same directory. Both also specify a
tower layer that parses a credential once and inserts a typed identity into request extensions (mtls
§7.2, auth §11.1), and all three specify their own metric-naming and alert-emission conventions. This
is the canonical "leverage existing" failure, and it is structurally invisible to a reviewer reading one
document.

**(e) The composite expected value of v1, which no stage computed.** Stage 7's counter-argument gives
the best case: the real deltas over "NetworkPolicy + fix 3001" are transport encryption on one hop of
three (M11: Redis and S3 hops stay plaintext), exclusion of unauthenticated outsiders, queue-binding at
registration, and pool-granular completion ownership. Now layer on (b) and C2: the last two deltas only
exist in `enforce`, which is phase 3, which is gated on another plan's fourth milestone, and §16 names
"permissive left on indefinitely" as its real risk. So the *expected* terminal state — not the
pessimistic one — is:

> **full PKI operational burden, encryption on one of three hops, and nothing enforced.**

That is the sentence the approval decision should turn on, and it is only visible by composing Stage 5
M7 + Stage 6 B6 + the alerting plan's phase table + §16.

---

## New findings

**🔴 N1 — The enforcement phase is transitively gated on another plan's fourth milestone, which
promotes §16's "real risk" from a discipline problem to a structural one.**
*Scope:* §13 (phase 2→3 gate), §15, §16. Per Q4-(b). As written, phases 0–2 can land and then stall in
`permissive` indefinitely, and §16's only mitigation is "put a deadline on it" — Stage 7 M8 is right
that a deadline is not a mechanism. Fix: extract the metrics exposition endpoint (R4) and sequence it
before this work, or choose a gate observable from data the process already has.

**🔴 N2 — Mutual deferral with the sibling plan leaves both holes unowned, and the one fact that would
break the tie is unassigned.**
*Scope:* §17, §19.8; `auth-authz-plan.md` §3/§14/§21; `alerting-system-plan.md` §16 Q3. Per Q4-(a) and
Q4-(c). Fix is R2, and it costs an afternoon. Until it exists neither plan can be correctly sequenced
and both can be read as deferring to the other.

**🟡 N3 — Holes 2 and 3 are not closable by peer identity, and the mechanism that would close them is
cheaper than PKI and absent from the document.**
*Scope:* §2.3 items 2–3, §7.3 rows 2–3. Per C5. A per-run capability minted at dispatch closes both at
instance granularity for ~50 lines, with no CA, no SAN grammar and no IdP. Composed with C4's allowlist
(hole 1) and encryption from any source (hole 5), the holes §2.3 calls "the reason to do this work" are
closable *better* than this plan achieves and without PKI. This must be the first row of the
alternatives section Stage 7 B1 requires.

**🟡 N4 — Three sibling plans independently specify the same hot-reloaded-config component and the same
identity-into-extensions tower layer.**
*Scope:* §9.3 and §7.2; `auth-authz-plan.md` §10.6 and §11.1; `alerting-system-plan.md` §12. Per
Q4-(d). Whichever plan lands first should land the shared helper and the other two should cite it. The
same crate is requested three times at three versions: mtls §9.1 pins `arc-swap = "1.9"`, auth-authz
§20 asks for `"1"`, and `Cargo.lock` already carries 1.7.1 transitively.

**🟢 N5 — The project's stated first differentiator is never tested against this plan, and the README is
invalidated with no edit proposed.**
*Scope:* whole document; `README.md:27`, `:122-126`, `:217`. `README.md:27` makes "as lightweight as
possible… about 10MiB" the project's opening claim against Temporal. Neither this plan nor its sibling
mentions footprint; between them they add rustls/ring + x509-parser + arc-swap + cedar-policy +
jsonwebtoken + jwks + reqwest. For mTLS specifically the cost is largely unavoidable, so this is a nit
here — but the *pair* needs the check, and it is the kind of thing that decides Cedar-vs-casbin in R1.
Separately, `README.md:217` (`[ ] Security (Casbin)`) and `README.md:122-126` (jwt.pem generation) are
made wrong by one or both plans, and neither proposes the edit.

> *Orchestrator verification:* all three README lines confirmed as quoted.

**🟢 N6 — Two shippable-today fixes are buried inside a five-phase plan.**
*Scope:* §9.1, §10.3. Per R3. The crypto-provider panic is latent in the tree now and is three lines;
the `cron.rs` `.unwrap()` panics a live reconcile loop. Neither depends on any decision in this
document, and as currently packaged both ship a quarter late.

---

## Carry forward unchanged

§2 and §2.3 (verified independently by all four reviewers; the clearest security writing in the repo —
keep verbatim, add Stage 7 S7's traceability rows and B4's run-id annotations). §11.2's CA-overlap
mechanism (verified: `client_ca_root` → `add_parsable_certificates`, so the concatenated-bundle trick
works). §16's failure-mode table. §18's `rcgen`-fixtures-not-checked-in-PEMs instinct and its
`DuplexStream` transport note (verified). §20's first slice, which Stage 5 correctly identified as the
only part of the document sized to the problem as actually understood. And the honesty of §17 and
§19.8 — the document names the thing that should outrank it, which is why the right answer is to
reorder the work rather than to distrust the author.
