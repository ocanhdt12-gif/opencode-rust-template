//! `dispatch` — port of scripts/parallel-dispatch.mjs.
//!
//! Subcommands: plan | setup | merge | cleanup | status. Pure planning lives in
//! core::dispatch; git side-effects are shell-out here (decision #4).

use clap::{Args as ClapArgs, Subcommand};
use opencode_core::dispatch::{self, Task};
use serde_json::json;
use std::env;
use std::path::Path;
use std::process::Command;

#[derive(ClapArgs)]
pub struct Args {
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand)]
enum Action {
    /// Plan parallel waves for a layer (or change phase).
    Plan {
        #[arg(long)]
        layer: Option<String>,
        #[arg(long)]
        scope: Option<String>,
        #[arg(long)]
        phase: Option<String>,
    },
    /// Set up a worktree + branch for one task.
    Setup {
        #[arg(long)]
        task: String,
        #[arg(long)]
        base: Option<String>,
    },
    /// Merge task branches into the integration branch.
    Merge {
        #[arg(long)]
        layer: Option<String>,
        #[arg(long)]
        scope: Option<String>,
        #[arg(long)]
        phase: Option<String>,
        #[arg(long = "no-verify")]
        no_verify: bool,
    },
    /// Remove worktrees/branches for a finished unit.
    Cleanup {
        #[arg(long)]
        layer: Option<String>,
        #[arg(long)]
        scope: Option<String>,
        #[arg(long)]
        phase: Option<String>,
    },
    /// List worktrees + wt/ branches.
    Status,
}

fn git_try(root: &Path, args: &[&str]) -> (bool, String) {
    match Command::new("git").current_dir(root).args(args).output() {
        Ok(o) if o.status.success() => {
            (true, String::from_utf8_lossy(&o.stdout).trim().to_string())
        }
        Ok(o) => (false, String::from_utf8_lossy(&o.stderr).trim().to_string()),
        Err(e) => (false, e.to_string()),
    }
}

/// Read worktree hooks: `.context/project-config.json` wins, then `.md`.
fn read_hooks(root: &Path) -> dispatch::Hooks {
    let mut hooks = dispatch::Hooks::default();
    if let Ok(raw) = std::fs::read_to_string(root.join(".context/project-config.json")) {
        match serde_json::from_str::<serde_json::Value>(&raw) {
            Ok(v) => {
                let pick = |k: &str| {
                    v.get(k)
                        .and_then(|x| x.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                };
                hooks.setup = pick("worktree_setup_cmd");
                hooks.teardown = pick("worktree_teardown_cmd");
            }
            Err(e) => eprintln!("⚠ project-config.json không parse được: {e} — bỏ qua hook"),
        }
    }
    if let Ok(md) = std::fs::read_to_string(root.join(".context/project-config.md")) {
        let from_md = dispatch::parse_hooks(&md);
        hooks.setup = hooks.setup.or(from_md.setup);
        hooks.teardown = hooks.teardown.or(from_md.teardown);
    }
    hooks
}

/// Run a project hook via `sh -c` (cwd = worktree). `None` = not configured.
/// A failing hook only warns — it must never block the build/merge flow.
fn run_hook(cmd: Option<&str>, cwd: &Path, task: &str, slug: &str, label: &str) -> Option<bool> {
    let cmd = cmd?;
    let res = Command::new("sh")
        .arg("-c")
        .arg(cmd)
        .current_dir(cwd)
        .env("WORKTREE_PATH", cwd)
        .env("TASK_ID", task)
        .env("WORKTREE_SLUG", slug)
        .output();
    match res {
        Ok(o) if o.status.success() => {
            let out = String::from_utf8_lossy(&o.stdout);
            if !out.trim().is_empty() {
                eprintln!("{}", out.trim());
            }
            eprintln!("✓ {label} hook ok");
            Some(true)
        }
        Ok(o) => {
            eprintln!(
                "⚠ {label} hook FAIL (bỏ qua, không chặn luồng): {}",
                String::from_utf8_lossy(&o.stderr).trim()
            );
            Some(false)
        }
        Err(e) => {
            eprintln!("⚠ {label} hook FAIL (bỏ qua, không chặn luồng): {e}");
            Some(false)
        }
    }
}

fn find_unit_tasks(root: &Path, u: &dispatch::Unit) -> Vec<Task> {
    let tasks_root = root.join("tasks");
    if !tasks_root.is_dir() {
        return Vec::new();
    }
    let slugs: Vec<String> = match &u.dir_name {
        Some(d) => vec![d.clone()],
        None => std::fs::read_dir(&tasks_root)
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .filter_map(|e| e.file_name().into_string().ok())
                    .collect()
            })
            .unwrap_or_default(),
    };
    let mut results: Vec<Task> = Vec::new();
    for slug in slugs {
        let dir = tasks_root.join(&slug);
        if !dir.is_dir() {
            continue;
        }
        let mut entries: Vec<String> = std::fs::read_dir(&dir)
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .filter_map(|e| e.file_name().into_string().ok())
                    .collect()
            })
            .unwrap_or_default();
        entries.sort();
        for f in entries {
            if f.starts_with(&u.prefix) && f.ends_with(".md") {
                let tnum = f
                    .split("task-")
                    .nth(1)
                    .and_then(|s| s.split(|c: char| !c.is_ascii_digit()).next())
                    .unwrap_or("??")
                    .to_string();
                let id = if u.kind == "change" {
                    // u.unit = "<scope>-phase-<N>"
                    let (scope, phase) = u
                        .unit
                        .rsplit_once("-phase-")
                        .unwrap_or((u.unit.as_str(), "?"));
                    format!("{scope}/phase-{phase}/task-{tnum}")
                } else {
                    let layer = u.unit.strip_prefix("layer-").unwrap_or(&u.unit);
                    format!("layer-{layer}/task-{tnum}")
                };
                let file = dir.join(&f);
                let text = std::fs::read_to_string(&file).unwrap_or_default();
                let files = dispatch::files_of_task(&text);
                results.push(Task {
                    id,
                    file: file
                        .strip_prefix(root)
                        .unwrap_or(&file)
                        .to_string_lossy()
                        .replace('\\', "/"),
                    files,
                });
            }
        }
    }
    results.sort_by(|a, b| a.file.cmp(&b.file));
    results
}

