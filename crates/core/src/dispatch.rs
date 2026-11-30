//! Parallel task dispatch via git worktree-per-task (port of scripts/parallel-dispatch.mjs).
//!
//! Model: each independent task → its own git worktree + branch. A builder runs its
//! full loop inside the worktree; a merger folds the branches back into the layer's
//! integration branch. This module holds the pure, testable logic (unit resolution,
//! slug/branch naming, wave planning, task-file parsing). The git side-effects live
//! in the `tools` command (shell-out, decision #4).

/// A work unit: either an initial-build layer or a change phase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unit {
    /// e.g. `layer-1` or `feature-x-phase-2`.
    pub unit: String,
    /// "build" or "change".
    pub kind: String,
    /// For change mode, the scope dir to scan (e.g. `feature-x`); None = scan all.
    pub dir_name: Option<String>,
    /// Task-file prefix, e.g. `layer-1-task-` or `phase-2-task-`.
    pub prefix: String,
}

/// Resolve the work unit from layer or scope+phase.
///
/// - `--layer N` → build, unit `layer-N`.
/// - `--scope <s> --phase N` → change, unit `<s>-phase-N`.
pub fn resolve_unit(
    layer: Option<&str>,
    scope: Option<&str>,
    phase: Option<&str>,
) -> crate::Result<Unit> {
    if let Some(scope) = scope {
        let phase = phase.ok_or_else(|| {
            anyhow::anyhow!("change mode cần cả --scope <feature|bug>-<slug> VÀ --phase <N>")
        })?;
        return Ok(Unit {
            unit: format!("{scope}-phase-{phase}"),
            kind: "change".into(),
            dir_name: Some(scope.to_string()),
            prefix: format!("phase-{phase}-task-"),
        });
    }
    let layer = layer.ok_or_else(|| {
        anyhow::anyhow!("cần --layer <N> (initial build) HOẶC --scope <...> --phase <N> (change)")
    })?;
    Ok(Unit {
        unit: format!("layer-{layer}"),
        kind: "build".into(),
        dir_name: None,
        prefix: format!("layer-{layer}-task-"),
    })
}

/// task id → slug safe for branch/worktree (`layer-1/task-03` → `layer-1__task-03`).
pub fn task_slug(task_id: &str) -> String {
    task_id.replace('/', "__")
}

/// Branch name for a task (`wt/<slug>`).
pub fn branch_name(task_id: &str) -> String {
    format!("wt/{}", task_slug(task_id))
}

/// Integration branch for a unit (`<unit>-integration`).
pub fn integration_branch(unit: &str) -> String {
    format!("{unit}-integration")
}

/// Branch/worktree prefix used to filter a unit's task branches (`wt/<unit>__`).
pub fn unit_branch_prefix(unit: &str) -> String {
    format!("wt/{}__", unit.replace('/', "__"))
}

/// Resolve the unit name from a task id.
/// `layer-1/task-03` → `layer-1`; `feature-x/phase-1/task-03` → `feature-x-phase-1`.
pub fn unit_of_task_id(task_id: &str) -> crate::Result<String> {
    if let Some(rest) = task_id.strip_prefix("layer-")
        && let Some(slash) = rest.find('/')
    {
        return Ok(format!("layer-{}", &rest[..slash]));
    }
    // <scope>/phase-<N>/...
    if let Some(phase_pos) = task_id.find("/phase-") {
        let scope = &task_id[..phase_pos];
        let after = &task_id[phase_pos + "/phase-".len()..];
        if let Some(slash) = after.find('/') {
            let n = &after[..slash];
            return Ok(format!("{scope}-phase-{n}"));
        }
    }
    anyhow::bail!(
        "taskId không hợp lệ: {task_id} (dạng \"layer-N/task-NN\" hoặc \"<scope>/phase-N/task-NN\")"
    )
}

/// A task discovered under `tasks/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    pub id: String,
    pub file: String,
    pub files: Vec<String>,
}

/// Extract paths under a task file's `## Files to Create/Modify` section.
pub fn files_of_task(text: &str) -> Vec<String> {
    let mut files = Vec::new();
    let mut in_section = false;
    for line in text.lines() {
        let t = line.trim_start();
        if t.starts_with('#') {
            // A heading line: enter the section on the target heading, else leave it.
            in_section = t.to_lowercase().starts_with("## files to create/modify");
            continue;
        }
        if !in_section {
            continue;
        }
        if let Some(p) = parse_bullet_path(line)
            && !p.starts_with('#')
        {
            files.push(p);
        }
    }
    files
}

/// Parse a `- `path`` or `* path` bullet into a path, stripping backticks.
fn parse_bullet_path(line: &str) -> Option<String> {
    let t = line.trim_start();
    let rest = t.strip_prefix("- ").or_else(|| t.strip_prefix("* "))?;
    let rest = rest.trim();
    let token: String = rest
        .trim_start_matches('`')
        .chars()
        .take_while(|c| !c.is_whitespace() && *c != '`')
        .collect();
    let token = token.trim_matches('`').trim().to_string();
    if token.is_empty() { None } else { Some(token) }
}

