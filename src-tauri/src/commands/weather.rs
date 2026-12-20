//! One serial forecast worker. Only the read and commit steps use SQLite.
use crate::{authorize, decode, emit_changed, now_ms, DatabaseWorker, MAIN};
use homebase::{
    weather::{self, PlaceSearch, Provider, WeatherSettings, WeatherView},
    AppError, ErrorCode, Result,
};
use std::{
    sync::mpsc::{self, RecvTimeoutError, SyncSender},
    thread,
    time::Duration,
};
use tauri::{AppHandle, Manager, WebviewWindow};
use tokio::sync::oneshot;

enum Wake {
    Settings,
    Manual(oneshot::Sender<Result<bool>>),
}
struct Scheduler(SyncSender<Wake>);

pub(super) fn settings_changed(window: &WebviewWindow) {
    // A full queue already guarantees a settings recheck.
    let _ = window.state::<Scheduler>().0.try_send(Wake::Settings);
}

pub fn setup(app: &mut tauri::App) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let (sender, receiver) = mpsc::sync_channel(2);
    app.manage(Scheduler(sender));
    let handle = app.handle().clone();
    thread::Builder::new()
        .name("homebase-weather".into())
        .spawn(move || {
            let provider = weather::open_meteo::provider();
            let db = handle.state::<DatabaseWorker>();
            loop {
                let next = tauri::async_runtime::block_on(db.call(|c| weather::next_refresh_at(c)));
                let wait = match next {
                    Ok(None) => match receiver.recv() {
                        Ok(wake) => Ok(wake),
                        Err(_) => break,
                    },
                    Ok(Some(at)) => receiver.recv_timeout(Duration::from_millis(
                        at.saturating_sub(now_ms())
                            .clamp(0, weather::REFRESH_EVERY_MS) as u64,
                    )),
                    Err(_) => {
                        // A busy profile must never cause a tight retry loop.
                        match receiver.recv_timeout(Duration::from_secs(30)) {
                            Err(RecvTimeoutError::Timeout) => continue,
                            other => other,
                        }
                    }
                };
                match wait {
                    Err(RecvTimeoutError::Disconnected) => break,
                    Ok(Wake::Settings) => continue,
                    Ok(Wake::Manual(reply)) => {
                        let _ = reply.send(refresh(&handle, &provider, true));
                    }
                    Err(RecvTimeoutError::Timeout) => {
                        if refresh(&handle, &provider, false).is_err() {
                            thread::sleep(Duration::from_secs(5));
                        }
                    }
                }
            }
        })?;
    Ok(())
}

fn refresh(app: &AppHandle, provider: &dyn Provider, manual: bool) -> Result<bool> {
    let db = app.state::<DatabaseWorker>();
    let job = tauri::async_runtime::block_on(db.call(move |c| {
        let now = now_ms();
        if !manual && weather::next_refresh_at(c)?.is_none_or(|at| at > now) {
            return Ok(None);
        }
        let revision = weather::settings(c)?.revision;
        Ok(weather::refresh_request(c, now, manual)?.map(|request| (revision, request)))
    }))?;
    let Some((revision, request)) = job else {
        return Ok(false);
    };
    let outcome = provider.forecast(&request);
    let changed = tauri::async_runtime::block_on(db.call(move |c| {
        if weather::settings(c)?.revision != revision {
            return Ok(false);
        }
        weather::record_result(c, &request, outcome, now_ms())
    }))?;
    if changed {
        emit_changed(app, "weather");
    }
    Ok(changed)
}

#[tauri::command]
pub async fn get_weather_settings(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
) -> Result<WeatherSettings> {
    authorize(window.label(), MAIN)?;
    db.call(|c| weather::settings(c)).await
}

#[tauri::command]
pub async fn update_weather_settings(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    update: serde_json::Value,
) -> Result<WeatherSettings> {
    authorize(window.label(), MAIN)?;
    let update = decode(update)?;
    let (saved, changed) = db
        .call(move |c| weather::update_settings(c, update, now_ms()))
        .await?;
    if changed {
        emit_changed(&window, "weather");
        settings_changed(&window);
    }
    Ok(saved)
}

#[tauri::command]
pub async fn get_weather(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
) -> Result<WeatherView> {
    authorize(window.label(), MAIN)?;
    db.call(|c| weather::view(c, now_ms())).await
}

#[tauri::command]
pub async fn refresh_weather(window: WebviewWindow) -> Result<bool> {
    authorize(window.label(), MAIN)?;
    let (send, receive) = oneshot::channel();
    window
        .state::<Scheduler>()
        .0
        .try_send(Wake::Manual(send))
        .map_err(|_| AppError::busy())?;
    receive
        .await
        .map_err(|_| AppError::new(ErrorCode::Unavailable))?
}

#[tauri::command]
pub async fn search_weather_places(
    window: WebviewWindow,
    query: serde_json::Value,
) -> Result<PlaceSearch> {
    authorize(window.label(), MAIN)?;
    let query = decode(query)?;
    let app = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let db = app.state::<DatabaseWorker>();
        let text =
            tauri::async_runtime::block_on(db.call(move |c| weather::place_query(c, &query)))?;
        Ok(weather::search_places(
            &weather::open_meteo::provider(),
            &text,
        ))
    })
    .await
    .map_err(|_| AppError::new(ErrorCode::Unavailable))?
}
