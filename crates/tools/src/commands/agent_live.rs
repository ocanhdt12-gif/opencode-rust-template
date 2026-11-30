//! `agent-live` — write `.context/agents-live.json` for the vibe-studio dashboard.
//!
//! Port of `tools/agent-live.mjs`; same flags and same one-line JSON on stdout,
//! so loop prompts only change the command name. Display-only: a failure here
//! must never block the build loop (callers ignore non-zero exits).

use clap::{Args as ClapArgs, Subcommand};
use opencode_core::{clock, fsx, git, live};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

#[derive(ClapArgs)]
pub struct Args {
    #[command(subcommand)]
    cmd: Cmd,
    /// Repo root (a worktree path is resolved to its main repo). Default: auto-detect.
    #[arg(long, global = true)]
    repo: Option<PathBuf>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Show an agent as working (adds or replaces the entry).
    Enter {
        #[arg(long)]
        agent: String,
        /// builder|builder-strong|reviewer|merger|dispatcher|chat|change-request|spec-init|
        /// spec-validator|spec-publisher|design|graph|error-analyzer|bug-check|brainstorm|
        /// devops|rollback|context-manager|general-purpose|claude-code-guide
        #[arg(long, default_value = "builder")]
        role: String,
        #[arg(long)]
        task: Option<String>,
        #[arg(long)]
        title: Option<String>,
        /// Default depends on role (e.g. reviewer → review, merger → merging).
        #[arg(long)]
        phase: Option<String>,
        #[arg(long)]
        worktree: Option<String>,
    },
    /// Remove an agent (unknown id is a no-op).
    Leave {
        #[arg(long)]
        agent: String,
    },
    /// Remove every agent (end of layer).
    Clear,
}

fn fail(msg: &str) -> ! {
    eprintln!("⚠ agent-live: {msg}");
    std::process::exit(1);
}

pub fn state_file(repo: &Path) -> PathBuf {
    repo.join(".context").join("agents-live.json")
}

/// Read the state file; missing → empty; corrupt → warn + empty (display file).
pub fn load(file: &Path) -> Vec<Value> {
    match std::fs::read_to_string(file) {
        Ok(raw) => live::parse_state(&raw).unwrap_or_else(|e| {
            eprintln!("⚠ agent-live: agents-live.json không parse được ({e}) — reset về rỗng");
            Vec::new()
        }),
        Err(_) => Vec::new(),
    }
}

pub fn save(file: &Path, agents: &[Value]) -> anyhow::Result<()> {
    fsx::atomic_write(
        file,
        live::render_state(agents, &clock::now_iso()).as_bytes(),
    )
}

pub fn run(args: Args) -> anyhow::Result<()> {
    let repo = git::repo_root(args.repo.as_deref());
    let file = state_file(&repo);
    let file_s = file.to_string_lossy().to_string();
    let out = match args.cmd {
        Cmd::Enter {
            agent,
            role,
            task,
            title,
            phase,
            worktree,
        } => {
            let agent = agent.trim().to_string();
            if agent.is_empty() {
                fail("enter cần --agent <id>");
            }
            if !live::is_role(&role) {
                fail(&format!(
                    "--role không hợp lệ: {role} (chỉ {})",
                    live::ROLES.join("|")
                ));
            }
            let phase = phase.unwrap_or_else(|| live::default_phase(&role).to_string());
            if !live::is_phase(&phase) {
                fail(&format!(
                    "--phase không hợp lệ: {phase} (chỉ {})",
                    live::PHASES.join("|")
                ));
            }
            let e = live::Enter {
                agent: agent.clone(),
                role,
                phase,
                task,
                title,
                worktree,
            };
            let count = fsx::with_lock(&file, || {
                let agents = live::apply_enter(load(&file), &e, &clock::now_iso());
                save(&file, &agents)?;
                Ok(agents.len())
            })?;
            json!({"ok": true, "file": file_s, "action": "enter", "agent": agent, "count": count})
        }
        Cmd::Leave { agent } => {
            let agent = agent.trim().to_string();
            if agent.is_empty() {
                fail("leave cần --agent <id>");
            }
            let (count, noop) = fsx::with_lock(&file, || {
                let existed = file.exists();
                let before = load(&file);
                if !existed && before.is_empty() {
                    return Ok((0, true));
                }
                let agents = live::apply_leave(before, &agent);
                save(&file, &agents)?;
                Ok((agents.len(), false))
            })?;
            json!({"ok": true, "file": file_s, "action": "leave", "agent": agent, "count": count, "noop": noop})
        }
        Cmd::Clear => {
            fsx::with_lock(&file, || save(&file, &[]))?;
            json!({"ok": true, "file": file_s, "action": "clear", "count": 0})
        }
    };
    println!("{out}");
    Ok(())
}
