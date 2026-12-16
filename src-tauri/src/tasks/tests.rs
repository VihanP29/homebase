use super::*;
use crate::{
    db::Profile,
    settings::{self, SettingsUpdate, Theme},
};

const NOW: i64 = 1_800_000_000_000;

fn id() -> String {
    Uuid::new_v4().to_string()
}

fn new(title: &str) -> NewTask {
    NewTask {
        id: id(),
        title: title.into(),
        list_id: None,
        priority: None,
        due_date: None,
        planned_date: None,
    }
}

fn count(db: &Connection, sql: &str) -> i64 {
    db.query_row(sql, [], |row| row.get(0)).unwrap()
}

#[test]
fn create_is_validated_and_idempotent() {
    let temp = tempfile::tempdir().unwrap();
    let profile = Profile::lock(temp.path()).unwrap();
    let mut db = profile.open().unwrap();
    assert_eq!(overview(&db).unwrap().lists.len(), 1);

    for (bad, field) in [
        (
            NewTask {
                title: "  ".into(),
                ..new("")
            },
            "title",
        ),
        (
            NewTask {
                due_date: Some("2026-02-30".into()),
                ..new("x")
            },
            "dueDate",
        ),
        (
            NewTask {
                planned_date: Some("2026-1-01".into()),
                ..new("x")
            },
            "plannedDate",
        ),
        (
            NewTask {
                priority: Some(4),
                ..new("x")
            },
            "priority",
        ),
        (
            NewTask {
                id: "nope".into(),
                ..new("x")
            },
            "id",
        ),
        (
            NewTask {
                list_id: Some(id()),
                ..new("x")
            },
            "listId",
        ),
    ] {
        assert_eq!(create(&mut db, bad, NOW).unwrap_err().field, Some(field));
    }

    let request = NewTask {
        due_date: Some("2028-02-29".into()),
        planned_date: Some("2028-02-27".into()),
        priority: Some(1),
        ..new("  Pay rent ")
    };
    let task_id = request.id.clone();
    let (task, created) = create(&mut db, request, NOW).unwrap();
    assert!(created);
    assert_eq!(task.title, "Pay rent");
    assert_eq!(task.due_date.as_deref(), Some("2028-02-29"));
    assert_eq!(task.planned_date.as_deref(), Some("2028-02-27"));
    let retry = NewTask {
        id: task_id.clone(),
        ..new("Pay rent")
    };
    let (same, created) = create(&mut db, retry, NOW + 1).unwrap();
    assert!(!created);
    assert_eq!(same, task);
    let clash = NewTask {
        id: task_id,
        ..new("Different")
    };
    assert_eq!(
        create(&mut db, clash, NOW).unwrap_err().code,
        ErrorCode::Conflict
    );
    assert_eq!(count(&db, "SELECT count(*) FROM tasks"), 1);
}

#[test]
fn completion_records_history_once_and_reopen_is_explicit() {
    let temp = tempfile::tempdir().unwrap();
    let profile = Profile::lock(temp.path()).unwrap();
    let mut db = profile.open().unwrap();
    settings::update(
        &mut db,
        SettingsUpdate {
            theme: Theme::System,
            record_activity: true,
            expected_revision: 0,
        },
    )
    .unwrap();
    let (task, _) = create(&mut db, new("Water plants"), NOW).unwrap();
    let operation = id();
    let complete = |op: &str| StatusChange {
        id: task.id.clone(),
        status: Status::Completed,
        operation_id: op.into(),
    };

    let (done, changed) = set_status(&mut db, complete(&operation), NOW + 5).unwrap();
    assert!(changed);
    assert_eq!(done.status, Status::Completed);
    assert_eq!(done.completed_at, Some(NOW + 5));
    assert_eq!(done.revision, 1);
    // Retry after a lost reply and a second completion from another widget.
    assert!(
        !set_status(&mut db, complete(&operation), NOW + 6)
            .unwrap()
            .1
    );
    assert!(!set_status(&mut db, complete(&id()), NOW + 7).unwrap().1);
    assert_eq!(count(&db, "SELECT count(*) FROM task_transitions"), 1);
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM activity_events WHERE event_type = 'task.completed'"
        ),
        1
    );

    let reopen = StatusChange {
        id: task.id.clone(),
        status: Status::Open,
        operation_id: id(),
    };
    let (open, changed) = set_status(&mut db, reopen, NOW + 9).unwrap();
    assert!(changed);
    assert_eq!(
        (open.status, open.completed_at, open.revision),
        (Status::Open, None, 2)
    );
    assert_eq!(count(&db, "SELECT count(*) FROM task_transitions"), 2);
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM activity_events WHERE event_type = 'task.reopened'"
        ),
        1
    );
    // An operation id can't be reused for a different task.
    let (other, _) = create(&mut db, new("Other"), NOW).unwrap();
    let reused = StatusChange {
        id: other.id,
        status: Status::Completed,
        operation_id: operation,
    };
    assert_eq!(
        set_status(&mut db, reused, NOW).unwrap_err().field,
        Some("operationId")
    );
}