/// Split tasks into waves: tasks sharing a file never land in the same wave.
/// Preserves input order; mirrors the greedy algorithm of the legacy script.
pub fn plan_waves(tasks: &[Task]) -> Vec<Vec<Task>> {
    let mut waves: Vec<Vec<Task>> = Vec::new();
    let mut remaining: Vec<Task> = tasks.to_vec();
    while !remaining.is_empty() {
        let mut wave: Vec<Task> = Vec::new();
        let mut claimed: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut i = 0;
        while i < remaining.len() {
            let conflict = remaining[i].files.iter().any(|f| claimed.contains(f));
            if !conflict {
                for f in &remaining[i].files {
                    claimed.insert(f.clone());
                }
                wave.push(remaining.remove(i));
            } else {
                i += 1;
            }
        }
        if wave.is_empty() {
            // all remaining mutually conflict → take one to avoid a stall
            wave.push(remaining.remove(0));
        }
        waves.push(wave);
    }
    waves
}

/// Worktree path for a task relative to root (`.worktrees/<slug>`).
pub fn worktree_rel(task_id: &str) -> String {
    format!(".worktrees/{}", task_slug(task_id))
}

/// True if a worktree-list porcelain path belongs to this unit.
pub fn worktree_belongs_to_unit(worktree_path: &str, unit: &str) -> bool {
    let needle = format!(".worktrees/{}__", unit.replace('/', "__"));
    worktree_path.contains(&needle)
}

/// Worktree hooks declared in `.context/project-config.md`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Hooks {
    /// Runs right after a task worktree is created (cwd = worktree).
    pub setup: Option<String>,
    /// Runs right before a task worktree is removed (cwd = worktree).
    pub teardown: Option<String>,
}

fn indent_width(s: &str) -> usize {
    s.chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .map(|c| if c == '\t' { 2 } else { 1 })
        .sum()
}

/// Only the `## Config` section holds real values; later sections of
/// project-config.md contain copy-paste EXAMPLES that must never be executed.
fn config_section(text: &str) -> String {
    let mut out = Vec::new();
    let mut inside = false;
    let mut found = false;
    for line in text.lines() {
        if line.starts_with("## ") {
            if inside {
                break;
            }
            if line.trim() == "## Config" {
                inside = true;
                found = true;
                continue;
            }
        }
        if inside {
            out.push(line);
        }
    }
    if found {
        out.join("\n")
    } else {
        text.to_string()
    }
}

/// Inline YAML scalar → command string; placeholder / null / empty → "".
fn clean_scalar(raw: &str) -> String {
    let v = raw.trim();
    let v = match v.chars().next() {
        Some(q) if q == '"' || q == '\'' => match v[1..].find(q) {
            Some(end) => v[1..1 + end].trim().to_string(),
            None => String::new(),
        },
        Some('#') => String::new(),
        _ => {
            let cut = v
                .char_indices()
                .find(|(i, c)| *c == '#' && v[..*i].ends_with([' ', '\t']))
                .map(|(i, _)| i)
                .unwrap_or(v.len());
            v[..cut].trim().to_string()
        }
    };
    let lower = v.to_lowercase();
    let placeholder = v.starts_with('<') && v.ends_with('>');
    if v.is_empty() || placeholder || matches!(lower.as_str(), "null" | "none" | "~") {
        String::new()
    } else {
        v
    }
}

fn is_block_scalar(rest: &str) -> bool {
    let mut chars = rest.chars();
    if !matches!(chars.next(), Some('|') | Some('>')) {
        return false;
    }
    let tail = chars.as_str();
    let tail = tail.strip_prefix(['+', '-']).unwrap_or(tail).trim();
    tail.is_empty() || tail.starts_with('#')
}

fn dedent(lines: &[&str]) -> String {
    let min = lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start().len())
        .min()
        .unwrap_or(0);
    lines
        .iter()
        .map(|l| if l.trim().is_empty() { "" } else { &l[min..] })
        .collect::<Vec<_>>()
        .join("\n")
        .trim_end()
        .to_string()
}

/// Parse `worktree_setup_cmd` / `worktree_teardown_cmd` from project-config text.
///
/// Supports `key: cmd`, `key: "cmd"  # comment` and block scalars (`key: |`).
/// The first declaration that HAS a value wins; `""` / `null` / `<...>` = unset.
pub fn parse_hooks(text: &str) -> Hooks {
    let section = config_section(text);
    let lines: Vec<&str> = section.lines().collect();
    let mut hooks = Hooks::default();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        i += 1;
        let trimmed = line.trim_start();
        let (is_setup, rest) = if let Some(r) = trimmed.strip_prefix("worktree_setup_cmd") {
            (true, r)
        } else if let Some(r) = trimmed.strip_prefix("worktree_teardown_cmd") {
            (false, r)
        } else {
            continue;
        };
        let Some(rest) = rest.trim_start().strip_prefix(':') else {
            continue;
        };
        let rest = rest.trim();
        let key_indent = indent_width(line);
        let value = if is_block_scalar(rest) {
            let start = i;
            while i < lines.len()
                && (lines[i].trim().is_empty() || indent_width(lines[i]) > key_indent)
            {
                i += 1;
            }
            dedent(&lines[start..i])
        } else {
            clean_scalar(rest)
        };
        let slot = if is_setup {
            &mut hooks.setup
        } else {
            &mut hooks.teardown
        };
        if slot.is_none() && !value.trim().is_empty() {
            *slot = Some(value);
        }
    }
    hooks
}
