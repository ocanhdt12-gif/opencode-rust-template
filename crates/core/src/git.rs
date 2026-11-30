//! Git helpers via **shell-out** (decision #4: call the `git` binary, not libgit2).
//!
//! Keeping the legacy behaviour means we invoke `git` exactly like the `.mjs`
//! scripts did (e.g. `git rev-parse --short HEAD`, worktree add/merge). This avoids
//! a libgit2 dependency and matches edge cases of the user's installed git.

use crate::Result;
use std::path::Path;
use std::process::Command;

/// Run `git` with `args` in `cwd`, returning trimmed stdout on success.
fn git_output(cwd: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new("git").current_dir(cwd).args(args).output()?;
    if !out.status.success() {
        anyhow::bail!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Return the short HEAD sha (`git rev-parse --short HEAD`) run in `cwd`.
pub fn short_head(cwd: &Path) -> Result<String> {
    git_output(cwd, &["rev-parse", "--short", "HEAD"])
}

/// Short HEAD sha, or `fallback` when not a git repo / git missing.
///
/// Mirrors the legacy script's `try { … } catch { return "no-git" }`.
pub fn short_head_or(cwd: &Path, fallback: &str) -> String {
    short_head(cwd).unwrap_or_else(|_| fallback.to_string())
}

/// List existing git worktrees (`git worktree list --porcelain`), one entry per
/// `worktree <path>` line.
#[allow(dead_code)]
pub fn worktrees(cwd: &Path) -> Result<Vec<String>> {
    let text = git_output(cwd, &["worktree", "list", "--porcelain"])?;
    Ok(text
        .lines()
        .filter_map(|l| l.strip_prefix("worktree "))
        .map(|s| s.to_string())
        .collect())
}

/// Main repo root for `dir`, resolving a git **worktree** back to the main repo
/// (`--git-common-dir`), so every worktree writes the same `.context/*.json`.
fn root_from_git(dir: &Path) -> Option<std::path::PathBuf> {
    if let Ok(common) = git_output(
        dir,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    ) && !common.is_empty()
    {
        return Path::new(&common).parent().map(Path::to_path_buf);
    }
    git_output(dir, &["rev-parse", "--show-toplevel"])
        .ok()
        .filter(|s| !s.is_empty())
        .map(std::path::PathBuf::from)
}

/// Project root used by the state writers (`agent-live`, `progress`, `live`).
///
/// `explicit` (may be a worktree) → its main repo; else the main repo of the
/// cwd; else the nearest ancestor containing `.git`; else the cwd.
pub fn repo_root(explicit: Option<&Path>) -> std::path::PathBuf {
    let cwd = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
    if let Some(p) = explicit {
        let p = if p.is_absolute() {
            p.to_path_buf()
        } else {
            cwd.join(p)
        };
        return root_from_git(&p).unwrap_or(p);
    }
    if let Some(r) = root_from_git(&cwd) {
        return r;
    }
    let mut dir = cwd.clone();
    loop {
        if dir.join(".git").exists() {
            return dir;
        }
        if !dir.pop() {
            break;
        }
    }
    cwd
}