#[test]
fn edit_checks_revision_and_archive_keeps_history() {
    let temp = tempfile::tempdir().unwrap();
    let profile = Profile::lock(temp.path()).unwrap();
    let mut db = profile.open().unwrap();
    let (task, _) = create(&mut db, new("Draft"), NOW).unwrap();
    let edit_to = |revision: i64, title: &str| TaskEdit {
        id: task.id.clone(),
        expected_revision: revision,
        list_id: task.list_id.clone(),
        title: title.into(),
        notes: "Bring receipts".into(),
        priority: Some(2),
        due_date: Some("2027-01-08".into()),
        planned_date: Some("2027-01-06".into()),
        parent_task_id: None,
        estimate_minutes: None,
        someday: false,
        stage: Stage::Todo,
        tags: Vec::new(),
    };
    let (edited, changed) = edit(&mut db, edit_to(0, "Taxes"), NOW + 1).unwrap();
    assert!(changed);
    assert_eq!(edited.revision, 1);
    assert_eq!(edited.due_date.as_deref(), Some("2027-01-08"));
    assert_eq!(
        edit(&mut db, edit_to(0, "Stale"), NOW).unwrap_err().code,
        ErrorCode::Conflict
    );
    assert!(!edit(&mut db, edit_to(1, "Taxes"), NOW).unwrap().1);

    set_status(
        &mut db,
        StatusChange {
            id: task.id.clone(),
            status: Status::Completed,
            operation_id: id(),
        },
        NOW + 2,
    )
    .unwrap();
    assert_eq!(
        archive(
            &mut db,
            Archive {
                id: task.id.clone(),
                expected_revision: 1
            },
            NOW
        )
        .unwrap_err()
        .code,
        ErrorCode::Conflict
    );
    archive(
        &mut db,
        Archive {
            id: task.id.clone(),
            expected_revision: 2,
        },
        NOW + 3,
    )
    .unwrap();
    assert!(overview(&db).unwrap().tasks.is_empty());
    assert_eq!(count(&db, "SELECT count(*) FROM task_transitions"), 1);
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM tasks WHERE archived_at IS NOT NULL"
        ),
        1
    );
    // Archived ids are not reusable and the task is not found for edits.
    let retry = NewTask {
        id: task.id.clone(),
        ..new("Taxes")
    };
    assert_eq!(
        create(&mut db, retry, NOW).unwrap_err().code,
        ErrorCode::Conflict
    );
    assert_eq!(
        edit(&mut db, edit_to(3, "x"), NOW).unwrap_err().code,
        ErrorCode::NotFound
    );
}

#[test]
fn schema_enforces_status_and_date_invariants() {
    let temp = tempfile::tempdir().unwrap();
    let profile = Profile::lock(temp.path()).unwrap();
    let db = profile.open().unwrap();
    let insert = |status: &str, completed: Option<i64>, due: Option<&str>| {
        db.execute(
            "INSERT INTO tasks (id, list_id, title, status, completed_at, due_date, created_at, updated_at)
             VALUES (?1, ?2, 't', ?3, ?4, ?5, 0, 0)",
            params![id(), DEFAULT_LIST_ID, status, completed, due],
        )
    };
    assert!(insert("completed", None, None).is_err());
    assert!(insert("open", Some(1), None).is_err());
    assert!(insert("open", None, Some("2026-13-01")).is_err());
    assert!(insert("open", None, Some("2026-12-15")).is_ok());
}

// ---- M1 task details ----

fn open_db(temp: &tempfile::TempDir) -> Connection {
    Profile::lock(temp.path()).unwrap().open().unwrap()
}

fn detailed(title: &str) -> CreateTask {
    CreateTask {
        id: id(),
        title: title.into(),
        ..CreateTask::default()
    }
}

fn edit_of(task: &Task) -> TaskEdit {
    TaskEdit {
        id: task.id.clone(),
        expected_revision: task.revision,
        list_id: task.list_id.clone(),
        title: task.title.clone(),
        notes: task.notes.clone(),
        priority: task.priority,
        due_date: task.due_date.clone(),
        planned_date: task.planned_date.clone(),
        parent_task_id: task.parent_task_id.clone(),
        estimate_minutes: task.estimate_minutes,
        someday: task.someday,
        stage: task.stage,
        tags: task.tags.clone(),
    }
}

fn find(db: &Connection, id: &str) -> Task {
    get(db, id).unwrap().unwrap()
}

fn new_list(db: &mut Connection, area_id: &str, name: &str) -> TaskList {
    create_list(
        db,
        NewList {
            id: id(),
            area_id: area_id.into(),
            name: name.into(),
        },
        NOW,
    )
    .unwrap()
    .0
}

const DEFAULT_AREA_ID: &str = "00000000-0000-4000-8000-000000000001";

