//! Safe writes to `.context/progress.json` (port of `tools/progress-write.mjs`).
//!
//! Agents call `opencode-tools progress <cmd>` instead of hand-editing JSON
//! (a frequent source of schema errors). Rules kept from the Node helper:
//! - `completedTasks` = array of objects `{task, review?, round?, report?, completedAt?}`;
//!   legacy plain strings are upgraded to `{task}` and duplicates dropped.
//! - `blockedTasks` = array of `{task, reason, since}`.
//! - An unparseable progress.json is NEVER overwritten (caller must fix it by hand).
//! - Unknown top-level fields are preserved in their original order.

use serde_json::{Map, Number, Value, json};

/// One progress mutation.
#[derive(Debug, Clone, PartialEq)]
pub enum Cmd {
    Complete {
        task: String,
        review: Option<String>,
        round: Option<Number>,
        report: Option<String>,
    },
    Block {
        task: String,
        reason: String,
    },
    InProgress {
        task: String,
    },
    ClearInProgress,
    SetLayer {
        current: Number,
        total: Number,
    },
}

/// JS-like `Number(s)` for CLI args: integers stay integers.
pub fn parse_number(s: &str) -> Option<Number> {
    let t = s.trim();
    if let Ok(i) = t.parse::<i64>() {
        return Some(Number::from(i));
    }
    t.parse::<f64>()
        .ok()
        .filter(|f| f.is_finite())
        .and_then(Number::from_f64)
}

/// Task id from a string or an object with `task` / `id` / `slug`.
pub fn task_id_of(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.trim().to_string()).filter(|s| !s.is_empty()),
        Value::Object(o) => ["task", "id", "slug"].iter().find_map(|k| {
            o.get(*k)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        }),
        _ => None,
    }
}

/// Normalise `completedTasks` (dedupe, upgrade strings, keep known fields only).
pub fn normalize_completed(list: Option<&Value>) -> Vec<Value> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for x in list.and_then(Value::as_array).into_iter().flatten() {
        let Some(id) = task_id_of(x) else { continue };
        if !seen.insert(id.clone()) {
            continue;
        }
        let mut e = Map::new();
        e.insert("task".into(), json!(id));
        if let Value::Object(o) = x {
            if let Some(r) = o.get("review").filter(|v| v.is_string()) {
                e.insert("review".into(), r.clone());
            }
            let round = match o.get("round") {
                Some(Value::Number(n)) => Some(n.clone()),
                Some(Value::String(s)) => parse_number(s),
                _ => None,
            };
            if let Some(n) = round {
                e.insert("round".into(), Value::Number(n));
            }
            for k in ["report", "completedAt"] {
                if let Some(v) = o.get(k).filter(|v| v.is_string()) {
                    e.insert(k.into(), v.clone());
                }
            }
        }
        out.push(Value::Object(e));
    }
    out
}

/// Normalise `blockedTasks` (dedupe; missing reason/since get defaults).
pub fn normalize_blocked(list: Option<&Value>, now: &str) -> Vec<Value> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for x in list.and_then(Value::as_array).into_iter().flatten() {
        let Some(id) = task_id_of(x) else { continue };
        if !seen.insert(id.clone()) {
            continue;
        }
        let reason = x
            .get("reason")
            .and_then(Value::as_str)
            .unwrap_or("không rõ lý do");
        let since = x
            .get("since")
            .filter(|v| !v.is_null() && *v != &json!(false) && v.as_str() != Some(""))
            .cloned()
            .unwrap_or_else(|| json!(now));
        out.push(json!({ "task": id, "reason": reason, "since": since }));
    }
    out
}

/// Parse file contents. `None` (missing file) or a non-object → empty object;
/// invalid JSON → `Err` (refuse to overwrite).
pub fn parse_progress(raw: Option<&str>) -> Result<Map<String, Value>, String> {
    let Some(raw) = raw else {
        return Ok(Map::new());
    };
    match serde_json::from_str::<Value>(raw) {
        Ok(Value::Object(m)) => Ok(m),
        Ok(_) => Ok(Map::new()),
        Err(e) => Err(e.to_string()),
    }
}

