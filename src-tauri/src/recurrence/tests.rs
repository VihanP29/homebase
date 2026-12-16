use rusqlite::Connection;
use serde_json::json;
use uuid::Uuid;

use super::*;
use crate::db::Profile;

const TZ: &str = "America/New_York";

fn id() -> String {
    Uuid::new_v4().to_string()
}

/// Noon local time on a date in New York.
fn at(date: &str) -> i64 {
    let zone = time::zone(TZ, "tz").unwrap();
    time::to_instant(
        time::date(date, "d").unwrap(),
        time::wall_time("12:00", "t").unwrap(),
        &zone,
    )
    .unwrap()
}

fn setup() -> (tempfile::TempDir, Connection) {
    let temp = tempfile::tempdir().unwrap();
    let profile = Profile::lock(temp.path()).unwrap();
    let connection = profile.open().unwrap();
    (temp, connection)
}

fn daily(start: &str) -> RuleSpec {
    RuleSpec {
        frequency: Frequency::Daily,
        interval: 1,
        weekdays: 0,
        month_day: None,
        month: None,
        start_date: start.into(),
        until_date: None,
        count: None,
    }
}

fn weekly(start: &str, weekdays: u8) -> RuleSpec {
    RuleSpec {
        frequency: Frequency::Weekly,
        weekdays,
        ..daily(start)
    }
}

fn template(title: &str) -> Template {
    Template {
        title: title.into(),
        notes: "Synthetic".into(),
        list_id: tasks::DEFAULT_LIST_ID.into(),
        priority: Some(2),
        estimate_minutes: Some(30),
        tags: vec!["Chores".into()],
    }
}

fn create_series(db: &mut Connection, rule: RuleSpec, now: i64) -> SeriesResult {
    create(
        db,
        NewSeries {
            id: id(),
            task_id: None,
            template: Some(template("Water plants")),
            rule,
            anchor: Anchor::Due,
            time_zone: TZ.into(),
        },
        now,
    )
    .unwrap()
}

/// (date, task) pairs of active occurrences, ascending.
fn active(db: &Connection, series: &str) -> Vec<(String, tasks::Task)> {
    let mut rows: Vec<_> = occurrences(db, series, 500)
        .unwrap()
        .into_iter()
        .filter(|o| o.state == OccurrenceState::Active)
        .filter_map(|o| {
            let task = tasks::get(db, o.task_id.as_deref()?).unwrap()?;
            Some((o.occurrence_date, task))
        })
        .collect();
    rows.reverse();
    rows
}

fn complete(db: &mut Connection, task_id: &str, now: i64) {
    tasks::set_status(
        db,
        tasks::StatusChange {
            id: task_id.into(),
            status: tasks::Status::Completed,
            operation_id: id(),
        },
        now,
    )
    .unwrap();
}

#[test]
fn creating_a_series_materializes_a_bounded_window_idempotently() {
    let (_temp, mut db) = setup();
    let now = at("2027-01-13");
    let created = create_series(&mut db, daily("2027-01-13"), now);
    assert!(created.changed && created.tasks_changed);
    let rows = active(&db, &created.series.id);
    // Today through HORIZON_DAYS ahead.
    assert_eq!(rows.len(), HORIZON_DAYS as usize + 1);
    assert_eq!(rows[0].0, "2027-01-13");
    assert_eq!(rows.last().unwrap().0, "2027-01-20");
    let (_, first) = &rows[0];
    assert_eq!(first.title, "Water plants");
    assert_eq!(first.due_date.as_deref(), Some("2027-01-13"));
    assert_eq!(first.planned_date, None);
    assert_eq!(first.priority, Some(2));
    assert_eq!(first.estimate_minutes, Some(30));
    assert_eq!(first.tags, vec!["Chores".to_owned()]);

    // Running again the same day, or a retried create, changes nothing.
    assert_eq!(materialize_all(&mut db, now + 1000).unwrap(), 0);
    let retry = create(
        &mut db,
        NewSeries {
            id: created.series.id.clone(),
            task_id: None,
            template: Some(template("Water plants")),
            rule: daily("2027-01-13"),
            anchor: Anchor::Due,
            time_zone: TZ.into(),
        },
        now + 2000,
    )
    .unwrap();
    assert!(!retry.changed);
    assert_eq!(active(&db, &created.series.id).len(), rows.len());

    // A different payload under the same id is a conflict.
    let conflict = create(
        &mut db,
        NewSeries {
            id: created.series.id.clone(),
            task_id: None,
            template: Some(template("Water plants")),
            rule: daily("2027-01-14"),
            anchor: Anchor::Due,
            time_zone: TZ.into(),
        },
        now,
    );
    assert_eq!(conflict.unwrap_err().code, ErrorCode::Conflict);

    // The next day extends the window by one.
    assert_eq!(materialize_all(&mut db, at("2027-01-14")).unwrap(), 1);
    assert_eq!(
        active(&db, &created.series.id).last().unwrap().0,
        "2027-01-21"
    );
}

