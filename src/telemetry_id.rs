//! Port of `Stripe\TelemetryId`.

use std::path::MAIN_SEPARATOR_STR;
use std::sync::Mutex;

pub struct TelemetryId;

struct State {
    cached_id: Option<String>,
    loaded: bool,
}

static STATE: Mutex<State> = Mutex::new(State { cached_id: None, loaded: false });

/// `getenv()` treating unset, empty and non-UTF-8 values alike.
fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

fn join_path(segments: &[&str]) -> String {
    segments.join(MAIN_SEPARATOR_STR)
}

impl TelemetryId {
    /// A random identifier persisted in the user's Stripe config directory,
    /// or `None` when no config directory is available or writable.
    pub fn get() -> Option<String> {
        let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
        if state.loaded {
            return state.cached_id.clone();
        }
        state.loaded = true;
        state.cached_id = Self::load();
        state.cached_id.clone()
    }

    fn load() -> Option<String> {
        let config_dir = Self::get_config_dir()?;
        let file_path = join_path(&[&config_dir, "telemetry_id"]);

        if let Ok(content) = std::fs::read(&file_path) {
            let content = String::from_utf8_lossy(&content);
            let content = content.trim_matches([' ', '\n', '\r', '\t', '\u{0b}', '\0']);
            if !content.is_empty() {
                return Some(content.to_string());
            }
        }

        let id = hex::encode(rand::random::<[u8; 16]>());

        if !std::path::Path::new(&config_dir).is_dir() {
            let mut builder = std::fs::DirBuilder::new();
            builder.recursive(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            builder.create(&config_dir).ok()?;
        }
        std::fs::write(&file_path, &id).ok()?;

        Some(id)
    }

    pub fn get_config_dir() -> Option<String> {
        if cfg!(windows) {
            let app_data = env("APPDATA")?;
            return Some(join_path(&[&app_data, "Stripe"]));
        }

        if let Some(xdg) = env("XDG_CONFIG_HOME") {
            return Some(join_path(&[&xdg, "stripe"]));
        }

        let home = env("HOME")?;
        Some(join_path(&[&home, ".config", "stripe"]))
    }

    /// For testing only.
    pub fn reset() {
        let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
        state.cached_id = None;
        state.loaded = false;
    }
}
