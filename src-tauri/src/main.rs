#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::{
    path::{Path, PathBuf},
    sync::{
        mpsc::{self, SyncSender, TrySendError},
        Mutex,
    },
    thread::{self, JoinHandle},
};

mod commands;

use homebase::{
    db::Profile,
    settings::{self, Settings, SettingsUpdate},
    AppError, ErrorCode, Result,
};
use rusqlite::Connection;
use serde::Serialize;
use tauri::{
    webview::NewWindowResponse, Emitter, Manager, Runtime, WebviewWindow, WebviewWindowBuilder,
};
use tokio::sync::oneshot;

/// The worker's open profile: the only connection plus the profile lock.
pub(crate) type Opened = (Connection, Profile);
type Job = Box<dyn FnOnce(&Path, &mut Option<Opened>) + Send>;

fn open_profile(root: &Path, active: &mut Option<Opened>) -> Result<()> {
    if active.is_none() {
        let profile = Profile::lock(root)?;
        let connection = profile.open()?;
        *active = Some((connection, profile));
    }
    Ok(())
}

pub(crate) struct DatabaseWorker {
    sender: Mutex<Option<SyncSender<Job>>>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl DatabaseWorker {
    fn start(root: PathBuf) -> std::io::Result<Self> {
        let (sender, receiver) = mpsc::sync_channel::<Job>(8);
        let thread = thread::Builder::new()
            .name("homebase-sqlite".into())
            .spawn(move || {
                let mut active = None;
                for job in receiver {
                    job(&root, &mut active);
                }
            })?;
        Ok(Self {
            sender: Mutex::new(Some(sender)),
            thread: Mutex::new(Some(thread)),
        })
    }

    fn submit<T: Send + 'static>(
        &self,
        job: impl FnOnce(&Path, &mut Option<Opened>) -> Result<T> + Send + 'static,
    ) -> Result<oneshot::Receiver<Result<T>>> {
        let (send, receive) = oneshot::channel();
        let sender = self
            .sender
            .lock()
            .map_err(|_| AppError::new(ErrorCode::Unexpected))?;
        sender
            .as_ref()
            .ok_or(AppError::new(ErrorCode::Unavailable))?
            .try_send(Box::new(move |root, active| {
                let _ = send.send(job(root, active));
            }))
            .map_err(|error| match error {
                TrySendError::Full(_) => AppError::busy(),
                TrySendError::Disconnected(_) => AppError::new(ErrorCode::Unavailable),
            })?;
        Ok(receive)
    }

    /// Runs a use case on the profile's connection, opening it on first use.
    pub(crate) async fn call<T: Send + 'static>(
        &self,
        query: impl FnOnce(&mut Connection) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let receive = self.submit(move |root, active| {
            open_profile(root, active)?;
            let (connection, _) = active
                .as_mut()
                .ok_or(AppError::new(ErrorCode::Unavailable))?;
            query(connection)
        })?;
        receive
            .await
            .map_err(|_| AppError::new(ErrorCode::Unavailable))?
    }

    /// Exclusive profile maintenance (backup restore). The job may close and
    /// must leave `active` reopened or empty; the next call reopens it.
    pub(crate) async fn maintain<T: Send + 'static>(
        &self,
        job: impl FnOnce(&Path, &mut Option<Opened>) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let receive = self.submit(move |root, active| {
            open_profile(root, active)?;
            job(root, active)
        })?;
        receive
            .await
            .map_err(|_| AppError::new(ErrorCode::Unavailable))?
    }

    fn shutdown(&self) {
        if let Ok(mut sender) = self.sender.lock() {
            drop(sender.take());
        }
        if let Ok(mut thread) = self.thread.lock() {
            if let Some(thread) = thread.take() {
                let _ = thread.join();
            }
        }
    }
}

/// Windows allowed to call a command. Capture-window commands opt in to
/// `CAPTURE`; everything else is main-window only.
pub(crate) const MAIN: &[&str] = &["main"];
#[allow(dead_code)] // Used by capture commands (Agent B).
pub(crate) const MAIN_AND_CAPTURE: &[&str] = &["main", "capture"];

pub(crate) fn authorize(label: &str, allowed: &[&str]) -> Result<()> {
    if allowed.contains(&label) {
        Ok(())
    } else {
        Err(AppError::new(ErrorCode::Permission))
    }
}

