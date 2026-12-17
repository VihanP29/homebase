//! Pure project derivations, shared by every read so a card, the project
//! page and Home widgets never disagree.

use std::cmp::Ordering;

use serde::Serialize;

use super::{Milestone, MilestoneRef, MilestoneStatus, NextAction, ProgressMode, ProjectTask};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub mode: ProgressMode,
    /// Counted units: tasks or milestones; for manual, percent of 100.
    pub done: i64,
    pub total: i64,
    /// 0..=100, rounded to the nearest whole percent.
    pub percent: u8,
}

/// Progress in the project's chosen mode. With nothing to count, progress is
/// 0 rather than undefined; manual progress without a value is 0.
pub fn progress(
    mode: ProgressMode,
    manual: Option<u8>,
    tasks: (i64, i64),
    milestones: (i64, i64),
) -> Progress {
    let (done, total) = match mode {
        ProgressMode::Tasks => tasks,
        ProgressMode::Milestones => milestones,
        ProgressMode::Manual => (i64::from(manual.unwrap_or(0).min(100)), 100),
    };
    let percent = if total <= 0 {
        0
    } else {
        let done = done.clamp(0, total);
        u8::try_from((done * 100 + total / 2) / total).unwrap_or(100)
    };
    Progress {
        mode,
        done,
        total,
        percent,
    }
}

/// Lower is more urgent: priority 1 (high) first, unprioritized last.
fn priority_rank(priority: Option<u8>) -> u8 {
    priority.unwrap_or(u8::MAX)
}

/// Earlier dates first, missing dates last.
fn date_rank(a: &Option<String>, b: &Option<String>) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) => a.cmp(b),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

/// What to work on next. A pinned task wins while it is open and belongs to
/// the project. Otherwise: the highest-priority open task that is neither
/// deferred to Someday nor blocked by an open dependency; ties go to the
/// earlier deadline, then the earlier planned date, then the task order
/// (`tasks` is in task order).
pub fn next_action(tasks: &[ProjectTask], pinned: Option<&str>) -> Option<NextAction> {
    let found = |task: &ProjectTask, pinned: bool| NextAction {
        task_id: task.id.clone(),
        title: task.title.clone(),
        priority: task.priority,
        due_date: task.due_date.clone(),
        pinned,
    };
    if let Some(pinned) = pinned {
        if let Some(task) = tasks.iter().find(|t| t.id == pinned && !t.completed) {
            return Some(found(task, true));
        }
    }
    tasks
        .iter()
        .filter(|t| !t.completed && !t.someday && t.blocked_by.is_empty())
        .min_by(|a, b| {
            priority_rank(a.priority)
                .cmp(&priority_rank(b.priority))
                .then_with(|| date_rank(&a.due_date, &b.due_date))
                .then_with(|| date_rank(&a.planned_date, &b.planned_date))
        })
        .map(|task| found(task, false))
}

/// Backlog: open project tasks with no planned work date, in task order.
pub fn backlog(tasks: &[ProjectTask]) -> Vec<String> {
    tasks
        .iter()
        .filter(|t| !t.completed && t.planned_date.is_none())
        .map(|t| t.id.clone())
        .collect()
}

/// The milestone being worked toward: the first open milestone by due date
/// (undated last), then milestone order. Archived milestones never count.
pub fn current_milestone(milestones: &[Milestone]) -> Option<MilestoneRef> {
    milestones
        .iter()
        .filter(|m| m.status == MilestoneStatus::Open && m.archived_at.is_none())
        .min_by(|a, b| {
            date_rank(&a.due_date, &b.due_date)
                .then_with(|| a.sort_order.cmp(&b.sort_order))
                .then_with(|| a.created_at.cmp(&b.created_at))
        })
        .map(|m| MilestoneRef {
            id: m.id.clone(),
            title: m.title.clone(),
            due_date: m.due_date.clone(),
        })
}