pub fn run(args: Args) -> anyhow::Result<()> {
    let root = env::current_dir()?;
    match args.action {
        Action::Plan {
            layer,
            scope,
            phase,
        } => {
            let u = dispatch::resolve_unit(layer.as_deref(), scope.as_deref(), phase.as_deref())?;
            let tasks = find_unit_tasks(&root, &u);
            let waves = dispatch::plan_waves(&tasks);
            let waves_json: Vec<Vec<_>> = waves
                .iter()
                .map(|w| {
                    w.iter()
                        .map(|t| json!({"id": t.id, "file": t.file, "files": t.files}))
                        .collect()
                })
                .collect();
            let out = json!({
                "unit": u.unit,
                "kind": u.kind,
                "integrationBranch": dispatch::integration_branch(&u.unit),
                "waves": waves_json,
            });
            println!("{}", serde_json::to_string_pretty(&out)?);
        }
        Action::Setup { task, base } => {
            let unit = dispatch::unit_of_task_id(&task)?;
            let base = base.unwrap_or_else(|| {
                let (ok, out) = git_try(&root, &["rev-parse", "--abbrev-ref", "HEAD"]);
                if ok { out } else { "HEAD".into() }
            });
            let ib = dispatch::integration_branch(&unit);
            // ensure integration branch
            let exists = git_try(
                &root,
                &[
                    "show-ref",
                    "--verify",
                    "--quiet",
                    &format!("refs/heads/{ib}"),
                ],
            )
            .0;
            if !exists {
                let (ok, err) = git_try(&root, &["branch", &ib, &base]);
                if !ok {
                    anyhow::bail!("tạo integration branch lỗi: {err}");
                }
            }
            let wt = dispatch::worktree_rel(&task);
            let br = dispatch::branch_name(&task);
            if root.join(&wt).exists() {
                anyhow::bail!("worktree đã tồn tại: {wt} (chạy cleanup trước nếu muốn làm lại)");
            }
            std::fs::create_dir_all(root.join(".worktrees"))?;
            let (ok, err) = git_try(&root, &["worktree", "add", "-b", &br, &wt, &ib]);
            if !ok {
                anyhow::bail!("tạo worktree lỗi: {err}");
            }
            // project hook: per-worktree DB / .env.local so parallel tasks don't share state
            let hooks = read_hooks(&root);
            let hook = run_hook(
                hooks.setup.as_deref(),
                &root.join(&wt),
                &task,
                &dispatch::task_slug(&task),
                "worktree_setup",
            );
            let setup_hook = match hook {
                Some(true) => "ok",
                Some(false) => "FAILED (xem stderr)",
                None => "skipped (chưa khai worktree_setup_cmd)",
            };
            let out = json!({"task": task, "unit": unit, "worktree": wt, "branch": br, "base": ib, "setupHook": setup_hook});
            println!("{}", serde_json::to_string_pretty(&out)?);
        }
        Action::Merge {
            layer,
            scope,
            phase,
            no_verify,
        } => {
            let u = dispatch::resolve_unit(layer.as_deref(), scope.as_deref(), phase.as_deref())?;
            let ib = dispatch::integration_branch(&u.unit);
            if !git_try(
                &root,
                &[
                    "show-ref",
                    "--verify",
                    "--quiet",
                    &format!("refs/heads/{ib}"),
                ],
            )
            .0
            {
                anyhow::bail!("chưa có integration branch {ib} — chạy setup trước");
            }
            let (ok, err) = git_try(&root, &["checkout", &ib]);
            if !ok {
                anyhow::bail!("checkout {ib} lỗi: {err}");
            }
            let prefix = dispatch::unit_branch_prefix(&u.unit);
            let (_, listed) = git_try(
                &root,
                &[
                    "for-each-ref",
                    "--format=%(refname:short)",
                    "refs/heads/wt/",
                ],
            );
            let branches: Vec<String> = listed
                .lines()
                .map(|s| s.trim().to_string())
                .filter(|b| b.starts_with(&prefix))
                .collect();
            let mut merged = Vec::new();
            for b in &branches {
                let msg = format!("merge({b}): {} parallel task", u.unit);
                let (ok, err) = git_try(&root, &["merge", "--no-ff", "-m", &msg, b]);
                if !ok {
                    git_try(&root, &["merge", "--abort"]);
                    anyhow::bail!("CONFLICT khi merge {b} — DỪNG. Xử lý thủ công.\n{err}");
                }
                merged.push(b.clone());
            }
            let mut out =
                json!({"unit": u.unit, "kind": u.kind, "integrationBranch": ib, "merged": merged});
            if !no_verify {
                out["verifyHint"] = json!(
                    "Chạy verify tổng thể (build/test/lint) theo .context/project-config.md."
                );
            }
            println!("{}", serde_json::to_string_pretty(&out)?);
        }
        Action::Cleanup {
            layer,
            scope,
            phase,
        } => {
            let u = dispatch::resolve_unit(layer.as_deref(), scope.as_deref(), phase.as_deref())?;
            let hooks = read_hooks(&root);
            let (_, list) = git_try(&root, &["worktree", "list", "--porcelain"]);
            let mut removed = Vec::new();
            for block in list.split("\n\n") {
                if let Some(line) = block.lines().find(|l| l.starts_with("worktree ")) {
                    let p = &line["worktree ".len()..];
                    if dispatch::worktree_belongs_to_unit(p, &u.unit) {
                        // teardown hook BEFORE removal (drop temp DB, clean runtime files)
                        let slug = Path::new(p)
                            .file_name()
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_default();
                        let task_id = slug.replace("__", "/");
                        let hook = run_hook(
                            hooks.teardown.as_deref(),
                            Path::new(p),
                            &task_id,
                            &slug,
                            "worktree_teardown",
                        );
                        if hook == Some(false) {
                            eprintln!("⚠ bỏ qua teardown lỗi cho {p} — vẫn xoá worktree");
                        }
                        git_try(&root, &["worktree", "remove", "--force", p]);
                        removed.push(p.to_string());
                    }
                }
            }
            let prefix = dispatch::unit_branch_prefix(&u.unit);
            let (_, listed) = git_try(
                &root,
                &[
                    "for-each-ref",
                    "--format=%(refname:short)",
                    "refs/heads/wt/",
                ],
            );
            for b in listed
                .lines()
                .map(|s| s.trim())
                .filter(|b| b.starts_with(&prefix))
            {
                git_try(&root, &["branch", "-D", b]);
                removed.push(b.to_string());
            }
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "unit": u.unit,
                    "removed": removed,
                    "teardownHook": if hooks.teardown.is_some() {
                        "ran (xem stderr nếu lỗi)"
                    } else {
                        "skipped (chưa khai worktree_teardown_cmd)"
                    },
                }))?
            );
        }
        Action::Status => {
            let (_, wt) = git_try(&root, &["worktree", "list"]);
            let (_, br) = git_try(
                &root,
                &[
                    "for-each-ref",
                    "--format=%(refname:short)",
                    "refs/heads/wt/",
                ],
            );
            println!(
                "=== worktrees ===\n{wt}\n\n=== wt/ branches ===\n{}",
                if br.is_empty() { "(none)".into() } else { br }
            );
        }
    }
    Ok(())
}
