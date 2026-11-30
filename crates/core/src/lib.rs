//! # opencode-core
//!
//! Shared library for the `opencode-rust-template` tooling (Tầng B — machine tooling).
//!
//! This crate holds the logic behind every `opencode-tools` subcommand, ported
//! from the legacy Node `.mjs` scripts/helpers. Only vibe-studio (the browser
//! dashboard, TypeScript) is not part of it.
//!
//! ## Module map
//! - [`config`]   — parse `.context/project-config.md` (`## Config` key: value).
//! - [`git`]      — git helpers via **shell-out** (no libgit2) + repo-root resolution.
//! - [`fsx`]      — atomic write, cross-process lock, managed-path guard.
//! - [`live`]     — `.context/agents-live.json` state + Claude Code hook mapping.
//! - [`progress`] — safe `.context/progress.json` mutations.
//! - [`clock`]    — JS-compatible ISO timestamps.
//! - [`log`]      — stdout/stderr formatting kept consistent with the old `.mjs` output.

pub mod clock;
pub mod config;
pub mod detect;
pub mod dispatch;
pub mod fsx;
pub mod git;
pub mod inventory;
pub mod live;
pub mod log;
pub mod perms;
pub mod progress;
pub mod sync;

/// Crate-wide result alias.
pub type Result<T> = anyhow::Result<T>;
