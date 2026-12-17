use rusqlite::{params, Connection};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use uuid::Uuid;

use super::*;
use crate::{
    db::Profile,
    settings::{self, SettingsUpdate, Theme},
    tasks::{self, DependencyChange, Status, StatusChange},
    workspace, ErrorCode,
};

const NOW: i64 = 1_800_000_000_000;

fn id() -> String {
    Uuid::new_v4().to_string()
}

fn req<T: DeserializeOwned>(value: Value) -> T {
    serde_json::from_value(value).unwrap()
}

fn setup() -> (tempfile::TempDir, Connection) {
    let temp = tempfile::tempdir().unwrap();
    let profile = Profile::lock(temp.path()).unwrap();
    let connection = profile.open().unwrap();
    (temp, connection)
}

fn record_activity(db: &mut Connection) {
    let revision = settings::read(db).unwrap().revision;
    settings::update(
        db,
        SettingsUpdate {
            theme: Theme::System,
            record_activity: true,
            expected_revision: revision,
        },
    )
    .unwrap();
}

fn count(db: &Connection, sql: &str) -> i64 {
    db.query_row(sql, [], |row| row.get(0)).unwrap()
}

fn project(db: &mut Connection, name: &str) -> ProjectSummary {
    create(
        db,
        req(json!({ "id": id(), "boardId": id(), "name": name })),
        NOW,
    )
    .unwrap()
    .0
}

fn milestone(db: &mut Connection, project: &str, title: &str, due: Option<&str>) -> Milestone {
    create_milestone(
        db,
        req(json!({ "id": id(), "projectId": project, "title": title, "dueDate": due })),
        NOW,
    )
    .unwrap()
    .0
}

fn task(db: &mut Connection, project: &str, title: &str, extra: Value) -> ProjectTask {
    let mut task = json!({ "id": id(), "title": title });
    if let (Value::Object(task), Value::Object(extra)) = (&mut task, extra) {
        task.extend(extra);
    }
    create_task(db, req(json!({ "projectId": project, "task": task })), NOW)
        .unwrap()
        .0
}

fn complete(db: &mut Connection, task: &str) {
    tasks::set_status(
        db,
        StatusChange {
            id: task.into(),
            status: Status::Completed,
            operation_id: id(),
        },
        NOW + 10,
    )
    .unwrap();
}

fn edit_request(summary: &ProjectSummary) -> Value {
    let p = &summary.project;
    json!({
        "id": p.id, "expectedRevision": p.revision, "name": p.name, "description": p.description,
        "status": p.status, "areaId": p.area_id, "progressMode": p.progress_mode,
        "manualProgress": p.manual_progress, "pinnedTaskId": p.pinned_task_id,
        "coverAttachmentId": p.cover_attachment_id,
    })
}

fn with(mut value: Value, changes: Value) -> Value {
    if let (Value::Object(value), Value::Object(changes)) = (&mut value, changes) {
        value.extend(changes);
    }
    value
}

fn summary_of(db: &Connection, project: &str) -> ProjectSummary {
    detail(db, project).unwrap().summary
}

