//! Live agent state for the vibe-studio dashboard (`.context/agents-live.json`).
//!
//! Port of the old Node helpers `tools/agent-live.mjs` (enter/leave/clear) and
//! `.claude/hooks/live-studio.mjs` (Claude Code hook → enter/leave). The file is
//! DISPLAY-ONLY: `progress.json` stays the source of truth and losing this file
//! never affects the build loop. vibe-studio (TypeScript UI) only reads it.
//!
//! File shape (unchanged, vibe-studio depends on it):
//! `{"updatedAt": "<iso>", "agents": [{"agent","role","phase","task?","title?","worktree?","since"}]}`

use serde_json::{Map, Value, json};

/// Roles vibe-studio knows how to draw.
pub const ROLES: &[&str] = &[
    "builder",
    "builder-strong",
    "reviewer",
    "merger",
    "dispatcher",
    "chat",
    "change-request",
    "spec-init",
    "spec-validator",
    "spec-publisher",
    "design",
    "graph",
    "error-analyzer",
    "bug-check",
    "brainstorm",
    "devops",
    "rollback",
    "context-manager",
    "general-purpose",
    "claude-code-guide",
];

/// Phases vibe-studio knows how to draw.
pub const PHASES: &[&str] = &[
    "building",
    "review",
    "merging",
    "orchestrating",
    "idle",
    "validating",
    "publishing",
    "designing",
    "planning",
    "debugging",
];

/// Roles the loop enters/leaves itself — the hook must not double them.
const LOOP_ROLES: &[&str] = &["builder", "builder-strong", "reviewer"];

/// Roles the hook may have entered; `SubagentStop` carries no role, so leave all.
const HOOK_LEAVE_ROLES: &[&str] = &[
    "general-purpose",
    "claude-code-guide",
    "change-request",
    "spec-validator",
    "spec-publisher",
    "design",
    "graph",
    "dispatcher",
];

pub fn is_role(role: &str) -> bool {
    ROLES.contains(&role)
}

pub fn is_phase(phase: &str) -> bool {
    PHASES.contains(&phase)
}

/// Phase used when `--phase` is not given.
pub fn default_phase(role: &str) -> &'static str {
    match role {
        "merger" => "merging",
        "dispatcher" | "change-request" | "graph" | "context-manager" => "orchestrating",
        "reviewer" => "review",
        "spec-validator" => "validating",
        "spec-init" | "spec-publisher" => "publishing",
        "design" => "designing",
        "brainstorm" => "planning",
        "error-analyzer" | "bug-check" => "debugging",
        _ => "building",
    }
}

/// Phase the hook assigns per role (others → building).
fn hook_phase(role: &str) -> &'static str {
    match role {
        "change-request" | "graph" => "orchestrating",
        "spec-validator" => "review",
        _ => "building",
    }
}

/// Parse the state file leniently: keep every object entry that has a non-empty
/// string `agent` (unknown fields preserved). `Err` = not valid JSON.
pub fn parse_state(raw: &str) -> Result<Vec<Value>, String> {
    let v: Value = serde_json::from_str(raw).map_err(|e| e.to_string())?;
    Ok(v.get("agents")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter(|e| {
                    e.get("agent")
                        .and_then(Value::as_str)
                        .is_some_and(|s| !s.is_empty())
                })
                .cloned()
                .collect()
        })
        .unwrap_or_default())
}

fn agent_of(v: &Value) -> &str {
    v.get("agent").and_then(Value::as_str).unwrap_or("")
}

/// One `enter` call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Enter {
    pub agent: String,
    pub role: String,
    pub phase: String,
    pub task: Option<String>,
    pub title: Option<String>,
    pub worktree: Option<String>,
}

/// Add/replace an agent. `since` is kept when task + phase are unchanged
/// (re-entering must not reset the on-screen timer). Result sorted by agent id.
pub fn apply_enter(mut agents: Vec<Value>, e: &Enter, now: &str) -> Vec<Value> {
    let prev = agents.iter().find(|a| agent_of(a) == e.agent);
    let since = prev
        .filter(|p| {
            p.get("task").and_then(Value::as_str) == e.task.as_deref()
                && p.get("phase").and_then(Value::as_str) == Some(e.phase.as_str())
        })
        .and_then(|p| p.get("since").and_then(Value::as_str))
        .unwrap_or(now)
        .to_string();
    let mut entry = Map::new();
    entry.insert("agent".into(), json!(e.agent));
    entry.insert("role".into(), json!(e.role));
    entry.insert("phase".into(), json!(e.phase));
    for (k, v) in [
        ("task", &e.task),
        ("title", &e.title),
        ("worktree", &e.worktree),
    ] {
        if let Some(v) = v {
            entry.insert(k.into(), json!(v));
        }
    }
    entry.insert("since".into(), json!(since));
    agents.retain(|a| agent_of(a) != e.agent);
    agents.push(Value::Object(entry));
    agents.sort_by(|a, b| agent_of(a).cmp(agent_of(b)));
    agents
}

/// Remove an agent (unknown id = no-op).
pub fn apply_leave(mut agents: Vec<Value>, agent: &str) -> Vec<Value> {
    agents.retain(|a| agent_of(a) != agent);
    agents
}

