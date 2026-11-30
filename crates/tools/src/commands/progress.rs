//! `progress` — mutate `.context/progress.json` safely (port of `tools/progress-write.mjs`).
//!
//! Atomic write + cross-process lock + dedupe. A corrupt progress.json is never
//! overwritten (exit 2). Output: pretty JSON `{ok, action, …, file, repo}`.

use clap::{Args as ClapArgs, Subcommand};
use opencode_core::{clock, fsx, git, progress};
use serde_json::{Value, json};
use std::path::PathBuf;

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
    /// Mark a task done (dedupes; clears it from inProgressTask/blockedTasks).
    Complete {
        #[arg(long)]
        task: String,
        #[arg(long)]
        review: Option<String>,
        #[arg(long)]
        round: Option<String>,
        #[arg(long)]
        report: Option<String>,
    },
    /// Mark a task blocked with a reason.
    Block {
        #[arg(long)]
        task: String,
        #[arg(long)]
        reason: Option<String>,
    },
    /// Set inProgressTask.
    InProgress {
        #[arg(long)]
        task: String,
    },
    /// Clear inProgressTask.
    ClearInProgress,
    /// Set currentLayer / totalLayers.
    SetLayer {
        #[arg(long)]
        current: String,
        #[arg(long)]
        total: String,
    },
}

fn fail(code: i32, msg: &str) -> ! {
    eprintln!("⚠ progress-write: {msg}");
    std::process::exit(code);
}

fn task_arg(t: &str, cmd: &str) -> String {
    let t = t.trim();
    if t.is_empty() {
        fail(1, &format!("{cmd} cần --task <id>"));
    }
    t.to_string()
}

pub fn run(args: Args) -> anyhow::Result<()> {
    let cmd = match args.cmd {
        Cmd::Complete {
            task,
            review,
            round,
            report,
        } => progress::Cmd::Complete {
            task: task_arg(&task, "complete"),
            review,
            round: round.as_deref().and_then(progress::parse_number),
            report,
        },
        Cmd::Block { task, reason } => progress::Cmd::Block {
            task: task_arg(&task, "block"),
            reason: reason.unwrap_or_default(),
        },
        Cmd::InProgress { task } => progress::Cmd::InProgress {
            task: task_arg(&task, "in-progress"),
        },
        Cmd::ClearInProgress => progress::Cmd::ClearInProgress,
        Cmd::SetLayer { current, total } => {
            match (
                progress::parse_number(&current),
                progress::parse_number(&total),
            ) {
                (Some(current), Some(total)) => progress::Cmd::SetLayer { current, total },
                _ => fail(1, "set-layer cần --current <n> --total <m>"),
            }
        }
    };

    let repo = git::repo_root(args.repo.as_deref());
    let file = repo.join(".context").join("progress.json");
    enum Outcome {
        Done(Value),
        Corrupt,
        Invalid(String),
    }
    let outcome = fsx::with_lock(&file, || {
        let raw = match std::fs::read_to_string(&file) {
            Ok(s) => Some(s),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.into()),
        };
        let mut p = match progress::parse_progress(raw.as_deref()) {
            Ok(p) => p,
            Err(e) => {
                eprintln!(
                    "⚠ progress-write: progress.json không parse được ({e}) — giữ nguyên file, KHÔNG ghi đè"
                );
                return Ok(Outcome::Corrupt);
            }
        };
        let now = clock::now_iso();
        match progress::apply(&mut p, &cmd, &now) {
            Ok(result) => {
                fsx::atomic_write(&file, progress::render(&mut p, &now).as_bytes())?;
                Ok(Outcome::Done(result))
            }
            Err(msg) => Ok(Outcome::Invalid(msg)),
        }
    });
    match outcome {
        Ok(Outcome::Done(mut result)) => {
            if let Value::Object(m) = &mut result {
                m.insert("file".into(), json!(file.to_string_lossy()));
                m.insert("repo".into(), json!(repo.to_string_lossy()));
            }
            println!("{}", serde_json::to_string_pretty(&result)?);
            Ok(())
        }
        Ok(Outcome::Corrupt) => fail(2, "progress.json hỏng — không ghi đè (sửa tay trước)"),
        Ok(Outcome::Invalid(msg)) => fail(1, &msg),
        Err(e) => fail(1, &format!("lỗi ghi: {e}")),
    }
}