#[test]
fn creating_a_project_creates_its_root_board_and_retries_are_idempotent() {
    let (_temp, mut db) = setup();
    let (project_id, board_id) = (id(), id());
    let new = || -> NewProject {
        req(
            json!({ "id": project_id, "boardId": board_id, "name": "  Siamux ",
                    "description": "Durable dispatch" }),
        )
    };
    let (created, changed) = create(&mut db, new(), NOW).unwrap();
    assert!(changed);
    assert_eq!(created.project.name, "Siamux");
    assert_eq!(created.project.status, ProjectStatus::Active);
    assert_eq!(created.project.board_id, board_id);
    let (title, kind, parent): (String, String, Option<String>) = db
        .query_row(
            "SELECT title, kind, parent_board_id FROM boards WHERE id = ?1",
            [&board_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(
        (title.as_str(), kind.as_str(), parent),
        ("Siamux", "project", None)
    );
    assert_eq!(
        workspace::project_of_board(&db, &board_id).unwrap(),
        Some(project_id.clone())
    );

    // A retry after a lost reply returns the same project without a second board.
    let (again, changed) = create(&mut db, new(), NOW + 5).unwrap();
    assert!(!changed);
    assert_eq!(again.project, created.project);
    assert_eq!(count(&db, "SELECT count(*) FROM boards"), 1);

    // The same id with other content, or someone else's board, conflicts.
    let other = req(json!({ "id": project_id, "boardId": board_id, "name": "Other" }));
    assert_eq!(
        create(&mut db, other, NOW).unwrap_err().code,
        ErrorCode::Conflict
    );
    let stolen = req(json!({ "id": id(), "boardId": board_id, "name": "Siamux" }));
    assert_eq!(
        create(&mut db, stolen, NOW).unwrap_err().code,
        ErrorCode::Conflict
    );
    assert_eq!(count(&db, "SELECT count(*) FROM projects"), 1);
}

#[test]
fn project_creation_is_validated_and_atomic() {
    let (_temp, mut db) = setup();
    for (request, field) in [
        (json!({ "id": "x", "boardId": id(), "name": "A" }), "id"),
        (
            json!({ "id": id(), "boardId": "x", "name": "A" }),
            "boardId",
        ),
        (json!({ "id": id(), "boardId": id(), "name": "  " }), "name"),
        (
            json!({ "id": id(), "boardId": id(), "name": "x".repeat(201) }),
            "name",
        ),
        (
            json!({ "id": id(), "boardId": id(), "name": "A", "description": "x".repeat(2001) }),
            "description",
        ),
        (
            json!({ "id": id(), "boardId": id(), "name": "A", "areaId": id() }),
            "areaId",
        ),
    ] {
        assert_eq!(
            create(&mut db, req(request), NOW).unwrap_err().field,
            Some(field)
        );
    }
    assert_eq!(count(&db, "SELECT count(*) FROM boards"), 0);
    assert!(serde_json::from_value::<NewProject>(
        json!({ "id": id(), "boardId": id(), "name": "A", "extra": 1 })
    )
    .is_err());
}

#[test]
fn progress_follows_the_chosen_mode() {
    assert_eq!(
        progress(ProgressMode::Tasks, None, (0, 0), (0, 0)).percent,
        0
    );
    assert_eq!(
        progress(ProgressMode::Tasks, None, (1, 3), (0, 0)).percent,
        33
    );
    assert_eq!(
        progress(ProgressMode::Tasks, None, (2, 3), (0, 0)).percent,
        67
    );
    assert_eq!(
        progress(ProgressMode::Milestones, None, (0, 3), (2, 4)).percent,
        50
    );
    assert_eq!(
        progress(ProgressMode::Manual, Some(42), (3, 3), (4, 4)).percent,
        42
    );
    assert_eq!(
        progress(ProgressMode::Manual, None, (3, 3), (4, 4)).percent,
        0
    );
    let full = progress(ProgressMode::Milestones, None, (0, 0), (4, 4));
    assert_eq!((full.done, full.total, full.percent), (4, 4, 100));

    let (_temp, mut db) = setup();
    let p = project(&mut db, "Siamux");
    let first = task(&mut db, &p.project.id, "Write tests", json!({}));
    task(&mut db, &p.project.id, "Ship", json!({}));
    let m1 = milestone(&mut db, &p.project.id, "Lifecycle", None);
    milestone(&mut db, &p.project.id, "Recovery", None);
    milestone(&mut db, &p.project.id, "Observability", None);
    complete(&mut db, &first.id);
    let s = summary_of(&db, &p.project.id);
    assert_eq!(
        (s.progress.done, s.progress.total, s.progress.percent),
        (1, 2, 50)
    );
    assert_eq!((s.open_tasks, s.completed_tasks), (1, 1));

    set_milestone_status(
        &mut db,
        req(json!({ "id": m1.id, "expectedRevision": 0, "status": "done" })),
        NOW,
    )
    .unwrap();
    let edit_to = |db: &mut Connection, changes: Value| {
        let s = summary_of(db, &p.project.id);
        edit(db, req(with(edit_request(&s), changes)), NOW)
            .unwrap()
            .0
    };
    let s = edit_to(&mut db, json!({ "progressMode": "milestones" }));
    assert_eq!(
        (s.progress.done, s.progress.total, s.progress.percent),
        (1, 3, 33)
    );
    let s = edit_to(
        &mut db,
        json!({ "progressMode": "manual", "manualProgress": 80 }),
    );
    assert_eq!(s.progress.percent, 80);
    let s = summary_of(&db, &p.project.id);
    assert_eq!(
        edit(
            &mut db,
            req(with(edit_request(&s), json!({ "manualProgress": 101 }))),
            NOW
        )
        .unwrap_err()
        .field,
        Some("manualProgress")
    );
}

fn plain(id: &str, priority: Option<u8>, due: Option<&str>) -> ProjectTask {
    ProjectTask {
        id: id.into(),
        project_id: "p".into(),
        milestone_id: None,
        list_id: "l".into(),
        parent_task_id: None,
        title: id.into(),
        completed: false,
        priority,
        due_date: due.map(str::to_owned),
        planned_date: None,
        someday: false,
        completed_at: None,
        updated_at: 0,
        revision: 0,
        blocked_by: Vec::new(),
    }
}

#[test]
fn next_action_prefers_pinned_then_priority_and_skips_blocked_and_deferred() {
    let blocked = ProjectTask {
        blocked_by: vec![TaskRef {
            id: "x".into(),
            title: "x".into(),
        }],
        ..plain("blocked", Some(1), None)
    };
    let someday = ProjectTask {
        someday: true,
        ..plain("someday", Some(1), None)
    };
    let done = ProjectTask {
        completed: true,
        ..plain("done", Some(1), None)
    };
    let tasks = vec![
        plain("none", None, None),
        blocked,
        someday,
        done,
        plain("low", Some(3), Some("2027-01-01")),
        plain("medium-late", Some(2), Some("2027-03-01")),
        plain("medium-early", Some(2), Some("2027-02-01")),
        plain("medium-undated", Some(2), None),
    ];
    let next = next_action(&tasks, None).unwrap();
    assert_eq!(
        (next.task_id.as_str(), next.pinned),
        ("medium-early", false)
    );
    let pinned = next_action(&tasks, Some("none")).unwrap();
    assert_eq!((pinned.task_id.as_str(), pinned.pinned), ("none", true));
    // A completed or foreign pinned task falls back to the derived action.
    assert_eq!(
        next_action(&tasks, Some("done")).unwrap().task_id,
        "medium-early"
    );
    assert_eq!(
        next_action(&tasks, Some("elsewhere")).unwrap().task_id,
        "medium-early"
    );
    // Ties keep task order.
    let tied = vec![plain("a", None, None), plain("b", None, None)];
    assert_eq!(next_action(&tied, None).unwrap().task_id, "a");
    assert_eq!(next_action(&[], None), None);
}

#[test]
fn next_action_and_backlog_follow_real_tasks_and_dependencies() {
    let (_temp, mut db) = setup();
    let p = project(&mut db, "Siamux").project;
    let high = task(
        &mut db,
        &p.id,
        "Add failure-injection test",
        json!({ "priority": 1 }),
    );
    let planned = task(
        &mut db,
        &p.id,
        "Measure queue latency",
        json!({ "priority": 2, "plannedDate": "2027-01-04" }),
    );
    let low = task(
        &mut db,
        &p.id,
        "Document lease expiry",
        json!({ "priority": 3 }),
    );
    tasks::add_dependency(
        &mut db,
        DependencyChange {
            task_id: high.id.clone(),
            depends_on_task_id: low.id.clone(),
        },
        NOW,
    )
    .unwrap();
    let d = detail(&db, &p.id).unwrap();
    let blocked = d.tasks.iter().find(|t| t.id == high.id).unwrap();
    assert_eq!(blocked.blocked_by[0].id, low.id);
    assert_eq!(d.summary.next_action.unwrap().task_id, planned.id);
    assert_eq!(d.backlog, vec![high.id.clone(), low.id.clone()]);

    complete(&mut db, &low.id);
    let d = detail(&db, &p.id).unwrap();
    assert_eq!(d.summary.next_action.as_ref().unwrap().task_id, high.id);
    assert_eq!(d.backlog, vec![high.id.clone()]);

    // Pinning: only an open task of this project.
    let s = d.summary;
    let pin = edit(
        &mut db,
        req(with(
            edit_request(&s),
            json!({ "pinnedTaskId": planned.id }),
        )),
        NOW,
    )
    .unwrap()
    .0;
    assert_eq!(
        pin.next_action
            .as_ref()
            .map(|n| (n.task_id.as_str(), n.pinned)),
        Some((planned.id.as_str(), true))
    );
    let other = project(&mut db, "Tollgate").project;
    let foreign = task(&mut db, &other.id, "Elsewhere", json!({}));
    for bad in [foreign.id.as_str(), low.id.as_str()] {
        assert_eq!(
            edit(
                &mut db,
                req(with(edit_request(&pin), json!({ "pinnedTaskId": bad }))),
                NOW
            )
            .unwrap_err()
            .field,
            Some("pinnedTaskId")
        );
    }
}

#[test]
fn milestones_complete_idempotently_record_activity_and_set_the_current_milestone() {
    let (_temp, mut db) = setup();
    record_activity(&mut db);
    let p = project(&mut db, "Siamux").project;
    let later = milestone(&mut db, &p.id, "Trace observability", Some("2027-03-01"));
    let undated = milestone(&mut db, &p.id, "Load tests", None);
    let sooner = milestone(&mut db, &p.id, "Lease recovery", Some("2027-02-01"));
    assert_eq!(
        summary_of(&db, &p.id).current_milestone.unwrap().id,
        sooner.id
    );
    let names: Vec<_> = detail(&db, &p.id)
        .unwrap()
        .milestones
        .into_iter()
        .map(|m| m.title)
        .collect();
    assert_eq!(
        names,
        ["Lease recovery", "Trace observability", "Load tests"]
    );

    let done = |db: &mut Connection, revision: i64| {
        set_milestone_status(
            db,
            req(json!({ "id": sooner.id, "expectedRevision": revision, "status": "done" })),
            NOW + 1,
        )
    };
    let (completed, changed) = done(&mut db, 0).unwrap();
    assert!(changed);
    assert_eq!(completed.status, MilestoneStatus::Done);
    assert_eq!(completed.completed_at, Some(NOW + 1));
    // A retried completion (even with the stale revision) changes nothing.
    let (again, changed) = done(&mut db, 0).unwrap();
    assert!(!changed);
    assert_eq!(again.revision, 1);
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM activity_events WHERE event_type = 'project.milestone_completed'"
        ),
        1
    );
    assert_eq!(
        summary_of(&db, &p.id).current_milestone.unwrap().id,
        later.id
    );

    // Reopening with a stale revision conflicts; with the current one it works.
    let reopen = |db: &mut Connection, revision: i64| {
        set_milestone_status(
            db,
            req(json!({ "id": sooner.id, "expectedRevision": revision, "status": "open" })),
            NOW + 2,
        )
    };
    assert_eq!(reopen(&mut db, 0).unwrap_err().code, ErrorCode::Conflict);
    let (reopened, _) = reopen(&mut db, 1).unwrap();
    assert_eq!(
        (reopened.status, reopened.completed_at),
        (MilestoneStatus::Open, None)
    );

    // Archiving hides a milestone from progress and the current milestone.
    let archive = |db: &mut Connection, id: &str, revision: i64, archived: bool| {
        set_milestone_archived(
            db,
            req(json!({ "id": id, "expectedRevision": revision, "archived": archived })),
            NOW,
        )
    };
    archive(&mut db, &sooner.id, 2, true).unwrap();
    archive(&mut db, &later.id, 0, true).unwrap();
    let s = summary_of(&db, &p.id);
    assert_eq!(s.current_milestone.unwrap().id, undated.id);
    assert_eq!((s.open_milestones, s.completed_milestones), (1, 0));
    let (restored, changed) = archive(&mut db, &later.id, 1, false).unwrap();
    assert!(changed && restored.archived_at.is_none());

    // Milestone tasks are counted on the milestone.
    let linked = create_task(
        &mut db,
        req(json!({ "projectId": p.id, "milestoneId": later.id,
                    "task": { "id": id(), "title": "Instrument dispatcher" } })),
        NOW,
    )
    .unwrap()
    .0;
    assert_eq!(linked.milestone_id.as_deref(), Some(later.id.as_str()));
    complete(&mut db, &linked.id);
    let m = detail(&db, &p.id)
        .unwrap()
        .milestones
        .into_iter()
        .find(|m| m.id == later.id)
        .unwrap();
    assert_eq!((m.open_tasks, m.completed_tasks), (0, 1));
}

