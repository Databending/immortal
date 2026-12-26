# EGM Consolidated Review Report — `docs/sleep-plan.md`

**Target:** [`sleep-plan.md`](../../sleep-plan.md) (387 lines, proposed/unimplemented)
**Reviewed:** 2026-12-04
**Pipeline:** EGM Goldfish Review Protocol, uninterrupted full flow, stages 5–9. Nine zero-context reviewers, sequential stages, parallel within each stage. The document was **not** revised between stages, so later stages judge the same text.

| Stage | Reviewers | Report | Verdict |
| --- | --- | --- | --- |
| 5 — Initial zoom out | `egm-zoom-out` | [`zoom_out_report.md`](zoom_out_report.md) | Request changes — 1 B, 5 M, 6 N |
| 6 — Comprehension | `egm-comprehension` | [`comprehension_report.md`](comprehension_report.md) | **FAIL** — 4 B, 16 M, 6 N |
| 7 — Critic | `egm-design`, `egm-structural`, `egm-style` | [`critic_report.md`](critic_report.md) | **FAIL** / **FAIL** / Request changes — 7 B, 24 M, 26 N |
| 8 — Intermediate zoom out | `egm-zoom-out` | [`intermediate_zoom_out_report.md`](intermediate_zoom_out_report.md) | Request changes, **split required** — 1 B, 4 M, 4 N |
| 9 — Implementation readiness | `egm-implementation-readiness`, `egm-codebase-details`, `egm-style` | [`implementation_readiness_report.md`](implementation_readiness_report.md) | **FAIL** / **FAIL** / Request changes — 16 B, 36 M, 28 N |

Raw totals: **29 blockers, 85 majors, 70 nits**, deduplicated below to **13 blockers, 15 majors, and one nit sweep**.

---

## Verdict: revise and split. Do not implement; do not start P0.

The design is sound and the document is unusually well grounded — 37 of 45 citations the codebase auditor checked are accurate to the line, and the stage-8 reviewer re-verified the central diagnoses independently rather than taking stage 7's word. No reviewer attacked the premise (§2), the non-goals (§3), the mechanism (§5) or the failure table (§10). The replay-based design is **inherited** from the existing engine (`resurrect` → `start_workflow_internal` → re-run from the top), not chosen here, and the alternative would be a rewrite of the execution model.

Three things are wrong, in descending order of consequence:

1. **The document contains two projects.** Eight of the hardest blockers live in §4/§6.1, which is not sleep — it is the correctness of *replay*, which `resurrect` and the orphan requeue already depend on and already get wrong today. §6.1 is a live bug fix with a wider blast radius, a different rollout shape (observe → measure → enforce) and its own unanswered design question. It must become `docs/replay-correctness-plan.md` and ship **first and faster** than sleep.
2. **§6.1's central mechanism rests on a misread of two lines of code**, and as written would make crash recovery unconditionally fatal — before sleep exists. See E1.
3. **§6.2's TTL fix is defeated by the write path it shares with the rest of the system.** Three reviewers found this independently from three angles. The remedy the plan rejects in passing (a TTL on the primitive) is the one that works, and the monotonic form of it deletes a dozen other findings.

This is a revise, not a replace — unlike [`auth-authz-plan`](../auth-authz-plan/consolidated_review_report.md). Stage 8's estimate, which I endorse: the revised sleep document should come back **roughly 50 lines shorter**, plus one new sibling. A longer revision has mis-weighted stage 7's additions.

---

## Errata — factual errors in the plan, verified against the tree

These were checked directly, not accepted on a reviewer's report.

