//! Local review queue for untrusted macOS open-URL events. The queue never
//! opens a shared URL, accesses a named file or stores anything on arrival.

use std::sync::Mutex;

use homebase::{
    capture::{inbox, url, CaptureResult, Privacy},
    AppError, ErrorCode, Result,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Url, WebviewWindow};
use uuid::Uuid;

use super::capture::percent_decode;
use crate::{authorize, emit_changed, now_ms, DatabaseWorker, MAIN};

const MAX_PENDING: usize = 8;
const MAX_HANDOFF_BYTES: usize = 16_384;
const MAX_TEXT_BYTES: usize = 2_048;
const HANDOFF_EVENT: &str = "homebase://capture-handoff";

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Sender {
    Browser,
    Share,
}

#[derive(Clone, PartialEq, Eq, Serialize)]
struct Payload {
    sender: Sender,
    text: Option<String>,
    url: Option<String>,
}

#[derive(Clone, Serialize)]
pub struct Handoff {
    id: String,
    #[serde(flatten)]
    payload: Payload,
}

struct Review {
    handoff: Handoff,
    saving: bool,
}

#[derive(Default)]
pub struct HandoffQueue(Mutex<Vec<Review>>);

impl HandoffQueue {
    fn stage(&self, payload: Payload) -> Result<bool> {
        let mut queue = self.lock()?;
        if queue.len() >= MAX_PENDING || queue.iter().any(|entry| entry.handoff.payload == payload)
        {
            return Ok(false);
        }
        queue.push(Review {
            handoff: Handoff {
                id: Uuid::new_v4().to_string(),
                payload,
            },
            saving: false,
        });
        Ok(true)
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, Vec<Review>>> {
        self.0
            .lock()
            .map_err(|_| AppError::new(ErrorCode::Unexpected))
    }

    fn list(&self) -> Result<Vec<Handoff>> {
        Ok(self
            .lock()?
            .iter()
            .map(|review| review.handoff.clone())
            .collect())
    }

    fn begin_save(&self, id: &str) -> Result<Handoff> {
        let mut queue = self.lock()?;
        let index = review_index(&queue, id)?;
        queue[index].saving = true;
        Ok(queue[index].handoff.clone())
    }

    fn complete_save(&self, id: &str, success: bool) -> Result<()> {
        let mut queue = self.lock()?;
        if let Some(index) = queue.iter().position(|entry| entry.handoff.id == id) {
            if success {
                queue.remove(index);
            } else {
                queue[index].saving = false;
            }
        }
        Ok(())
    }

    fn discard(&self, id: &str) -> Result<()> {
        let mut queue = self.lock()?;
        let index = review_index(&queue, id)?;
        queue.remove(index);
        Ok(())
    }
}

fn review_index(queue: &[Review], id: &str) -> Result<usize> {
    let index = queue
        .iter()
        .position(|entry| entry.handoff.id == id)
        .ok_or(AppError::new(ErrorCode::NotFound))?;
    if queue[index].saving {
        return Err(AppError::new(ErrorCode::Conflict));
    }
    Ok(index)
}

fn parse(input: &Url) -> Option<Payload> {
    if input.as_str().len() > MAX_HANDOFF_BYTES
        || input.scheme() != "homebase-capture"
        || input.host_str() != Some("review")
        || input.path() != "/v1"
        || !input.username().is_empty()
        || input.password().is_some()
        || input.port().is_some()
        || input.fragment().is_some()
    {
        return None;
    }
    let mut sender = None;
    let mut text = None;
    let mut shared_url = None;
    for pair in input.query()?.split('&') {
        let (key, value) = pair.split_once('=')?;
        let value = percent_decode(&value.replace('+', " "))?;
        match key {
            "sender" if sender.is_none() => {
                sender = Some(match value.as_str() {
                    "browser" => Sender::Browser,
                    "share" => Sender::Share,
                    _ => return None,
                })
            }
            "text"
                if text.is_none()
                    && !value.trim().is_empty()
                    && value.len() <= MAX_TEXT_BYTES
                    && !value
                        .chars()
                        .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\r' | '\t')) =>
            {
                text = Some(value.trim().to_owned());
            }
            "url" if shared_url.is_none() && value.len() <= url::MAX_URL_CHARS => {
                shared_url = Some(url::parse(&value)?.original);
            }
            _ => return None,
        }
    }
    let sender = sender?;
    if (text.is_none() && shared_url.is_none())
        || (sender == Sender::Browser && shared_url.is_none())
    {
        return None;
    }
    Some(Payload {
        sender,
        text,
        url: shared_url,
    })
}

impl Handoff {
    fn capture(self, privacy: Privacy) -> inbox::NewCapture {
        inbox::NewCapture {
            id: self.id,
            text: self.payload.text,
            url: self.payload.url,
            attachment_id: None,
            source: inbox::Source::QuickCapture,
            privacy,
            tags: Vec::new(),
            convert: None,
        }
    }
}

pub fn on_opened(app: &AppHandle, urls: &[Url]) {
    let queue = app.state::<HandoffQueue>();
    let mut any = false;
    for url in urls.iter().take(MAX_PENDING) {
        if let Some(payload) = parse(url) {
            any |= queue.stage(payload).unwrap_or(false);
        }
    }
    if any {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.show();
            let _ = window.unminimize();
            let _ = window.set_focus();
            let _ = app.emit_to(window.label(), HANDOFF_EVENT, ());
        }
    }
}

