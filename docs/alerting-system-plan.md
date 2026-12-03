# Immortal Alerting System Plan

**Status:** proposed

**Audience:** maintainers of the Immortal server, worker SDKs, API/UI, and deployment infrastructure.

## 1. Purpose

Immortal should turn operationally significant state changes into durable, actionable alerts without
putting alert delivery on the workflow, activity, worker-ingress, or watchdog critical paths.

The alerting system is distinct from both existing concepts named "notification":

- `Notification` in `src/server.rs` is an in-process broadcast used for Socket.IO history updates
  and synchronous workflow result waiting. It is transient and process-local.
- Worker notification functions are user-defined work dispatched to a worker. They are application
  behavior, not operator alerts.

The proposed system introduces a third, deliberately named domain: `AlertEvent`, `AlertRule`,
`AlertInstance`, and `AlertDelivery`.

## 2. Goals

- Detect workflow, activity, worker, queue, persistence, and server-health problems.
- Preserve an alert even when no browser is connected or an Immortal server restarts.
- Deduplicate repeated evidence into one alert instance with a clear lifecycle.
- Support several Immortal server replicas without sending duplicate notifications.
- Keep detection and delivery out of latency-sensitive execution paths.
- Give every delivered alert enough identity to find the affected workflow, activity, run, worker,
  task queue, and logs.
- Make alerting observable and testable, including delivery failures and alert-system backlog.
- Start with a small built-in ruleset and a generic webhook destination, while leaving room for
  email, Slack, PagerDuty, and other adapters.

## 3. Non-goals for the first version

- A general stream-processing or query language.
- Arbitrary user code inside the server.
- Exactly-once delivery. The system will provide at-least-once delivery with stable idempotency
  keys.
- Replacing Sentry, logs, or an infrastructure metrics stack. Sentry remains appropriate for
  crashes and unexpected code errors; Immortal alerts cover durable workflow-system conditions.
- Multi-tenant authorization. The data model must carry a namespace/tenant field now so that it can
  be enforced when Immortal gains multi-tenancy.
- Automatic remediation, workflow cancellation, or scaling in response to an alert.

## 4. Design principles

1. **Record facts before interpreting them.** Producers emit normalized events; rules decide which
   facts are actionable.
2. **Never perform destination I/O in a producer.** A webhook outage cannot stall a workflow result,
   heartbeat, worker disconnect, or watchdog tick.
3. **State changes are durable.** Socket.IO is a view of alert state, not the source of truth.
4. **One condition, one open alert.** Repeated evidence increments an occurrence count and updates
   `last_seen_at` rather than paging repeatedly.
5. **Recovery is first-class.** Alerts can resolve automatically when a recovery event or evaluation
   shows that the condition is healthy again.
6. **All retries are bounded.** Delivery attempts use exponential backoff, jitter, a maximum attempt
   count, and a dead-letter stream.
7. **Payloads are small and safe.** Alerts reference history/log blobs and contain short summaries;
   they do not copy arbitrary workflow inputs, outputs, or credentials.

## 5. Proposed architecture

```text
domain transitions       periodic collectors       metric deltas
       |                         |                       |
       +-------------------------+-----------------------+
                                 |
                         AlertEvent producers
                                 |
                    Redis Stream: alert-events:v1
                                 |
                        rule evaluator group
                                 |
                  Redis alert instance + outbox state
                         |                 |
                 API / Socket.IO      delivery group
                                           |
                         webhook / future channel adapters
                                           |
                          delivered or dead-letter state
```

There are three independent stages:

1. **Producers** create small `AlertEventV1` facts and append them to a bounded Redis Stream.
2. **Evaluators** consume facts, match enabled rules, and atomically open, update, or resolve durable
   alert instances. A periodic collector produces facts for conditions that are not naturally
   emitted as transitions, such as a queue staying non-empty for too long.
3. **Dispatchers** consume an outbox stream and call configured destinations. Delivery status is
   persisted independently from alert state.

Redis is the initial store because it is already Immortal's required durable coordination layer.
The event and outbox streams must use consumer groups so multiple server replicas share work.

## 6. Event model

An event is immutable evidence, not an alert itself.

```rust
pub struct AlertEventV1 {
    pub event_id: Uuid,
    pub occurred_at: DateTime<Utc>,
    pub observed_at: DateTime<Utc>,
    pub source: AlertSource,
    pub kind: AlertEventKind,
    pub severity_hint: Option<AlertSeverity>,
    pub tenant: String, // "default" until multi-tenancy exists
    pub resource: AlertResource,
    pub summary: String,
    pub attributes: BTreeMap<String, String>,
}
```

