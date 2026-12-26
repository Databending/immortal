# EGM Stage 5 — Zoom Out Review (Skeptical Architect)

**Target:** `/Users/adam/Documents/databending/immortal/docs/sleep-plan.md` (lines 1–387, read in full)
**Standard:** `/Users/adam/.claude/plugins/cache/egm/egm/0.1.0/resources/document_standards/zoom-out-standard.md` (read in full)
**Persona:** `/Users/adam/.claude/plugins/cache/egm/egm/0.1.0/agents/zoom_out.md` (read in full)
**Mode:** REVIEW

## Verdict

**Request changes — 1 Blocker, 5 Major, 6 Nits.**

Context sufficiency (standard §0) **passes**: §1 and §2 establish what is being built and why from the document alone, without external briefing. Root problem focus (§1) is unusually good — the plan correctly identifies that the missing part of sleep is not plumbing but two correctness properties, and §6 makes those the content of the plan rather than an appendix. YAGNI discipline is above average (§3 non-goals, §9.3's explicit refusal of an in-process fast path, "there is no trait"-style reasoning for a single wake code path in §8.3).

The Blocker is not a complexity problem — it is the opposite. §6.2, billed as one of the two load-bearing fixes, is **structurally undone by the existing write path** and will not work as written. Everything else is scope framing, one hole in a correctness claim, and altitude.

---

## Blocker

### B1 — §6.2 (lines 149–167) and §8.2 (line 203): the TTL extension is a one-shot `EXPIRE` against a helper that unconditionally overwrites it

**Affected scope:** §6.2 "Fix" bullets (lines 156–167); §8.2 ordering (line 203); §5 step 3 (lines 107–109); §10 row 7 (line 310); P1 (lines 319–320).

**Rationale.** `refresh_ttl` hard-codes the TTL — `src/history.rs:997` does `EXPIRE <key> immortal_ttl()` with no parameter — and it is called on **every** workflow and activity write: `src/history.rs:426`, `:812`, `:903`, `src/history_metadata.rs:301`, `:727`, `:916`. `WorkflowTimelineEntryV1`'s append does its own `expire(..., immortal_ttl())` at `src/timeline.rs:26-29`.

So a schedule-time extension to 30 days is reset to 3 days by the next write of any kind during the sleep. That includes:

- **The plan's own ordering.** §8.2 line 203 reads "extend TTLs, write the record, `ZADD`, set `wake_at`, append `TimerScheduled`". The `TimerScheduled` append re-`EXPIRE`s the timeline key to `immortal_ttl()` *in the same RPC that just extended it*. Reordering does not fix it, only hides it.
- **Activities still in flight.** §9.2 (lines 290–292) explicitly says activities keep running server-side after the abort and land in history. Each completion walks `ActivityHistoryMetadata::store` / `ActivityRun` store and shrinks the TTLs back.
- Any metadata write on the sleeping workflow at all.

§10's row "History expired anyway (TTL misconfigured downward mid-sleep)" (line 310) treats this as operator misconfiguration. It is the default behaviour of the current code on an unmodified deployment.

The structural fix the standard asks for (§3 Right Placement, Workarounds vs Structural Fixes) is to make the TTL **a property of the workflow rather than a one-shot command**: store the effective TTL (or derive it from the timer record / `fire_at`) and have `refresh_ttl` take it as a parameter so every existing call site preserves it automatically. That is a smaller change than `extend_workflow_ttl` plus a documented hazard, and it removes the need to audit future write paths for TTL-shrink regressions. As written, P1 ships a helper that the next `store()` call defeats.

---

## Major

### M1 — §4 (lines 64–76) and §6.1 (lines 137–143): the nondeterminism claim is stronger than the proposed key allows

**Rationale.** §4 asserts the contract is "detectable: §6.1 makes a fingerprint mismatch at a replayed position a hard failure, so nondeterminism fails loudly at the first divergence". The proposed identity key is `{workflow_id}:{activity_type}:{seq}` and the verifier is `fingerprint` vs the stored `hash`, which is `blake3(input.data)` only (`immortal-worker-lib/src/models/workflow.rs:97`).

Put the activity *type* inside the identity and type divergence stops being detectable: a replay that issues activity `B` where the first run issued `A` at the same `seq` produces a key that has never been seen, so there is no stored record, no mismatch, and the activity simply runs — while `A`'s completed record sits unused at the same position. The loud failure only covers input changes at positions where the type happens to match.

Cleaner and smaller: make the identity **position only** (`{workflow_id}:{seq}`) and fold `activity_type` into the fingerprint alongside the input. One concept ("position") identifies, one concept ("fingerprint") verifies, and every class of divergence lands in the verifier. It also makes the §6.1 bullet "Position, not attempt" literally true. Either fix the key or weaken §4's claim; the two cannot both stand.

### M2 — §5 steps 4–5 (lines 110–113), §7 row 4 (line 176), §9.2 (lines 284–292), D3 (lines 373–375): the server-initiated unload round trip buys nothing the worker could not do locally

**Rationale.** At the moment `Sleep` returns `Pending`, the worker already knows the workflow id, the timer id and which join handle to abort. The plan nonetheless routes the tear-down out to the server and back: server sends `sleep_workflow` → worker aborts its own task → worker posts `WorkflowResult{Sleep}`. The cost of that extra hop is visible in the plan itself:

- a protocol frame and its documentation (§7 row 4),
- an open decision that exists *only* because of the hop (D3: does the action carry the timer id, or does the worker keep a `workflow_id → pending timer_id` map — the worker needs no map if it tears down locally, because it is holding the timer id in the stack frame that just returned `Pending`),
- a failure mode (§10 row 4, line 307: action lost → the workflow task stays parked on `std::future::pending()` on a worker that still counts it against local capacity, silently violating property 2 at line 45).

I accept the plan's implicit reason for *aborting* rather than returning — `ctx.sleep()` is called from inside user code, so a normal return would run the function past the sleep. That argues for an abort; it does not argue for the abort being commanded from the far side of the stream. State the reason for server-initiated tear-down, or drop the frame and D3 together.

**Reuse point the plan misses.** §9.2 says the new handler is "modelled on `kill_workflow` ... but enqueueing `WorkflowResultV1 { status: Sleep(timer_id) }` rather than a failure". `kill_workflow` cannot be modelled that way without a type change: the outbox channel is `UnboundedSender<(String, Result<WfExitValue<OwnedValue>, Error>, u64)>` (`immortal-worker-lib/src/models/worker.rs:191`) and the conversion to `WorkflowResultV1` is a two-arm `Ok → Completed` / `Err → Failed` match (`worker.rs:1008-1031`). There is no representation for a non-terminal exit. Meanwhile `WfExitValue` already carries `Cancelled` and `Evicted` variants (`immortal-worker-lib/src/models/workflow.rs:252-264`) that are produced nowhere and mapped nowhere — that enum is the existing seam for "this run ended without a result", and a `Slept(timer_id)` variant there is the pattern-consistent placement. The plan should name the carrier explicitly; "modelled on `kill_workflow`" understates the change.

### M3 — §3 (lines 59–60), §6.2, §13 (lines 356–364): a workflow that sleeps in a loop keeps its history alive forever, and its replay cost grows with every wake

**Rationale.** Three choices combine into an unbounded case the plan never names: replay is from the top (property 3, line 46), continue-as-new is a non-goal (lines 59–60), and TTL is extended per sleep by `remaining_sleep + grace` (line 163). `IMMORTAL_MAX_SLEEP` caps a *single* sleep, not a workflow's lifetime or history size. A workflow looping `sleep(1 day)` therefore (a) never lets its keys expire, (b) accumulates activity records indefinitely, and (c) pays a full replay — function re-run plus one Redis read per completed activity — on every wake, growing linearly.

This is the scenario sleep most invites (a daily poller, a trial-expiry retry loop), and §3 removes the standard escape hatch for it without noting that the hatch is what bounds the cost. §13 has no lifetime or history-size ceiling to compensate. Either state a bound (max wakes / max history entries / total workflow lifetime, rejecting beyond it as §6.2 rejects long sleeps) or add it to §3 as an explicit, named non-goal with the consequence spelled out. Right now a reader finishes §6.2 believing storage growth is handled.

### M4 — §5 step 3 (line 109), §8.2 (line 203), §8.3 (line 221), P8 (line 332): `wake_at` is a third copy of one fact

**Rationale.** The fire time is already in the ZSET score (§8.1, member `{workflow_id}:{timer_id}`) and in the timer HASH record's `fire_at` field. `wake_at` on workflow metadata makes three. Only two of the three are written atomically ("Writing the record and the ZSET member in one Lua script keeps them from diverging", line 204) — `wake_at` is a separate write and §8.3 adds a separate "clear `wake_at`" step at line 221 that can fail on its own, leaving a workflow that reads as sleeping-until-X while its timer is fired and its status is `Running`.

Its only stated consumer is the API listing (P8, line 332), which can read the timer record or the ZSET. Minimal data flow (standard §2) says derive it. Separately: `wake_at` is a **new persisted metadata field** — it does not exist anywhere in the tree — and the plan introduces it in passing in four places without a defining section; §7 "Protocol changes" does not list it. If it survives this review it needs to be declared somewhere.

### M5 — §8.5 (lines 239–247): a deliberately unbounded RPC, asserted rather than decided

**Rationale.** "A client that calls `ExecuteWorkflow` on a workflow that sleeps for 30 days gets a 30-day RPC; that is the honest answer" is the plan's only argument for leaving the call blocked. It is an argument for not *lying*, not an argument for *waiting*. The costs are unbudgeted: a parked server task and a held stream per caller for the sleep duration, through load balancers and keepalives that will drop it long before day 30 — at which point the caller gets a transport error and no result, which is less honest than the alternatives. Note that the plan is already adding `Notification::WorkflowSleeping` (lines 242–243), so the server has everything needed to answer the caller properly.

Given that §14 carries seven decisions for smaller questions, this one — block, return a sleeping status, or reject `ExecuteWorkflow` for workflows that sleep — belongs there rather than being settled in a parenthesis in an implementation section.

---

## Nits

### N1 — HA framing is ahead of the project (§2 lines 43–44 and 50, §8.1 lines 193–197, §10 rows 1–2, tests 5–6, D6)

Multi-node does not exist; HA is an unticked README todo (`README.md:220`) and the engine is single-node today. The plan's property 5 ("Exactly one server node claims"), "a sweep on every node" (line 116), and the clock-skew justification for Redis-side `TIME` (lines 196–198 — a single node has one clock) all read as delivering HA.

I am **not** asking for lease-on-claim to be removed: claim-then-crash loses a timer permanently under today's `ZREM`-on-claim (`src/timer.rs:13-16`), so the lease is justified on single-node crash recovery alone. The ask is to *restate the justification* in those terms so the plan is not read as a clustering deliverable, and to move the clock-skew rationale to a forward-looking note.

**D6 (lines 382–384)** should go further: it asks how to shard a ZSET for a multi-tenancy feature that does not exist and whose vocabulary ("`tenant` vs `namespace`") is itself unsettled. That is a decision about a decision about a speculative feature. Demote to a one-line "when multi-tenancy lands, this member needs a scope prefix" and remove it from the pre-implementation gate.

### N2 — §8.3 (lines 217–221): a new sweep thread where a periodic sweep thread already exists

`ImmortalService::watchdog` (`src/service.rs:1035`) is already the 100 ms periodic reconciliation loop — it snapshots orphaned workflows, times out activities and calls, and drives kill-state transitions. The plan adds `timer_thread` with its own tick, spawned beside it, without saying why the timer sweep is not a stanza in the existing loop. Isolation is a legitimate answer (a slow Redis sweep shouldn't delay heartbeat timeouts), and so is "the watchdog is already too long" — but the plan should give one, because "start a second periodic thread" is the kind of choice that becomes a third and a fourth.

### N3 — reuse that should be explicitly ruled out: `src/cron.rs`

I searched for existing scheduling machinery. `src/cron.rs` runs a `tokio_cron_scheduler::JobScheduler` driven by a Kubernetes ConfigMap watcher, and its jobs already call `start_workflow_v1` (`src/cron.rs:236-282`). It is correctly **not** a candidate — in-process, non-durable across restart, k8s-coupled, no history awareness — but it is the first thing a fresh reader will point at, and the plan never mentions it. One sentence ruling it out (and noting that a durable timer store is a plausible future home for cron's triggers, not v1 work) prevents the question being re-litigated in review.

### N4 — §5/§8.2/§9.1 vs `immortal.proto:271`: `timer_id` has no wire field

The plan uses `timer_id` throughout, but the existing message carries the field as `idempotency_key` (`immortal-lib/proto/immortal.proto:268-272`), which is also the codebase's established name for a position-derived dedup key on the activity path (consumed at `src/service.rs:1677`). §7's four-row table does not mention it, and §7 claims "no existing message changes shape". State that `idempotency_key` carries the timer id — or that it is being renamed, which contradicts that claim. An implementer reading §8.2 "read the timer record" currently cannot tell which field to read.

### N5 — altitude drops (§9.1 lines 270–281, §8.2 lines 201–205)

Mostly the plan holds altitude well, and the line citations earn their keep. Two places drop to statement level: §9.1 specifies `let seq = self.next_sleep_seq();`, the `format!` template, and `std::future::pending()`; §8.2 is a sentence of sequenced control flow. The architectural content there is small and gets buried — the SDK section needs the *signature* plus "two outcomes: continue, or never return on this run", and §8.2 needs the state machine (absent / pending / fired) and the atomicity requirement, not the statement order. The `std::future::pending()` choice in particular is load-bearing enough to deserve a sentence of reasoning (see M2) rather than appearing as an implementation note.

### N6 — naming drift and one phase-narrative error

- §6.2/§8.1/§8.7 use `IMMORTAL_MAX_SLEEP`, `IMMORTAL_TIMER_LEASE`, `IMMORTAL_TIMER_TICK`, `IMMORTAL_SLEEP_TTL_GRACE`; §13 defines all four with a `_SECS`/`_MS` suffix. Pick one spelling.
- P4 (lines 324–325) claims the end state is "a workflow can be put to sleep and is correctly marked `Sleeping`" — impossible until P7 lands the SDK call. The *ordering* is right and worth keeping (server capability lands before any SDK can reach it, so no intermediate phase exposes a hanging sleep to users); only the wording is wrong. Say "the RPC and the status transition are exercisable by test, not by user code".

---

## What I checked and found accurate

Every code citation in the document that I sampled is correct, which is unusual and worth saying: the `Sleep` stub returning `Ok(())` (`src/grpc.rs:67-72`), the epoch in the activity idempotency key (`immortal-worker-lib/src/models/workflow.rs:88-96`), the dedup lookup (`src/service.rs:1674-1703`), the unconditional epoch bump (`src/service.rs:2229`), `end_time` set before the status match (`src/service.rs:328`) and the unconditional `WorkflowCompleted` send (`src/service.rs:500-504`), the `Sleep` arm already present at `src/service.rs:355`, `immortal_ttl()` defaulting to 259 200 (`src/lib.rs:61-68`), the `Notification` enum with no sleeping variant (`src/lib.rs:75-85`), the dead `timer.rs` helpers with `ZREM`-on-claim, the three defined-but-unappended timeline events (`src/timeline.rs:123-151`), `kill_workflow` requiring `workflow.owner` (`src/service.rs:961-1005`), and the worker-side abort (`immortal-worker-lib/src/models/worker.rs:1715-1738`). §6.1's diagnosis is real and §1's inventory is honest.
