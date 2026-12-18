//! Pure learning derivations, shared by every read so the Learning page,
//! topic pages and Home widgets never disagree.

use std::collections::{HashMap, HashSet};

use super::{Topic, TopicState};

/// The learning queue: unarchived topics with a queue position, by position
/// (then creation, then id, so ties are stable). Queue membership is
/// independent of state; completing or archiving a topic leaves the queue.
pub fn queue_order(topics: &[Topic]) -> Vec<String> {
    let mut queued: Vec<&Topic> = topics
        .iter()
        .filter(|t| t.archived_at.is_none() && t.queue_position.is_some())
        .collect();
    queued.sort_by(|a, b| {
        a.queue_position
            .cmp(&b.queue_position)
            .then_with(|| a.created_at.cmp(&b.created_at))
            .then_with(|| a.id.cmp(&b.id))
    });
    queued.into_iter().map(|t| t.id.clone()).collect()
}

/// Continue learning: unarchived, unfinished topics that have a session or
/// are being explored or worked on. Most recent session first; topics with
/// no session yet follow, most recently edited first.
pub fn continue_order(topics: &[Topic]) -> Vec<String> {
    let mut active: Vec<&Topic> = topics
        .iter()
        .filter(|t| {
            t.archived_at.is_none()
                && t.state != TopicState::Completed
                && (t.last_session_at.is_some()
                    || matches!(t.state, TopicState::Exploring | TopicState::InProgress))
        })
        .collect();
    active.sort_by(|a, b| {
        b.last_session_at
            .cmp(&a.last_session_at)
            .then_with(|| b.updated_at.cmp(&a.updated_at))
            .then_with(|| a.id.cmp(&b.id))
    });
    active.into_iter().map(|t| t.id.clone()).collect()
}

/// Whether `from` reaches `to` by following `(topic, prerequisite)` edges.
/// Adding "A builds on B" is a cycle exactly when B reaches A (or A is B).
pub fn reaches(edges: &[(String, String)], from: &str, to: &str) -> bool {
    if from == to {
        return true;
    }
    let mut next: HashMap<&str, Vec<&str>> = HashMap::new();
    for (topic, prerequisite) in edges {
        next.entry(topic.as_str())
            .or_default()
            .push(prerequisite.as_str());
    }
    let mut seen: HashSet<&str> = HashSet::new();
    let mut stack = vec![from];
    while let Some(current) = stack.pop() {
        if current == to {
            return true;
        }
        if !seen.insert(current) {
            continue;
        }
        if let Some(targets) = next.get(current) {
            stack.extend(targets.iter().copied());
        }
    }
    false
}

/// A path's next topic: the first in path order that is neither completed
/// nor archived. `None` once every topic is done (or the path is empty).
pub fn path_next(path_topics: &[String], topics: &[Topic]) -> Option<String> {
    let by_id: HashMap<&str, &Topic> = topics.iter().map(|t| (t.id.as_str(), t)).collect();
    path_topics
        .iter()
        .find(|id| {
            by_id
                .get(id.as_str())
                .is_some_and(|t| t.archived_at.is_none() && t.state != TopicState::Completed)
        })
        .cloned()
}

/// Whole minutes between two instants, rounded to the nearest minute.
pub fn session_minutes(started_at: i64, ended_at: i64) -> i64 {
    ((ended_at - started_at).max(0) + 30_000) / 60_000
}
