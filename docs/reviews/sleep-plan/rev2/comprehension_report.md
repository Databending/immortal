# EGM Stage 6 — Comprehension Review: `docs/sleep-plan.md`

**Target:** `/Users/adam/Documents/databending/immortal/docs/sleep-plan.md` (573 lines)
**Standard:** `/Users/adam/.claude/plugins/cache/egm/egm/0.1.0/resources/document_standards/re-implementation-standard.md`
**Persona:** Comprehension Goldfish (Naive Reader), Mode: REVIEW
**Ranges:** FeatureRange = lines 1–137; DetailedRange = lines 138–573
**Context read:** `docs/worker-protocol.md`, `docs/replay-correctness-plan.md`, `README.md:215-223`, `immortal-lib/proto/immortal.proto` (sleep messages + service block), `docs/` listing.

---

## Verdict

**FAIL** against the Re-Implementation Standard.

This is a strong document — far above the project's average. Its prose is precise, nearly every claim is anchored to a file and line, and it is unusually honest about what it does *not* do (§3, §7.2, §15). The FeatureRange is close to clean: a reader with no institutional knowledge finishes §5 understanding what durable sleep is, why replay is the resume model, and what the seven inert pieces are. The failure is concentrated in the DetailedRange, and it is not a failure of vocabulary — it is that **four behaviourally load-bearing contracts are absent or self-contradictory**, so a competent engineer cannot write this code without making independent design choices:

1. the actual TTL value a sleep must write (the document's own headline storage property);
2. the sweep's branch for a due timer whose workflow is `Running` — specified three times, three different ways;
3. the claim Lua script, including a dangling "below" that points at a script the document never contains;
4. when the workflow's status leaves `Sleeping` and when the epoch bump becomes visible — the only two facts the sweep's correctness rests on.

On the specific question of the two-document split: **the split is handled well in the outbound direction and leaks in two places.** The header, Goal 3, §3's clock bullet and §10.1 all point at `replay-correctness-plan.md` with section-level anchors, and the P0a-only dependency is named. A sleep reader is correctly told what is not theirs. But §12's divergence row credits a mechanism sleep does not depend on and that the other plan explicitly scopes out (Finding 6), and the prerequisite-reading contract in the header over-claims what `worker-protocol.md` defines (Finding 5).

---

## Blockers

### B1 — The TTL a sleep must set is never specified
**Scope:** DetailedRange, §7 (lines 153–180), §7.1 (181–193), §14 test 9 (538–541)

§7 is the document's centrepiece: "history must outlive the sleep." It specifies the *mechanism* (add `GT` to the `EXPIRE` in `refresh_ttl` and in `timeline.rs`, so no write can lower a TTL) and then says "The schedule path then sets a long TTL once and nothing clobbers it."

**How long is "a long TTL", and over which keys, and at what point in the RPC?** The document never says. A reader must invent the formula. The candidates are materially different: `duration_ms`, `duration_ms + IMMORTAL_TTL`, `fire_at - now + IMMORTAL_TTL`, or `IMMORTAL_MAX_SLEEP_SECS` flat. The first is wrong — history would expire at the instant of the wake, before the replay has finished reading it. §14 test 9 only constrains the answer to "exceeds the remaining sleep", which the broken variant also satisfies. Nor is it stated whether the `EXPIRE … GT` loop covers the whole of `workflow_key_set` (§7.1 implies yes but never says the `Sleep` RPC calls it), whether it happens inside the §9.2 schedule script or after it, or what happens if the process dies between the ZADD and the TTL raise — which is precisely the "history gone at wake" row of §12 arriving with nothing misconfigured.

This is the one storage property §1 says the plan exists to add, and its value is missing.

### B2 — The sweep's `Running` branch is specified three times, three incompatible ways
**Scope:** DetailedRange, §9.3 (lines 303–317) and §12 row 6 (line 489)

- §9.3 bullet 2: "**any other status** → the wake already happened, or the workflow was killed or failed. `ZREM`."
- §9.3's `MAX_CLAIMS` rationale: "Without that ceiling a workflow stuck in `Running` because its `Sleep` result never arrived is re-claimed every lease cycle forever."
- §12 row 6: "The status is still `Running`, so the sweep skips and re-leases until `IMMORTAL_TIMER_MAX_CLAIMS`, then fails the workflow and alerts."

Bullet 2 reaps a `Running` workflow's timer on the *first* claim, so it can never be "re-claimed every lease cycle forever" and can never reach `MAX_CLAIMS`. Under bullet 2, `IMMORTAL_TIMER_MAX_CLAIMS` (§13) is unreachable code and §12 row 6 is false. Under the rationale and §12, bullet 2 is wrong. A reader implementing §9.3 literally ships a sweep whose configured ceiling never fires; a reader implementing §12 ships a different state machine. The document gives no way to tell which was meant.

Note also that if bullet 2 is the intent, the only branch that leaves a member in the ZSET is the successful wake — so the real re-claim loop is a workflow that stays `Sleeping` with a matching epoch, which is the *unserved queue* case, not the `Running` case the rationale names.

### B3 — The claim script is unspecified, and §9.1 contains a dangling forward reference
**Scope:** DetailedRange, §9.1 (lines 244–267)

§9.1 says a script that calls `TIME` and then writes "needs effects replication (default on Redis 5+, `redis.replicate_commands()` below)". **There is nothing below.** No Lua appears anywhere in the document. A naive reader looks for a script listing through §15 and finds none, and cannot tell whether a listing was cut or whether "below" means some other document.

Worse, the two store constraints as stated are incoherent for the claim path. "Dragonfly wants every key declared … Declare both keys" works for the §9.2 *schedule* script (the global ZSET plus that one workflow's timers hash). But the claim script claims up to `IMMORTAL_TIMER_BATCH` = 256 timers spanning **up to 256 different workflows**, and §9.3 requires `claim_attempts` to be incremented on every claim — a field that lives in each workflow's own hash (§9.1), whose key is only known after the ZRANGEBYSCORE result is read inside the script. "Both keys" cannot cover that. The reader is left to choose between: increment outside the script (losing atomicity with the lease), pass 257 keys speculatively (impossible — the members are not known in advance), or accept undeclared-key access on Dragonfly. That is a design choice the standard forbids leaving to the reader, and it sits on the feature's critical path.

### B4 — When the status leaves `Sleeping`, and when the epoch bump becomes visible, are never stated
**Scope:** DetailedRange, §9.3 (286–320); also FeatureRange, §5 step 7 (132–134)

The sweep's entire correctness rests on exactly two reads: the workflow's persisted status and the record-vs-metadata epoch comparison. The document never says **who writes `Running` back, or when**, nor **at what point in the wake the metadata epoch increments**.

§5 step 7 says "The dispatcher bumps the epoch", §9.3 says `requeue_from_history` calls `start_workflow_internal`, and §9.3 mentions in passing that `add_workflow` LPUSHes into `workflow_index` — from which a reader may *infer* that `add_workflow` also rewrites the status. But the timing is decisive and unstated:

- If the epoch and status change at *enqueue*, then §12's "No worker on the task queue at wake" row is wrong: the next pass sees a non-`Sleeping` status and `ZREM`s the member, so the wake survives only in the dispatcher's in-memory retry, and "nothing is lost while the queue is unserved" is false.
- If they change only at *dispatch to a worker*, then a workflow waiting on an unserved queue stays `Sleeping` at a matching epoch, is re-claimed every lease cycle, and is marked **`Failed`** after `MAX_CLAIMS` × `LEASE` = 20 minutes — which also contradicts that same §12 row.

Both readings contradict §12; the document supplies nothing to choose between them. Since §14 test 1 asserts the `Running` → `Sleeping` → `Running` transition, the status write is clearly expected to exist somewhere, but a re-implementer cannot know where to put it.

---

## Major

### M5 — The prerequisite-reading contract over-claims: *fence* and *owner* are not defined in `worker-protocol.md`
**Scope:** FeatureRange, lines 13–16 (header), reinforced at §5 step 2 (line 122) and §9.7 (line 372)

The header states: "*Epoch*, *fence*, *owner*, *workflow_capacity*, *outbox* and *task queue* are used as that document defines them."

I read `worker-protocol.md` in full and grepped it. **The strings "fence", "fencing" and "owner" do not occur in it at all** (zero matches). *Epoch* (§7.1), *workflow_capacity* (§5), *outbox* (§10) and *task queue* (§2) all check out, and every section pointer in that list resolves correctly — which makes the two misses more costly, because the reader has been given a precise contract and will trust it.

The consequences are concrete:
- **fence / fencing** is the document's most-used verb of art — Goal 4, §5 step 2, §9.2, §9.3, §9.6, §12 (three rows). A reader can *reconstruct* it from worker-protocol §7.1's "the server uses it to distinguish live work from a stale prior attempt", but the term itself is never introduced anywhere the reader is sent.
- **owner** is worse, because §5 step 2 and §9.7 use it structurally: "its `worker_instance_id` must equal `owner.instance_id`" and "`kill_workflow` requires `workflow.owner`". The reader must guess that `owner` is a per-workflow record of the worker instance currently holding it, that it has an `instance_id` field, and where it lives (in-memory `running_workflows`? persisted metadata?). Whether it survives a server restart matters directly to §9.6 and §9.7, and nothing in either document says.

`replay-correctness-plan.md:12` makes the identical claim, so this is a shared defect of the split, not a typo.

### M6 — §12's divergence row credits a mechanism sleep does not depend on, and that the other plan scopes out
**Scope:** DetailedRange, §12 last row (line 496); cross-document

> "Workflow code diverges across the wake | The replay plan's fingerprint check fails the run at the diverging position…"

Two problems, both visible only by reading the other document:

1. The fingerprint check is `replay-correctness-plan.md` **P0b/P0c**, and both plans state explicitly that sleep depends on **P0a only** and that P0b/P0c "may land after sleep works" (sleep-plan lines 9–11; replay plan line 261). So on the day sleep ships as planned, this failure mode has **no** mitigation. The row reads as a discharged risk and is not one.
2. Even after P0c, the replay plan's §6 says: "What it cannot detect is divergence that never reaches an activity — **a workflow that sleeps a different number of times**, or returns a different value from the same activity results, is outside this mechanism." That is the sleep-specific divergence, named in the other document, and it is exactly what §12's row claims is covered.

A reader of sleep-plan alone has no way to find either fact. This is the one place where the split actively misleads.

### M7 — `fire_at_ms` derivation and clock source unspecified
**Scope:** DetailedRange, §9.2 (lines 269–284), §9.1 (line 260)

§9.1 is careful to say the *claim* takes `now` from the store's `TIME` inside the Lua rather than from the caller. §9.2 says nothing about where the *schedule* path's `now` comes from, or that `fire_at_ms = now + duration_ms` at all — it is only implied by the field name. Given that the document deliberately legislates the clock source on the read side, its silence on the write side reads as an oversight rather than a licence, and the two choices are not equivalent (a server-process clock skewed from the store's makes every wake early or late by the skew, and §3 promises "never before `fire_at`"). Also unstated: the epoch 0 / wall-clock basis (`fire_at_ms` is Unix ms, presumably — `Elapsed.fired_at_ms` and `Pending.fire_at_ms` carry no stated unit beyond the suffix, where `when` in the prerequisite doc is Unix *seconds*, so the suffix convention is not safe to assume).

### M8 — Two `Elapsed` replies have no specified `fired_at_ms`
**Scope:** DetailedRange, §9.2 (lines 275, 283)

`Elapsed { int64 fired_at_ms = 1; }` (§6, line 145) has one field. Two of the four reply paths cannot fill it:
- **cancelled** → "`Elapsed`" (no payload given; the record has `cancelled` set and `fired_at_ms` null by §9.1's schema);
- **stale epoch** → "A stale-epoch caller gets `Elapsed`, not an error" — here there may be no record to read at all.

The reader must choose `0`, `now`, or the epoch of the stale record. The SDK maps `Elapsed → Ok(())` (§10.1) and does not read the field today, so any choice "works" — which is exactly the kind of undocumented contract that a later feature (a timeline entry, a UI column) resolves differently in each caller.

### M9 — `sleep_seq` increment semantics unspecified
**Scope:** DetailedRange, §10.1 (lines 405–414)

The whole replay-stability argument rests on the sleep counter being positional, but §10.1 only says "A second counter supplies the `timer_id`" and that it is initialised to 0 beside `activity_seq`. It never says **when it increments**. Three cases a reader will get wrong:
- Does the **`Elapsed`** path increment? It must — otherwise the second sleep in a two-sleep workflow computes `timer_id = 0` on replay and collides with the first. The document's own `MIN_SLEEP`/looping-sleep discussions assume multi-sleep workflows work.
- Does a **retried** `Sleep` call (the 200 ms-doubling loop, same paragraph) consume a second number? It must not, or the retry defeats the idempotency §9.2 promises.
- Does an `InvalidArgument` rejection consume one?

The prerequisite document is explicit for the activity counter ("incremented on every `activity()` call", worker-protocol §8.2). The analogous sentence is missing here, and §10.1 is the only place it could go.

### M10 — "the auth work" is an unlinked referent, and it gates a phase
**Scope:** DetailedRange, §8 P1 (line 227)

> "Land the replay plan's `activity_id` reshape, and **any format change the auth work wants**, before it."

P1 is described one sentence earlier as closing "the project's last free format break" — so this is a hard, one-shot ordering constraint, and one of its two inputs is an unnamed body of work with **four** candidate documents sitting in the same directory (`docs/auth-plan.md`, `docs/auth-authz-plan.md`, `docs/authorization-plan.md`, `docs/mtls-plan.md`). The replay-plan half is linked and names the exact change; the auth half names neither a document nor a format. A reader cannot discharge this precondition, and getting it wrong is irreversible by the document's own argument.

### M11 — No error handling specified for the wake itself
**Scope:** DetailedRange, §9.3 (lines 288–312)

`requeue_from_history` is given the signature `-> anyhow::Result<()>`, and the wake bullet is "`requeue_from_history`, mark `fired_at_ms`, append `TimerFired`." What happens on `Err` is never stated. The four bullets enumerate *status* cases, not *failure* cases, and the one failure case they do cover (metadata absent) is explicitly terminal ("do not retry"). So a reader has no guidance on a transient store error mid-wake: leave the member leased and retry next cycle (correct, and counts toward `MAX_CLAIMS`), or treat it like absent metadata and `ZREM` (loses the wake permanently). The standard lists Errors as a required area, and §12's failure-mode table covers node death but not store errors on the wake path.

### M12 — The HTTP surface for sleeping workflows is under-specified
**Scope:** DetailedRange, §9.8 (lines 390–397)

"surface each sleeping workflow's `fire_at_ms` by reading its timer record" leaves three things to the reader: (a) **which** record — the timers hash holds one per sleep (§9.1), so the listing must select the one with `fired_at_ms` null and `cancelled` false, which is nowhere stated; (b) the **response schema** — field name, type, and what a non-sleeping workflow returns (absent? null?); (c) the **cost** — one `HGET`/`HGETALL` per row of a paginated listing, which the document flags as an N+1 concern elsewhere (§7.1) but not here. Also unstated: the query-parameter spelling the new `StatusFilter::Sleeping` variant accepts.

### M13 — §6 gives deltas only, so the request message the fence reads is invisible
**Scope:** DetailedRange, §6 (lines 138–151)

The protocol section is a change table, not a schema. It never states the resulting shape of `RequestSleepOptionsV1`. §5 step 2's fence requires the request to carry a workflow id *and* an epoch, and §9.2's state machine requires it to carry a timer id and a duration — but of those four, only `worker_instance_id` (new), `idempotency_key` and `duration` appear in §6. A reader cannot tell from the document that `workflow_id = 1` and `epoch = 2` exist (they do; I checked `immortal.proto:268-273`), and therefore cannot tell whether the fence needs another new field. Given that §6 goes to the trouble of specifying the new messages field-by-field down to the capitalisation of `V1`, a six-line restatement of the final request message would close this; as written the reader must open the proto to learn the RPC's inputs.

### M14 — The gauge three sections lean on has no stated derivation
**Scope:** DetailedRange, §11 (lines 464–469); referenced from §3 (line 66) and §7.2 (line 207)

`workflows_sleeping` is named three times as "the number to watch" before admission control or bounded sleep loops can be recommended — it is the document's designated answer to two of its own non-goals. §11 specifies its *shape* (an atomic in a `TimerMetrics` struct modelled on `AlertingMetrics`) but not how it is maintained: incremented on sleep and decremented on wake, or sampled from the ZSET per pass like `oldest_overdue_ms`? The distinction is not cosmetic — a process-local atomic resets to zero on every server restart and leaks on every kill-while-sleeping (§9.7) and every `ZREM`-on-absent-metadata (§9.3), so the counter the capacity decision depends on would drift away from the truth exactly in the deployments that have been running long enough to matter. `oldest_overdue_ms` gets its derivation spelled out in parentheses; this one needed the same treatment.

### M15 — The inbound half of the split: `replay-correctness-plan.md` defers to "sleep-plan.md §9", which does not discharge it
**Scope:** DetailedRange, §10.3 (lines 443–454); cross-document

The replay plan's §9 final row says the long-gap dead-owner case must be treated in "`sleep-plan.md` §9": "the plan for `sleep-plan.md` §9 must state it for a wake 30 days later, where the activity's input blob may itself have expired." Sleep-plan §9 (Server implementation, lines 242–397) says nothing about it. The case *is* discharged — correctly and well — in **§10.3** (lines 450–454), including the point the replay plan was worried about ("it works only because §7 kept the activity's input blob alive"), plus test 11. But a reader arriving from the other document reads §9, finds nothing, and concludes the deferral was dropped. §10.3 never signals that it is answering `replay-correctness-plan.md` D2/§9, so the handshake only closes if the reader happens to read the whole sleep plan. A back-reference in §10.3 would close it.

---

## Nits

- **N16 — "reap" is used before it is defined.** DetailedRange, §8 P0 (line 220) asks the harness to expose a hook that "claim[s] a timer without reaping it" — 37 lines before §9.3 establishes that reaping means `ZREM`. The word recurs in §9.3 (line 306) and §12 (line 487), and §4 (FeatureRange, line 89) uses it in an unrelated sense ("call reaping"). First use should gloss it.
- **N17 — "the dispatcher" is never defined.** FeatureRange §5 step 7 (line 133) and DetailedRange §9.3, §12 (lines 488, 489). §3 tells the reader the workflow queue is an in-process `Mutex<HashMap<…>>` and §9.3 says the sweep starts "beside the queue threads", so a reader can assemble it — but the agent that bumps the epoch, chooses a worker and retries on an unserved queue is the single most load-bearing actor in the wake path and is referred to only by a definite article.
- **N18 — The prerequisite document disagrees about which file holds the `Sleep` stub.** `worker-protocol.md` §12 locates it at `server.rs:235`; sleep-plan §1 and §6 say `grpc.rs:67`. The reader is told to read worker-protocol *first*, so they meet the wrong pointer first, and the split between `src/server.rs` and `src/grpc.rs` is never explained in either document (both are cited throughout, sometimes for the same subsystem — e.g. capacity at `service.rs:483` in §9.4 vs `service.rs:508` in worker-protocol §5).
- **N19 — The sequential-sleep walkthrough is left to the reader.** §3 (FeatureRange, line 64) explicitly contemplates `sleep(1 day)` loops, and §9.1's per-workflow timers *hash* implies several records per workflow, but nothing walks through what happens to sleep #0's still-leased member once sleep #1 is pending. It does work — §9.3's third bullet reaps it because the record's epoch is now below the metadata epoch — but that is the single most reassuring trace in the design and a reader has to derive it. One sentence in §9.3's third bullet ("this is also how a previous sleep's member is cleaned up after a later sleep begins") would earn the reader's trust cheaply.
- **N20 — `KillState::Healthy` for *workflows* is unexplained.** §9.6 (line 362) turns on it; the prerequisite reading covers `KillState` only for activities (worker-protocol §8.5, `Healthy → Suspected{attempts}`), and §9.6 is not among the sections the header tells the reader to read.
- **N21 — §9.7 step 3's output blob is reachable only through a code link.** "the same serialized cancellation payload as the output blob" (line 386) — the reader must open `service.rs:443` to learn the bytes a killed sleeping workflow stores, and §14 test 3 asserts against "the cancellation payload" without stating it either.
- **N22 — Line-number citations into `README.md`.** `README.md:221`, `:220`, `:222`, `:27` (§1, §3, §7.2, §8). I verified `221` is the Sleep todo and `220`/`222` are HA/S3, so they are accurate today, but a todo list is the least line-stable file in a repo and these are the document's only unanchored-by-name references.

---

## What the FeatureRange gets right (for the parent's calibration)

Lines 1–137 are near-passing as a feature narrative. The §1 inventory table of seven inert pieces, the §3 non-goals (particularly the honesty of "Wake in 30 days unless the user upgrades first **cannot** be expressed"), the §4 alternatives naming `src/cron.rs` as "the first thing a reader points at and it is the wrong tool", and the §5 ASCII sequence followed by eight numbered steps are exactly what a naive reader needs. The only FeatureRange findings are M5 (the `fence`/`owner` over-claim in the header) and shared exposure to B4 via §5 step 7. If the DetailedRange findings are addressed, this document is well above the bar.

## Required to reach a pass

B1–B4 are the gate: the TTL formula and its write site; one authoritative sweep state machine with §12 reconciled to it; the claim and schedule scripts given explicitly with their declared keys, or the "below" reference removed and the key-declaration problem for a batched claim resolved; and an explicit statement of where the status returns to `Running` and where the epoch increments, with §12's "no worker at wake" row made consistent with whichever answer is chosen. M5 and M6 are cheap and should go with them, since both are cross-document contracts that a reader has no way to audit from inside one file.

---

## Parent's verification note

- **M5 confirmed.** `grep -icE "fenc|owner" docs/worker-protocol.md` returns **0**, while `epoch` (18), `workflow_capacity` (2), `outbox` (6) and `task queue` (1) all occur. The header's contract is accurate for four of its six terms and wrong for two, in both plan documents.
- **N18 confirmed, with the blame reversed.** `worker-protocol.md:473` locates the `Sleep` stub at `server.rs:235`; the sleep plan says `grpc.rs:67`. The sleep plan is right — the `impl Immortal for ImmortalService` block lives in `src/grpc.rs`, whose header comment explains it was moved there to avoid an orphan-rule violation. So this is a stale citation in the prerequisite document, and fixing it belongs in the `worker-protocol.md` update the sleep plan's P8 already carries.