#[test]
fn details_are_validated_and_someday_excludes_a_planned_date() {
    let temp = tempfile::tempdir().unwrap();
    let mut db = open_db(&temp);
    for (bad, field) in [
        (
            CreateTask {
                someday: true,
                planned_date: Some("2027-01-01".into()),
                ..detailed("x")
            },
            "someday",
        ),
        (
            CreateTask {
                estimate_minutes: Some(0),
                ..detailed("x")
            },
            "estimateMinutes",
        ),
        (
            CreateTask {
                estimate_minutes: Some(MAX_ESTIMATE_MINUTES + 1),
                ..detailed("x")
            },
            "estimateMinutes",
        ),
        (
            CreateTask {
                tags: vec!["a,b".into()],
                ..detailed("x")
            },
            "tags",
        ),
        (
            CreateTask {
                parent_task_id: Some(id()),
                ..detailed("x")
            },
            "parentTaskId",
        ),
        (
            CreateTask {
                notes: "n".repeat(20_001),
                ..detailed("x")
            },
            "notes",
        ),
    ] {
        assert_eq!(create(&mut db, bad, NOW).unwrap_err().field, Some(field));
    }
    let (task, _) = create(
        &mut db,
        CreateTask {
            someday: true,
            stage: Stage::Doing,
            estimate_minutes: Some(45),
            tags: vec![" Deep  work ".into(), "errands".into(), "DEEP WORK".into()],
            ..detailed("Plan trip")
        },
        NOW,
    )
    .unwrap();
    assert!(task.someday);
    assert_eq!(task.stage, Stage::Doing);
    assert_eq!(task.estimate_minutes, Some(45));
    assert_eq!(task.tags, vec!["Deep work", "errands"]);

    // Editing in a planned date while Someday stays set is rejected; clearing
    // Someday in the same edit is accepted.
    let mut planned = edit_of(&task);
    planned.planned_date = Some("2027-02-01".into());
    assert_eq!(
        edit(&mut db, planned, NOW).unwrap_err().field,
        Some("someday")
    );
    let mut planned = edit_of(&task);
    planned.planned_date = Some("2027-02-01".into());
    planned.someday = false;
    planned.tags = vec!["Errands".into(), "Travel".into()];
    let (edited, changed) = edit(&mut db, planned, NOW + 1).unwrap();
    assert!(changed);
    assert!(!edited.someday);
    assert_eq!(edited.tags, vec!["errands", "Travel"]);
    // The tag spelling is normalized, so a case-only change is not an edit.
    let mut same = edit_of(&edited);
    same.tags = vec!["ERRANDS".into(), "travel".into()];
    assert!(!edit(&mut db, same, NOW + 2).unwrap().1);
    assert_eq!(count(&db, "SELECT count(*) FROM task_tags"), 2);
    // The schema refuses the combination even without Rust validation.
    assert!(db
        .execute("UPDATE tasks SET someday = 1 WHERE id = ?1", [&edited.id])
        .is_err());
    assert!(db
        .execute(
            "UPDATE tasks SET stage = 'done' WHERE id = ?1",
            [&edited.id]
        )
        .is_err());

    let (staged, changed) = set_stage(
        &mut db,
        StageChange {
            id: edited.id.clone(),
            stage: Stage::Todo,
        },
        NOW + 3,
    )
    .unwrap();
    assert!(changed);
    assert_eq!(staged.stage, Stage::Todo);
    assert_eq!(staged.revision, edited.revision + 1);
}

#[test]
fn subtasks_are_one_level_and_follow_their_parent() {
    let temp = tempfile::tempdir().unwrap();
    let mut db = open_db(&temp);
    let other = new_list(&mut db, DEFAULT_AREA_ID, "Errands");
    let (parent, _) = create(&mut db, detailed("Move flat"), NOW).unwrap();
    let (child, _) = create(
        &mut db,
        CreateTask {
            parent_task_id: Some(parent.id.clone()),
            ..detailed("Book van")
        },
        NOW,
    )
    .unwrap();
    assert_eq!(child.parent_task_id.as_deref(), Some(parent.id.as_str()));
    assert_eq!(child.list_id, parent.list_id);

    // No grandchildren, no subtask in another list, no parent becoming a subtask.
    let grandchild = CreateTask {
        parent_task_id: Some(child.id.clone()),
        ..detailed("x")
    };
    assert_eq!(
        create(&mut db, grandchild, NOW).unwrap_err().field,
        Some("parentTaskId")
    );
    let elsewhere = CreateTask {
        parent_task_id: Some(parent.id.clone()),
        list_id: Some(other.id.clone()),
        ..detailed("x")
    };
    assert_eq!(
        create(&mut db, elsewhere, NOW).unwrap_err().field,
        Some("listId")
    );
    let (loose, _) = create(&mut db, detailed("Loose"), NOW).unwrap();
    let mut nest_parent = edit_of(&parent);
    nest_parent.parent_task_id = Some(loose.id.clone());
    assert_eq!(
        edit(&mut db, nest_parent, NOW).unwrap_err().field,
        Some("parentTaskId")
    );
    let mut stray = edit_of(&child);
    stray.list_id = other.id.clone();
    assert_eq!(edit(&mut db, stray, NOW).unwrap_err().field, Some("listId"));
    let mut own = edit_of(&loose);
    own.parent_task_id = Some(loose.id.clone());
    assert_eq!(
        edit(&mut db, own, NOW).unwrap_err().field,
        Some("parentTaskId")
    );
    // Triggers enforce the same rules below Rust.
    assert!(db
        .execute(
            "UPDATE tasks SET list_id = ?2 WHERE id = ?1",
            params![child.id, other.id]
        )
        .is_err());
    assert!(db
        .execute(
            "UPDATE tasks SET parent_task_id = ?2 WHERE id = ?1",
            params![loose.id, child.id]
        )
        .is_err());

    // Moving the parent (edit or bulk move) moves its subtasks.
    let mut moved = edit_of(&parent);
    moved.list_id = other.id.clone();
    edit(&mut db, moved, NOW + 1).unwrap();
    assert_eq!(find(&db, &child.id).list_id, other.id);
    assert_eq!(find(&db, &child.id).revision, child.revision + 1);
    assert!(move_many(
        &mut db,
        MoveTasks {
            ids: vec![parent.id.clone(), child.id.clone()],
            list_id: DEFAULT_LIST_ID.into(),
            before_id: None,
        },
        NOW + 2
    )
    .unwrap());
    assert_eq!(find(&db, &child.id).list_id, DEFAULT_LIST_ID);
    // A subtask can't be moved alone.
    assert_eq!(
        move_many(
            &mut db,
            MoveTasks {
                ids: vec![child.id.clone()],
                list_id: other.id.clone(),
                before_id: None,
            },
            NOW
        )
        .unwrap_err()
        .field,
        Some("ids")
    );
    // Detaching makes it a top-level task that can move freely.
    let mut detach = edit_of(&find(&db, &child.id));
    detach.parent_task_id = None;
    detach.list_id = other.id.clone();
    let (detached, _) = edit(&mut db, detach, NOW + 3).unwrap();
    assert_eq!(
        (detached.parent_task_id, detached.list_id),
        (None, other.id)
    );
}

