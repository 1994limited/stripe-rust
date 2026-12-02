//! Port of `tests/Stripe/TelemetryIdTest.php`.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use stripe::TelemetryId;

/// These tests change process-wide environment variables, so they run one
/// at a time.
static ENV_LOCK: Mutex<()> = Mutex::new(());

fn stripe_subdir() -> &'static str {
    if cfg!(windows) { "Stripe" } else { "stripe" }
}

fn put_env(name: &str, value: Option<&str>) {
    // SAFETY: every test in this binary holds ENV_LOCK while it reads or
    // writes the environment.
    unsafe {
        match value {
            Some(v) => std::env::set_var(name, v),
            None => std::env::remove_var(name),
        }
    }
}

fn set_config_env(path: &Path) {
    let path = path.to_str().unwrap();
    if cfg!(windows) {
        put_env("APPDATA", Some(path));
    } else {
        put_env("XDG_CONFIG_HOME", Some(path));
    }
}

/// The `@after` hook `resetTelemetryId`, plus restoring the environment the
/// test process started with.
struct Fixture {
    saved: Vec<(&'static str, Option<std::ffi::OsString>)>,
    tmp_dir: Option<PathBuf>,
    _guard: MutexGuard<'static, ()>,
}

impl Fixture {
    fn new() -> Self {
        let guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        TelemetryId::reset();
        Fixture { saved: ["XDG_CONFIG_HOME", "HOME", "APPDATA"].into_iter().map(|k| (k, std::env::var_os(k))).collect(), tmp_dir: None, _guard: guard }
    }

    /// A fresh temporary directory name (not created), removed afterwards.
    fn tmp_dir(&mut self) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("stripe_test_{}", hex::encode(rand::random::<[u8; 8]>())));
        self.tmp_dir = Some(dir.clone());
        dir
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        TelemetryId::reset();
        put_env("XDG_CONFIG_HOME", None);
        put_env("HOME", None);
        put_env("APPDATA", None);
        for (k, v) in &self.saved {
            if let Some(v) = v {
                // SAFETY: see `put_env`.
                unsafe { std::env::set_var(k, v) };
            }
        }
        if let Some(dir) = &self.tmp_dir {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

#[test]
fn test_get_returns_hex_string() {
    let mut f = Fixture::new();
    let tmp_dir = f.tmp_dir();
    set_config_env(&tmp_dir);

    let id = TelemetryId::get();
    let id = id.expect("telemetry_id should not be null");
    assert!(id.len() == 32 && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)), "Expected telemetry_id to be a 32-char hex string, got: {id}");
}

#[test]
fn test_get_returns_same_value_on_subsequent_calls() {
    let mut f = Fixture::new();
    let tmp_dir = f.tmp_dir();
    set_config_env(&tmp_dir);

    let first = TelemetryId::get();
    let second = TelemetryId::get();
    assert!(first.is_some());
    assert_eq!(first, second, "Subsequent calls should return the same telemetry_id");
}

#[test]
fn test_get_returns_same_value_after_reset() {
    let mut f = Fixture::new();
    let tmp_dir = f.tmp_dir();
    set_config_env(&tmp_dir);

    let first = TelemetryId::get();

    // reset in-memory cache but keep the file
    TelemetryId::reset();

    let second = TelemetryId::get();
    assert!(first.is_some());
    assert_eq!(first, second, "After reset, should read the same id from disk");
}

#[test]
fn test_get_returns_null_when_no_home_dir() {
    let _f = Fixture::new();
    put_env("XDG_CONFIG_HOME", None);
    put_env("HOME", None);
    put_env("APPDATA", None);
    let id = TelemetryId::get();
    assert!(id.is_none(), "Should return null when no config directory is available");
}

#[test]
fn test_reset_clears_cache() {
    let mut f = Fixture::new();
    let tmp_dir = f.tmp_dir();
    set_config_env(&tmp_dir);

    let first = TelemetryId::get();
    TelemetryId::reset();

    // Delete the file so a new id is generated
    let file_path = tmp_dir.join(stripe_subdir()).join("telemetry_id");
    std::fs::remove_file(&file_path).unwrap();

    let second = TelemetryId::get();
    assert!(second.is_some());
    assert_ne!(first, second, "After reset and file deletion, a new id should be generated");
}

#[test]
fn test_get_creates_parent_directories_if_missing() {
    let mut f = Fixture::new();
    let tmp_dir = f.tmp_dir();
    let nested_dir = tmp_dir.join("nested").join("deep");
    set_config_env(&nested_dir);

    let subdir = stripe_subdir();

    assert!(!nested_dir.join(subdir).exists());

    let id = TelemetryId::get();

    assert!(id.is_some());
    assert!(nested_dir.join(subdir).is_dir());
    assert!(nested_dir.join(subdir).join("telemetry_id").is_file());
    assert_eq!(std::fs::read_to_string(nested_dir.join(subdir).join("telemetry_id")).unwrap(), id.unwrap());
}

#[test]
fn test_get_config_dir_uses_xdg_config_home() {
    if cfg!(windows) {
        return; // XDG is not used on Windows
    }
    let _f = Fixture::new();
    put_env("XDG_CONFIG_HOME", Some("/custom/xdg"));
    let dir = TelemetryId::get_config_dir();
    assert_eq!(dir.as_deref(), Some("/custom/xdg/stripe"));
}

#[test]
fn test_get_config_dir_falls_back_to_home() {
    if cfg!(windows) {
        return; // XDG is not used on Windows
    }
    let _f = Fixture::new();
    put_env("XDG_CONFIG_HOME", None);
    put_env("HOME", Some("/home/testuser"));
    let dir = TelemetryId::get_config_dir();
    assert_eq!(dir.as_deref(), Some("/home/testuser/.config/stripe"));
}

#[test]
fn test_get_config_dir_returns_null_when_no_home() {
    if cfg!(windows) {
        return; // XDG is not used on Windows
    }
    let _f = Fixture::new();
    put_env("XDG_CONFIG_HOME", None);
    put_env("HOME", None);
    let dir = TelemetryId::get_config_dir();
    assert!(dir.is_none());
}
