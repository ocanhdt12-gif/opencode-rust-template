//! Golden tests for `live`: agents-live.json state + Claude Code hook mapping.

use opencode_core::live::{self, Enter, Op};
use serde_json::{Value, json};

fn enter(agent: &str, role: &str, phase: &str, task: Option<&str>) -> Enter {
    Enter {
        agent: agent.into(),
        role: role.into(),
        phase: phase.into(),
        task: task.map(Into::into),
        title: None,
        worktree: None,
    }
}

#[test]
fn enter_sorts_replaces_and_keeps_since() {
    let a = live::apply_enter(
        vec![],
        &enter("b-2", "builder", "building", Some("t2")),
        "T1",
    );
    let a = live::apply_enter(a, &enter("b-1", "builder", "building", Some("t1")), "T2");
    let ids: Vec<_> = a.iter().map(|x| x["agent"].as_str().unwrap()).collect();
    assert_eq!(ids, ["b-1", "b-2"]);
    // same task + phase → `since` kept
    let a = live::apply_enter(a, &enter("b-1", "builder", "building", Some("t1")), "T3");
    assert_eq!(a[0]["since"], "T2");
    // phase changes → `since` reset, still one entry per agent
    let a = live::apply_enter(a, &enter("b-1", "builder", "review", Some("t1")), "T4");
    assert_eq!(a.len(), 2);
    assert_eq!(a[0]["since"], "T4");
    // field order matches the Node helper (vibe-studio reads it)
    let keys: Vec<_> = a[0].as_object().unwrap().keys().cloned().collect();
    assert_eq!(keys, ["agent", "role", "phase", "task", "since"]);
}

#[test]
fn leave_and_render() {
    let a = live::apply_enter(vec![], &enter("x", "merger", "merging", None), "T");
    assert!(live::apply_leave(a.clone(), "nope").len() == 1);
    let a = live::apply_leave(a, "x");
    assert!(a.is_empty());
    let out = live::render_state(&a, "NOW");
    assert_eq!(out, "{\n  \"updatedAt\": \"NOW\",\n  \"agents\": []\n}\n");
}

#[test]
fn parse_state_is_lenient() {
    let raw =
        r#"{"agents":[{"agent":"a","role":"builder","extra":1},{"role":"x"},{"agent":""},3]}"#;
    let a = live::parse_state(raw).unwrap();
    assert_eq!(a.len(), 1);
    assert_eq!(a[0]["extra"], 1);
    assert!(live::parse_state("not json").is_err());
    assert!(live::parse_state("{}").unwrap().is_empty());
}

#[test]
fn roles_phases_defaults() {
    assert!(live::is_role("spec-validator") && !live::is_role("hacker"));
    assert!(live::is_phase("debugging") && !live::is_phase("sleeping"));
    assert_eq!(live::default_phase("reviewer"), "review");
    assert_eq!(live::default_phase("merger"), "merging");
    assert_eq!(live::default_phase("graph"), "orchestrating");
    assert_eq!(live::default_phase("whatever"), "building");
}

fn ops(v: Value) -> Vec<Op> {
    live::hook_ops(&v)
}

#[test]
fn hook_chat_events() {
    let o = ops(
        json!({"hook_event_name":"UserPromptSubmit","session_id":"abcdef123456","prompt":"  sửa   lỗi\nđăng nhập giúp em với nhé, cảm ơn nhiều lắm luôn đó nha"}),
    );
    let Op::Enter(e) = &o[0] else { panic!() };
    assert_eq!(e.agent, "chat-abcdef12");
    assert_eq!(e.role, "merger");
    assert_eq!(e.title.as_deref().unwrap().chars().count(), 40);
    assert!(e.title.as_deref().unwrap().starts_with("sửa lỗi đăng nhập"));
    assert_eq!(
        ops(json!({"hook_event_name":"Stop","session_id":"abcdef123456"})),
        vec![Op::Leave("chat-abcdef12".into())]
    );
    assert_eq!(
        ops(json!({"hook_event_name":"Stop"})),
        vec![Op::Leave("chat-chat".into())]
    );
}

#[test]
fn hook_subagent_lifecycle() {
    let pre = json!({"hook_event_name":"PreToolUse","tool_name":"Task","tool_use_id":"toolu_0123456789",
        "tool_input":{"subagent_type":"spec-validator","description":"Validate spec"}});
    let Op::Enter(e) = &ops(pre)[0] else { panic!() };
    assert_eq!(
        (e.agent.as_str(), e.phase.as_str()),
        ("spec-validator-456789", "review")
    );
    assert_eq!(e.title.as_deref(), Some("Validate spec"));
    // sync subagent finishes → leave
    let post = json!({"hook_event_name":"PostToolUse","tool_name":"Agent","tool_use_id":"toolu_0123456789",
        "tool_input":{"subagent_type":"spec-validator"}});
    assert_eq!(ops(post), vec![Op::Leave("spec-validator-456789".into())]);
    // background subagent → no leave until SubagentStop
    let bg = json!({"hook_event_name":"PostToolUse","tool_name":"Agent",
        "tool_input":{"subagent_type":"graph","run_in_background":true},"tool_response":{"agent_id":"ag_999888"}});
    assert!(ops(bg).is_empty());
    let stop = ops(json!({"hook_event_name":"SubagentStop","agent_id":"ag_999888"}));
    assert!(stop.contains(&Op::Leave("graph-999888".into())));
    assert_eq!(stop.len(), 8);
    // loop roles are reported by the loop itself
    assert!(ops(json!({"hook_event_name":"PreToolUse","tool_name":"Task","tool_input":{"subagent_type":"builder"}})).is_empty());
    // unrelated tools / events ignored
    assert!(ops(json!({"hook_event_name":"PreToolUse","tool_name":"Read"})).is_empty());
    assert!(ops(json!({"hook_event_name":"Notification"})).is_empty());
    assert!(ops(Value::Null).is_empty());
    // SendMessage resume re-enters by target id
    let Op::Enter(e) = &ops(
        json!({"hook_event_name":"PreToolUse","tool_name":"SendMessage","tool_input":{"to":"ag_999888"}}),
    )[0] else {
        panic!()
    };
    assert_eq!(e.agent, "general-purpose-999888");
}