/// Payload-free invalidation. Scopes: settings, tasks, capture, layout, search.
#[derive(Clone, Serialize)]
pub(crate) struct Changed {
    scope: &'static str,
}

/// Notifies every Homebase window after a commit. A missed event is reconciled
/// by the focus refresh, so emission failure is not a write failure.
pub(crate) fn emit_changed<R: Runtime>(emitter: &impl Emitter<R>, scope: &'static str) {
    let _ = emitter.emit("homebase://changed", Changed { scope });
}

pub(crate) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

pub(crate) fn decode<T: serde::de::DeserializeOwned>(value: serde_json::Value) -> Result<T> {
    serde_json::from_value(value).map_err(|_| AppError::validation("request"))
}

/// Applies Homebase's navigation restrictions to any window it creates:
/// bundled pages (or the dev server) only, and no new windows.
pub(crate) fn secured<'a, R: Runtime, M: Manager<R>>(
    builder: WebviewWindowBuilder<'a, R, M>,
) -> WebviewWindowBuilder<'a, R, M> {
    builder
        .on_navigation(|url| {
            let local = url.scheme() == "tauri"
                && url.host_str() == Some("localhost")
                && url.port().is_none();
            // `tauri::is_dev()` follows Tauri's own build flag, which the CLI
            // sets for bundles; the crate's `custom-protocol` feature is not.
            let dev = tauri::is_dev()
                && url.scheme() == "http"
                && url.host_str() == Some("127.0.0.1")
                && url.port() == Some(1420);
            (local || dev) && url.username().is_empty() && url.password().is_none()
        })
        .on_new_window(|_, _| NewWindowResponse::Deny)
        // Homebase uses HTML5 drag and drop (tasks, sidebar, planner,
        // calendar) and reads dropped files from `DataTransfer`. Tauri's native
        // drop handler would swallow those events on macOS.
        .disable_drag_drop_handler()
}

/// Accepts only absolute http(s) URLs without credentials (shared contract).
pub(crate) fn external_url(value: &str) -> Result<tauri::Url> {
    let url = tauri::Url::parse(value).map_err(|_| AppError::validation("url"))?;
    let allowed = value.len() <= 2048
        && matches!(url.scheme(), "http" | "https")
        && url.host_str().is_some()
        && url.username().is_empty()
        && url.password().is_none();
    if allowed {
        Ok(url)
    } else {
        Err(AppError::validation("url"))
    }
}

/// Opens a validated web link in the default browser. The webview itself never
/// navigates away from bundled pages.
#[tauri::command]
async fn open_external_url(window: WebviewWindow, url: String) -> Result<()> {
    authorize(window.label(), MAIN)?;
    let url = external_url(&url)?;
    if !cfg!(target_os = "macos") {
        return Err(AppError::new(ErrorCode::Unavailable));
    }
    let status = std::process::Command::new("/usr/bin/open")
        .arg(url.as_str())
        .status()
        .map_err(|_| AppError::new(ErrorCode::Unavailable))?;
    if status.success() {
        Ok(())
    } else {
        Err(AppError::new(ErrorCode::Unavailable))
    }
}

#[tauri::command]
async fn get_settings(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
) -> Result<Settings> {
    authorize(window.label(), MAIN)?;
    db.call(|connection| settings::read(connection)).await
}

#[tauri::command]
async fn update_settings(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    update: serde_json::Value,
) -> Result<Settings> {
    authorize(window.label(), MAIN)?;
    let update: SettingsUpdate =
        serde_json::from_value(update).map_err(|_| AppError::validation("update"))?;
    let (settings, changed) = db
        .call(move |connection| settings::update(connection, update))
        .await?;
    if changed {
        // Commit already succeeded. Returning a write error would invite a retry.
        emit_changed(&window, "settings");
    }
    Ok(settings)
}