#[test]
fn dependencies_reject_self_links_and_cycles() {
    let temp = tempfile::tempdir().unwrap();
    let mut db = open_db(&temp);
    let [a, b, c] = ["A", "B", "C"].map(|t| create(&mut db, detailed(t), NOW).unwrap().0);
    let link = |task: &Task, on: &Task| DependencyChange {
        task_id: task.id.clone(),
        depends_on_task_id: on.id.clone(),
    };
    assert_eq!(
        add_dependency(&mut db, link(&a, &a), NOW)
            .unwrap_err()
            .field,
        Some("dependsOnTaskId")
    );
    assert!(add_dependency(&mut db, link(&a, &b), NOW).unwrap());
    assert!(!add_dependency(&mut db, link(&a, &b), NOW).unwrap());
    assert!(add_dependency(&mut db, link(&b, &c), NOW).unwrap());
    for cycle in [link(&b, &a), link(&c, &a)] {
        assert_eq!(
            add_dependency(&mut db, cycle, NOW).unwrap_err().field,
            Some("dependsOnTaskId")
        );
    }
    assert!(db
        .execute(
            "INSERT INTO task_dependencies VALUES (?1, ?2, 0)",
            params![b.id, a.id]
        )
        .is_err());
    let missing = DependencyChange {
        task_id: a.id.clone(),
        depends_on_task_id: id(),
    };
    assert_eq!(
        add_dependency(&mut db, missing, NOW).unwrap_err().code,
        ErrorCode::NotFound
    );
    let overview = overview(&db).unwrap();
    assert_eq!(overview.dependencies.len(), 2);
    assert!(remove_dependency(&mut db, link(&b, &c)).unwrap());
    assert!(!remove_dependency(&mut db, link(&b, &c)).unwrap());
    // Now c -> a is allowed: a -> b no longer reaches c.
    assert!(add_dependency(&mut db, link(&c, &a), NOW).unwrap());
}

#[test]
fn duplicate_copies_fields_tags_and_subtasks_but_not_history() {
    let temp = tempfile::tempdir().unwrap();
    let mut db = open_db(&temp);
    let (source, _) = create(
        &mut db,
        CreateTask {
            priority: Some(1),
            due_date: Some("2027-03-01".into()),
            estimate_minutes: Some(30),
            notes: "Bring ID".into(),
            tags: vec!["Admin".into()],
            ..detailed("Renew passport")
        },
        NOW,
    )
    .unwrap();
    let (sub, _) = create(
        &mut db,
        CreateTask {
            parent_task_id: Some(source.id.clone()),
            ..detailed("Photos")
        },
        NOW,
    )
    .unwrap();
    set_status(
        &mut db,
        StatusChange {
            id: source.id.clone(),
            status: Status::Completed,
            operation_id: id(),
        },
        NOW + 1,
    )
    .unwrap();
    let request = |new_id: &str| Duplicate {
        id: source.id.clone(),
        new_id: new_id.into(),
    };
    let copy_id = id();
    let (copy, created) = duplicate(&mut db, request(&copy_id), NOW + 2).unwrap();
    assert!(created);
    assert_eq!(copy.id, copy_id);
    assert_eq!(
        (copy.title.as_str(), copy.notes.as_str(), copy.priority),
        ("Renew passport", "Bring ID", Some(1))
    );
    assert_eq!(copy.due_date.as_deref(), Some("2027-03-01"));
    assert_eq!(copy.estimate_minutes, Some(30));
    assert_eq!(copy.tags, vec!["Admin"]);
    assert_eq!(
        (copy.status, copy.completed_at, copy.revision),
        (Status::Open, None, 0)
    );
    // A retry returns the same copy without copying the subtasks again.
    let (again, created) = duplicate(&mut db, request(&copy_id), NOW + 3).unwrap();
    assert!(!created);
    assert_eq!(again, copy);
    let copied_subtasks: Vec<Task> = overview(&db)
        .unwrap()
        .tasks
        .into_iter()
        .filter(|t| t.parent_task_id.as_deref() == Some(copy_id.as_str()))
        .collect();
    assert_eq!(copied_subtasks.len(), 1);
    assert_eq!(copied_subtasks[0].title, sub.title);
    assert_ne!(copied_subtasks[0].id, sub.id);
    assert_eq!(
        count(
            &db,
            &format!("SELECT count(*) FROM task_transitions WHERE task_id = '{copy_id}'")
        ),
        0
    );
    assert_eq!(
        duplicate(&mut db, request(&source.id), NOW)
            .unwrap_err()
            .field,
        Some("newId")
    );
}