| # | The plan says | The tree says |
| --- | --- | --- |
| **E1** | §6.1: compare the request `fingerprint` against `ActivityHistoryMetadata.hash`, "already populated from `fingerprint` at `src/grpc.rs:929`" | `grpc.rs:929` populates the **timeline** `ActivityScheduled` event. `ActivityHistory::new` sets `hash` to the **idempotency key** whenever one is sent (`history.rs:151-156`), and the SDK always sends one (`workflow.rs:127`). `fingerprint` is persisted nowhere. The comparison would mismatch on every replay and fail every recovered workflow. |
| **E2** | §6.2: "`refresh_ttl` already takes an iterator; today's callers only pass the workflow-level subset, which is why this needs its own helper rather than a flag" | `refresh_ttl` takes **no TTL argument** (`history.rs:990-1004`): `EXPIRE key immortal_ttl()`. The flag is exactly what is needed. Every `store` and every timeline `append` clamps the TTL back to 3 days, including the writes §8.2 orders *after* the extension. |
| **E3** | §12: "Integration tests go beside `tests/http_routes.rs`, which already stands up the service" | That file builds the axum router only, over `unconnected_redis_pool()` — a pool at `redis://127.0.0.1:1` designed never to connect (`testing.rs:35-43`). Nothing in the tree starts the gRPC service, registers a worker, or runs a workflow. `redis_pool_from_env()` exists and has no callers. |
| **E4** | Nothing — the plan never mentions `register_worker`'s re-attach loop | `grpc.rs:588-606` special-cases only `Completed`; everything else is re-inserted into `running_workflows` as `KillState::Healthy`. A `Sleeping` workflow is re-adopted as running on worker reconnect, holding capacity for the whole sleep. Its sibling branch calls `kill_workflow`, which under §8.6 would cancel sleeping workflows on a reconnect. |
| **E5** | §5 step 2 / §8.2: fence on epoch **and** `owner.instance_id` | `RequestSleepOptionsV1` is `{workflow_id, epoch, idempotency_key, duration}` (`proto:268-273`) — no worker identity, and §7 adds none while claiming "no existing message changes shape". Also: `timer_id` has no field; presumably `idempotency_key`, never stated. |
| **E6** | §6.1: "Keep `workflow_epoch` … fencing stays exactly as it is" | `start_activity` performs **no epoch fence** (`grpc.rs:899-960`); it reads `workflow_epoch` only to stamp a timeline entry. Today the epoch *inside the key* is the separation. §6.1 deletes it and adds no replacement. |
| **E7** | §10 row 2: "Second requeue finds status `Running`, not `Sleeping`, and skips"; row 4: a lost `sleep_workflow` is superseded by the orphan path or the epoch bump | Neither mechanism fires. Status flips to `Running` only later, in the dispatcher's `add_workflow` (`service.rs:2350`). `KillState::Orphaned` is set only when a worker's stream ends (`grpc.rs:723-735`), and with the action lost no `Sleep` result is ever sent, so the sweep skips the timer forever while the SDK sits in `pending()`. |
| **E8** | §1: "Six pieces of it are in the tree" | The table has seven rows. |
| **E9** | §1 cites `src/timeline.rs:121-135` for all three timer events; §7 cites `proto:271` for `duration` | `TimerCanceled` is at `timeline.rs:148-151`; `proto:271` is `idempotency_key`, `duration` is 272. |

---

## Action items, in execution order

Severity: 🔴 blocker, 🟡 major. Sources are abbreviated: `S5` zoom out, `S6` comprehension, `S7-dg/st/sy` design/structural/style, `S8` intermediate zoom out, `S9-rd/cd/sy` readiness/codebase/style.

### Phase A — split the document (do this before anything else)

- **A1 🔴 Move §4 and §6.1 (with D4 and D5) into `docs/replay-correctness-plan.md`.** Sleep then lists it under `**Depends on:**`, and line 7 stops claiming "nothing unbuilt". The replay document ships first — it fixes a live bug in `resurrect` and the orphan requeue, which today re-run completed activities with no sleep feature in the tree. *(S8-B1; supported by the clustering of S7-dg B1/B3/B5/M1/M2/M3, S6-F3/F4, S9-rd B1/B2, S9-cd F1)*
- **A2 🔴 In the new document, correct E1 and name the field.** Specify `ActivityHistoryMetadata.fingerprint` (HSET at `history_metadata.rs:671-672`, parse at `:605`, both `Into` conversions), **or** repurpose `hash` — cheap, because its only identity consumer `get_by_hash_opt` (`history_metadata.rs:558-569`) has no callers. Prefer the **server-side** `ActivityHistory::hash` (`history.rs:120-137`: type + input + sorted metadata, "metadata must be deterministic") over the SDK's `blake3(input.data)`, which ignores metadata and cannot be trusted. State the absent-value policy for records written before the upgrade. *(S7-dg B1; S9-rd B1; S9-cd F1; S8-M1/M2)*
- **A3 🔴 Split P0 into three.** **P0a** identity only: position-keyed `{workflow_id}:{seq}`, the epoch fence on `start_activity` (E6), and defined replay behaviour at `Failed` and `Running` positions — no fingerprint comparison, so it adds no failure branch and cannot make recovery worse. **P0b** fingerprint in observe mode: metric plus timeline event, serve the cache anyway. **P0c** enforcement behind a flag, after the mismatch metric reads zero. **Sleep needs P0a only.** *(S8-M1; S7-dg M3; S9-rd B2)*
- **A4 🟡 Fold `activity_type` into the fingerprint, not the identity.** With the type in the key, a replay that takes a different branch produces a cache *miss*, not a mismatch — the divergence that actually happens is undetectable, so §4's "fails loudly at the first divergence" is false as written. *(S5-M1; S7-dg M2; S9-rd N1)*
- **A5 🟡 Resolve the clock contradiction.** §2's lead example (trial expiry) requires reading `Utc::now()` after the wake; §4 forbids it; `WfContext` exposes only `sleep` and `activity`. Add clock and randomness reading to §3's non-goals and cut §2's three examples to the one v1 actually serves — with no signals and no timer cancellation, trial expiry is not it. `ctx.now()` / side-effect memoisation is the right follow-up and belongs in the replay document, not here. *(S7-dg B5/N2; S8-M3)*

