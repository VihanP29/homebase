use rusqlite::{params, Transaction};
use uuid::Uuid;

use crate::{settings, timeline, Result};

/// Domain services opt into these typed events as they arrive.
#[derive(Debug, Clone, Copy)]
pub enum ActivityKind {
    TaskCompleted,
    TaskReopened,
    /// An Inbox capture was converted into another entity (Agent B).
    InboxConverted,
    /// A focus session (work mode) was completed (Agent F, M2).
    FocusCompleted,
    /// An end-of-day review was saved (Agent F, M2).
    DailyReviewCompleted,
    /// M3 Agent H (projects): project lifecycle, milestones and decisions.
    ProjectCreated,
    ProjectStatusChanged,
    ProjectArchived,
    ProjectRestored,
    MilestoneCompleted,
    MilestoneReopened,
    ProjectDecisionRecorded,
    /// M4 Agent L (explore): an item marked experienced, and an intentional
    /// conversion of an item into a task or project.
    ExploreExperienced,
    ExploreConverted,
    /// M5 lead: a resource saved to the Library, and one marked done.
    ResourceSaved,
    ResourceConsumed,
    /// M4 Agent K (learning): a learning session was finished, a topic completed.
    LearningSessionCompleted,
    LearningTopicCompleted,
    /// M5 Agent O (journal): an entry was written. Never carries text.
    JournalEntryCreated,
    /// M5 Agent R (goals): a goal was marked achieved (no text recorded).
    GoalReached,
    /// M5 Agent Q (reviews): a Weekly Reset review was completed (no text).
    WeeklyResetCompleted,
    FinanceSavingsReached,
    /// M6 Agent T (shopping): an item was marked purchased (no text, no amounts).
    ShoppingPurchased,
    #[cfg(test)]
    FixtureCompleted,
}

#[derive(Debug, Clone, Copy)]
pub struct Activity {
    pub kind: ActivityKind,
    pub entity_id: Uuid,
    /// Optional area context for timeline filters (migration 004).
    pub area_id: Option<Uuid>,
    pub occurred_at_ms: i64,
    pub operation_id: Option<Uuid>,
}

pub fn record(transaction: &Transaction<'_>, event: Activity) -> Result<bool> {
    let (event_type, entity_type) = match event.kind {
        ActivityKind::TaskCompleted => ("task.completed", "task"),
        ActivityKind::TaskReopened => ("task.reopened", "task"),
        ActivityKind::InboxConverted => ("inbox.converted", "inbox_item"),
        ActivityKind::FocusCompleted => ("focus_session.completed", "focus_session"),
        ActivityKind::DailyReviewCompleted => ("daily_review.completed", "daily_review"),
        ActivityKind::ProjectCreated => ("project.created", "project"),
        ActivityKind::ProjectStatusChanged => ("project.status_changed", "project"),
        ActivityKind::ProjectArchived => ("project.archived", "project"),
        ActivityKind::ProjectRestored => ("project.restored", "project"),
        ActivityKind::MilestoneCompleted => ("project.milestone_completed", "milestone"),
        ActivityKind::MilestoneReopened => ("project.milestone_reopened", "milestone"),
        ActivityKind::ProjectDecisionRecorded => ("project.decision_recorded", "project_decision"),
        ActivityKind::ExploreExperienced => ("explore.experienced", "explore_item"),
        ActivityKind::ExploreConverted => ("explore.converted", "explore_item"),
        ActivityKind::ResourceSaved => ("resource.saved", "resource"),
        ActivityKind::ResourceConsumed => ("resource.consumed", "resource"),
        ActivityKind::LearningSessionCompleted => {
            ("learning.session_completed", "learning_session")
        }
        ActivityKind::LearningTopicCompleted => ("learning.topic_completed", "learning_topic"),
        ActivityKind::JournalEntryCreated => ("journal.entry_created", "journal_entry"),
        ActivityKind::GoalReached => ("goal.reached", "goal"),
        ActivityKind::WeeklyResetCompleted => ("weekly_reset.completed", "weekly_review"),
        ActivityKind::FinanceSavingsReached => ("finance.savings_reached", "savings_goal"),
        ActivityKind::ShoppingPurchased => ("shopping.purchased", "shopping_item"),
        #[cfg(test)]
        ActivityKind::FixtureCompleted => ("fixture.completed", "fixture"),
    };
    insert(
        transaction,
        event_type,
        entity_type,
        event.entity_id,
        event.area_id,
        event.occurred_at_ms,
        event.operation_id,
    )
}

