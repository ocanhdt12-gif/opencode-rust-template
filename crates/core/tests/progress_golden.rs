//! Golden tests for `progress` (port of tools/progress-write.mjs).

use opencode_core::progress::{self, Cmd};
use serde_json::{Number, Value, json};

fn obj(v: Value) -> serde_json::Map<String, Value> {
    v.as_object().unwrap().clone()
}

#[test]
fn complete_dedupes_and_clears_other_lists() {
    let mut p = obj(json!({
        "project": "x",
        "completedTasks": ["layer-1/task-01", {"task":"layer-1/task-01"}, {"id":"layer-1/task-02","junk":1}],
        "inProgressTask": "layer-1/task-03",
        "activeWorkItem": {"task":"layer-1/task-03"},
        "blockedTasks": [{"task":"layer-1/task-03","reason":"r","since":"S"}]
    }));
    let cmd = Cmd::Complete {
        task: "layer-1/task-03".into(),
        review: Some("STRICT PASS".into()),
        round: Some(Number::from(2)),
        report: None,
    };
    let r = progress::apply(&mut p, &cmd, "NOW").unwrap();
    assert_eq!(r["action"], "complete");
    let done = p["completedTasks"].as_array().unwrap();
    assert_eq!(done.len(), 3);
    assert_eq!(done[1], json!({"task":"layer-1/task-02"}));
    assert_eq!(
        done[2],
        json!({"task":"layer-1/task-03","review":"STRICT PASS","round":2,"completedAt":"NOW"})
    );
    assert_eq!(p["inProgressTask"], Value::Null);
    assert_eq!(p["activeWorkItem"], Value::Null);
    assert_eq!(p["blockedTasks"], json!([]));
    // re-complete merges into the existing entry (keeps review when not given)
    let again = Cmd::Complete {
        task: "layer-1/task-03".into(),
        review: None,
        round: None,
        report: Some("r.md".into()),
    };
    progress::apply(&mut p, &again, "LATER").unwrap();
    let last = &p["completedTasks"].as_array().unwrap()[2];
    assert_eq!(last["review"], "STRICT PASS");
    assert_eq!(last["report"], "r.md");
    assert_eq!(last["completedAt"], "LATER");
    // unknown top-level field preserved and first
    assert_eq!(p.keys().next().unwrap(), "project");
}

#[test]
fn block_requires_reason_and_replaces() {
    let mut p = obj(json!({"inProgressTask":"t1","blockedTasks":[{"task":"t1"}]}));
    assert!(
        progress::apply(
            &mut p,
            &Cmd::Block {
                task: "t1".into(),
                reason: "  ".into()
            },
            "N"
        )
        .is_err()
    );
    progress::apply(
        &mut p,
        &Cmd::Block {
            task: "t1".into(),
            reason: "thiếu API key".into(),
        },
        "N",
    )
    .unwrap();
    assert_eq!(
        p["blockedTasks"],
        json!([{"task":"t1","reason":"thiếu API key","since":"N"}])
    );
    assert_eq!(p["inProgressTask"], Value::Null);
}

#[test]
fn in_progress_and_layers() {
    let mut p = obj(json!({}));
    progress::apply(&mut p, &Cmd::InProgress { task: "t9".into() }, "N").unwrap();
    assert_eq!(p["inProgressTask"], "t9");
    progress::apply(&mut p, &Cmd::ClearInProgress, "N").unwrap();
    assert_eq!(p["inProgressTask"], Value::Null);
    let cmd = Cmd::SetLayer {
        current: progress::parse_number("2").unwrap(),
        total: progress::parse_number("5").unwrap(),
    };
    progress::apply(&mut p, &cmd, "N").unwrap();
    assert_eq!(
        (p["currentLayer"].clone(), p["totalLayers"].clone()),
        (json!(2), json!(5))
    );
    let out = progress::render(&mut p, "NOW");
    assert!(out.ends_with("}\n") && out.contains("\"lastUpdated\": \"NOW\""));
}

#[test]
fn parse_rules() {
    assert!(progress::parse_progress(None).unwrap().is_empty());
    assert!(progress::parse_progress(Some("[1,2]")).unwrap().is_empty());
    assert!(progress::parse_progress(Some("{broken")).is_err());
    assert_eq!(progress::parse_number("3"), Some(Number::from(3)));
    assert_eq!(progress::parse_number("1.5").unwrap().as_f64(), Some(1.5));
    assert_eq!(progress::parse_number("abc"), None);
    assert_eq!(
        progress::task_id_of(&json!({"slug":" s "})).as_deref(),
        Some("s")
    );
    assert_eq!(progress::task_id_of(&json!(" ")), None);
}

// ── Added after `cargo mutants -f crates/core/src/progress.rs` reported 8 missed mutants ──

#[test]
fn normalize_completed_upgrades_legacy_round_strings() {
    let list = json!([
        {"task": "a", "round": "2"},
        {"task": "b", "round": "not-a-number"},
        {"task": "c", "round": 3}
    ]);
    let out = progress::normalize_completed(Some(&list));
    assert_eq!(out[0], json!({"task": "a", "round": 2}));
    assert_eq!(out[1], json!({"task": "b"}), "unparseable round is dropped");
    assert_eq!(out[2], json!({"task": "c", "round": 3}));
}

#[test]
fn normalize_blocked_keeps_valid_since_and_defaults_the_rest() {
    let list = json!([
        {"task": "a", "reason": "r", "since": "S"},
        {"task": "b", "since": null},
        {"task": "c", "since": false},
        {"task": "d", "since": ""},
        "e",
        {"task": "a", "reason": "dup"}
    ]);
    let out = progress::normalize_blocked(Some(&list), "NOW");
    assert_eq!(out.len(), 5, "duplicate task dropped");
    assert_eq!(out[0], json!({"task": "a", "reason": "r", "since": "S"}));
    for (i, id) in [(1, "b"), (2, "c"), (3, "d"), (4, "e")] {
        assert_eq!(out[i]["task"], id);
        assert_eq!(
            out[i]["since"], "NOW",
            "{id}: null/false/empty since falls back to now"
        );
        assert_eq!(out[i]["reason"], "không rõ lý do");
    }
}

#[test]
fn apply_normalises_untouched_arrays_but_leaves_null_alone() {
    // legacy plain strings are upgraded even when the command does not touch the arrays
    let mut p = obj(json!({"completedTasks": ["a"], "blockedTasks": ["x"]}));
    progress::apply(&mut p, &Cmd::ClearInProgress, "NOW").unwrap();
    assert_eq!(p["completedTasks"], json!([{"task": "a"}]));
    assert_eq!(
        p["blockedTasks"],
        json!([{"task": "x", "reason": "không rõ lý do", "since": "NOW"}])
    );
    // an explicit null stays null — it must not turn into []
    let mut q = obj(json!({"completedTasks": null, "blockedTasks": null}));
    progress::apply(&mut q, &Cmd::ClearInProgress, "NOW").unwrap();
    assert_eq!(q["completedTasks"], Value::Null);
    assert_eq!(q["blockedTasks"], Value::Null);
}
