//! Pure scheduler decisions, testable without Tauri or a database.

use super::Fired;

/// A reminder handled at most this late still notifies as due; later it is
/// missed (Homebase was not running, or the Mac was asleep).
pub const GRACE_MS: i64 = 5 * 60_000;
/// The scheduler re-checks at least this often (clock changes, sleep).
pub const MAX_SLEEP_MS: i64 = 60_000;
/// Individual notifications per pass; more are summarized in one.
pub const MAX_INDIVIDUAL: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Due {
    Deliver,
    Miss,
}

/// What to do with a reminder due at `due_at`, or `None` if not yet due.
pub fn classify(due_at: i64, now_ms: i64) -> Option<Due> {
    if due_at > now_ms {
        None
    } else if now_ms - due_at <= GRACE_MS {
        Some(Due::Deliver)
    } else {
        Some(Due::Miss)
    }
}

/// Milliseconds to sleep before the next pass: until the next due instant,
/// never longer than `MAX_SLEEP_MS`, never negative.
pub fn next_wake(next_due: Option<i64>, now_ms: i64) -> u64 {
    let wait = match next_due {
        Some(due) => (due - now_ms).clamp(0, MAX_SLEEP_MS),
        None => MAX_SLEEP_MS,
    };
    u64::try_from(wait).unwrap_or(0)
}

/// A native notification to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub title: String,
    pub body: String,
}

fn plural(count: usize, one: &str, many: &str) -> String {
    if count == 1 {
        format!("1 {one}")
    } else {
        format!("{count} {many}")
    }
}

/// Notifications for one pass. Up to `MAX_INDIVIDUAL` due reminders notify
/// individually, more become one summary. Missed reminders produce at most
/// one summary notification, never one each.
pub fn notices(delivered: &[Fired], missed: &[Fired], enabled: bool) -> Vec<Notice> {
    if !enabled {
        return Vec::new();
    }
    let mut out = Vec::new();
    if delivered.len() <= MAX_INDIVIDUAL {
        for fired in delivered {
            let body = if fired.reminder.note.trim().is_empty() {
                "Reminder from Homebase".to_owned()
            } else {
                fired.reminder.note.chars().take(240).collect()
            };
            out.push(Notice {
                title: fired.reminder.title.clone(),
                body,
            });
        }
    } else {
        let names: Vec<&str> = delivered
            .iter()
            .take(MAX_INDIVIDUAL)
            .map(|fired| fired.reminder.title.as_str())
            .collect();
        out.push(Notice {
            title: format!(
                "{} are due",
                plural(delivered.len(), "reminder", "reminders")
            ),
            body: format!(
                "{}, and more. Open Homebase to see them all.",
                names.join(", ")
            ),
        });
    }
    match missed {
        [] => {}
        [only] => out.push(Notice {
            title: "Missed reminder".to_owned(),
            body: format!(
                "{} was due while Homebase wasn’t running. It’s waiting in Reminders.",
                only.reminder.title
            ),
        }),
        many => out.push(Notice {
            title: format!("{} missed", plural(many.len(), "reminder", "reminders")),
            body: "They came due while Homebase wasn’t running. Review them in Reminders."
                .to_owned(),
        }),
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reminders::{Reminder, ReminderState};

    fn fired(title: &str, note: &str) -> Fired {
        Fired {
            reminder: Reminder {
                id: "00000000-0000-4000-8000-0000000000aa".into(),
                title: title.into(),
                note: note.into(),
                local_date: "2027-01-13".into(),
                local_time: "09:00".into(),
                time_zone: "UTC".into(),
                fire_at: 0,
                task_id: None,
                time_block_id: None,
                calendar_event_id: None,
                state: ReminderState::Delivered,
                due_at: None,
                snoozed_until: None,
                delivered_at: Some(0),
                dismissed_at: None,
                created_at: 0,
                updated_at: 0,
                revision: 1,
            },
            due_at: 0,
        }
    }

    #[test]
    fn classifies_due_late_and_future_reminders() {
        assert_eq!(classify(1_000, 999), None);
        assert_eq!(classify(1_000, 1_000), Some(Due::Deliver));
        assert_eq!(classify(1_000, 1_000 + GRACE_MS), Some(Due::Deliver));
        assert_eq!(classify(1_000, 1_001 + GRACE_MS), Some(Due::Miss));
    }

    #[test]
    fn wakes_at_the_next_due_instant_within_bounds() {
        assert_eq!(next_wake(None, 0), MAX_SLEEP_MS as u64);
        assert_eq!(next_wake(Some(5_000), 1_000), 4_000);
        assert_eq!(next_wake(Some(500), 1_000), 0, "overdue wakes now");
        assert_eq!(next_wake(Some(10 * MAX_SLEEP_MS), 0), MAX_SLEEP_MS as u64);
    }

    #[test]
    fn notices_summarize_bursts_and_missed_reminders() {
        let one = [fired("Call the dentist", "")];
        let shown = notices(&one, &[], true);
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].title, "Call the dentist");
        assert_eq!(shown[0].body, "Reminder from Homebase");
        assert!(notices(&one, &[], false).is_empty(), "turned off");

        let burst: Vec<Fired> = (0..5).map(|i| fired(&format!("R{i}"), "n")).collect();
        let shown = notices(&burst, &burst, true);
        assert_eq!(shown.len(), 2, "one summary each for due and missed");
        assert_eq!(shown[0].title, "5 reminders are due");
        assert_eq!(shown[1].title, "5 reminders missed");

        let missed = notices(&[], &one, true);
        assert_eq!(missed.len(), 1);
        assert_eq!(missed[0].title, "Missed reminder");
        assert!(missed[0].body.starts_with("Call the dentist"));
    }
}
