//! Port of `Stripe\Util\AgentPluginHint`.
//!
//! Emits a Claude Code plugin hint: https://code.claude.com/docs/en/plugin-hints.
//!
//! The hint goes to stderr, so it is never emitted merely because the crate
//! is linked: only constructing a client or preparing a request emits it.

use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};

pub struct AgentPluginHint;

static EMITTED: AtomicBool = AtomicBool::new(false);

impl AgentPluginHint {
    pub const HINT: &'static str = r#"<claude-code-hint v="1" type="plugin" value="stripe@claude-plugins-official" />"#;

    /// Writes the hint to stderr the first time it's called in a process, if
    /// the environment looks like a coding agent that can act on it.
    pub fn maybe_emit() {
        if EMITTED.swap(true, Ordering::SeqCst) {
            return;
        }
        if !Self::should_emit() {
            return;
        }
        // Never let hint emission crash the SDK.
        let _ = writeln!(std::io::stderr(), "{}", Self::HINT);
    }

    fn should_emit() -> bool {
        // Claude Code sets this to "1" in every subprocess it spawns; treat an
        // empty value as unset, so `CLAUDECODE= <command>` suppresses the hint.
        if std::env::var_os("CLAUDECODE").is_none_or(|v| v.is_empty()) {
            return false;
        }

        // Under a test runner, stderr is parsed rather than displayed.
        !Self::under_test_harness()
    }

    /// The counterpart of PHP's "is PHPUnit loaded" check. Rust has no
    /// runtime registry of loaded crates, so this recognises the binaries
    /// cargo builds for `cargo test`/`cargo bench` by where cargo puts them,
    /// and nextest by the environment variable it sets. Cargo names such a
    /// binary `<name>-<16 hex digit hash>` and keeps it in
    /// `target/<profile>/deps/` or, with the newer build-directory layout,
    /// in `<build dir>/<profile>/build/<package>/<the same hash>/out/`.
    fn under_test_harness() -> bool {
        if std::env::var_os("NEXTEST").is_some_and(|v| !v.is_empty()) {
            return true;
        }
        let Ok(exe) = std::env::current_exe() else {
            return false;
        };
        let Some(hash) = exe.file_stem().and_then(|s| s.to_str()).and_then(|s| s.rsplit_once('-')).map(|(_, hash)| hash).filter(|hash| hash.len() == 16 && hash.bytes().all(|b| b.is_ascii_hexdigit())) else {
            return false;
        };
        let dir_name = |path: Option<&std::path::Path>| path.and_then(|p| p.file_name()).and_then(|n| n.to_str()).map(str::to_owned);
        let parent = exe.parent();
        match dir_name(parent).as_deref() {
            Some("deps") => true,
            Some("out") => dir_name(parent.and_then(|p| p.parent())).as_deref() == Some(hash),
            _ => false,
        }
    }
}