/// M2 acceptance gate 3: completing a recurring occurrence does not affect
/// future occurrences.
#[test]
fn completing_one_occurrence_never_affects_future_occurrences() {
    let (_temp, mut db) = setup();
    let now = at("2027-01-13");
    let series = create_series(&mut db, daily("2027-01-13"), now).series;
    let before = active(&db, &series.id);
    let (_, today) = &before[0];
    complete(&mut db, &today.id, now + 1);

    let after = active(&db, &series.id);
    assert_eq!(after.len(), before.len());
    assert_eq!(after[0].1.status, tasks::Status::Completed);
    for ((date_a, a), (date_b, b)) in before.iter().zip(&after).skip(1) {
        assert_eq!(date_a, date_b);
        assert_eq!(
            a, b,
            "a future occurrence changed when another was completed"
        );
    }
    // Materializing after completion neither recreates the completed date
    // nor touches the rest.
    assert_eq!(materialize_all(&mut db, now + 2).unwrap(), 0);
    let again = active(&db, &series.id);
    assert_eq!(again, after);

    // A series edit leaves the completed occurrence (history) untouched.
    let edited = edit(
        &mut db,
        SeriesEdit {
            id: series.id.clone(),
            expected_revision: series.revision,
            template: template("Water all plants"),
            rule: daily("2027-01-13"),
            anchor: Anchor::Due,
        },
        now + 3,
    )
    .unwrap();
    assert!(edited.tasks_changed);
    let done = tasks::get(&db, &today.id).unwrap().unwrap();
    assert_eq!(done.title, "Water plants");
    assert_eq!(done.status, tasks::Status::Completed);
    let rest = active(&db, &series.id);
    assert!(rest[1..]
        .iter()
        .all(|(_, task)| task.title == "Water all plants"));
}

#[test]
fn series_edits_skip_detached_and_individually_edited_occurrences() {
    let (_temp, mut db) = setup();
    let now = at("2027-01-13");
    let series = create_series(&mut db, daily("2027-01-13"), now).series;
    let rows = active(&db, &series.id);
    let (_, explicit) = &rows[1];
    let (_, implicit) = &rows[2];
    // "This occurrence": an explicit detach.
    assert!(detach(&mut db, &explicit.id, now).unwrap());
    assert!(
        !detach(&mut db, &explicit.id, now).unwrap(),
        "retry is a no-op"
    );
    // An individual edit through the ordinary task editor, never detached.
    let edit_request: tasks::TaskEdit = serde_json::from_value(json!({
        "id": implicit.id, "expectedRevision": implicit.revision, "listId": implicit.list_id,
        "title": "Water the fern only", "notes": implicit.notes, "priority": implicit.priority,
        "dueDate": implicit.due_date, "plannedDate": null, "parentTaskId": null,
        "estimateMinutes": implicit.estimate_minutes, "someday": false, "stage": "todo",
        "tags": implicit.tags,
    }))
    .unwrap();
    tasks::edit(&mut db, edit_request, now).unwrap();
    let recurrence = for_task(&db, &implicit.id).unwrap().unwrap();
    assert!(recurrence.diverged);
    assert!(!for_task(&db, &rows[3].1.id).unwrap().unwrap().diverged);

    // Planning an occurrence for an earlier day is not an edit.
    let planned = &rows[4].1;
    tasks::reschedule_many(
        &mut db,
        tasks::Reschedule {
            ids: vec![planned.id.clone()],
            planned_date: Some("2027-01-14".into()),
            someday: false,
        },
        now,
    )
    .unwrap();

    let mut changed = template("Mist plants");
    changed.priority = Some(1);
    changed.tags = vec!["Home".into(), "chores".into()];
    edit(
        &mut db,
        SeriesEdit {
            id: series.id.clone(),
            expected_revision: series.revision,
            template: changed,
            rule: daily("2027-01-13"),
            anchor: Anchor::Due,
        },
        now + 5,
    )
    .unwrap();
    let get = |task: &tasks::Task| tasks::get(&db, &task.id).unwrap().unwrap();
    assert_eq!(get(explicit).title, "Water plants");
    assert_eq!(get(implicit).title, "Water the fern only");
    assert!(
        for_task(&db, &implicit.id)
            .unwrap()
            .unwrap()
            .occurrence
            .detached
    );
    let updated = get(&rows[3].1);
    assert_eq!(updated.title, "Mist plants");
    assert_eq!(updated.priority, Some(1));
    assert_eq!(updated.tags, vec!["Chores".to_owned(), "Home".to_owned()]);
    let updated_planned = get(planned);
    assert_eq!(updated_planned.title, "Mist plants");
    assert_eq!(updated_planned.planned_date.as_deref(), Some("2027-01-14"));

    // A stale revision is rejected.
    let stale = edit(
        &mut db,
        SeriesEdit {
            id: series.id.clone(),
            expected_revision: series.revision,
            template: template("Again"),
            rule: daily("2027-01-13"),
            anchor: Anchor::Due,
        },
        now + 6,
    );
    assert_eq!(stale.unwrap_err().code, ErrorCode::Conflict);
}