#[test]
fn bulk_operations_run_in_one_transaction() {
    let temp = tempfile::tempdir().unwrap();
    let mut db = open_db(&temp);
    settings::update(
        &mut db,
        SettingsUpdate {
            theme: Theme::System,
            record_activity: true,
            expected_revision: 0,
        },
    )
    .unwrap();
    let target = new_list(&mut db, DEFAULT_AREA_ID, "Later");
    let [a, b, c] = ["A", "B", "C"].map(|t| {
        create(
            &mut db,
            CreateTask {
                due_date: Some("2027-05-01".into()),
                ..detailed(t)
            },
            NOW,
        )
        .unwrap()
        .0
    });

    // Reschedule: one failing id rolls back the whole selection.
    let failing = Reschedule {
        ids: vec![a.id.clone(), id()],
        planned_date: Some("2027-04-01".into()),
        someday: false,
    };
    assert_eq!(
        reschedule_many(&mut db, failing, NOW).unwrap_err().code,
        ErrorCode::NotFound
    );
    assert_eq!(find(&db, &a.id).planned_date, None);
    let postpone = Reschedule {
        ids: vec![a.id.clone(), b.id.clone()],
        planned_date: Some("2027-04-01".into()),
        someday: false,
    };
    assert!(reschedule_many(&mut db, postpone, NOW + 1).unwrap());
    let rescheduled = find(&db, &a.id);
    assert_eq!(rescheduled.planned_date.as_deref(), Some("2027-04-01"));
    // Postponing never changes the deadline.
    assert_eq!(rescheduled.due_date.as_deref(), Some("2027-05-01"));
    let to_someday = Reschedule {
        ids: vec![a.id.clone()],
        planned_date: None,
        someday: true,
    };
    assert!(reschedule_many(&mut db, to_someday, NOW + 2).unwrap());
    assert!(find(&db, &a.id).someday);
    assert_eq!(find(&db, &a.id).planned_date, None);
    let invalid = Reschedule {
        ids: vec![a.id.clone()],
        planned_date: Some("2027-04-01".into()),
        someday: true,
    };
    assert_eq!(
        reschedule_many(&mut db, invalid, NOW).unwrap_err().field,
        Some("someday")
    );
    assert_eq!(
        reschedule_many(
            &mut db,
            Reschedule {
                ids: vec![a.id.clone(), a.id.clone()],
                planned_date: None,
                someday: false
            },
            NOW
        )
        .unwrap_err()
        .field,
        Some("ids")
    );

    // Move, with ordering before another task.
    assert!(move_many(
        &mut db,
        MoveTasks {
            ids: vec![a.id.clone()],
            list_id: target.id.clone(),
            before_id: None,
        },
        NOW + 3
    )
    .unwrap());
    assert!(move_many(
        &mut db,
        MoveTasks {
            ids: vec![c.id.clone(), b.id.clone()],
            list_id: target.id.clone(),
            before_id: Some(a.id.clone()),
        },
        NOW + 4
    )
    .unwrap());
    let order: Vec<String> = overview(&db)
        .unwrap()
        .tasks
        .into_iter()
        .filter(|t| t.list_id == target.id)
        .map(|t| t.title)
        .collect();
    assert_eq!(order, vec!["C", "B", "A"]);
    assert_eq!(
        move_many(
            &mut db,
            MoveTasks {
                ids: vec![a.id.clone()],
                list_id: target.id.clone(),
                before_id: Some(a.id.clone()),
            },
            NOW
        )
        .unwrap_err()
        .field,
        Some("beforeId")
    );

    // Bulk completion: one transition and activity event per task, retry-safe.
    let changes = || StatusChanges {
        changes: vec![
            StatusChange {
                id: a.id.clone(),
                status: Status::Completed,
                operation_id: "10000000-0000-4000-8000-000000000001".into(),
            },
            StatusChange {
                id: b.id.clone(),
                status: Status::Completed,
                operation_id: "10000000-0000-4000-8000-000000000002".into(),
            },
        ],
    };
    let (done, changed) = set_status_many(&mut db, changes(), NOW + 5).unwrap();
    assert!(changed);
    assert!(done.iter().all(|t| t.status == Status::Completed));
    assert!(!set_status_many(&mut db, changes(), NOW + 6).unwrap().1);
    assert_eq!(count(&db, "SELECT count(*) FROM task_transitions"), 2);
    assert_eq!(
        count(
            &db,
            "SELECT count(*) FROM activity_events WHERE event_type = 'task.completed'"
        ),
        2
    );
    // A failure partway (unknown task) leaves no partial completion.
    let partial = StatusChanges {
        changes: vec![
            StatusChange {
                id: c.id.clone(),
                status: Status::Completed,
                operation_id: id(),
            },
            StatusChange {
                id: id(),
                status: Status::Completed,
                operation_id: id(),
            },
        ],
    };
    assert!(set_status_many(&mut db, partial, NOW).is_err());
    assert_eq!(find(&db, &c.id).status, Status::Open);
    assert_eq!(count(&db, "SELECT count(*) FROM task_transitions"), 2);

    // Bulk archive is retry-safe.
    let archive_all = || ArchiveTasks {
        ids: vec![a.id.clone(), c.id.clone()],
    };
    assert!(archive_many(&mut db, archive_all(), NOW + 7).unwrap());
    assert!(!archive_many(&mut db, archive_all(), NOW + 8).unwrap());
    assert_eq!(overview(&db).unwrap().tasks.len(), 1);
    assert_eq!(archived(&db).unwrap().tasks.len(), 2);
}