#[test]
fn milestone_writes_are_validated_retried_and_revision_checked() {
    let (_temp, mut db) = setup();
    let p = project(&mut db, "Siamux").project;
    let new_id = id();
    let new = |title: &str| -> NewMilestone {
        req(json!({ "id": new_id, "projectId": p.id, "title": title, "dueDate": "2027-02-01" }))
    };
    let (first, created) = create_milestone(&mut db, new("Lifecycle"), NOW).unwrap();
    assert!(created);
    let (retry, created) = create_milestone(&mut db, new("Lifecycle"), NOW).unwrap();
    assert!(!created);
    assert_eq!(retry, first);
    assert_eq!(
        create_milestone(&mut db, new("Other"), NOW)
            .unwrap_err()
            .code,
        ErrorCode::Conflict
    );
    for (request, field) in [
        (
            json!({ "id": id(), "projectId": p.id, "title": " " }),
            "title",
        ),
        (
            json!({ "id": id(), "projectId": p.id, "title": "A", "dueDate": "2027-02-30" }),
            "dueDate",
        ),
        (
            json!({ "id": id(), "projectId": id(), "title": "A" }),
            "projectId",
        ),
    ] {
        assert_eq!(
            create_milestone(&mut db, req(request), NOW)
                .unwrap_err()
                .field,
            Some(field)
        );
    }
    let edit_request = |revision: i64, title: &str| -> MilestoneEdit {
        req(
            json!({ "id": first.id, "expectedRevision": revision, "title": title,
                    "notes": "", "dueDate": null }),
        )
    };
    let (edited, changed) =
        edit_milestone(&mut db, edit_request(0, "Persistent lifecycle"), NOW).unwrap();
    assert!(changed);
    assert_eq!((edited.revision, edited.due_date), (1, None));
    assert_eq!(
        edit_milestone(&mut db, edit_request(0, "Stale"), NOW)
            .unwrap_err()
            .code,
        ErrorCode::Conflict
    );
    let (_, changed) =
        edit_milestone(&mut db, edit_request(1, "Persistent lifecycle"), NOW).unwrap();
    assert!(!changed, "an identical edit records nothing");

    // A task can't join a milestone of another project.
    let other = project(&mut db, "Tollgate").project;
    let foreign = milestone(&mut db, &other.id, "Elsewhere", None);
    let request = req(json!({ "projectId": p.id, "milestoneId": foreign.id,
                              "task": { "id": id(), "title": "Wrong" } }));
    assert_eq!(
        create_task(&mut db, request, NOW).unwrap_err().field,
        Some("milestoneId")
    );
}