#[test]
fn rule_changes_cancel_untouched_future_dates_and_keep_history() {
    let (_temp, mut db) = setup();
    // 2027-01-11 is a Monday. Daily, then changed to Mondays and Wednesdays.
    let now = at("2027-01-11");
    let series = create_series(&mut db, daily("2027-01-04"), now).series;
    let rows = active(&db, &series.id);
    // The latest missed date (yesterday) is back-filled once.
    assert_eq!(rows[0].0, "2027-01-10");
    assert_eq!(rows[1].0, "2027-01-11");
    let result = edit(
        &mut db,
        SeriesEdit {
            id: series.id.clone(),
            expected_revision: series.revision,
            template: template("Water plants"),
            rule: weekly("2027-01-04", 0b101),
            anchor: Anchor::Due,
        },
        now + 1,
    )
    .unwrap();
    assert!(result.tasks_changed);
    let dates: Vec<String> = active(&db, &series.id)
        .into_iter()
        .map(|(date, _)| date)
        .collect();
    // Yesterday (history) stays even though Sunday is no longer a rule date.
    assert_eq!(
        dates,
        ["2027-01-10", "2027-01-11", "2027-01-13", "2027-01-18"]
    );
    let cancelled: Vec<Occurrence> = occurrences(&db, &series.id, 100)
        .unwrap()
        .into_iter()
        .filter(|o| o.state == OccurrenceState::Cancelled)
        .collect();
    assert_eq!(cancelled.len(), 5);
    assert!(
        cancelled.iter().all(|o| o.archived),
        "archived, not deleted"
    );

    // Switching back to daily restores the cancelled tasks rather than
    // creating duplicates.
    let back = edit(
        &mut db,
        SeriesEdit {
            id: series.id.clone(),
            expected_revision: result.series.revision,
            template: template("Water plants"),
            rule: daily("2027-01-04"),
            anchor: Anchor::Due,
        },
        now + 2,
    )
    .unwrap();
    let rows = active(&db, &series.id);
    assert_eq!(rows.len(), 2 + HORIZON_DAYS as usize);
    let restored = cancelled[0].task_id.as_deref().unwrap();
    assert!(rows.iter().any(|(_, task)| task.id == restored));
    assert_eq!(back.series.rule, daily("2027-01-04"));
}