`observed_at` is server time and is used for thresholds. Producer timestamps are diagnostic only.
`attributes` must have count, key-length, and value-length limits. Large errors stay in workflow
history or logs and are linked by resource identity.

### Initial event kinds

| Area | Event kind | Current source |
|---|---|---|
| Workflow | `workflow_failed` | `completed_workflow_inner` failure/cancel paths |
| Workflow | `workflow_orphaned` / `workflow_recovered` | worker disconnect and orphan requeue |
| Activity | `activity_failed` | `completed_activity_inner` |
| Activity | `activity_timed_out` | watchdog forced timeout path |
| Worker | `worker_connected` / `worker_disconnected` | worker registration lifecycle |
| Worker | `worker_control_stalled` | consecutive-full control-channel probe |
| Queue | `task_queue_starved` / `task_queue_recovered` | periodic queue collector |
| Logging | `log_dropped` / `log_persist_timeout` | deltas from `LoggingMetricsSnapshot` |
| Archive | `archive_unhealthy` / `archive_recovered` | archiver state, Redis group lag, deletion tombstones |
| Server | `redis_unavailable` / `redis_recovered` | dependency health probe |

Successful workflow and activity events need not enter the alert stream unless they resolve an open
condition. The existing workflow timeline remains the authoritative per-workflow execution record.

## 7. Rule model

Rules are configuration over known event kinds, not arbitrary expressions in the MVP.

```rust
pub struct AlertRuleV1 {
    pub rule_id: Uuid,
    pub name: String,
    pub enabled: bool,
    pub event_kind: AlertEventKind,
    pub severity: AlertSeverity,
    pub filters: AlertFilters,
    pub threshold: u64,
    pub window_seconds: u64,
    pub cooldown_seconds: u64,
    pub auto_resolve_seconds: Option<u64>,
    pub destination_ids: Vec<Uuid>,
}
```

Initial filters should be exact-match allow/deny lists for `task_queue`, `workflow_type`,
`activity_type`, and `worker_id`. This is sufficient for the first implementation and can be
indexed and validated. Regex, grouping expressions, and user-defined payload queries can follow
after real usage demonstrates the need.

### Default rules worth shipping

| Rule | Default condition | Severity | Resolution |
|---|---|---:|---|
| Workflow failed | 1 failure | warning | manual or retention expiry |
| Activity repeatedly failed | 3 failures for the same workflow/activity in 10 min | warning | 30 min healthy |
| Activity timed out | 1 forced watchdog timeout | critical | manual |
| Worker unavailable | last worker for a task queue disconnected for 60 sec | critical | worker reconnects |
| Task queue starved | oldest queued item exceeds 60 sec with no eligible capacity | critical | eligible capacity returns |
| Logs dropped | any counter increase over 5 min | warning | 10 min without increase |
| Log persistence degraded | timeout ratio exceeds 1% over 5 min, minimum 20 attempts | warning | ratio healthy for 10 min |
| Archive stopped | production enabled and archiver not running for 60 sec | critical | archiver healthy |
| Archive deletion overdue | tombstone age exceeds configured SLA | warning | tombstone removed |
| Redis unavailable | 3 consecutive failed probes | critical | 2 consecutive successful probes |

Defaults must be overridable or disableable. Thresholds above are starting values, not protocol
constants.

## 8. Alert lifecycle and deduplication

An `AlertInstanceV1` has this lifecycle:

```text
pending -> firing -> acknowledged -> resolved
                \---------------------> resolved
```

- `pending`: evidence exists but the rule's threshold or `for` duration has not been met.
- `firing`: threshold met; create delivery outbox records.
- `acknowledged`: still unhealthy, but an operator has taken ownership. New evidence updates the
  instance without repeating normal notifications.
- `resolved`: recovery condition met or an operator resolves it.

The fingerprint determines which evidence belongs to the same condition:

```text
hash(rule_id, tenant, resource.kind, grouping fields)
```

For example, “last worker unavailable” groups by task queue, while “activity timed out” groups by
workflow ID and activity ID. The rule definition owns the grouping policy; producers do not.

Opening/updating the alert and adding its first delivery to the outbox must happen atomically,
preferably in one Redis Lua script. Each delivery uses an idempotency key derived from
`alert_instance_id`, transition number, and destination ID.

Cooldown controls repeat notifications while an alert remains firing. A critical alert may repeat
after the cooldown; acknowledgements suppress repeats until the acknowledgement expires or the
alert materially escalates.

## 9. Redis storage layout

Suggested versioned keys:

```text
immortal:alerts:events:v1                         STREAM
immortal:alerts:outbox:v1                         STREAM
immortal:alerts:dead-letter:v1                    STREAM
immortal:alerts:rules:v1                          HASH rule_id -> encoded rule
immortal:alerts:destinations:v1                   HASH destination_id -> encoded destination
immortal:alerts:instances:v1                      HASH instance_id -> encoded instance
immortal:alerts:fingerprints:v1                   HASH fingerprint -> open instance_id
immortal:alerts:index:status:<status>:v1           ZSET score=last_seen timestamp
immortal:alerts:index:resource:<kind>:<id>:v1      ZSET score=last_seen timestamp
immortal:alerts:delivery:<delivery_id>:v1          HASH delivery state
```

The events and outbox streams require explicit `MAXLEN` safety ceilings, lag metrics, and documented
behavior when a ceiling is reached. Alert evidence should be compact enough that a temporary
evaluator outage is recoverable. Trimming unprocessed entries is itself a critical internal alert
and structured error.

Instance retention should be longer than raw event retention. Resolved instances can expire after a
configurable period; firing instances must not expire.

## 10. Destinations and delivery

The MVP destination is an HTTP webhook:

```rust
pub struct WebhookDestinationV1 {
    pub destination_id: Uuid,
    pub name: String,
    pub enabled: bool,
    pub url: SecretRef,
    pub signing_secret: Option<SecretRef>,
    pub timeout_ms: u64,
}
```

Requirements:

- Never store plaintext secrets in API responses or alert events.
- Prefer environment/Kubernetes secret references initially; add encrypted secret persistence only
  with an explicit key-management design.
- Sign requests with HMAC-SHA256 and include timestamp, event ID, alert ID, and idempotency key.
- Treat `2xx` as success, `408`, `429`, and `5xx` as retryable, and other `4xx` as permanent after a
  small confirmation retry count.
- Honor bounded `Retry-After` values.
- Use exponential backoff with jitter and a configurable maximum attempt count.
- Record status code, latency, attempt count, next attempt, and a truncated/sanitized error.
- Never log authentication headers or full signed payloads.

Slack, PagerDuty, email, and other destinations should implement the same adapter trait over the
durable outbox. They are follow-on work, not changes to the event or rule model.

## 11. API and live updates

Proposed HTTP endpoints under `/api/v1`:

```text
GET    /alerts
GET    /alerts/{id}
POST   /alerts/{id}/acknowledge
POST   /alerts/{id}/resolve
GET    /alert-rules
POST   /alert-rules
PATCH  /alert-rules/{id}
DELETE /alert-rules/{id}
GET    /alert-destinations
POST   /alert-destinations
PATCH  /alert-destinations/{id}
DELETE /alert-destinations/{id}
POST   /alert-destinations/{id}/test
GET    /alerting/metrics
```

List endpoints need cursor pagination and filters for status, severity, task queue, resource kind,
and time. Mutations should use optimistic version checks to prevent concurrent UI edits from
silently overwriting each other.

After a durable alert transition commits, publish a lightweight `AlertChanged` message through a
separate broadcast channel for Socket.IO. A lagged or restarted browser refetches from the HTTP API;
it never depends on replaying the broadcast channel.

Authentication and authorization are currently not mature enough for production mutation APIs.
Until they are, rule/destination mutation should be disabled by default or restricted at the
deployment boundary. Destination secrets must never be included in Socket.IO payloads.

## 12. Instrumentation and self-monitoring

Alerting must expose counters and gauges suitable for scraping, not only process-local snapshots:

- events produced, consumed, invalid, and trimmed;
- evaluator lag and oldest event age;
- alerts pending, firing, acknowledged, and resolved;
- rule evaluation failures;
- outbox depth and oldest delivery age;
- delivery attempts, successes, retries, permanent failures, and latency;
- dead-letter count;
- per-destination health without high-cardinality destination names;
- collector duration and failures.

Immortal currently exposes process-local JSON logging counters at `/api/v1/logging/metrics` and
streams CPU/memory samples to the UI. The first alerting milestone can consume counter deltas
internally, but a subsequent observability milestone should expose a standard metrics endpoint and
health/readiness checks. An external infrastructure monitor must watch the alerting pipeline itself;
an alert system cannot reliably page about its own total outage.

## 13. Integration points in the current code

Keep producers next to durable state transitions so the event describes something that actually
happened:

- `src/service.rs::completed_workflow_inner`: workflow failed/completed recovery evidence.
- `src/service.rs::completed_activity_inner`: activity failure and timeout outcomes.
- `src/service.rs::watchdog`: suspected timeout and forced timeout facts. Emit the actionable event
  once, when finalized, not on every 100 ms pass.
