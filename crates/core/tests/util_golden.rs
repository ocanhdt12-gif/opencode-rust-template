//! Golden tests for config parsing, fsx (atomic write / lock / guard) and clock.

use opencode_core::{clock, config::ProjectConfig, fsx};
use std::path::Path;

fn tmpdir(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!(
        "oc-{tag}-{}-{}",
        std::process::id(),
        clock::now_iso().replace(':', "")
    ));
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn config_reads_only_config_section() {
    let md = "# Project config\n\n## Config\n\n```yaml\npackage_manager: cargo   # note\ntest_command: \"cargo nextest run --workspace\"\nlint_command: null\nbuild_command: <build>\ndb_tool: none\nworktree_setup_cmd: |\n  createdb a\n  echo ok\n```\n\n## Examples\nlint_command: cargo clippy\nworktree_teardown_cmd: dropdb a\n";
    let c = ProjectConfig::parse(md);
    assert_eq!(c.get("package_manager"), Some("cargo"));
    assert_eq!(c.get("test_command"), Some("cargo nextest run --workspace"));
    assert_eq!(c.get("lint_command"), None);
    assert_eq!(c.get("build_command"), None);
    assert_eq!(c.get("db_tool"), None);
    assert_eq!(c.get("worktree_setup_cmd"), Some("createdb a\necho ok"));
    assert_eq!(c.get("worktree_teardown_cmd"), None);
}

#[test]
fn config_load_missing_and_shipped_template() {
    let d = tmpdir("cfg");
    assert_eq!(ProjectConfig::load(&d).unwrap(), ProjectConfig::default());
    // the template's own project-config.md: unconfigured → no hooks, no commands
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let c = ProjectConfig::load(&root).unwrap();
    assert_eq!(c.get("worktree_setup_cmd"), None);
    assert_eq!(c.get("test_command"), None);
}

#[test]
fn atomic_write_and_lock() {
    let d = tmpdir("fsx");
    let f = d.join("sub/state.json");
    fsx::atomic_write(&f, b"one").unwrap();
    fsx::atomic_write(&f, b"two").unwrap();
    assert_eq!(std::fs::read_to_string(&f).unwrap(), "two");
    let leftovers = std::fs::read_dir(d.join("sub")).unwrap().count();
    assert_eq!(leftovers, 1, "no tmp files left behind");
    let v = fsx::with_lock(&f, || {
        assert!(d.join("sub/state.json.lock").is_dir());
        Ok(7)
    })
    .unwrap();
    assert_eq!(v, 7);
    assert!(!d.join("sub/state.json.lock").exists());
    // stale lock (older than 3s) is taken over
    std::fs::create_dir(d.join("sub/state.json.lock")).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(3200));
    assert_eq!(fsx::with_lock(&f, || Ok(1)).unwrap(), 1);
    assert!(!d.join("sub/state.json.lock").exists());
}

#[test]
fn managed_path_guard() {
    assert!(fsx::is_managed(Path::new("AGENTS.md")));
    assert!(fsx::is_managed(Path::new("./.agent/loop.md")));
    assert!(fsx::is_managed(Path::new("skills")));
    assert!(!fsx::is_managed(Path::new("skillsX/a.md")));
    assert!(!fsx::is_managed(Path::new("src/main.rs")));
    assert!(!fsx::is_managed(Path::new("../AGENTS.md")));
    assert!(!fsx::is_managed(Path::new("tools/vibe-studio")));
    for bad in ["", ".", "./", "/etc", "../x", "a/../../b"] {
        assert!(!fsx::is_safe_sync_path(bad), "{bad:?}");
    }
    assert!(fsx::is_safe_sync_path(".opencode/"));
}

#[test]
fn clock_matches_js_iso() {
    assert_eq!(clock::iso_from_millis(0), "1970-01-01T00:00:00.000Z");
    assert_eq!(
        clock::iso_from_millis(951_782_400_000),
        "2000-02-29T00:00:00.000Z"
    );
    assert_eq!(
        clock::iso_from_millis(1_793_851_749_970),
        "2026-11-05T04:09:09.970Z"
    );
    let now = clock::now_iso();
    assert_eq!(now.len(), 24);
    assert!(now.ends_with('Z'));
}