#[test]
fn skipping_pausing_and_ending_keep_records() {
    let (_temp, mut db) = setup();
    let now = at("2027-01-13");
    let series = create_series(&mut db, daily("2027-01-13"), now).series;
    let rows = active(&db, &series.id);
    assert!(skip(&mut db, &rows[1].1.id, now).unwrap());
    assert!(!skip(&mut db, &rows[1].1.id, now).unwrap());
    let skipped = for_task(&db, &rows[1].1.id).unwrap().unwrap();
    assert_eq!(skipped.occurrence.state, OccurrenceState::Skipped);
    assert!(skipped.occurrence.archived);
    // A completed occurrence can't be skipped.
    complete(&mut db, &rows[0].1.id, now);
    assert_eq!(
        skip(&mut db, &rows[0].1.id, now).unwrap_err().field,
        Some("taskId")
    );
    // Materialization does not regenerate a skipped date.
    assert_eq!(materialize_all(&mut db, now + 1).unwrap(), 0);

    let paused = set_state(
        &mut db,
        SeriesStateChange {
            id: series.id.clone(),
            expected_revision: series.revision,
            state: SeriesState::Paused,
        },
        now,
    )
    .unwrap();
    // Paused series do not materialize.
    assert_eq!(materialize_all(&mut db, at("2027-01-30")).unwrap(), 0);
    // Resuming does not back-fill the paused period.
    let resumed = set_state(
        &mut db,
        SeriesStateChange {
            id: series.id.clone(),
            expected_revision: paused.series.revision,
            state: SeriesState::Active,
        },
        at("2027-01-30"),
    )
    .unwrap();
    assert!(resumed.tasks_changed);
    let dates: Vec<String> = active(&db, &series.id)
        .into_iter()
        .map(|(date, _)| date)
        .collect();
    assert!(dates.contains(&"2027-01-30".to_owned()));
    assert!(!dates.contains(&"2027-01-29".to_owned()));
    assert!(!dates.contains(&"2027-01-25".to_owned()));

    let ended = set_state(
        &mut db,
        SeriesStateChange {
            id: series.id.clone(),
            expected_revision: resumed.series.revision,
            state: SeriesState::Ended,
        },
        at("2027-01-30"),
    )
    .unwrap();
    assert_eq!(ended.series.state, SeriesState::Ended);
    let dates: Vec<String> = active(&db, &series.id)
        .into_iter()
        .filter(|(date, _)| date.as_str() >= "2027-01-30")
        .map(|(date, _)| date)
        .collect();
    assert_eq!(
        dates,
        ["2027-01-30"],
        "today stays, later dates are archived"
    );
    assert_eq!(materialize_all(&mut db, at("2027-02-10")).unwrap(), 0);
    let again = set_state(
        &mut db,
        SeriesStateChange {
            id: series.id,
            expected_revision: ended.series.revision,
            state: SeriesState::Active,
        },
        now,
    );
    assert_eq!(again.unwrap_err().field, Some("state"));
}

#[test]
fn an_existing_task_becomes_the_first_occurrence() {
    let (_temp, mut db) = setup();
    let now = at("2027-01-13");
    let new: tasks::NewTask = serde_json::from_value(json!({
        "id": id(), "title": "Weekly review", "plannedDate": "2027-01-13",
    }))
    .unwrap();
    let (task, _) = tasks::create(&mut db, new, now).unwrap();
    let result = create(
        &mut db,
        NewSeries {
            id: id(),
            task_id: Some(task.id.clone()),
            template: None,
            // Wednesdays (4).
            rule: weekly("2027-01-13", 0b100),
            anchor: Anchor::Planned,
            time_zone: TZ.into(),
        },
        now,
    )
    .unwrap();
    assert_eq!(result.series.template.title, "Weekly review");
    let recurrence = for_task(&db, &task.id).unwrap().unwrap();
    assert_eq!(recurrence.occurrence.occurrence_date, "2027-01-13");
    assert!(!recurrence.diverged);
    let rows = active(&db, &result.series.id);
    assert_eq!(rows[0].1.id, task.id);
    assert_eq!(rows[1].0, "2027-01-20");
    assert_eq!(rows[1].1.planned_date.as_deref(), Some("2027-01-20"));
    assert_eq!(rows[1].1.due_date, None);
    // A task can belong to one series only, and must be open and top-level.
    let twice = create(
        &mut db,
        NewSeries {
            id: id(),
            task_id: Some(task.id.clone()),
            template: None,
            rule: weekly("2027-01-13", 0b100),
            anchor: Anchor::Planned,
            time_zone: TZ.into(),
        },
        now,
    );
    assert_eq!(twice.unwrap_err().field, Some("taskId"));
    assert!(for_task(&db, &id()).unwrap().is_none());
}

