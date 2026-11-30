//! Parse `.context/project-config.md`.
//!
//! `/brainstorm` writes project values as YAML-ish `key: value` lines inside the
//! `## Config` section. Later sections of the file hold copy-paste EXAMPLES
//! (e.g. `worktree_setup_cmd: createdb …`) that must never be treated as real
//! config, so only `## Config` is read (whole text when that heading is absent).
//!
//! Supported value forms: `key: cmd`, `key: "cmd"  # comment`, `key: 'cmd'`, and
//! block scalars (`key: |` followed by more-indented lines). Unset markers —
//! empty, `""`, `null`, `none`, `~`, `<placeholder>` — mean "not configured".
//! The first declaration that HAS a value wins.

use crate::Result;
use std::collections::BTreeMap;
use std::path::Path;

/// Parsed project configuration (flat key → value).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ProjectConfig {
    pub values: BTreeMap<String, String>,
}

impl ProjectConfig {
    /// Read and parse `.context/project-config.md` at `root` (missing file → empty).
    pub fn load(root: &Path) -> Result<Self> {
        let path = root.join(".context/project-config.md");
        match std::fs::read_to_string(&path) {
            Ok(text) => Ok(Self::parse(&text)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.into()),
        }
    }

    /// Parse config text (see module docs for the accepted format).
    pub fn parse(text: &str) -> Self {
        let section = config_section(text);
        let lines: Vec<&str> = section.lines().collect();
        let mut values = BTreeMap::new();
        let mut i = 0;
        while i < lines.len() {
            let line = lines[i];
            i += 1;
            let Some((key, rest)) = split_key(line) else {
                continue;
            };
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
            if !value.trim().is_empty() {
                values.entry(key.to_string()).or_insert(value);
            }
        }
        Self { values }
    }

    /// Value of `key`, if configured.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(String::as_str)
    }
}

/// `  key: rest` → `(key, rest)`; key = `[A-Za-z_][A-Za-z0-9_]*`.
fn split_key(line: &str) -> Option<(&str, &str)> {
    let t = line.trim_start();
    let end = t
        .char_indices()
        .find(|(_, c)| !(c.is_ascii_alphanumeric() || *c == '_'))
        .map(|(i, _)| i)
        .unwrap_or(t.len());
    let key = &t[..end];
    if key.is_empty() || key.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let rest = t[end..].trim_start().strip_prefix(':')?;
    Some((key, rest.trim()))
}

fn indent_width(s: &str) -> usize {
    s.chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .map(|c| if c == '\t' { 2 } else { 1 })
        .sum()
}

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

/// Inline scalar → value; unset markers → "".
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