#[test]
fn archive_restore_and_confirmed_permanent_delete() {
    let temp = tempfile::tempdir().unwrap();
    let mut db = open_db(&temp);
    settings::update(
        &mut db,
        SettingsUpdate {
            theme: Theme::System,
            record_activity: true,
            expected_revision: 0,
        },
    )
    .unwrap();
    let list = new_list(&mut db, DEFAULT_AREA_ID, "Home");
    let (parent, _) = create(
        &mut db,
        CreateTask {
            list_id: Some(list.id.clone()),
            tags: vec!["House".into()],
            ..detailed("Paint")
        },
        NOW,
    )
    .unwrap();
    let (child, _) = create(
        &mut db,
        CreateTask {
            parent_task_id: Some(parent.id.clone()),
            ..detailed("Buy brushes")
        },
        NOW,
    )
    .unwrap();
    let (blocker, _) = create(&mut db, detailed("Choose colour"), NOW).unwrap();
    add_dependency(
        &mut db,
        DependencyChange {
            task_id: parent.id.clone(),
            depends_on_task_id: blocker.id.clone(),
        },
        NOW,
    )
    .unwrap();
    set_status(
        &mut db,
        StatusChange {
            id: parent.id.clone(),
            status: Status::Completed,
            operation_id: id(),
        },
        NOW + 1,
    )
    .unwrap();
    let parent = find(&db, &parent.id);

    // Only archived tasks can be deleted.
    assert_eq!(
        delete_many(
            &mut db,
            DeleteTasks {
                ids: vec![parent.id.clone()]
            },
            NOW
        )
        .unwrap_err()
        .field,
        Some("ids")
    );
    archive(
        &mut db,
        Archive {
            id: parent.id.clone(),
            expected_revision: parent.revision,
        },
        NOW + 2,
    )
    .unwrap();
    assert!(get(&db, &child.id).unwrap().is_none());
    // A subtask can't come back without its parent.
    assert_eq!(
        restore(
            &mut db,
            Restore {
                id: child.id.clone(),
                list_id: None
            },
            NOW
        )
        .unwrap_err()
        .field,
        Some("parentTaskId")
    );
    // Restoring the parent brings back the subtasks archived with it. When its
    // list was archived meanwhile, a destination is required.
    set_list_archived(
        &mut db,
        ContainerArchive {
            id: list.id.clone(),
            expected_revision: list.revision,
            archived: true,
        },
        NOW + 3,
    )
    .unwrap();
    assert_eq!(
        restore(
            &mut db,
            Restore {
                id: parent.id.clone(),
                list_id: None
            },
            NOW
        )
        .unwrap_err()
        .field,
        Some("listId")
    );
    let (restored, changed) = restore(
        &mut db,
        Restore {
            id: parent.id.clone(),
            list_id: Some(DEFAULT_LIST_ID.into()),
        },
        NOW + 4,
    )
    .unwrap();
    assert!(changed);
    assert_eq!(restored.list_id, DEFAULT_LIST_ID);
    assert_eq!(restored.status, Status::Completed);
    assert_eq!(find(&db, &child.id).list_id, DEFAULT_LIST_ID);
    assert!(
        !restore(
            &mut db,
            Restore {
                id: parent.id.clone(),
                list_id: None
            },
            NOW
        )
        .unwrap()
        .1
    );

    // History is readable, then deletion cascades and leaves activity rows.
    let transitions = history(&db, &parent.id).unwrap();
    assert_eq!(transitions.len(), 1);
    assert_eq!(transitions[0].to_status, Status::Completed);
    archive_many(
        &mut db,
        ArchiveTasks {
            ids: vec![parent.id.clone()],
        },
        NOW + 5,
    )
    .unwrap();
    let delete = || DeleteTasks {
        ids: vec![parent.id.clone(), child.id.clone()],
    };
    assert!(delete_many(&mut db, delete(), NOW + 6).unwrap());
    assert!(!delete_many(&mut db, delete(), NOW + 7).unwrap());
    for table in ["tasks", "task_tags", "task_dependencies"] {
        let remaining = count(
            &db,
            &format!(
                "SELECT count(*) FROM {table} WHERE {} IN ('{}', '{}')",
                if table == "tasks" { "id" } else { "task_id" },
                parent.id,
                child.id
            ),
        );
        assert_eq!(remaining, 0, "{table}");
    }
    assert_eq!(count(&db, "SELECT count(*) FROM task_transitions"), 0);
    assert_eq!(
        count(
            &db,
            &format!(
                "SELECT count(*) FROM activity_events WHERE entity_id = '{}'",
                parent.id
            )
        ),
        1
    );
    assert_eq!(
        history(&db, &parent.id).unwrap_err().code,
        ErrorCode::NotFound
    );
    // A stale create retry can't resurrect the deleted id.
    let resurrect = CreateTask {
        id: parent.id.clone(),
        ..detailed("Paint")
    };
    assert_eq!(
        create(&mut db, resurrect, NOW).unwrap_err().code,
        ErrorCode::Conflict
    );
    assert_eq!(
        get(&db, &blocker.id).unwrap().unwrap().title,
        "Choose colour"
    );
}

