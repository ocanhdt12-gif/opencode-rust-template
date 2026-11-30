//! Safe filesystem helpers.
//!
//! - [`atomic_write`]: write a temp file next to the target, then rename over it,
//!   so a crash or a concurrent reader never sees a half-written file.
//! - [`with_lock`]: cross-process lock via `mkdir <file>.lock` (atomic on every
//!   OS); a lock older than 3s is treated as stale (crashed writer) and removed.
//!   Same protocol as the old Node helpers, so mixed old/new writers still agree.
//! - [`is_managed`] / [`is_safe_sync_path`]: template-sync guard — sync may only
//!   overwrite template-owned paths and must never target the project root.

use crate::Result;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Paths the template owns and may overwrite during sync.
pub const MANAGED_PATHS: &[&str] = &["AGENTS.md", ".agent/", ".opencode/", "scripts/", "skills/"];

const LOCK_TRIES: usize = 80;
const LOCK_WAIT: Duration = Duration::from_millis(20);
const LOCK_STALE: Duration = Duration::from_secs(3);

fn ensure_parent(path: &Path) -> Result<()> {
    if let Some(dir) = path.parent()
        && !dir.as_os_str().is_empty()
    {
        fs::create_dir_all(dir)?;
    }
    Ok(())
}

/// Atomically write `contents` to `path` (temp + rename, retried on transient errors).
pub fn atomic_write(path: &Path, contents: &[u8]) -> Result<()> {
    ensure_parent(path)?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".to_string());
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = path.with_file_name(format!("{name}.tmp-{}-{nanos}", std::process::id()));
    fs::write(&tmp, contents)?;
    let mut last_err = None;
    for _ in 0..10 {
        match fs::rename(&tmp, path) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = Some(e);
                std::thread::sleep(Duration::from_millis(30));
            }
        }
    }
    let _ = fs::remove_file(&tmp);
    match last_err {
        Some(e) => Err(e.into()),
        None => anyhow::bail!("rename {} failed", path.display()),
    }
}

fn lock_path(file: &Path) -> PathBuf {
    let mut s = file.as_os_str().to_owned();
    s.push(".lock");
    PathBuf::from(s)
}

/// Run `f` while holding `<file>.lock`. After ~1.6s without the lock the
/// function runs anyway (display/state files must never deadlock the loop).
pub fn with_lock<T>(file: &Path, f: impl FnOnce() -> Result<T>) -> Result<T> {
    ensure_parent(file)?;
    let lock = lock_path(file);
    let mut held = false;
    for _ in 0..LOCK_TRIES {
        match fs::create_dir(&lock) {
            Ok(()) => {
                held = true;
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                let stale = fs::metadata(&lock)
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.elapsed().ok())
                    .is_some_and(|age| age > LOCK_STALE);
                if stale {
                    let _ = fs::remove_dir(&lock);
                    continue;
                }
                std::thread::sleep(LOCK_WAIT);
            }
            Err(e) => return Err(e.into()),
        }
    }
    let out = f();
    if held {
        let _ = fs::remove_dir(&lock);
    }
    out
}

/// Normalise a project-relative path to `a/b/c`; `None` for absolute paths,
/// `..`, or paths that resolve to the project root itself.
fn normalized(rel: &Path) -> Option<String> {
    let mut parts = Vec::new();
    for c in rel.components() {
        match c {
            Component::Normal(s) => parts.push(s.to_string_lossy().to_string()),
            Component::CurDir => {}
            _ => return None,
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("/"))
    }
}

/// True if `rel` is one of the template-owned [`MANAGED_PATHS`] (or inside one).
pub fn is_managed(rel: &Path) -> bool {
    let Some(p) = normalized(rel) else {
        return false;
    };
    MANAGED_PATHS.iter().any(|m| match m.strip_suffix('/') {
        Some(dir) => p == dir || p.starts_with(&format!("{dir}/")),
        None => p == *m,
    })
}

/// True if a configured sync path stays inside the project and is not the
/// project root (`""`, `.`, `/abs`, `../x` are rejected — `rsync --delete` on
/// those would wipe user code).
pub fn is_safe_sync_path(rel: &str) -> bool {
    normalized(Path::new(rel.trim_end_matches('/'))).is_some()
}