fn main() {
    let app = tauri::Builder::default()
        // Native notifications are sent from Rust only (reminders, Agent G);
        // no notification permission is granted to any webview.
        .plugin(tauri_plugin_notification::init())
        .manage(commands::capture_handoff::HandoffQueue::default())
        .setup(|app| {
            // Bundles use the per-identifier app data folder; only `tauri dev`
            // uses the repository's `.homebase-dev` profile.
            let root = if !tauri::is_dev() {
                app.path().app_data_dir()?
            } else {
                PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.homebase-dev")
            };
            app.manage(DatabaseWorker::start(root)?);
            let main = app
                .config()
                .app
                .windows
                .iter()
                .find(|window| window.label == "main" && !window.create)
                .ok_or("missing manually created main window configuration")?;
            let main = secured(WebviewWindowBuilder::from_config(app, main)?).build()?;
            commands::desktop::setup(&main);
            // Owner hooks: plugins, extra windows and startup reconciliation.
            app.manage(commands::tag_assistant::TagAssistant::default());
            commands::capture::setup(app)?;
            commands::layout::setup(app)?;
            commands::calendar::setup(app)?;
            commands::planner::setup(app)?;
            commands::reminders::setup(app)?;
            commands::projects::setup(app)?;
            commands::boards::setup(app)?;
            commands::resources::setup(app)?;
            commands::learning::setup(app)?;
            commands::explore::setup(app)?;
            commands::recommendations::setup(app)?;
            commands::library::setup(app)?;
            commands::journal::setup(app)?;
            commands::timeline::setup(app)?;
            commands::reviews::setup(app)?;
            commands::goals::setup(app)?;
            commands::finance::setup(app)?;
            commands::shopping::setup(app)?;
            commands::weather::setup(app)?;
            commands::utilities::setup(app)?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            update_settings,
            commands::desktop::get_desktop_settings,
            commands::desktop::update_desktop_settings,
            open_external_url,
            commands::tag_assistant::get_tag_assistant,
            commands::tag_assistant::set_tag_assistant,
            commands::tag_assistant::suggest_capture_tags,
            // Lead (backup and restore)
            commands::data::preview_portable_export,
            commands::data::write_portable_export,
            commands::data::reveal_portable_exports,
            commands::data::list_backups,
            commands::data::create_backup,
            commands::data::restore_backup,
            commands::data::reveal_backups,
            // Agent A (tasks)
            commands::tasks::get_tasks,
            commands::tasks::get_archived_tasks,
            commands::tasks::get_task_history,
            commands::tasks::create_task,
            commands::tasks::edit_task,
            commands::tasks::set_task_status,
            commands::tasks::set_task_stage,
            commands::tasks::archive_task,
            commands::tasks::duplicate_task,
            commands::tasks::add_task_dependency,
            commands::tasks::remove_task_dependency,
            commands::tasks::move_tasks,
            commands::tasks::reschedule_tasks,
            commands::tasks::set_tasks_status,
            commands::tasks::archive_tasks,
            commands::tasks::restore_task,
            commands::tasks::delete_tasks,
            commands::tasks::create_area,
            commands::tasks::edit_area,
            commands::tasks::reorder_areas,
            commands::tasks::set_area_archived,
            commands::tasks::create_list,
            commands::tasks::edit_list,
            commands::tasks::reorder_lists,
            commands::tasks::set_list_archived,
            // Agent B (capture)
            commands::capture::get_inbox,
            commands::capture::get_capture_destinations,
            commands::capture_handoff::get_capture_handoffs,
            commands::capture_handoff::save_capture_handoff,
            commands::capture_handoff::discard_capture_handoff,
            commands::capture::capture_item,
            commands::capture::convert_inbox_items,
            commands::capture::archive_inbox_items,
            commands::capture::tag_inbox_items,
            commands::capture::set_inbox_item_privacy,
            commands::capture::upload_attachment,
            commands::capture::read_attachment,
            commands::capture::get_notes,
            commands::capture::create_note,
            commands::capture::edit_note,
            commands::capture::archive_note,
            commands::capture::attach_note_file,
            commands::capture::get_capture_shortcut,
            commands::capture::update_capture_shortcut,
            commands::capture::show_capture_window,
            commands::capture::hide_capture_window,
            // Agent C (layout)
            commands::layout::get_layout,
            commands::layout::save_layout,
            commands::layout::reset_layout,
            commands::layout::get_navigation,
            commands::layout::save_navigation,
            // Agent D (search)
            commands::search::search,
            // M2 shared contract (lead)
            commands::schedule::get_time_blocks,
            commands::schedule::get_task_time_blocks,
            commands::schedule::create_time_block,
            commands::schedule::edit_time_block,
            commands::schedule::reschedule_time_block,
            commands::schedule::delete_time_block,
            // M2 Agent E (calendar)
            commands::calendar::get_calendar_occurrences,
            commands::calendar::get_calendar_event,
            commands::calendar::get_task_calendar_events,
            commands::calendar::create_calendar_event,
            commands::calendar::edit_calendar_event,
            commands::calendar::move_calendar_event,
            commands::calendar::delete_calendar_event,
            commands::calendar::import_calendar_ics,
            commands::calendar::export_calendar_ics,
            commands::calendar::list_external_calendars,
            commands::calendar::connect_external_calendar,
            commands::calendar::set_external_calendar_enabled,
            commands::calendar::remove_external_calendar,
            commands::calendar::preview_external_calendar,
            commands::calendar::refresh_external_calendar,
            // M2 Agent F (planner)
            commands::planner::get_planner_day,
            commands::planner::save_daily_plan,
            commands::planner::start_focus_session,
            commands::planner::change_focus_session,
            commands::planner::submit_daily_review,
            // M2 Agent G (recurrence, reminders)
            commands::reminders::get_reminders,
            commands::reminders::get_task_reminders,
            commands::reminders::create_reminder,
            commands::reminders::edit_reminder,
            commands::reminders::snooze_reminder,
            commands::reminders::dismiss_reminder,
            commands::reminders::acknowledge_missed_reminders,
            commands::reminders::delete_reminder,
            commands::reminders::get_notification_settings,
            commands::reminders::update_notification_settings,
            commands::reminders::send_test_notification,
            commands::reminders::get_task_recurrence,
            commands::reminders::create_task_series,
            commands::reminders::edit_task_series,
            commands::reminders::set_task_series_state,
            commands::reminders::detach_task_occurrence,
            commands::reminders::skip_task_occurrence,
            // M3 Agent H (projects)
            commands::projects::get_projects,
            commands::projects::get_project,
            commands::projects::get_task_project,
            commands::projects::get_milestone_project,
            commands::projects::get_project_activity,
            commands::projects::get_milestones_in_range,
            commands::projects::create_project,
            commands::projects::edit_project,
            commands::projects::set_project_archived,
            commands::projects::create_milestone,
            commands::projects::edit_milestone,
            commands::projects::set_milestone_status,
            commands::projects::set_milestone_archived,
            commands::projects::create_project_task,
            commands::projects::set_task_project,
            commands::projects::capture_to_project,
            commands::projects::create_project_objective,
            commands::projects::edit_project_objective,
            commands::projects::delete_project_objective,
            commands::projects::create_project_phase,
            commands::projects::edit_project_phase,
            commands::projects::delete_project_phase,
            commands::projects::create_project_decision,
            commands::projects::edit_project_decision,
            // M3 Agent I (boards)
            commands::boards::get_boards,
            commands::boards::get_board,
            commands::boards::create_board,
            commands::boards::rename_board,
            commands::boards::set_board_pinned,
            commands::boards::reorder_boards,
            commands::boards::move_board,
            commands::boards::set_board_archived,
            commands::boards::save_board_viewport,
            commands::boards::apply_board_template,
            commands::boards::create_board_item,
            commands::boards::update_board_items,
            commands::boards::edit_board_item,
            commands::boards::remove_board_items,
            commands::boards::set_board_task_status,
            commands::boards::convert_inbox_to_card,
            commands::boards::get_placeable,
            commands::boards::create_board_connector,
            commands::boards::edit_board_connector,
            commands::boards::delete_board_connector,
            // M3 Agent J (resources)
            commands::resources::get_library,
            commands::resources::get_project_resources,
            commands::resources::create_resource,
            commands::resources::edit_resource,
            commands::resources::set_resource_flags,
            commands::resources::archive_resource,
            commands::resources::record_resource_opened,
            commands::resources::link_resource_project,
            commands::resources::unlink_resource_project,
            commands::resources::convert_inbox_to_resource,
            // M4 Agent K (learning)
            commands::learning::get_learning,
            commands::learning::get_learning_topic,
            commands::learning::get_project_topics,
            commands::learning::get_inbox_topic,
            commands::learning::create_learning_topic,
            commands::learning::edit_learning_topic,
            commands::learning::set_learning_topic_state,
            commands::learning::set_learning_topic_archived,
            commands::learning::set_learning_topic_queued,
            commands::learning::reorder_learning_queue,
            commands::learning::create_knowledge_board,
            commands::learning::link_learning_topic_project,
            commands::learning::link_learning_topic_resource,
            commands::learning::link_learning_topics,
            commands::learning::capture_learning_note,
            commands::learning::link_learning_note,
            commands::learning::create_learning_item,
            commands::learning::edit_learning_item,
            commands::learning::delete_learning_item,
            commands::learning::create_learning_path,
            commands::learning::edit_learning_path,
            commands::learning::set_learning_path_archived,
            commands::learning::start_learning_session,
            commands::learning::save_learning_session,
            commands::learning::finish_learning_session,
            commands::learning::discard_learning_session,
            commands::learning::edit_learning_settings,
            commands::learning::convert_inbox_to_topic,
            // M4 Agent L (explore)
            commands::explore::get_explore,
            commands::explore::create_explore_item,
            commands::explore::edit_explore_item,
            commands::explore::set_explore_bookmarked,
            commands::explore::set_explore_state,
            commands::explore::archive_explore_item,
            commands::explore::record_explore_viewed,
            commands::explore::save_explore_to_library,
            commands::explore::convert_explore_item,
            commands::explore::convert_inbox_to_explore,
            // M4 Agent M (recommendations)
            commands::recommendations::get_free_time_suggestions,
            commands::recommendations::get_related_suggestions,
            commands::recommendations::get_rediscovery,
            commands::recommendations::record_recommendation_feedback,
            commands::recommendations::undo_recommendation_feedback,
            commands::recommendations::get_recommendation_settings,
            commands::recommendations::update_recommendation_settings,
            commands::recommendations::reset_recommendation_history,
            commands::recommendations::get_hidden_recommendations,
            commands::recommendations::restore_recommendation,
            // M4 Agent N (library)
            commands::library::get_library_overview,
            commands::library::get_resource_enrichment,
            commands::library::get_recent_resources,
            commands::library::create_collection,
            commands::library::edit_collection,
            commands::library::archive_collection,
            commands::library::reorder_collections,
            commands::library::add_to_collection,
            commands::library::remove_from_collection,
            commands::library::reorder_collection,
            commands::library::set_resource_details,
            commands::library::create_annotation,
            commands::library::edit_annotation,
            commands::library::delete_annotation,
            commands::library::link_resource_topic,
            commands::library::unlink_resource_topic,
            commands::library::link_resource_note,
            commands::library::unlink_resource_note,
            commands::library::dismiss_duplicate_hint,
            // M5 Agent O (journal)
            commands::journal::get_journal_month,
            commands::journal::get_journal_entry,
            commands::journal::get_journal_status,
            commands::journal::search_journal,
            commands::journal::get_journal_day_activity,
            commands::journal::get_journal_link_targets,
            commands::journal::get_journal_templates,
            commands::journal::create_journal_entry,
            commands::journal::edit_journal_entry,
            commands::journal::archive_journal_entry,
            commands::journal::delete_journal_entry,
            commands::journal::create_journal_template,
            commands::journal::edit_journal_template,
            commands::journal::delete_journal_template,
            // M5 Agent P (timeline)
            commands::timeline::get_timeline,
            commands::timeline::get_timeline_heatmap,
            commands::timeline::get_timeline_settings,
            commands::timeline::update_timeline_settings,
            commands::timeline::create_timeline_entry,
            commands::timeline::edit_timeline_entry,
            commands::timeline::delete_timeline_entry,
            commands::timeline::set_timeline_event_hidden,
            commands::timeline::delete_timeline_event,
            commands::timeline::export_timeline,
            // M5 Agent Q (reviews)
            commands::reviews::get_weekly_reset,
            commands::reviews::get_weekly_review,
            commands::reviews::start_weekly_review,
            commands::reviews::edit_weekly_review,
            commands::reviews::complete_weekly_review,
            commands::reviews::save_weekly_reflection_to_journal,
            commands::reviews::set_weekly_priority_done,
            commands::reviews::reschedule_review_task,
            commands::reviews::archive_review_capture,
            commands::reviews::archive_review_explore_item,
            commands::reviews::compare_weekly_reviews,
            commands::reviews::update_weekly_review_settings,
            commands::reviews::get_weekly_objectives,
            commands::reviews::get_daily_review_extras,
            // M5 Agent R (goals)
            commands::goals::get_goals,
            commands::goals::create_goal,
            commands::goals::edit_goal,
            commands::goals::set_goal_state,
            commands::goals::set_goal_progress,
            commands::goals::archive_goal,
            commands::goals::set_goal_link,
            commands::goals::create_habit,
            commands::goals::edit_habit,
            commands::goals::set_habit_paused,
            commands::goals::archive_habit,
            commands::goals::log_habit_day,
            commands::goals::unlog_habit_day,
            commands::goals::get_habit_history,
            // M6 Agent S (finance)
            commands::finance::finance_overview,
            commands::finance::finance_settings,
            commands::finance::finance_get_transaction,
            commands::finance::finance_update_settings,
            commands::finance::finance_create_category,
            commands::finance::finance_edit_category,
            commands::finance::finance_archive_category,
            commands::finance::finance_create_transaction,
            commands::finance::finance_edit_transaction,
            commands::finance::finance_archive_transaction,
            commands::finance::finance_create_budget,
            commands::finance::finance_edit_budget,
            commands::finance::finance_delete_budget,
            commands::finance::finance_copy_budgets,
            commands::finance::finance_create_bill,
            commands::finance::finance_edit_bill,
            commands::finance::finance_archive_bill,
            commands::finance::finance_mark_paid,
            commands::finance::finance_save_goal,
            commands::finance::finance_archive_goal,
            commands::finance::finance_add_contribution,
            commands::finance::finance_edit_contribution,
            commands::finance::finance_delete_contribution,
            commands::finance::finance_save_plan,
            commands::finance::finance_archive_plan,
            commands::finance::finance_preview_import,
            commands::finance::finance_import_csv,
            commands::finance::finance_export_csv,
            // M6 Agent T (shopping)
            commands::shopping::get_shopping,
            commands::shopping::create_shopping_item,
            commands::shopping::edit_shopping_item,
            commands::shopping::move_shopping_item,
            commands::shopping::reorder_shopping_items,
            commands::shopping::archive_shopping_item,
            commands::shopping::mark_shopping_purchased,
            commands::shopping::set_shopping_status,
            commands::shopping::confirm_shopping_expense,
            commands::shopping::set_shopping_rediscovery,
            commands::shopping::convert_inbox_to_shopping,
            // M6 Agent U (weather)
            commands::weather::get_weather_settings,
            commands::weather::update_weather_settings,
            commands::weather::get_weather,
            commands::weather::refresh_weather,
            commands::weather::search_weather_places,
            // M6 Agent V (utilities)
            commands::utilities::get_utilities,
            commands::utilities::get_utility_boards,
            commands::utilities::create_utility_countdown,
            commands::utilities::edit_utility_countdown,
            commands::utilities::archive_utility_countdown,
            commands::utilities::delete_utility_countdown,
            commands::utilities::create_utility_photo,
            commands::utilities::edit_utility_photo,
            commands::utilities::delete_utility_photo,
            commands::utilities::reorder_utility_photos,
            commands::utilities::create_utility_link,
            commands::utilities::edit_utility_link,
            commands::utilities::delete_utility_link,
            commands::utilities::reorder_utility_links,
            commands::utilities::import_utility_links,
        ])
        .build(tauri::generate_context!())
        .expect("start Homebase");
    app.run(|handle, event| {
        commands::desktop::run(handle, &event);
        #[cfg(target_os = "macos")]
        if let tauri::RunEvent::Opened { urls } = &event {
            commands::capture_handoff::on_opened(handle, urls);
        }
        if matches!(event, tauri::RunEvent::Exit) {
            handle.state::<DatabaseWorker>().shutdown();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn external_links_are_restricted_to_web_urls() {
        assert!(external_url("https://example.com/a?b=1").is_ok());
        for bad in [
            "file:///etc/hosts",
            "javascript:alert(1)",
            "https://user:pw@example.com",
            "example.com",
            "tauri://localhost",
        ] {
            assert!(external_url(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn commands_check_the_calling_window() {
        assert!(authorize("main", MAIN).is_ok());
        assert_eq!(
            authorize("capture", MAIN).unwrap_err().code,
            ErrorCode::Permission
        );
        assert!(authorize("capture", MAIN_AND_CAPTURE).is_ok());
        assert_eq!(
            authorize("other", MAIN_AND_CAPTURE).unwrap_err().code,
            ErrorCode::Permission
        );
    }
}
