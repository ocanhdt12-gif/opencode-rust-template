//! `live` — Claude Code hook for the vibe-studio dashboard (port of
//! `.claude/hooks/live-studio.mjs`).
//!
//! Reads the hook payload (JSON) from stdin, maps it with
//! [`opencode_core::live::hook_ops`] and updates `.context/agents-live.json`.
//! Defensive by design: never fails, never prints — a broken dashboard must not
//! break the Claude Code session. Wire it in `.claude/settings.json`:
//! `opencode-tools live 2>/dev/null || true`.

use super::agent_live;
use clap::Args as ClapArgs;
use opencode_core::{clock, fsx, git, live};
use serde_json::Value;
use std::io::{IsTerminal, Read};
use std::path::PathBuf;

#[derive(ClapArgs)]
pub struct Args {
    /// Read the payload from a file instead of stdin (debugging).
    #[arg(long)]
    payload: Option<PathBuf>,
    /// Repo root. Default: payload `cwd`, else auto-detect from the current dir.
    #[arg(long)]
    repo: Option<PathBuf>,
}

pub fn run(args: Args) -> anyhow::Result<()> {
    let _ = apply(args);
    Ok(())
}

fn apply(args: Args) -> anyhow::Result<()> {
    let raw = match &args.payload {
        Some(p) => std::fs::read_to_string(p)?,
        None => {
            let mut stdin = std::io::stdin();
            if stdin.is_terminal() {
                eprintln!(
                    "opencode-tools live: hook Claude Code — đọc payload JSON từ stdin (xem .claude/settings.json)."
                );
                return Ok(());
            }
            let mut s = String::new();
            stdin.read_to_string(&mut s)?;
            s
        }
    };
    let payload: Value = serde_json::from_str(&raw).unwrap_or(Value::Null);
    let ops = live::hook_ops(&payload);
    if ops.is_empty() {
        return Ok(());
    }
    let hint = args.repo.clone().or_else(|| {
        payload
            .get("cwd")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
    });
    let repo = git::repo_root(hint.as_deref());
    let file = agent_live::state_file(&repo);
    // only leaves and no state file yet → nothing to remove; don't create .context/
    if !file.exists() && !ops.iter().any(|o| matches!(o, live::Op::Enter(_))) {
        return Ok(());
    }
    fsx::with_lock(&file, || {
        let existed = file.exists();
        let before = agent_live::load(&file);
        let now = clock::now_iso();
        let mut agents = before.clone();
        let mut entered = false;
        for op in &ops {
            agents = match op {
                live::Op::Enter(e) => {
                    entered = true;
                    live::apply_enter(agents, e, &now)
                }
                live::Op::Leave(a) => live::apply_leave(agents, a),
            };
        }
        if entered || (existed && agents != before) {
            agent_live::save(&file, &agents)?;
        }
        Ok(())
    })
}