#[test]
fn deleted_occurrences_are_not_recreated_and_today_follows_the_series_zone() {
    let (_temp, mut db) = setup();
    // 23:30 on 2027-03-13 in New York is already 2027-03-14 in UTC.
    let zone = time::zone(TZ, "tz").unwrap();
    let late = time::to_instant(
        time::date("2027-03-13", "d").unwrap(),
        time::wall_time("23:30", "t").unwrap(),
        &zone,
    )
    .unwrap();
    assert_eq!(time::format_date(today_in(TZ, late).unwrap()), "2027-03-13");
    let series = create_series(&mut db, daily("2027-03-13"), late).series;
    let rows = active(&db, &series.id);
    assert_eq!(rows[0].0, "2027-03-13");
    // The DST change on 2027-03-14 does not skip or duplicate a date.
    assert_eq!(rows[1].0, "2027-03-14");
    assert_eq!(rows[2].0, "2027-03-15");

    let doomed = rows[1].1.id.clone();
    tasks::archive_many(
        &mut db,
        tasks::ArchiveTasks {
            ids: vec![doomed.clone()],
        },
        late,
    )
    .unwrap();
    tasks::delete_many(&mut db, tasks::DeleteTasks { ids: vec![doomed] }, late).unwrap();
    let kept = occurrences(&db, &series.id, 100)
        .unwrap()
        .into_iter()
        .find(|o| o.occurrence_date == "2027-03-14")
        .unwrap();
    assert_eq!(kept.task_id, None);
    assert_eq!(materialize_all(&mut db, late + 60_000).unwrap(), 0);
}

#[test]
fn invalid_series_requests_are_rejected() {
    let (_temp, mut db) = setup();
    let now = at("2027-01-13");
    let attempt = |db: &mut Connection, template: Option<Template>, zone: &str| {
        create(
            db,
            NewSeries {
                id: id(),
                task_id: None,
                template,
                rule: daily("2027-01-13"),
                anchor: Anchor::Due,
                time_zone: zone.into(),
            },
            now,
        )
        .unwrap_err()
        .field
    };
    assert_eq!(attempt(&mut db, None, TZ), Some("template"));
    assert_eq!(
        attempt(&mut db, Some(template("x")), "Nowhere/City"),
        Some("timeZone")
    );
    let mut bad = template(" ");
    assert_eq!(attempt(&mut db, Some(bad.clone()), TZ), Some("title"));
    bad = template("ok");
    bad.list_id = id();
    assert_eq!(attempt(&mut db, Some(bad.clone()), TZ), Some("listId"));
    bad = template("ok");
    bad.priority = Some(4);
    assert_eq!(attempt(&mut db, Some(bad), TZ), Some("priority"));
}

#[test]
fn applying_an_occurrence_edit_to_the_whole_series_keeps_it_attached() {
    let (_temp, mut db) = setup();
    let now = at("2027-01-13");
    let series = create_series(&mut db, daily("2027-01-13"), now).series;
    let rows = active(&db, &series.id);
    let edited = &rows[0].1;
    let request: tasks::TaskEdit = serde_json::from_value(json!({
        "id": edited.id, "expectedRevision": edited.revision, "listId": edited.list_id,
        "title": "Water and feed plants", "notes": edited.notes, "priority": edited.priority,
        "dueDate": edited.due_date, "plannedDate": null, "parentTaskId": null,
        "estimateMinutes": edited.estimate_minutes, "someday": false, "stage": "todo",
        "tags": edited.tags,
    }))
    .unwrap();
    tasks::edit(&mut db, request, now).unwrap();
    edit(
        &mut db,
        SeriesEdit {
            id: series.id.clone(),
            expected_revision: series.revision,
            template: template("Water and feed plants"),
            rule: daily("2027-01-13"),
            anchor: Anchor::Due,
        },
        now,
    )
    .unwrap();
    let recurrence = for_task(&db, &edited.id).unwrap().unwrap();
    assert!(!recurrence.occurrence.detached);
    assert!(!recurrence.diverged);
    assert!(active(&db, &series.id)
        .iter()
        .all(|(_, task)| task.title == "Water and feed plants"));
}