### Phase B — the sleep document's own blockers

- **A6 🔴 Take the monotonic TTL (`EXPIRE ... GT`) instead of `extend_workflow_ttl`.** One change at one site; no write can shorten a pinned key, including writes from code not yet written. It **deletes** the new helper, §6.2's key enumeration, the §8.2 ordering hazard, style M11's two readings, and `wake_at` entirely. Costs: a stated store floor (Redis ≥ 7.0 / Dragonfly — the same requirement the Lua `TIME` dependency already needs) and one sentence that `log_ingest.rs:231` is excluded deliberately, which resolves D7 in a clause. If instead you thread a TTL through `refresh_ttl`, every call site in `history.rs` (`:426`, `:514`, `:694`, `:805`), `history_metadata.rs` (`:301`, `:718`, `:916`) and `timeline.rs:26-29` must pass it, and `delete_history` (`history.rs:262-316`) should be factored into a shared `workflow_key_set` — which also reveals `run_status_blob_key` (`history.rs:1127-1129`), missed by both the plan and `delete_history`. *(S5-B1; S6-F2; S7-dg B2; S8-M4; S9-rd B5; S9-cd F2/F7)*
- **A7 🔴 Fix the protocol so the fence is implementable (E5).** Add `string worker_instance_id = 5;` to `RequestSleepOptionsV1`, state that `idempotency_key` carries the `timer_id` (or rename the field), and drop §7's "no existing message changes shape". Give the `SleepResponseVersion` envelope verbatim with its field casing — the proto is inconsistent (`V1 = 1` at `:265` vs `v1 = 1` at `:161`), and that changes the generated Rust path. Say what the still-stubbed RPC returns in P2, since changing the response type breaks `grpc.rs:67-72` and "no behaviour change" is not achievable. *(S6-F1/D1/D2; S9-rd B3/M8; S9-cd F3; S9-sy N7)*
- **A8 🔴 Make the wake durable.** Do not `ZREM` after an in-memory enqueue: `start_workflow_internal` writes nothing to Redis, and the dispatcher may hold the item indefinitely when no worker has capacity. Hold the lease until the new epoch is persisted (`add_workflow`), and define the skip disposition explicitly — re-`ZADD` at `now + tick`, not `now + lease`, so a benign skip retries next tick instead of in 60 s. Add a claim-attempt counter with a terminal failure, so a permanently-skipped timer escalates instead of livelocking. *(S9-rd B8; S9-cd F4/F15; S7-dg M7; S8-N2)*
- **A9 🔴 Add a `Sleeping` arm to `register_worker`'s re-attach loop (E4).** Exclude sleeping and terminal statuses from re-adoption, and make sure the new §8.6 cancel logic is not reachable from that loop's `kill_workflow` calls (`grpc.rs:597`, `:640`). Add the row to `worker-protocol.md` §3.2. *(S9-cd F5; S9-rd M3)*
- **A10 🔴 Specify kill-while-sleeping completely.** `kill_workflow` writes no status today; `history::Status` has no `Cancelled` variant. Name the status, the `end_time`, the output payload and the notification — and note that because §8.5 keeps `execute_workflow` blocked for the whole sleep, this path is the only thing that ever releases such a caller, so it must emit a result notification. State the change inside `ImmortalService::kill_workflow`, which has three callers including `DELETE /workflow/kill/{id}` (`api/v1/server.rs:192-198`). Strengthen test 9 to assert all of it. *(S6-D9; S9-rd M9; S9-cd F6)*
- **A11 🔴 Own the test harness (E3).** Add a phase before P4 that builds it: a fixture in `src/testing.rs` that starts the tonic service and a live worker over `redis_pool_from_env()`, shutdown handles (the `*_thread` spawns at `server.rs:186-190` have none, so test 4's "drop the service" does not drop them), the Redis gating policy when `IMMORTAL_TEST_REDIS_URL` is unset, the observation mechanism for status transitions, and the hooks tests 4–6 need. Then map every §12 test to a phase. Note capacity is observable only server-side (`RegisteredWorker.workflow_capacity`), not on the worker. *(S9-rd B4/M7; S9-cd F11/F19)*
- **A12 🔴 Delete the HA frame.** State single-node as a v1 constraint and justify lease-on-claim by single-node crash recovery alone — today's `ZREM`-on-claim loses a timer permanently, which is sufficient reason. This also removes the real data-loss path: in a multi-node fleet the claiming node enqueues into its **own in-memory queue** and then `ZREM`s, so a workflow whose task queue that node does not serve is lost with its timer already gone. Do not instead specify shared enqueue and release-on-dispatch — that is a different project. Demote D6 to a one-line forward note. *(S7-dg B4; S8-cut-list-2; S5-N1; S9-cd F4)*
- **A13 🔴 Delete the `sleep_workflow` round trip and D3.** At the moment `Sleep` returns `Pending` the worker already holds the workflow id, the timer id and the join handle; routing the tear-down through the server buys a protocol frame, an open decision and a failure mode (a task parked on `pending()` that still counts against local capacity). Then name the carrier explicitly, because `kill_workflow`'s channel cannot express a non-terminal exit — `workflow_sender` is `(String, Result<WfExitValue, Error>, u64)` and `workflow_thread` maps `Ok→Completed`/`Err→Failed` only. Either add `WfExitValue::Sleeping(String)` (the enum already carries unused `Cancelled`/`Evicted` for exactly this "run ended without a result" case) or call `enqueue_completion` directly, and say who removes the `running_workflows` entry. Also warn against returning `WfExitValue::Evicted`, which `worker.rs:1009-1016` silently maps to `Completed`. *(S8-N1; S5-M2; S7-dg M2; S9-rd M1; S9-cd F9)*
- **A14 🔴 Resolve D1, D3, D5, D6 into the body.** They gate P2, P2+P7, P5 and P3 respectively, so the phases cannot start while they are open. D6 is in fact already decided: the tenancy axis is **`tenant`** per decision D3 (2026-12-03, recorded in `mtls-plan.md`'s void notice); the code's existing vocabulary is `AlertEventV1.tenant` (hardcoded `"default"`), the unused `WfContext::_namespace`, and `history_metadata::Scope`. Fold D2/D4/D7 into a pre-flight checklist with an owner. *(S9-rd B7; S9-sy M17; S9-cd F18; S8-N1)*

### Phase C — majors

- **A15 🟡 Fix §8.4's instruction (it would double-send).** `WorkflowCompleted` is *already* sent inside the `Completed` arm (`service.rs:408-415`) as well as unconditionally at `:500-504`; `WorkflowFailed` likewise at `:433-440`. So: delete the unconditional send, add sends to the `Cancelled` and `None` arms. Capacity release (`:483-495`) and `running_workflows` removal (`:348-351`) are already unconditional and already correct for the sleep arm — §5 step 6 overstates the work. Preserve `start_time` across the wake (§8.4's observation is correct and non-obvious) and have D5 reference that choice rather than reopening it. *(S9-cd F8; S9-sy M7/M10; S7-dg; S6-D5)*
- **A16 🟡 Fix the ZSET member encoding.** Member `{workflow_id}:{timer_id}` with `timer_id` already containing the workflow id yields `wf:wf:timer:0`; worse, workflow ids are client-supplied arbitrary strings and may contain `:`, so no split rule recovers the pair. Make the member the `timer_id` alone (or an opaque uuid with the pair in the hash), and state how §8.6 enumerates a workflow's timers (HKEYS the per-workflow hash, not a ZSET scan). *(S9-rd M2; S6-D2)*
- **A17 🟡 Add a minimum sleep and validate `duration = 0`.** A 1-second sleep can take ~61 s today: the sweep claims before the status flips to `Sleeping`, skips, and re-leases for 60 s. Reject or round up sleeps below a small multiple of the tick — same shape as the existing cap — which removes the race from the design instead of documenting it, and correct §3's accuracy bound. *(S8-N2; S7-dg M7; S6-F8)*
- **A18 🟡 State the `maxmemory-policy` requirement and one storage estimate.** Under `allkeys-lru`/`allkeys-random`, Redis and Dragonfly evict **regardless of TTL**, so §6.2's whole durability argument depends on an eviction policy the document never names: history can vanish under memory pressure while the timer survives. Two lines in §6.2 or §13, plus a worked bytes-per-sleeping-workflow × population sentence against the README's "about 10MiB to run + redis db" goal. *(S8-M3; S7-dg M5)*
- **A19 🟡 Define the wake's behaviour for an activity still `Running`.** If a run is `Running` with a long-dead owner, the dedup path re-inserts it into `running_activities` with a 30-second timeout pointing at a worker instance gone for a month (`service.rs:1830-1870`), or requeues indefinitely. State the rule (mark stale, re-run as a new run under the same `activity_id`), and replace §9.2's "attaches to or reuses them" — which offers the implementer a choice — with one behaviour. *(S9-rd M10; S9-sy B2)*
- **A20 🟡 Scope the observability work honestly or defer it.** "One new variant" is five changes: `AlertEventKind`, `AlertResource` plus its exhaustive `fingerprint()` arm, a rule-key const, a constructor, and rule-key/severity selection in `apply_event`, which hardcodes both (`alerting/mod.rs:418`, `:460`). And there is no metrics framework — `src/metrics.rs` is a cpu/mem sampler; the only counter precedent is the bespoke `AlertingMetrics` atomic struct plus route. Name the struct, fields and exposure path, or split it out of P8. Keep the metrics (they are what would justify any future admission control) and fix the threshold: `IMMORTAL_TIMER_TICK * 20` is 10 s, while ordinary lease recovery takes 60 s, so the alert would fire on every healthy recovery. *(S9-rd M5/M6; S9-cd F10; S9-sy M3/M4/M5/M6; S6-D4)*
- **A21 🟡 Note what `requeue_from_history` inherits from `resurrect`.** `workflow_version` is hardcoded `"V1"` (`service.rs:2533`) and the metadata has no such field, so a non-V1 workflow wakes as V1; and `add_workflow` unconditionally LPUSHes into `workflow_index` (`history.rs:393-395`), so a workflow that sleeps N times appears N+1 times in the paginated listing. State the signature precisely. Also assert, so a future change does not break it, that `resurrect`'s `Status::Running` filter (`service.rs:2484`) is what keeps it off sleeping workflows. *(S9-cd F14)*
- **A22 🟡 Say that P1 closes the project's last free format break.** Today D4's "a flag day is cheap" holds because nothing in Redis outlives the TTL window. The day a sleeping workflow's history can be 90 days old, every format in `history.rs`, `history_metadata.rs` and `timeline.rs` acquires a 90-day compatibility window. P0's `activity_id` reshape is the last free break — and there is auth work in flight on this branch whose format changes should be checked against that gate. *(S7-dg M6; S8-N3)*
- **A23 🟡 Bound the loop-sleep case or name it a non-goal.** Replay from the top + no continue-as-new + per-sleep TTL extension means a workflow looping `sleep(1 day)` never expires, accumulates activity records indefinitely, and pays a linearly growing replay on every wake. This is the use case sleep most invites. *(S5-M3)*
- **A24 🟡 State the store floor and the Lua constraints.** `TIME` inside a script that writes is non-deterministic (effects replication, Redis ≥ 5; `replicate_commands()` below that), the deployment store is **DragonflyDB** (`docker-compose.yml`), which constrains cross-key atomicity and wants declared keys — and there is no existing use of `TIME` in the tree to copy, while both existing scripts declare every key through `.key(...)`. Give the claim script's return contract too (members alone, or with scores, which §8.7's oldest-overdue metric needs). *(S9-cd F12; S6-D10)*
- **A25 🟡 Structure: add `## Goals` and a six-line alternatives paragraph.** Promote the five properties at lines 41–49 to their own heading so phases and tests can address them. For alternatives, the honest content is short: replay is inherited from the existing engine, not chosen here; keyspace-expiry notifications are rejected as lossy; `src/cron.rs` (in-process `tokio_cron_scheduler` + ConfigMap watcher, non-durable, k8s-coupled) is rejected as the timer store but is a plausible future *consumer* of one; and the existing `XAUTOCLAIM` lease pattern in `alerting/mod.rs` and `log_archiver.rs` — which already uses a 60 s idle constant and a `run_shard_forever` loop — is the shape to reuse, with a ZSET only because due-time ordering needs one. Also say why the sweep is a new thread rather than a stanza in `watchdog` (`service.rs:1035`), which is already the 100 ms periodic loop. *(S7-st F1/F3; S8-M3; S5-N2/N3; S9-cd F17)*
- **A26 🟡 Make the phase and configuration tables executable.** Every phase gets a verifiable end-state (name the §12 tests as the gates; "sleep works end to end" and "correctly marked" are not observables); restate P2–P6 as exercisable by a test client rather than by user code, and do not move P7 earlier. Reconcile every env-var mention with §13 (the body drops the `_SECS`/`_MS` suffixes), add the missing `IMMORTAL_TTL` row, say where the variables are read — and note `immortal_ttl()` caches in a process-wide `OnceLock`, which constrains test 10. Rewrite test 10 as an assertion on `TTL` values after a further write, not a three-day wall-clock run. *(S9-sy M1/M14/M15/M16; S9-rd M7; S9-cd F16; S7-st F6; S6-D12/D14)*
- **A27 🟡 Add the prerequisite pointer a fresh reader needs.** `epoch`, fencing, owner, `workflow_capacity`, fingerprint, `resurrect`, the orphan path and the outbox are all load-bearing and undefined on first use; they are reachable only through `worker-protocol.md`, which appears once as a bare filename. Point at its §5, §7.1, §7.3, §8.2 and §10, or add a six-line glossary. *(S6-F5)*