#[test]
fn areas_and_lists_are_editable_and_the_last_list_is_kept() {
    let temp = tempfile::tempdir().unwrap();
    let mut db = open_db(&temp);
    let area_id = id();
    let new_area = || NewArea {
        id: area_id.clone(),
        name: " School ".into(),
        color: Some(AreaColor::Classes),
    };
    let (area, created) = create_area(&mut db, new_area(), NOW).unwrap();
    assert!(created);
    assert_eq!(
        (area.name.as_str(), area.color, area.sort_order),
        ("School", Some(AreaColor::Classes), 1)
    );
    assert!(!create_area(&mut db, new_area(), NOW).unwrap().1);
    assert_eq!(
        create_area(
            &mut db,
            NewArea {
                name: "Other".into(),
                ..new_area()
            },
            NOW
        )
        .unwrap_err()
        .code,
        ErrorCode::Conflict
    );
    let (renamed, _) = edit_area(
        &mut db,
        AreaEdit {
            id: area_id.clone(),
            expected_revision: 0,
            name: "Classes".into(),
            color: Some(AreaColor::LifeAdmin),
        },
        NOW,
    )
    .unwrap();
    assert_eq!(renamed.revision, 1);
    assert_eq!(
        edit_area(
            &mut db,
            AreaEdit {
                id: area_id.clone(),
                expected_revision: 0,
                name: "Stale".into(),
                color: None,
            },
            NOW
        )
        .unwrap_err()
        .code,
        ErrorCode::Conflict
    );
    let comp = new_list(&mut db, &area_id, "COMP 301");
    let math = new_list(&mut db, &area_id, "MATH 383");
    assert_eq!((comp.sort_order, math.sort_order), (0, 1));
    assert_eq!(
        create_list(
            &mut db,
            NewList {
                id: id(),
                area_id: area_id.clone(),
                name: "COMP 301".into()
            },
            NOW
        )
        .unwrap_err()
        .field,
        Some("name")
    );
    assert!(reorder_lists(
        &mut db,
        ListOrder {
            area_id: area_id.clone(),
            ids: vec![math.id.clone(), comp.id.clone()]
        },
        NOW
    )
    .unwrap());
    // A stale set (missing a list) is a conflict.
    assert_eq!(
        reorder_lists(
            &mut db,
            ListOrder {
                area_id: area_id.clone(),
                ids: vec![math.id.clone()]
            },
            NOW
        )
        .unwrap_err()
        .code,
        ErrorCode::Conflict
    );
    assert!(reorder_areas(
        &mut db,
        AreaOrder {
            ids: vec![area_id.clone(), DEFAULT_AREA_ID.into()]
        },
        NOW
    )
    .unwrap());
    let view = overview(&db).unwrap();
    assert_eq!(view.areas[0].id, area_id);
    assert_eq!(view.lists[0].id, math.id);
    let (moved, _) = edit_list(
        &mut db,
        ListEdit {
            id: comp.id.clone(),
            expected_revision: 0,
            area_id: DEFAULT_AREA_ID.into(),
            name: "Comp".into(),
        },
        NOW,
    )
    .unwrap();
    assert_eq!(moved.area_name, "Personal");

    // Archiving hides tasks without archiving them; moving into it is refused.
    let (task, _) = create(
        &mut db,
        CreateTask {
            list_id: Some(math.id.clone()),
            ..detailed("Practice exam")
        },
        NOW,
    )
    .unwrap();
    set_area_archived(
        &mut db,
        ContainerArchive {
            id: area_id.clone(),
            expected_revision: 1,
            archived: true,
        },
        NOW,
    )
    .unwrap();
    assert!(get(&db, &task.id).unwrap().is_none());
    assert_eq!(
        count(&db, "SELECT count(*) FROM tasks WHERE archived_at IS NULL"),
        1
    );
    assert_eq!(
        create(
            &mut db,
            CreateTask {
                list_id: Some(math.id.clone()),
                ..detailed("x")
            },
            NOW
        )
        .unwrap_err()
        .field,
        Some("listId")
    );
    // A list in an archived area can't be restored before the area.
    let math_now = archived(&db).unwrap();
    assert_eq!(math_now.areas.len(), 1);
    set_list_archived(
        &mut db,
        ContainerArchive {
            id: math.id.clone(),
            expected_revision: 0,
            archived: true,
        },
        NOW,
    )
    .unwrap();
    assert_eq!(
        set_list_archived(
            &mut db,
            ContainerArchive {
                id: math.id.clone(),
                expected_revision: 1,
                archived: false,
            },
            NOW
        )
        .unwrap_err()
        .field,
        Some("areaId")
    );
    set_area_archived(
        &mut db,
        ContainerArchive {
            id: area_id.clone(),
            expected_revision: 2,
            archived: false,
        },
        NOW,
    )
    .unwrap();
    set_list_archived(
        &mut db,
        ContainerArchive {
            id: math.id.clone(),
            expected_revision: 1,
            archived: false,
        },
        NOW,
    )
    .unwrap();
    assert_eq!(find(&db, &task.id).title, "Practice exam");

    // Archive everything but one list; the last one is refused.
    set_list_archived(
        &mut db,
        ContainerArchive {
            id: math.id.clone(),
            expected_revision: 2,
            archived: true,
        },
        NOW,
    )
    .unwrap();
    set_list_archived(
        &mut db,
        ContainerArchive {
            id: DEFAULT_LIST_ID.into(),
            expected_revision: 0,
            archived: true,
        },
        NOW,
    )
    .unwrap();
    // Quick creation without a list falls back to the remaining list.
    let (fallback, _) = create(&mut db, new("Quick"), NOW).unwrap();
    assert_eq!(fallback.list_id, comp.id);
    assert_eq!(
        set_list_archived(
            &mut db,
            ContainerArchive {
                id: comp.id.clone(),
                expected_revision: 1,
                archived: true,
            },
            NOW
        )
        .unwrap_err()
        .field,
        Some("lastList")
    );
    assert_eq!(
        set_area_archived(
            &mut db,
            ContainerArchive {
                id: DEFAULT_AREA_ID.into(),
                expected_revision: 0,
                archived: true,
            },
            NOW
        )
        .unwrap_err()
        .field,
        Some("lastList")
    );
}