/// Serialise the state file (2-space JSON + trailing newline, like the Node helper).
pub fn render_state(agents: &[Value], now: &str) -> String {
    let body = json!({ "updatedAt": now, "agents": agents });
    format!(
        "{}\n",
        serde_json::to_string_pretty(&body).unwrap_or_else(|_| "{}".into())
    )
}

/// A state change produced by a Claude Code hook payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    Enter(Enter),
    Leave(String),
}

fn str_of(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn first<'a>(obj: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    keys.iter()
        .filter_map(|k| obj.get(*k))
        .find(|v| !v.is_null() && v.as_str() != Some(""))
}

fn head(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

fn tail(s: &str, n: usize) -> String {
    let count = s.chars().count();
    s.chars().skip(count.saturating_sub(n)).collect()
}

fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn object<'a>(p: &'a Value, keys: &[&str]) -> &'a Value {
    static EMPTY: Value = Value::Null;
    first(p, keys).unwrap_or(&EMPTY)
}

/// Map a Claude Code hook payload (stdin JSON) to state changes.
///
/// | event                   | change                                         |
/// |-------------------------|------------------------------------------------|
/// | UserPromptSubmit        | enter `chat-<session>` (role merger = Eve)     |
/// | Stop                    | leave `chat-<session>`                         |
/// | PreToolUse(Agent/Task)  | enter `<subagent_type>-<id>`                   |
/// | PostToolUse(Agent/Task) | leave — only for sync subagents                |
/// | PreToolUse(SendMessage) | enter again (resumed background subagent)      |
/// | SubagentStop            | leave `<role>-<id>` for every hook role        |
///
/// builder / builder-strong / reviewer are skipped (the loop reports them).
pub fn hook_ops(p: &Value) -> Vec<Op> {
    let event = str_of(first(p, &["hook_event_name", "hookEventName"]));
    let session = || {
        let s = str_of(first(p, &["session_id", "sessionId"]));
        head(if s.is_empty() { "chat" } else { &s }, 8)
    };
    match event.as_str() {
        "UserPromptSubmit" => {
            let prompt = squash(&str_of(first(p, &["prompt", "user_prompt"])));
            let title = head(&prompt, 40);
            vec![Op::Enter(Enter {
                agent: format!("chat-{}", session()),
                role: "merger".into(),
                phase: "building".into(),
                task: None,
                title: Some(if title.is_empty() {
                    "chat".into()
                } else {
                    title
                }),
                worktree: None,
            })]
        }
        "Stop" => vec![Op::Leave(format!("chat-{}", session()))],
        "SubagentStop" => {
            let aid = str_of(first(p, &["agent_id", "agentId"]));
            if aid.is_empty() {
                return vec![];
            }
            let t = tail(&aid, 6);
            HOOK_LEAVE_ROLES
                .iter()
                .map(|r| Op::Leave(format!("{r}-{t}")))
                .collect()
        }
        "PreToolUse" | "PostToolUse" => {
            let pre = event == "PreToolUse";
            let tool = str_of(first(p, &["tool_name", "toolName"]));
            let input = object(p, &["tool_input", "toolInput"]);
            let role = {
                let r = str_of(first(input, &["subagent_type", "subagentType"]));
                if r.is_empty() {
                    "general-purpose".to_string()
                } else {
                    r
                }
            };
            if LOOP_ROLES.contains(&role.as_str()) {
                return vec![];
            }
            if tool == "SendMessage" {
                let to = str_of(first(input, &["to", "agent_id", "agentId"]));
                if !pre || to.is_empty() {
                    return vec![];
                }
                return vec![Op::Enter(Enter {
                    agent: format!("{role}-{}", tail(&to, 6)),
                    phase: hook_phase(&role).into(),
                    role,
                    task: None,
                    title: None,
                    worktree: None,
                })];
            }
            if tool != "Agent" && tool != "Task" {
                return vec![];
            }
            let resp = object(p, &["tool_response", "toolResponse"]);
            let aid = str_of(
                first(resp, &["agent_id", "agentId"])
                    .or_else(|| first(input, &["agent_id", "agentId"]))
                    .or_else(|| first(p, &["tool_use_id", "toolUseId"])),
            );
            let agent = format!("{role}-{}", tail(&aid, 6));
            if pre {
                let desc = head(
                    &squash(&str_of(first(input, &["description", "prompt"]))),
                    40,
                );
                return vec![Op::Enter(Enter {
                    agent,
                    phase: hook_phase(&role).into(),
                    role,
                    task: None,
                    title: (!desc.is_empty()).then_some(desc),
                    worktree: None,
                })];
            }
            // Background subagent → leave later on SubagentStop, not here.
            let background = input
                .get("run_in_background")
                .or_else(|| input.get("runInBackground"))
                .and_then(Value::as_bool)
                .unwrap_or(false)
                || first(resp, &["agent_id", "agentId"]).is_some();
            if background {
                vec![]
            } else {
                vec![Op::Leave(agent)]
            }
        }
        _ => vec![],
    }
}