### Phase D — last

- **A28 🟢 The nit sweep, done last.** 41 style findings across stages 7 and 9, the structural nits, and the conversion of ~40 bare `file.rs:N` citations to the house `[file.rs:N](../path#LN)` form. Several style fixes rewrite sentences that A1 and the deletions remove, so polishing now wastes the pass. Fix E8 and E9 here. *(S7-sy; S9-sy; S7-st F5/N1-N10; S8-N4)*

---

## Traceability matrix

| Action | Stage 5 | Stage 6 | Stage 7 | Stage 8 | Stage 9 |
| --- | --- | --- | --- | --- | --- |
| A1 split | — | F3, F4 | dg B1/B3/B5/M1/M2/M3 | **B1** | rd B1/B2, cd F1 |
| A2 fingerprint field | — | — | **dg B1** | M1, M2 | **rd B1**, **cd F1** |
| A3 P0a/b/c | — | — | dg M3 | **M1** | rd B2 |
| A4 type in fingerprint | M1 | — | dg M2 | — | rd N1 |
| A5 clock contradiction | — | — | **dg B5**, dg N2 | M3 | — |
| A6 EXPIRE GT | **B1** | **F2** | **dg B2** | M4 | **rd B5**, **cd F2**, cd F7 |
| A7 proto fence | — | **F1**, **D1**, D2 | — | — | **rd B3**, rd M8, **cd F3**, sy N7 |
| A8 wake durability | — | — | dg M7 | N2 | **rd B8**, **cd F4**, cd F15 |
| A9 re-attach arm | — | — | — | — | rd M3, **cd F5** |
| A10 kill while sleeping | — | D9 | — | — | rd M9, **cd F6** |
| A11 test harness | — | — | — | — | **rd B4**, rd M7, **cd F11**, cd F19 |
| A12 cut HA | N1 | — | **dg B4** | cut list 2 | cd F4 |
| A13 cut round trip | M2 | D7 | dg M2 | N1 | rd M1, cd F9 |
| A14 resolve decisions | — | D15 | — | N1 | **rd B7**, sy M17, cd F18 |
| A15 §8.4 correction | — | D5 | — | — | cd F8, sy M7/M10 |
| A16 member encoding | — | **D2** | — | — | rd M2 |
| A17 minimum sleep | — | F8 | dg M7 | N2 | — |
| A18 maxmemory-policy | — | — | dg M5 | M3 | — |
| A19 in-flight activity | — | — | — | — | rd M10, **sy B2** |
| A20 observability scope | — | D4, D13 | — | M3 | rd M5/M6, cd F10, sy M3-M6 |
| A21 requeue inheritance | — | — | — | — | cd F14 |
| A22 format-break gate | — | — | dg M6 | N3 | — |
| A23 loop-sleep bound | M3 | — | — | — | — |
| A24 store floor / Lua | N1 | D10 | — | — | cd F12 |
| A25 Goals + alternatives | N2, N3 | — | **st F1**, st F3 | M3 | cd F17 |
| A26 phases + config | — | D11, D12, D14 | st F6 | — | rd M7, cd F16, sy M1/M14-M16 |
| A27 glossary | — | **F5** | — | — | — |
| A28 nit sweep | N4-N6 | F9-F11, D13 | **sy B1**, st F2/F5, st N1-N10, sy M1-M11 | N4 | sy M11-M13, sy N1-N19 |