#[tauri::command]
pub fn get_capture_handoffs(
    window: WebviewWindow,
    queue: tauri::State<'_, HandoffQueue>,
) -> Result<Vec<Handoff>> {
    authorize(window.label(), MAIN)?;
    queue.list()
}

#[tauri::command]
pub fn discard_capture_handoff(
    window: WebviewWindow,
    queue: tauri::State<'_, HandoffQueue>,
    id: String,
) -> Result<()> {
    authorize(window.label(), MAIN)?;
    queue.discard(&id)
}

#[tauri::command]
pub async fn save_capture_handoff(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    queue: tauri::State<'_, HandoffQueue>,
    id: String,
    private: bool,
) -> Result<CaptureResult> {
    authorize(window.label(), MAIN)?;
    let request = queue.begin_save(&id)?.capture(if private {
        Privacy::Private
    } else {
        Privacy::Standard
    });
    let result = db
        .call(move |connection| inbox::capture(connection, request, now_ms()))
        .await;
    queue.complete_save(&id, result.is_ok())?;
    if result.as_ref().is_ok_and(|result| result.created) {
        emit_changed(&window, "capture");
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use homebase::db::Profile;

    fn browser() -> Url {
        Url::parse("homebase-capture://review/v1?sender=browser&text=Coffee+%26+tea&url=https%3A%2F%2Fexample.test%2F%3Fq%3D%2523%23part").unwrap()
    }

    #[test]
    fn accepts_only_the_bounded_review_protocol() {
        let payload = parse(&browser()).unwrap();
        assert_eq!(payload.text.as_deref(), Some("Coffee & tea"));
        assert_eq!(
            payload.url.as_deref(),
            Some("https://example.test/?q=%23#part")
        );
        let share =
            Url::parse("homebase-capture://review/v1?sender=share&text=First%0ASecond").unwrap();
        assert_eq!(
            parse(&share).unwrap().text.as_deref(),
            Some("First\nSecond")
        );
        for invalid in [
            "file:///tmp/capture",
            "https://review/v1?sender=share&text=Example",
            "homebase-capture://review/v2?sender=share&text=Example",
            "homebase-capture://someone@review/v1?sender=share&text=Example",
            "homebase-capture://review:443/v1?sender=share&text=Example",
            "homebase-capture://review/v1?sender=share&text=Example#fragment",
            "homebase-capture://review/v1?sender=browser&text=Title",
            "homebase-capture://review/v1?sender=share&url=file%3A%2F%2F%2Ftmp%2Fa",
            "homebase-capture://review/v1?sender=share&url=https%3A%2F%2Fu%3Ap%40example.test",
            "homebase-capture://review/v1?sender=share&text=First&text=Second",
            "homebase-capture://review/v1?sender=share&text=First%00Second",
            "homebase-capture://review/v1?sender=share&text=Bad%FF",
            "homebase-capture://review/v1?sender=share&text=Bad%ZZ",
            "homebase-capture://review/v1?sender=share&text=%20",
            "homebase-capture://review/v1?sender=share&redirect=https%3A%2F%2Fexample.test",
        ] {
            assert!(parse(&Url::parse(invalid).unwrap()).is_none(), "{invalid}");
        }
        let huge = format!(
            "homebase-capture://review/v1?sender=share&text={}",
            "x".repeat(MAX_TEXT_BYTES + 1)
        );
        assert!(parse(&Url::parse(&huge).unwrap()).is_none());
    }

    #[test]
    fn queue_is_bounded_deduplicated_and_claims_exclude_discard() {
        let queue = HandoffQueue::default();
        let payload = parse(&browser()).unwrap();
        assert!(queue.stage(payload.clone()).unwrap());
        assert!(!queue.stage(payload.clone()).unwrap());
        for n in 1..MAX_PENDING {
            assert!(queue
                .stage(Payload {
                    text: Some(n.to_string()),
                    ..payload.clone()
                })
                .unwrap());
        }
        assert!(!queue
            .stage(Payload {
                text: Some("Extra".into()),
                ..payload
            })
            .unwrap());
        let id = &queue.list().unwrap()[0].id;
        queue.begin_save(id).unwrap();
        assert_eq!(queue.discard(id).unwrap_err().code, ErrorCode::Conflict);
        queue.complete_save(id, false).unwrap();
        queue.discard(id).unwrap();
        assert_eq!(queue.list().unwrap().len(), MAX_PENDING - 1);
    }

    #[test]
    fn persistence_only_follows_claim_and_uses_the_existing_capture_workflow() {
        let temp = tempfile::tempdir().unwrap();
        let profile = Profile::lock(temp.path()).unwrap();
        let mut db = profile.open().unwrap();
        let queue = HandoffQueue::default();
        queue.stage(parse(&browser()).unwrap()).unwrap();
        assert!(inbox::overview(&db).unwrap().items.is_empty());

        let id = &queue.list().unwrap()[0].id;
        let handoff = queue.begin_save(id).unwrap();
        let saved =
            inbox::capture(&mut db, handoff.clone().capture(Privacy::Private), 100).unwrap();
        assert!(saved.created);
        assert_eq!(saved.item.text.as_deref(), Some("Coffee & tea"));
        assert_eq!(saved.item.privacy, Privacy::Private);
        assert_eq!(saved.item.source, inbox::Source::QuickCapture);
        assert_eq!(
            saved.item.url.as_deref(),
            Some("https://example.test/?q=%23#part")
        );
        assert!(
            !inbox::capture(&mut db, handoff.capture(Privacy::Private), 101)
                .unwrap()
                .created
        );
        queue.complete_save(id, true).unwrap();
        assert!(queue.list().unwrap().is_empty());
        assert_eq!(inbox::overview(&db).unwrap().items.len(), 1);
    }
    #[test]
    fn selected_files_remain_managed_and_keep_the_gesture_source() {
        let temp = tempfile::tempdir().unwrap();
        let profile = Profile::lock(temp.path()).unwrap();
        let mut db = profile.open().unwrap();
        let data = b"Synthetic capture attachment";
        for source in [
            inbox::Source::Paste,
            inbox::Source::Drop,
            inbox::Source::FileImport,
        ] {
            let file_id = Uuid::new_v4().to_string();
            let (file, created) =
                homebase::capture::attachments::store(&mut db, &file_id, "sample.txt", data, 100)
                    .unwrap();
            assert!(created);
            let saved = inbox::capture(
                &mut db,
                inbox::NewCapture {
                    id: Uuid::new_v4().to_string(),
                    text: None,
                    url: None,
                    attachment_id: Some(file.id),
                    source,
                    privacy: Privacy::Standard,
                    tags: vec![],
                    convert: None,
                },
                101,
            )
            .unwrap();
            assert_eq!(saved.item.source, source);
            assert_eq!(
                homebase::capture::attachments::read(&db, &file_id)
                    .unwrap()
                    .1,
                data
            );
        }
        assert_eq!(inbox::overview(&db).unwrap().items.len(), 3);
    }
}
