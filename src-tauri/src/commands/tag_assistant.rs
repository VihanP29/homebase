//! Optional on-device classification for a single standard Inbox capture.
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Mutex,
};

use homebase::{capture::inbox, AppError, ErrorCode, Result};
use serde::Deserialize;
use tauri::{Manager, WebviewWindow};

use crate::{authorize, decode, emit_changed, DatabaseWorker, MAIN};

// The low bit stores consent. Every change also advances the generation, so
// a result is discarded after disabling even if re-enabled in the meantime.
#[derive(Default)]
pub struct TagAssistant {
    consent: AtomicU64,
    running: Mutex<()>,
}

impl TagAssistant {
    fn enabled(&self) -> bool {
        self.consent.load(Ordering::SeqCst) & 1 == 1
    }

    fn update(&self, enabled: bool) {
        let mut current = self.consent.load(Ordering::SeqCst);
        while enabled != (current & 1 == 1) {
            match self.consent.compare_exchange(
                current,
                current.wrapping_add(1),
                Ordering::SeqCst,
                Ordering::SeqCst,
            ) {
                Ok(_) => break,
                Err(latest) => current = latest,
            }
        }
    }

    fn authorized(&self, generation: u64) -> Result<()> {
        if generation & 1 == 0 || self.consent.load(Ordering::SeqCst) != generation {
            return Err(AppError::new(ErrorCode::Permission));
        }
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Suggestion {
    id: String,
    expected_revision: i64,
}

#[tauri::command]
pub fn get_tag_assistant(window: WebviewWindow) -> Result<bool> {
    authorize(window.label(), MAIN)?;
    Ok(window.state::<TagAssistant>().enabled())
}

#[tauri::command]
pub fn set_tag_assistant(window: WebviewWindow, enabled: bool) -> Result<bool> {
    authorize(window.label(), MAIN)?;
    window.state::<TagAssistant>().update(enabled);
    emit_changed(&window, "settings");
    Ok(enabled)
}

#[tauri::command]
pub async fn suggest_capture_tags(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<Vec<String>> {
    authorize(window.label(), MAIN)?;
    let request: Suggestion = decode(request)?;
    let state = window.state::<TagAssistant>();
    let generation = state.consent.load(Ordering::SeqCst);
    state.authorized(generation)?;
    let text = db
        .call(move |db| {
            let item = inbox::get(db, &request.id)?.ok_or(AppError::new(ErrorCode::NotFound))?;
            if item.revision != request.expected_revision {
                return Err(AppError::new(ErrorCode::Conflict));
            }
            if item.privacy != homebase::capture::Privacy::Standard
                || item.state != inbox::State::Inbox
            {
                return Err(AppError::new(ErrorCode::Permission));
            }
            let text = item
                .text
                .filter(|text| !text.trim().is_empty())
                .ok_or(AppError::validation("text"))?;
            Ok(text.chars().take(640).collect::<String>())
        })
        .await?;

    let app = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<TagAssistant>();
        run_request(&state, generation, |still_allowed| {
            classify(&text, still_allowed)
        })
    })
    .await
    .map_err(|_| AppError::new(ErrorCode::Unavailable))?
}

fn run_request(
    state: &TagAssistant,
    generation: u64,
    provider: impl FnOnce(&dyn Fn() -> Result<()>) -> Result<String>,
) -> Result<Vec<String>> {
    let _guard = state.running.try_lock().map_err(|_| AppError::busy())?;
    let authorized = || state.authorized(generation);
    authorized()?;
    let response = provider(&authorized)?;
    authorized()?;
    Ok(suggested_tags(&response))
}

fn suggested_tags(text: &str) -> Vec<String> {
    const ALLOWED: &[&str] = &[
        "work",
        "study",
        "shopping",
        "home",
        "travel",
        "health",
        "reading",
        "hobby",
        "finance",
        "follow-up",
    ];
    let mut tags = Vec::new();
    for word in text.trim().split(',') {
        let tag = word.trim().to_ascii_lowercase();
        if ALLOWED.contains(&tag.as_str()) && !tags.contains(&tag) {
            tags.push(tag);
        }
        if tags.len() == 3 {
            break;
        }
    }
    tags
}

#[cfg(target_os = "macos")]
fn classify(text: &str, authorized: impl Fn() -> Result<()>) -> Result<String> {
    use std::{
        fs,
        io::Write,
        os::unix::fs::PermissionsExt,
        process::{Command, Stdio},
        thread,
        time::{Duration, Instant},
    };

    const HELPER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/tag-assistant"));
    let staging = tempfile::tempdir()?;
    let executable = staging.path().join("tag-assistant");
    fs::write(&executable, HELPER)?;
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o700))?;
    authorized()?;
    let mut child = Command::new(executable)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let send = child
        .stdin
        .take()
        .ok_or(AppError::new(ErrorCode::Unavailable))
        .and_then(|mut input| input.write_all(text.as_bytes()).map_err(Into::into));
    let result = send.and_then(|()| {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            authorized()?;
            if child.try_wait()?.is_some() {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err(AppError::new(ErrorCode::Unavailable));
            }
            thread::sleep(Duration::from_millis(50));
        }
    });
    if let Err(error) = result {
        let _ = child.kill();
        let _ = child.wait();
        return Err(error);
    }
    let output = child.wait_with_output()?;
    if !output.status.success() || output.stdout.iter().all(u8::is_ascii_whitespace) {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    String::from_utf8(output.stdout).map_err(|_| AppError::new(ErrorCode::Unavailable))
}

#[cfg(not(target_os = "macos"))]
fn classify(_: &str, _: impl Fn() -> Result<()>) -> Result<String> {
    Err(AppError::new(ErrorCode::Unavailable))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn consent_dies_with_the_session_and_invalidates_existing_generation() {
        let state = TagAssistant::default();
        assert!(state.authorized(0).is_err());
        state.update(true);
        let generation = state.consent.load(Ordering::SeqCst);
        assert!(state.authorized(generation).is_ok());
        state.update(false);
        assert!(state.authorized(generation).is_err());
        state.update(true);
        assert!(state.authorized(generation).is_err());
    }

    #[test]
    fn a_failed_or_disabled_provider_returns_no_suggestions() {
        let state = TagAssistant::default();
        assert_eq!(
            run_request(&state, 0, |_| panic!("disabled provider must not run"))
                .unwrap_err()
                .code,
            ErrorCode::Permission
        );
        state.update(true);
        let generation = state.consent.load(Ordering::SeqCst);
        assert_eq!(
            run_request(&state, generation, |_| Err(AppError::new(
                ErrorCode::Unavailable
            )))
            .unwrap_err()
            .code,
            ErrorCode::Unavailable,
        );
        assert_eq!(
            run_request(&state, generation, |_| {
                state.update(false);
                Ok("work".into())
            })
            .unwrap_err()
            .code,
            ErrorCode::Permission,
        );
    }

    #[test]
    fn output_is_limited_to_known_tags() {
        assert_eq!(
            suggested_tags("work, ReadIng, work, bogus, study, home"),
            ["work", "reading", "study"]
        );
        assert!(suggested_tags("none").is_empty());
    }
}