- `src/server.rs::register_worker`: worker connected, disconnected, and stalled control channel.
- workflow/activity/call queue loops in `src/service.rs`: queue wait and eligible-capacity snapshots.
- log persistence and logging counters in `src/server.rs`: drop and timeout deltas.
- `src/log_archiver.rs` and archive deletion reconciliation: archiver running state, lag, upload
  failures, and overdue deletion tombstones.
- Redis pool setup: dependency readiness probes.

Producers should call a non-blocking bounded local `AlertEventSender`. A background writer appends to
Redis. If that local handoff is full, increment a counter and emit a rate-limited structured error;
never await Redis while holding worker, workflow, activity, queue, or history locks.

The existing `Notification` enum should not be expanded into the durable alert bus. It can later
gain only an `AlertChanged` UI invalidation variant, or a separate alert broadcast can be used to
keep types unambiguous.

## 14. Implementation phases

### Phase 0: foundations and naming

- Add `src/alerting/` with versioned models and storage key helpers.
- Introduce the bounded local event handoff and Redis event writer.
- Add stable resource identities and event validation/size limits.
- Add alerting metrics and configuration validation.
- Write Redis integration tests for append, consumer recovery, and safety ceilings.

### Phase 1: durable workflow and worker alerts

- Emit workflow failure, activity timeout, worker disconnect, and worker reconnect events.
- Implement exact-match rules, fingerprints, atomic instance transitions, and recovery.
- Seed built-in defaults only when no operator-managed rule with the same stable key exists.
- Add read-only alert/rule API endpoints and Socket.IO invalidation.

This phase proves detection, durability, HA consumption, and deduplication before any external
messages are sent.

### Phase 2: webhook delivery

- Add destination configuration with secret references.
- Implement atomic outbox creation, a consumer-group dispatcher, retry scheduling, and dead-letter
  handling.
- Add the destination test endpoint and delivery audit fields.
- Add acknowledgement/resolution APIs.
- Test crash-after-send/before-ack to verify idempotency behavior.

### Phase 3: queue and subsystem collectors

- Add queue starvation and last-worker-per-task-queue rules.
- Add logging counter-delta, archive health/lag, deletion SLA, and Redis dependency collectors.
- Add standard metrics and readiness endpoints.
- Create operational runbooks for every built-in rule.

### Phase 4: product hardening

- Add tenant scoping and authorization.
- Add maintenance windows, silences, escalation policies, and acknowledgement expiry.
- Add native channel adapters based on demand.
- Add a rule preview/backtest endpoint over retained events before adding richer rule expressions.

## 15. Test strategy

- **Unit tests:** fingerprints, threshold windows, cooldowns, recovery, severity escalation, payload
  redaction, webhook response classification, and retry timing with a paused Tokio clock.
- **Redis integration tests:** atomic open/update/resolve, concurrent evaluators, consumer claiming,
  restart recovery, retention, and outbox uniqueness.
- **Fault-injection tests:** Redis unavailable, evaluator panic/restart, dispatcher crash before and
  after HTTP send, destination timeout, `429`, permanent `4xx`, malformed rules, and full local
  queues.
- **End-to-end tests:** fail a workflow, time out an activity, disconnect the last worker, recover a
  worker, and verify the exact alert and delivery lifecycle.
- **Load tests:** high workflow failure rate and log-drop counter churn must not affect worker
  heartbeat or completion latency and must remain within configured memory ceilings.

## 16. Decisions to confirm before Phase 2

1. Is the first external destination a generic webhook, or should a native Slack/PagerDuty adapter
   be included in the MVP?
2. Should a workflow failure alert auto-resolve after a healthy rerun with the same business key,
   or remain resolved only by an operator? Immortal currently has a workflow ID but no explicit
   cross-run business identity.
3. What deployment boundary protects administrative APIs until Immortal has first-class authz?
4. What are the default retention periods for raw events, resolved instances, deliveries, and dead
   letters?
5. Which metrics system will watch Immortal from outside the process so a full server/Redis outage
   can page independently of this internal alert pipeline?

## 17. Recommended first implementation slice

Build Phase 0 plus a single vertical rule: **activity forced timeout**.

That slice exercises the important architecture without broad scope:

1. The watchdog finalizes one timeout and enqueues an `activity_timed_out` fact.
2. The Redis writer persists it without blocking the watchdog.
3. One built-in rule creates a durable, deduplicated firing alert.
4. The read-only API returns the alert after server restart.
5. A recovery/duplicate test proves that multiple replicas do not create multiple open instances.

Once this path is sound, workflow failures and worker/task-queue availability can reuse the same
pipeline.