fn insert(
    transaction: &Transaction<'_>,
    event_type: &str,
    entity_type: &str,
    entity_id: Uuid,
    area_id: Option<Uuid>,
    occurred_at_ms: i64,
    operation_id: Option<Uuid>,
) -> Result<bool> {
    if !settings::read(transaction)?.preferences.record_activity {
        return Ok(false);
    }
    // M5 Agent P: the per-kind recording policy (on unless turned off).
    if !timeline::records(transaction, event_type)? {
        return Ok(false);
    }
    let inserted = transaction.execute(
        "INSERT INTO activity_events (id, event_type, occurred_at, entity_type, entity_id, operation_id, area_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(event_type, operation_id) DO NOTHING",
        params![
            Uuid::new_v4().to_string(),
            event_type,
            occurred_at_ms,
            entity_type,
            entity_id.to_string(),
            operation_id.map(|id| id.to_string()),
            area_id.map(|id| id.to_string())
        ],
    )?;
    Ok(inserted == 1)
}

#[cfg(test)]
mod tests {
    use crate::{
        activity::{record, Activity, ActivityKind},
        db::Profile,
        settings::{self, SettingsUpdate, Theme},
    };
    use rusqlite::{params, Connection};
    use uuid::Uuid;

    #[test]
    fn activity_is_private_transactional_optional_and_deduplicated() {
        let temp = tempfile::tempdir().unwrap();
        let profile = Profile::lock(temp.path()).unwrap();
        let mut db = profile.open().unwrap();
        db.execute("CREATE TEMP TABLE fixture (id TEXT PRIMARY KEY)", [])
            .unwrap();
        let event = Activity {
            kind: ActivityKind::FixtureCompleted,
            entity_id: Uuid::new_v4(),
            area_id: None,
            occurred_at_ms: 1_800_000_000_000,
            operation_id: Some(Uuid::new_v4()),
        };
        let count = |db: &Connection| -> i64 {
            db.query_row("SELECT count(*) FROM activity_events", [], |row| row.get(0))
                .unwrap()
        };

        let transaction = db.transaction().unwrap();
        assert!(!record(&transaction, event).unwrap());
        transaction.commit().unwrap();
        assert_eq!(count(&db), 0);

        settings::update(
            &mut db,
            SettingsUpdate {
                theme: Theme::Dark,
                record_activity: true,
                expected_revision: 0,
            },
        )
        .unwrap();
        assert_eq!(count(&db), 0);
        let transaction = db.transaction().unwrap();
        transaction
            .execute(
                "INSERT INTO fixture VALUES (?1)",
                params![event.entity_id.to_string()],
            )
            .unwrap();
        assert!(record(&transaction, event).unwrap());
        transaction.rollback().unwrap();
        assert_eq!(count(&db), 0);
        assert_eq!(
            db.query_row("SELECT count(*) FROM fixture", [], |row| row
                .get::<_, i64>(0))
                .unwrap(),
            0
        );

        let transaction = db.transaction().unwrap();
        transaction
            .execute(
                "INSERT INTO fixture VALUES (?1)",
                params![event.entity_id.to_string()],
            )
            .unwrap();
        assert!(record(&transaction, event).unwrap());
        assert!(!record(&transaction, event).unwrap());
        transaction.commit().unwrap();
        assert_eq!(count(&db), 1);
        let privacy: String = db
            .query_row("SELECT privacy FROM activity_events", [], |row| row.get(0))
            .unwrap();
        assert_eq!(privacy, "private");
    }
}