/// Builds a version-3 profile by hand (M1 slice 1), with a task and its
/// transitions, then opens it so 004+ run as an upgrade.
#[test]
fn upgrade_from_populated_v3_preserves_tasks_and_transitions() {
    let temp = tempfile::tempdir().unwrap();
    {
        let profile = Profile::lock(temp.path()).unwrap();
        let db = Connection::open(profile.database_path()).unwrap();
        db.pragma_update(None, "foreign_keys", true).unwrap();
        db.execute_batch(&format!(
            "BEGIN; {} {} {} PRAGMA user_version = 3; PRAGMA application_id = {}; COMMIT;",
            include_str!("../../migrations/001_settings.sql"),
            include_str!("../../migrations/002_activity.sql"),
            include_str!("../../migrations/003_tasks.sql"),
            0x484F4D45
        ))
        .unwrap();
        db.execute(
            "INSERT INTO tasks (id, list_id, title, status, completed_at, priority, due_date,
                 planned_date, created_at, updated_at, revision)
             VALUES ('6f1d2a4e-0c1b-4d7a-9a51-2c7d1b9e8f10', ?1, 'Legacy', 'completed', 5, 2,
                 '2027-01-08', '2027-01-06', 1, 5, 2)",
            [DEFAULT_LIST_ID],
        )
        .unwrap();
        for (op, from, to, at) in [
            (
                "20000000-0000-4000-8000-000000000001",
                "open",
                "completed",
                3,
            ),
            (
                "20000000-0000-4000-8000-000000000002",
                "completed",
                "open",
                4,
            ),
            (
                "20000000-0000-4000-8000-000000000003",
                "open",
                "completed",
                5,
            ),
        ] {
            db.execute(
                "INSERT INTO task_transitions VALUES (?1, '6f1d2a4e-0c1b-4d7a-9a51-2c7d1b9e8f10',
                     ?2, ?3, ?4, ?1)",
                params![op, from, to, at],
            )
            .unwrap();
        }
    }
    let mut db = open_db(&temp);
    assert_eq!(
        crate::db::schema_version(&db).unwrap(),
        crate::db::SCHEMA_VERSION
    );
    let legacy = find(&db, "6f1d2a4e-0c1b-4d7a-9a51-2c7d1b9e8f10");
    assert_eq!(
        (legacy.title.as_str(), legacy.status, legacy.revision),
        ("Legacy", Status::Completed, 2)
    );
    assert_eq!(legacy.due_date.as_deref(), Some("2027-01-08"));
    assert_eq!(
        (
            legacy.someday,
            legacy.stage,
            legacy.parent_task_id.clone(),
            legacy.estimate_minutes
        ),
        (false, Stage::Todo, None, None)
    );
    assert!(legacy.tags.is_empty());
    assert_eq!(history(&db, &legacy.id).unwrap().len(), 3);
    let view = overview(&db).unwrap();
    assert_eq!(view.areas.len(), 1);
    assert_eq!(view.areas[0].color, None);
    assert_eq!(view.lists[0].revision, 0);
    // New details work on the upgraded row.
    let mut details = edit_of(&legacy);
    details.tags = vec!["Old".into()];
    details.estimate_minutes = Some(20);
    let (edited, _) = edit(&mut db, details, NOW).unwrap();
    assert_eq!(edited.revision, 3);
    assert_eq!(count(&db, "SELECT count(*) FROM task_transitions"), 3);
}

#[test]
fn rust_dto_matches_the_shared_fixture() {
    let fixtures: serde_json::Value =
        serde_json::from_str(include_str!("../../../contracts/fixtures/tasks.json")).unwrap();
    let temp = tempfile::tempdir().unwrap();
    let mut db = open_db(&temp);
    let new: CreateTask = serde_json::from_value(fixtures["createTask"].clone()).unwrap();
    let (task, _) = create(&mut db, new, NOW).unwrap();
    assert_eq!(
        serde_json::to_value(&task).unwrap(),
        fixtures["detailedTask"]
    );
    let edit: TaskEdit = serde_json::from_value(fixtures["taskEdit"].clone()).unwrap();
    assert_eq!(edit.expected_revision, 0);
    let view = serde_json::to_value(overview(&db).unwrap()).unwrap();
    assert_eq!(view["areas"][0], fixtures["area"]);
    assert_eq!(view["lists"][0], fixtures["list"]);
    assert_eq!(view["tags"][0]["name"], fixtures["detailedTask"]["tags"][0]);
    let keys: Vec<&String> = view.as_object().unwrap().keys().collect();
    assert_eq!(keys.len(), 5);
    let archived_view = serde_json::to_value(archived(&db).unwrap()).unwrap();
    assert_eq!(
        archived_view,
        serde_json::json!({ "areas": [], "lists": [], "tasks": [] })
    );
}