#[test]
fn archived_projects_are_kept_read_only_and_restorable() {
    let (_temp, mut db) = setup();
    record_activity(&mut db);
    let s = project(&mut db, "Travel planner");
    let p = s.project.clone();
    let t = task(&mut db, &p.id, "Book train", json!({}));
    let archive = |db: &mut Connection, revision: i64, archived: bool| {
        set_archived(
            db,
            req(json!({ "id": p.id, "expectedRevision": revision, "archived": archived })),
            NOW + 1,
        )
    };
    assert_eq!(
        archive(&mut db, 7, true).unwrap_err().code,
        ErrorCode::Conflict
    );
    let (archived, changed) = archive(&mut db, 0, true).unwrap();
    assert!(changed);
    assert_eq!(archived.project.archived_at, Some(NOW + 1));
    let (_, changed) = archive(&mut db, 0, true).unwrap();
    assert!(!changed, "archiving twice is a no-op");

    // Still listed (the Archived tab), its task and board untouched, but read-only.
    let listed = overview(&db).unwrap().projects;
    assert_eq!(listed.len(), 1);
    assert!(listed[0].project.archived_at.is_some());
    assert!(tasks::get(&db, &t.id).unwrap().is_some());
    assert_eq!(
        count(&db, "SELECT count(*) FROM boards WHERE archived_at IS NULL"),
        0
    );
    assert_eq!(
        edit(&mut db, req(edit_request(&archived)), NOW)
            .unwrap_err()
            .field,
        Some("id")
    );
    let blocked = req(json!({ "id": id(), "projectId": p.id, "title": "Later" }));
    assert_eq!(
        create_milestone(&mut db, blocked, NOW).unwrap_err().field,
        Some("projectId")
    );
    let search = |db: &Connection| {
        crate::search::search(db, &req(json!({ "query": "travel" })))
            .unwrap()
            .len()
    };
    assert_eq!(search(&db), 0);

    let (restored, changed) = archive(&mut db, 1, false).unwrap();
    assert!(changed && restored.project.archived_at.is_none());
    assert_eq!(restored.open_tasks, 1);
    assert_eq!(search(&db), 2, "the project and its board return");
    assert_eq!(
        count(&db, "SELECT count(*) FROM boards WHERE archived_at IS NULL"),
        1
    );
    for kind in ["project.archived", "project.restored", "project.created"] {
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM activity_events WHERE event_type = ?1",
                [kind],
                |row| row.get::<_, i64>(0)
            )
            .unwrap(),
            1,
            "{kind}"
        );
    }
}

