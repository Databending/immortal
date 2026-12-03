use super::*;

#[test]
fn activity_timeout_fingerprint_groups_runs_of_the_same_activity() {
    let worker = Uuid::new_v4();
    let first = AlertEventV1::activity_timed_out(
        "workflow-1".into(),
        "activity-1".into(),
        "run-1".into(),
        worker,
        "forced",
    );
    let second = AlertEventV1::activity_timed_out(
        "workflow-1".into(),
        "activity-1".into(),
        "run-2".into(),
        worker,
        "forced",
    );

    assert_eq!(first.fingerprint(), second.fingerprint());
}

#[test]
fn activity_timeout_fingerprint_separates_activities() {
    let worker = Uuid::new_v4();
    let first = AlertEventV1::activity_timed_out(
        "workflow-1".into(),
        "activity-1".into(),
        "run-1".into(),
        worker,
        "forced",
    );
    let second = AlertEventV1::activity_timed_out(
        "workflow-1".into(),
        "activity-2".into(),
        "run-1".into(),
        worker,
        "forced",
    );

    assert_ne!(first.fingerprint(), second.fingerprint());
}

#[test]
fn alert_instance_round_trips_from_redis_fields() {
    let now = Utc::now();
    let event_id = Uuid::new_v4();
    let resource = AlertResource::Activity {
        workflow_id: "workflow-1".into(),
        activity_id: "activity-1".into(),
        run_id: "run-1".into(),
    };
    let fields = HashMap::from([
        ("alert_id".into(), "alert-1".into()),
        ("fingerprint".into(), "fingerprint-1".into()),
        ("rule_key".into(), ACTIVITY_TIMEOUT_RULE_KEY.into()),
        (
            "severity".into(),
            serde_json::to_string(&AlertSeverity::Critical).unwrap(),
        ),
        (
            "status".into(),
            serde_json::to_string(&AlertStatus::Firing).unwrap(),
        ),
        ("tenant".into(), "default".into()),
        ("resource".into(), serde_json::to_string(&resource).unwrap()),
        ("summary".into(), "timed out".into()),
        ("first_seen_at".into(), now.to_rfc3339()),
        ("last_seen_at".into(), now.to_rfc3339()),
        ("occurrence_count".into(), "2".into()),
        ("last_event_id".into(), event_id.to_string()),
    ]);

    let alert = AlertInstanceV1::from_redis(fields).unwrap();
    assert_eq!(alert.alert_id, "alert-1");
    assert_eq!(alert.occurrence_count, 2);
    assert_eq!(alert.resource, resource);
    assert_eq!(alert.last_event_id, event_id);
}
