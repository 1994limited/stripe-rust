//! Port of `tests/Stripe/AgentPluginHintTest.php`.
//!
//! The PHP tests run PHP snippets in subprocesses with a controlled
//! environment. Here the subprocess is this test binary itself, started on
//! the [`subprocess_entry`] test, which runs the scenario named in
//! `STRIPE_HINT_TEST_SCENARIO`. To look like an ordinary program rather than
//! a test harness (under which the hint is suppressed), the binary is copied
//! out of cargo's `deps` directory first. See the porting notes.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use stripe::StripeClient;

const HINT: &str = r#"<claude-code-hint v="1" type="plugin" value="stripe@claude-plugins-official" />"#;
const API_KEY: &str = "sk_test_123";
const SCENARIO_VAR: &str = "STRIPE_HINT_TEST_SCENARIO";

static CUSTOMER: stripe::ClassMeta =
    stripe::ClassMeta { name: "stripe::Customer", object_name: Some("customer"), parents: &["stripe::ApiResource", "stripe::StripeObject"], is_api_resource: true, ..stripe::ClassMeta::DEFAULT };

/// Not a ported test: the body of the subprocess. Does nothing in a normal
/// test run.
#[test]
fn subprocess_entry() {
    let Ok(scenario) = std::env::var(SCENARIO_VAR) else {
        return;
    };
    match scenario.split_once(':') {
        // Loads the SDK without using it.
        _ if scenario == "load" => {}
        // Constructs N clients.
        Some(("clients", n)) => {
            for _ in 0..n.parse::<usize>().unwrap() {
                StripeClient::new(API_KEY).unwrap();
            }
        }
        // Sends a request the pre-client way, without ever constructing a
        // client. The request itself is allowed to fail; the hint is emitted
        // while the request is being prepared.
        _ if scenario == "request" => {
            stripe::Stripe::set_api_key(API_KEY);
            stripe::Stripe::set_api_base(common::mock_url());
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
            let _ = rt.block_on(stripe::api_resource::all(&CUSTOMER, stripe::Value::Null, ()));
        }
        _ => panic!("unknown scenario {scenario}"),
    }
}

/// A copy of this test binary that does not look like a cargo test harness.
fn plain_program() -> &'static Path {
    static PROGRAM: OnceLock<(tempfile::TempDir, PathBuf)> = OnceLock::new();
    let (_, path) = PROGRAM.get_or_init(|| {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(format!("sdk_user{}", std::env::consts::EXE_SUFFIX));
        std::fs::copy(std::env::current_exe().unwrap(), &path).unwrap();
        (dir, path)
    });
    path
}

struct Output {
    stderr: String,
}

/// Runs a scenario in a subprocess with a controlled env. Starts from the
/// current process env (minus CLAUDECODE, which is set whenever the suite
/// itself runs inside Claude Code), then overlays `extra`.
fn run_with_env(program: &Path, extra: &[(&str, &str)], scenario: &str) -> Output {
    let mut cmd = Command::new(program);
    cmd.args(["subprocess_entry", "--exact", "--nocapture", "--test-threads=1"]);
    cmd.env_remove("CLAUDECODE").env_remove("NEXTEST");
    cmd.envs(extra.iter().copied());
    cmd.env(SCENARIO_VAR, scenario);
    let out = cmd.output().expect("failed to start subprocess");
    assert!(out.status.success(), "subprocess failed: {}", String::from_utf8_lossy(&out.stderr));
    assert!(String::from_utf8_lossy(&out.stdout).contains("1 passed"), "subprocess did not run the scenario");
    Output { stderr: String::from_utf8_lossy(&out.stderr).into_owned() }
}

/// Loads the SDK in a subprocess without using it.
fn load_sdk(extra: &[(&str, &str)]) -> Output {
    run_with_env(plain_program(), extra, "load")
}

/// Loads the SDK in a subprocess and constructs `num_clients` clients.
fn construct_clients(extra: &[(&str, &str)], num_clients: usize) -> Output {
    run_with_env(plain_program(), extra, &format!("clients:{num_clients}"))
}

/// Loads the SDK in a subprocess and sends a request without a client.
fn request_without_client(extra: &[(&str, &str)]) -> Output {
    run_with_env(plain_program(), extra, "request")
}

#[test]
fn test_emits_nothing_when_sdk_is_merely_loaded() {
    let out = load_sdk(&[("CLAUDECODE", "1")]);
    assert_eq!(out.stderr, "");
}

#[test]
fn test_emits_nothing_when_composer_autoload_runs() {
    // There is only one way to load a Rust crate; see the porting notes.
    let out = load_sdk(&[("CLAUDECODE", "1")]);
    assert_eq!(out.stderr, "");
}

#[test]
fn test_emits_hint_when_claudecode_set() {
    let out = construct_clients(&[("CLAUDECODE", "1")], 1);
    assert!(out.stderr.contains(HINT), "{}", out.stderr);
}

#[test]
fn test_emits_hint_for_requests_made_without_a_client() {
    let out = request_without_client(&[("CLAUDECODE", "1")]);
    assert!(out.stderr.contains(HINT), "{}", out.stderr);
}

#[test]
fn test_hint_is_on_its_own_line() {
    let out = construct_clients(&[("CLAUDECODE", "1")], 1);
    let lines: Vec<&str> = out.stderr.split('\n').collect();
    assert!(lines.contains(&HINT), "{}", out.stderr);
}

#[test]
fn test_emits_hint_only_once_per_process() {
    let out = construct_clients(&[("CLAUDECODE", "1")], 3);
    assert_eq!(out.stderr.matches(HINT).count(), 1);
}

#[test]
fn test_does_not_emit_hint_when_no_claude_env_vars_set() {
    let out = construct_clients(&[], 1);
    assert!(!out.stderr.contains(HINT), "{}", out.stderr);
}

#[test]
fn test_does_not_emit_hint_when_claudecode_is_empty() {
    let out = construct_clients(&[("CLAUDECODE", "")], 1);
    assert!(!out.stderr.contains(HINT), "{}", out.stderr);
}

/// A client constructed inside a test harness process must not emit the
/// hint: harnesses parse a child's stderr rather than display it.
///
/// PHP relies on PHPUnit's process isolation failing the test on any child
/// stderr. Here the isolated child is this very harness binary (run from
/// cargo's `deps` directory, not the plain copy), and its stderr is checked.
#[test]
fn test_does_not_emit_hint_under_process_isolation() {
    let out = run_with_env(&std::env::current_exe().unwrap(), &[("CLAUDECODE", "1")], "clients:1");
    assert_eq!(out.stderr, "");
}