Bold = that reviewer rated it a blocker. Every raw blocker maps to an action item; **E1/A2, E2/A6 and the §14 gate (A14) are the three found independently by three or more reviewers**, which is the strongest signal in the set.

---

## Rejected recommendations, with reasons

Stage 8 adjudicated the conflicts between reviewers; these are not oversights.

| Rejected | Asked by | Why not |
| --- | --- | --- |
| A separate `Risks & Mitigations` section | S7-dg | §10 already is the risks table. Land the two load-bearing contents in place (A18, A20). |
| `IMMORTAL_MAX_SLEEPING_WORKFLOWS`, `fire_at` jitter, a separate lower-priority wake queue, a dispatch share | S7-dg M5/M8 | Four new mechanisms for a load profile whose current population is zero. Ship §8.7's metrics, read them, add the knob when a number justifies it. Record the wake-storm scenario as a named follow-up. |
| `ctx.now()` / `ctx.side_effect` / `ctx.random` in this document | S7-dg B5 | Three new SDK primitives. The contradiction must be resolved here (A5); the primitives belong in the replay document. |
| A closing `Recommended first slice` section | S7-st N10 | P0a *is* the first slice. The newest sibling omits the section, and the reviewer flagged its own low confidence. |
| Reordering §1/§2 to Purpose-first | S7-st F4 | §1's inventory-first opening is the document's best structural choice, praised independently by two reviewers; the house template was written for greenfield plans and this one finishes a half-built thing. **Accept the heading rename, reject the reorder.** |
| A third `SleepResponseV1` state (`Superseded`) | S7-dg B3 | The SDK would branch identically on `Pending` and `Superseded` — park, this run is over. A state nobody branches on is not a state. Answer `Elapsed` only when the timer genuinely fired for this epoch; everything else means park. The underlying concern is real and is handled by A13 plus the `start_activity` fence in A3. |
| Converting ~40 citations to markdown links now | S7-st F5 | Deferred, not rejected: every line number in §4/§6.1 is about to move to another file. Do it in A28. |

---

## Preserve through the rewrite

Named so a revision does not sand these off:

- §1's inventory table with file:line anchors — the most useful thing in the document, and the reason this review could be precise.
- §6.1's and §6.2's diagnoses. Both are correct and verified independently by four reviewers; only the *remedies* were wrong.
- §3's non-goals and §9.3's refusal of an in-process fast path with a stated reason.
- §10's failure table (fix rows 2 and 4 per E7) and §5's diagram-plus-steps exposition.
- The phase decomposition's *shape* — correctness first, then protocol, storage, RPC, completion, wake, SDK, surfaces. It is the contents of the phases, not the partition, that is underspecified.
- §8.5's diagnosis and the `Notification::WorkflowSleeping(Uuid, WorkflowHistoryMetadata)` shape, which makes `ws.rs`'s exhaustive match force the fan-out update at compile time.
- The direct declaratives ("`Sleeping` is not an end state"). That is house voice, not bluntness to soften.

## Recommended next step

Write `docs/replay-correctness-plan.md` first (A1–A5), then revise `sleep-plan.md` against A6–A28 in the stated order, with the nit sweep and link conversion last. The sleep revision should be shorter than 387 lines.