fn clear_if(p: &mut Map<String, Value>, key: &str, task: &str) {
    if p.get(key).and_then(task_id_of).as_deref() == Some(task) {
        p.insert(key.into(), Value::Null);
    }
}

/// Apply `cmd` to the progress object; returns the result JSON (`{ok, action, …}`)
/// or an error message for invalid input.
pub fn apply(p: &mut Map<String, Value>, cmd: &Cmd, now: &str) -> Result<Value, String> {
    let result = match cmd {
        Cmd::Complete {
            task,
            review,
            round,
            report,
        } => {
            let mut done = normalize_completed(p.get("completedTasks"));
            let mut entry = Map::new();
            entry.insert("task".into(), json!(task));
            if let Some(r) = review {
                entry.insert("review".into(), json!(r));
            }
            if let Some(n) = round {
                entry.insert("round".into(), Value::Number(n.clone()));
            }
            if let Some(r) = report {
                entry.insert("report".into(), json!(r));
            }
            entry.insert("completedAt".into(), json!(now));
            match done
                .iter_mut()
                .find(|e| task_id_of(e).as_deref() == Some(task))
            {
                Some(Value::Object(existing)) => {
                    for (k, v) in &entry {
                        existing.insert(k.clone(), v.clone());
                    }
                }
                _ => done.push(Value::Object(entry.clone())),
            }
            p.insert("completedTasks".into(), Value::Array(done));
            clear_if(p, "inProgressTask", task);
            clear_if(p, "activeWorkItem", task);
            let blocked: Vec<Value> = normalize_blocked(p.get("blockedTasks"), now)
                .into_iter()
                .filter(|b| task_id_of(b).as_deref() != Some(task))
                .collect();
            p.insert("blockedTasks".into(), Value::Array(blocked));
            json!({ "ok": true, "action": "complete", "entry": entry })
        }
        Cmd::Block { task, reason } => {
            let reason = reason.trim();
            if reason.is_empty() {
                return Err("block cần --reason \"<lý do>\"".into());
            }
            let mut blocked: Vec<Value> = normalize_blocked(p.get("blockedTasks"), now)
                .into_iter()
                .filter(|b| task_id_of(b).as_deref() != Some(task))
                .collect();
            let entry = json!({ "task": task, "reason": reason, "since": now });
            blocked.push(entry.clone());
            p.insert("blockedTasks".into(), Value::Array(blocked));
            clear_if(p, "inProgressTask", task);
            json!({ "ok": true, "action": "block", "entry": entry })
        }
        Cmd::InProgress { task } => {
            p.insert("inProgressTask".into(), json!(task));
            json!({ "ok": true, "action": "in-progress", "task": task })
        }
        Cmd::ClearInProgress => {
            p.insert("inProgressTask".into(), Value::Null);
            json!({ "ok": true, "action": "clear-in-progress" })
        }
        Cmd::SetLayer { current, total } => {
            p.insert("currentLayer".into(), Value::Number(current.clone()));
            p.insert("totalLayers".into(), Value::Number(total.clone()));
            json!({ "ok": true, "action": "set-layer", "currentLayer": current, "totalLayers": total })
        }
    };
    // keep both arrays normalised even when the command did not touch them
    if p.get("completedTasks").is_some_and(|v| !v.is_null()) {
        let v = normalize_completed(p.get("completedTasks"));
        p.insert("completedTasks".into(), Value::Array(v));
    }
    if p.get("blockedTasks").is_some_and(|v| !v.is_null()) {
        let v = normalize_blocked(p.get("blockedTasks"), now);
        p.insert("blockedTasks".into(), Value::Array(v));
    }
    Ok(result)
}

/// Serialise with `lastUpdated = now` (2-space JSON + trailing newline).
pub fn render(p: &mut Map<String, Value>, now: &str) -> String {
    p.insert("lastUpdated".into(), json!(now));
    format!(
        "{}\n",
        serde_json::to_string_pretty(&Value::Object(p.clone())).unwrap_or_else(|_| "{}".into())
    )
}