#[test]
fn project_edits_check_revisions_and_keep_the_root_board_title_in_step() {
    let (_temp, mut db) = setup();
    record_activity(&mut db);
    let s = project(&mut db, "Siamux");
    let area: String = db
        .query_row(
            "SELECT area_id FROM task_lists WHERE id = ?1",
            [tasks::DEFAULT_LIST_ID],
            |row| row.get(0),
        )
        .unwrap();
    let request = with(
        edit_request(&s),
        json!({ "name": "Siamux runtime", "status": "on_hold", "areaId": area }),
    );
    let (edited, changed) = edit(&mut db, req(request.clone()), NOW + 3).unwrap();
    assert!(changed);
    assert_eq!(edited.project.revision, 1);
    assert_eq!(edited.project.status, ProjectStatus::OnHold);
    assert_eq!(edited.last_worked_at, Some(NOW + 3));
    let board_title: String = db
        .query_row(
            "SELECT title FROM boards WHERE id = ?1",
            [&s.project.board_id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(board_title, "Siamux runtime");
    // Replaying the same edit is a stale revision.
    assert_eq!(
        edit(&mut db, req(request), NOW).unwrap_err().code,
        ErrorCode::Conflict
    );
    // An identical edit at the current revision records nothing.
    let (same, changed) = edit(&mut db, req(edit_request(&edited)), NOW).unwrap();
    assert!(!changed);
    assert_eq!(same.project.revision, 1);
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM activity_events WHERE event_type = 'project.status_changed'"
        ),
        1
    );

    // A renamed board is left alone on the next project rename.
    db.execute(
        "UPDATE boards SET title = 'My board' WHERE id = ?1",
        [&s.project.board_id],
    )
    .unwrap();
    edit(
        &mut db,
        req(with(edit_request(&edited), json!({ "name": "Siamux v2" }))),
        NOW,
    )
    .unwrap();
    let board_title: String = db
        .query_row(
            "SELECT title FROM boards WHERE id = ?1",
            [&s.project.board_id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(board_title, "My board");

    // A cover must be an image attachment.
    let edited = summary_of(&db, &s.project.id);
    let missing = with(edit_request(&edited), json!({ "coverAttachmentId": id() }));
    assert_eq!(
        edit(&mut db, req(missing), NOW).unwrap_err().field,
        Some("coverAttachmentId")
    );
}

#[test]
fn project_tasks_are_canonical_tasks_with_idempotent_creates() {
    let (_temp, mut db) = setup();
    let p = project(&mut db, "Siamux").project;
    let task_id = id();
    let request = || -> NewProjectTask {
        req(json!({ "projectId": p.id, "task": { "id": task_id, "title": "Trace dispatch" } }))
    };
    let (created, changed) = create_task(&mut db, request(), NOW).unwrap();
    assert!(changed);
    assert_eq!(created.project_id, p.id);
    let (again, changed) = create_task(&mut db, request(), NOW).unwrap();
    assert!(!changed);
    assert_eq!(again, created);
    // The same task id under another project is a conflict.
    let other = project(&mut db, "Tollgate").project;
    let moved =
        req(json!({ "projectId": other.id, "task": { "id": task_id, "title": "Trace dispatch" } }));
    assert_eq!(
        create_task(&mut db, moved, NOW).unwrap_err().code,
        ErrorCode::Conflict
    );
    // It is a normal task in the shared task overview.
    let overview = tasks::overview(&db).unwrap();
    assert!(overview.tasks.iter().any(|t| t.id == task_id));

    // Moving an existing task between projects bumps its revision.
    let plain = tasks::create(
        &mut db,
        req::<tasks::NewTask>(json!({ "id": id(), "title": "Loose task" })),
        NOW,
    )
    .unwrap()
    .0;
    let change = |revision: i64, project: Option<&str>| -> TaskProjectChange {
        req(json!({ "taskId": plain.id, "expectedRevision": revision,
                    "projectId": project, "milestoneId": null }))
    };
    assert!(set_task_project(&mut db, change(0, Some(&p.id)), NOW + 1).unwrap());
    assert_eq!(tasks::get(&db, &plain.id).unwrap().unwrap().revision, 1);
    assert_eq!(summary_of(&db, &p.id).open_tasks, 2);
    assert_eq!(
        set_task_project(&mut db, change(0, None), NOW)
            .unwrap_err()
            .code,
        ErrorCode::Conflict
    );
    assert!(!set_task_project(&mut db, change(1, Some(&p.id)), NOW).unwrap());
    assert!(set_task_project(&mut db, change(1, None), NOW).unwrap());
    assert_eq!(summary_of(&db, &p.id).open_tasks, 1);
    let orphan_milestone = req(json!({ "taskId": plain.id, "expectedRevision": 2,
                                       "projectId": null, "milestoneId": id() }));
    assert_eq!(
        set_task_project(&mut db, orphan_milestone, NOW)
            .unwrap_err()
            .field,
        Some("milestoneId")
    );

    // Tasks land in the project's area when it has one.
    let area: String = db
        .query_row(
            "SELECT area_id FROM task_lists WHERE id = ?1",
            [tasks::DEFAULT_LIST_ID],
            |row| row.get(0),
        )
        .unwrap();
    let second_list = tasks::create_list(
        &mut db,
        req(json!({ "id": id(), "areaId": area, "name": "Aaa first" })),
        NOW,
    )
    .unwrap()
    .0;
    let s = summary_of(&db, &other.id);
    edit(
        &mut db,
        req(with(edit_request(&s), json!({ "areaId": area }))),
        NOW,
    )
    .unwrap();
    let in_area = task(&mut db, &other.id, "In area", json!({}));
    let lists: Vec<String> = db
        .prepare("SELECT l.id FROM task_lists l WHERE l.area_id = ?1 ORDER BY l.sort_order, l.name, l.id")
        .unwrap()
        .query_map([&area], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(in_area.list_id, lists[0]);
    assert!(lists.contains(&second_list.id));
}

#[test]
fn last_worked_follows_project_work_and_task_changes() {
    let (_temp, mut db) = setup();
    let p = project(&mut db, "Siamux").project;
    assert_eq!(summary_of(&db, &p.id).last_worked_at, None);
    let t = task(&mut db, &p.id, "Write tests", json!({}));
    assert_eq!(summary_of(&db, &p.id).last_worked_at, Some(NOW));
    // Completing the task anywhere (here through the tasks module) counts.
    complete(&mut db, &t.id);
    assert_eq!(summary_of(&db, &p.id).last_worked_at, Some(NOW + 10));
    // Never moves backwards.
    milestone(&mut db, &p.id, "Later", None);
    assert_eq!(summary_of(&db, &p.id).last_worked_at, Some(NOW + 10));
}

#[test]
fn capture_creates_linked_tasks_and_notes() {
    let (_temp, mut db) = setup();
    let p = project(&mut db, "Siamux").project;
    let task_id = id();
    let capture_task = || -> Capture {
        req(json!({ "id": task_id, "projectId": p.id, "kind": "task",
                    "text": "Check lease expiry\nWorkers renew every 10s" }))
    };
    let (result, changed) = capture(&mut db, capture_task(), NOW).unwrap();
    assert!(changed);
    assert_eq!(result.kind, CaptureKind::Task);
    let (_, changed) = capture(&mut db, capture_task(), NOW).unwrap();
    assert!(!changed, "a retried capture creates nothing");
    let stored = tasks::get(&db, &task_id).unwrap().unwrap();
    assert_eq!(
        (stored.title.as_str(), stored.notes.as_str()),
        ("Check lease expiry", "Workers renew every 10s")
    );

    let note_id = id();
    let capture_note = || -> Capture {
        req(json!({ "id": note_id, "projectId": p.id, "kind": "note",
                    "text": "Dispatcher idea\nUse fencing tokens." }))
    };
    assert!(capture(&mut db, capture_note(), NOW).unwrap().1);
    assert!(!capture(&mut db, capture_note(), NOW).unwrap().1);
    let d = detail(&db, &p.id).unwrap();
    assert_eq!(d.notes.len(), 1);
    assert_eq!(d.notes[0].title, "Dispatcher idea");
    assert_eq!(d.tasks.len(), 1);

    // An existing note from elsewhere is never adopted.
    let other = project(&mut db, "Tollgate").project;
    let adopt = req(
        json!({ "id": note_id, "projectId": other.id, "kind": "note",
                            "text": "Dispatcher idea\nUse fencing tokens." }),
    );
    assert_eq!(
        capture(&mut db, adopt, NOW).unwrap_err().code,
        ErrorCode::Conflict
    );
    let blank = req(json!({ "id": id(), "projectId": p.id, "kind": "note", "text": "  " }));
    assert_eq!(
        capture(&mut db, blank, NOW).unwrap_err().field,
        Some("text")
    );
    assert_eq!(count(&db, "SELECT count(*) FROM project_notes"), 1);
}

#[test]
fn activity_lists_project_task_milestone_and_decision_events() {
    let (_temp, mut db) = setup();
    let p = project(&mut db, "Siamux").project;
    // Nothing is recorded while activity recording is off.
    let silent = task(&mut db, &p.id, "Quiet", json!({}));
    complete(&mut db, &silent.id);
    let query = |project: Option<&str>| -> ActivityQuery {
        req(json!({ "projectId": project, "limit": 20 }))
    };
    assert!(activity(&db, &query(Some(&p.id))).unwrap().is_empty());

    record_activity(&mut db);
    let t = task(&mut db, &p.id, "Add failure-injection test", json!({}));
    complete(&mut db, &t.id);
    let m = milestone(&mut db, &p.id, "Lifecycle", None);
    set_milestone_status(
        &mut db,
        req(json!({ "id": m.id, "expectedRevision": 0, "status": "done" })),
        NOW + 20,
    )
    .unwrap();
    let decision_id = id();
    let decision = || -> NewDecision {
        req(
            json!({ "id": decision_id, "projectId": p.id, "title": "Lease token validation",
                    "decision": "Only the current attempt commits." }),
        )
    };
    create_decision(&mut db, decision(), NOW + 30).unwrap();
    assert!(!create_decision(&mut db, decision(), NOW + 30).unwrap().1);
    // Another project's work stays out of this feed.
    let other = project(&mut db, "Tollgate").project;
    let elsewhere = task(&mut db, &other.id, "Elsewhere", json!({}));
    complete(&mut db, &elsewhere.id);

    let feed = activity(&db, &query(Some(&p.id))).unwrap();
    let kinds: Vec<_> = feed.iter().map(|e| e.event_type.as_str()).collect();
    assert_eq!(
        kinds,
        [
            "project.decision_recorded",
            "project.milestone_completed",
            "task.completed",
        ]
    );
    assert!(feed.iter().all(|e| e.project_id == p.id));
    assert_eq!(feed[0].title, "Lease token validation");
    assert_eq!(detail(&db, &p.id).unwrap().activity, feed);

    let all = activity(&db, &query(None)).unwrap();
    assert!(all.iter().any(|e| e.project_id == other.id));
    assert!(all.iter().any(|e| e.event_type == "project.created"));
    let bad: ActivityQuery = req(json!({ "limit": 0 }));
    assert_eq!(activity(&db, &bad).unwrap_err().field, Some("limit"));
    let missing: ActivityQuery = req(json!({ "projectId": id(), "limit": 5 }));
    assert_eq!(
        activity(&db, &missing).unwrap_err().code,
        ErrorCode::NotFound
    );
}

#[test]
fn milestones_in_range_cover_dated_milestones_of_active_projects() {
    let (_temp, mut db) = setup();
    let p = project(&mut db, "Siamux").project;
    milestone(&mut db, &p.id, "Before", Some("2027-01-31"));
    let inside = milestone(&mut db, &p.id, "Inside", Some("2027-02-01"));
    milestone(&mut db, &p.id, "End is exclusive", Some("2027-03-01"));
    milestone(&mut db, &p.id, "Undated", None);
    let range: MilestoneRange = req(json!({ "from": "2027-02-01", "to": "2027-03-01" }));
    let found = milestones_in_range(&db, &range).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(
        (found[0].id.as_str(), found[0].project_name.as_str()),
        (inside.id.as_str(), "Siamux")
    );
    let backwards: MilestoneRange = req(json!({ "from": "2027-03-01", "to": "2027-02-01" }));
    assert_eq!(
        milestones_in_range(&db, &backwards).unwrap_err().field,
        Some("to")
    );
    let invalid: MilestoneRange = req(json!({ "from": "2027-13-01", "to": "2027-02-01" }));
    assert_eq!(
        milestones_in_range(&db, &invalid).unwrap_err().field,
        Some("from")
    );

    let s = summary_of(&db, &p.id);
    set_archived(
        &mut db,
        req(json!({ "id": p.id, "expectedRevision": s.project.revision, "archived": true })),
        NOW,
    )
    .unwrap();
    assert!(milestones_in_range(&db, &range).unwrap().is_empty());
}

#[test]
fn objectives_phases_and_decisions_are_validated_and_revision_checked() {
    let (_temp, mut db) = setup();
    let p = project(&mut db, "Siamux").project;

    let objective_id = id();
    let new_objective = || -> NewObjective {
        req(
            json!({ "id": objective_id, "projectId": p.id, "kind": "criterion",
                    "text": "No duplicate commits under failover" }),
        )
    };
    let (o, created) = create_objective(&mut db, new_objective(), NOW).unwrap();
    assert!(created && o.met_at.is_none());
    assert!(!create_objective(&mut db, new_objective(), NOW).unwrap().1);
    let met = |revision: i64, met: bool| -> ObjectiveEdit {
        req(json!({ "id": objective_id, "expectedRevision": revision,
                    "text": "No duplicate commits under failover", "met": met }))
    };
    let (o, _) = edit_objective(&mut db, met(0, true), NOW + 5).unwrap();
    assert_eq!(o.met_at, Some(NOW + 5));
    assert_eq!(
        edit_objective(&mut db, met(0, false), NOW)
            .unwrap_err()
            .code,
        ErrorCode::Conflict
    );
    let blank = req(json!({ "id": id(), "projectId": p.id, "kind": "objective", "text": " " }));
    assert_eq!(
        create_objective(&mut db, blank, NOW).unwrap_err().field,
        Some("text")
    );
    let delete: ItemDelete = req(json!({ "id": objective_id, "expectedRevision": 0 }));
    assert_eq!(
        delete_objective(&mut db, delete, NOW).unwrap_err().code,
        ErrorCode::Conflict
    );
    delete_objective(
        &mut db,
        req(json!({ "id": objective_id, "expectedRevision": 1 })),
        NOW,
    )
    .unwrap();
    assert!(detail(&db, &p.id).unwrap().objectives.is_empty());

    let late = create_phase(
        &mut db,
        req(json!({ "id": id(), "projectId": p.id, "title": "Hardening",
                    "startDate": "2027-03-01", "endDate": "2027-04-01" })),
        NOW,
    )
    .unwrap()
    .0;
    create_phase(
        &mut db,
        req(
            json!({ "id": id(), "projectId": p.id, "title": "Foundations",
                    "startDate": "2027-01-01", "status": "active" }),
        ),
        NOW,
    )
    .unwrap();
    let backwards = req(json!({ "id": id(), "projectId": p.id, "title": "Bad",
                                "startDate": "2027-03-01", "endDate": "2027-02-01" }));
    assert_eq!(
        create_phase(&mut db, backwards, NOW).unwrap_err().field,
        Some("endDate")
    );
    let titles: Vec<_> = detail(&db, &p.id)
        .unwrap()
        .phases
        .into_iter()
        .map(|phase| phase.title)
        .collect();
    assert_eq!(titles, ["Foundations", "Hardening"]);
    let phase_edit = |revision: i64| -> PhaseEdit {
        req(
            json!({ "id": late.id, "expectedRevision": revision, "title": "Hardening",
                    "notes": "Chaos tests", "startDate": "2027-03-01", "endDate": null,
                    "status": "done" }),
        )
    };
    let (edited, _) = edit_phase(&mut db, phase_edit(0), NOW).unwrap();
    assert_eq!((edited.status, edited.revision), (PhaseStatus::Done, 1));
    assert_eq!(
        edit_phase(&mut db, phase_edit(0), NOW).unwrap_err().code,
        ErrorCode::Conflict
    );
    delete_phase(
        &mut db,
        req(json!({ "id": late.id, "expectedRevision": 1 })),
        NOW,
    )
    .unwrap();

    let d = create_decision(
        &mut db,
        req(
            json!({ "id": id(), "projectId": p.id, "title": "ADR-003 Worker recovery",
                    "decidedOn": "2027-01-10" }),
        ),
        NOW,
    )
    .unwrap()
    .0;
    assert_eq!(d.status, DecisionStatus::Accepted);
    let supersede = |revision: i64| -> DecisionEdit {
        req(
            json!({ "id": d.id, "expectedRevision": revision, "title": d.title,
                    "context": "", "decision": "", "status": "superseded",
                    "decidedOn": "2027-01-10" }),
        )
    };
    let (superseded, _) = edit_decision(&mut db, supersede(0), NOW).unwrap();
    assert_eq!(superseded.status, DecisionStatus::Superseded);
    assert_eq!(
        edit_decision(&mut db, supersede(0), NOW).unwrap_err().code,
        ErrorCode::Conflict
    );
    let bad_date = req(json!({ "id": id(), "projectId": p.id, "title": "X", "decidedOn": "soon" }));
    assert_eq!(
        create_decision(&mut db, bad_date, NOW).unwrap_err().field,
        Some("decidedOn")
    );
    assert_eq!(
        detail(&db, &p.id).unwrap().decisions.len(),
        1,
        "decisions are kept"
    );
}

#[test]
fn overview_counts_resources_and_detail_lists_them() {
    let (_temp, mut db) = setup();
    let p = project(&mut db, "Siamux").project;
    let (live, archived) = (id(), id());
    for (resource, at) in [(&live, None), (&archived, Some(NOW))] {
        db.execute(
            "INSERT INTO resources (id, kind, title, url, normalized_url, created_at, updated_at, archived_at)
             VALUES (?1, 'link', 'Database internals', ?2, ?2, ?3, ?3, ?4)",
            params![resource, format!("https://example.com/{resource}"), NOW, at],
        )
        .unwrap();
        db.execute(
            "INSERT INTO project_resources (project_id, resource_id, created_at) VALUES (?1, ?2, ?3)",
            params![p.id, resource, NOW],
        )
        .unwrap();
    }
    assert_eq!(overview(&db).unwrap().projects[0].resource_count, 1);
    let d = detail(&db, &p.id).unwrap();
    assert_eq!(d.resources.len(), 1);
    assert_eq!(d.resources[0].id, live);
    assert_eq!(d.summary.resource_count, 1);
    assert_eq!(detail(&db, &id()).unwrap_err().code, ErrorCode::NotFound);
    assert_eq!(detail(&db, "bad").unwrap_err().field, Some("id"));
}

#[test]
fn schema_is_validated() {
    let (_temp, db) = setup();
    validate_schema(&db).unwrap();
}

#[test]
fn task_project_reports_the_link_for_the_inspector() {
    let (_temp, mut db) = setup();
    let p = project(&mut db, "Siamux").project;
    let m = milestone(&mut db, &p.id, "Lifecycle", None);
    let linked = create_task(
        &mut db,
        req(json!({ "projectId": p.id, "milestoneId": m.id,
                    "task": { "id": id(), "title": "Trace dispatch" } })),
        NOW,
    )
    .unwrap()
    .0;
    let link = task_project(&db, &linked.id).unwrap();
    assert_eq!(link.project_id.as_deref(), Some(p.id.as_str()));
    assert_eq!(link.milestone_id.as_deref(), Some(m.id.as_str()));
    let loose = tasks::create(
        &mut db,
        req::<tasks::NewTask>(json!({ "id": id(), "title": "Loose" })),
        NOW,
    )
    .unwrap()
    .0;
    assert_eq!(task_project(&db, &loose.id).unwrap().project_id, None);
    assert_eq!(
        task_project(&db, &id()).unwrap_err().code,
        ErrorCode::NotFound
    );
    assert_eq!(task_project(&db, "bad").unwrap_err().field, Some("taskId"));
}
