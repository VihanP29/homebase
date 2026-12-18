//! Converting an Inbox capture into a learning topic (PROJECT_BRIEF §24
//! "Inbox and organization"). Single use and transactional like
//! `resources::convert_inbox_item`: the capture is kept as provenance,
//! marked converted and linked through `learning_inbox_conversions`. A URL
//! or file capture also becomes a Library resource (or reuses the one
//! already there) linked to the new topic, so nothing is lost.

use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{read, topics, uuid, NewTopic, TopicState, TopicSummary};
use crate::{
    activity::ActivityKind,
    capture::{self, truncate, Privacy},
    resources::{self, NewResource},
    AppError, ErrorCode, Result,
};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InboxToTopic {
    pub item_id: String,
    /// Client-generated: a retry returns the same topic.
    pub operation_id: String,
    /// Client-generated id of the new topic.
    pub topic_id: String,
    /// Optional title; otherwise the capture's first line or its URL. A
    /// private capture needs one, because topics are searchable.
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub state: TopicState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InboxTopicConversion {
    pub item_id: String,
    pub operation_id: String,
    /// Null once the topic is permanently deleted; the record remains.
    pub topic_id: Option<String>,
    pub converted_at: i64,
    pub topic: Option<TopicSummary>,
    /// Whether this call converted anything (false for a pure retry).
    pub created: bool,
}

type Stored = (String, Option<String>, i64);

fn by_operation(connection: &Connection, operation: &str) -> Result<Option<Stored>> {
    Ok(connection
        .query_row(
            "SELECT inbox_item_id, topic_id, converted_at FROM learning_inbox_conversions
             WHERE operation_id = ?1",
            [operation],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?)
}

fn conversion(
    connection: &Connection,
    operation: &str,
    created: bool,
) -> Result<InboxTopicConversion> {
    let (item_id, topic_id, converted_at) =
        by_operation(connection, operation)?.ok_or(AppError::new(ErrorCode::Unexpected))?;
    let topic = topic_id
        .as_deref()
        .map(|id| read::summary(connection, id))
        .transpose()?;
    Ok(InboxTopicConversion {
        item_id,
        operation_id: operation.to_owned(),
        topic_id,
        converted_at,
        topic,
        created,
    })
}

/// The topic an Inbox capture was converted into, if any.
pub fn topic_for_item(connection: &Connection, item_id: &str) -> Result<Option<String>> {
    uuid(item_id, "itemId")?;
    Ok(connection
        .query_row(
            "SELECT topic_id FROM learning_inbox_conversions WHERE inbox_item_id = ?1",
            [item_id],
            |row| row.get(0),
        )
        .optional()?
        .flatten())
}

/// Converts inside the caller's transaction (for `capture::convert` wiring).
pub fn convert_inbox_item_in(
    transaction: &Transaction<'_>,
    request: InboxToTopic,
    now_ms: i64,
) -> Result<InboxTopicConversion> {
    uuid(&request.item_id, "itemId")?;
    let operation = uuid(&request.operation_id, "operationId")?;
    uuid(&request.topic_id, "topicId")?;
    if let Some((item, ..)) = by_operation(transaction, &request.operation_id)? {
        if item != request.item_id {
            return Err(AppError::validation("operationId"));
        }
        return conversion(transaction, &request.operation_id, false);
    }
    let item = capture::inbox::require(transaction, &request.item_id)?;
    if item.state != capture::State::Inbox || item.conversion.is_some() {
        // Already converted (to anything) or archived.
        return Err(AppError::new(ErrorCode::Conflict));
    }
    // Private capture text never leaves the capture: topics are searchable.
    let text = item
        .text
        .as_deref()
        .filter(|_| item.privacy == Privacy::Standard)
        .map(str::trim)
        .filter(|text| !text.is_empty());
    let first_line = text.and_then(|text| {
        text.lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .map(|line| truncate(line, 200))
    });
    let title = request
        .title
        .as_deref()
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .map(str::to_owned)
        .or(first_line.clone())
        .or_else(|| {
            item.url
                .as_deref()
                .filter(|_| item.privacy == Privacy::Standard)
                .map(|url| truncate(url, 200))
        })
        .ok_or(AppError::validation("title"))?;
    // The capture's remaining text becomes the description.
    let description = text
        .map(|text| {
            let rest = match &first_line {
                Some(line) if *line == title => text
                    .split_once('\n')
                    .map(|(_, rest)| rest.trim())
                    .unwrap_or(""),
                _ => text,
            };
            truncate(rest, 5000)
        })
        .unwrap_or_default();
    let new = NewTopic {
        id: request.topic_id.clone(),
        title,
        description,
        motivation: String::new(),
        category: String::new(),
        state: request.state,
        interest_level: None,
        estimated_minutes: None,
        area_id: None,
    };
    if !topics::insert(transaction, new, now_ms)? {
        // The topic id is already in use: never adopt another record.
        return Err(AppError::new(ErrorCode::Conflict));
    }
    if item.url.is_some() || item.attachment.is_some() {
        let resource = resources::create_in(
            transaction,
            NewResource {
                id: Uuid::new_v4().to_string(),
                url: item.url.clone(),
                attachment_id: if item.url.is_none() {
                    item.attachment.as_ref().map(|a| a.id.clone())
                } else {
                    None
                },
                title: None,
                notes: None,
                content_type: None,
                tags: Vec::new(),
                project_id: None,
            },
            now_ms,
        )?;
        topics::link_resource_in(
            transaction,
            &request.topic_id,
            &resource.resource.id,
            now_ms,
        )?;
    }
    transaction.execute(
        "INSERT INTO learning_inbox_conversions (inbox_item_id, topic_id, operation_id, converted_at)
         VALUES (?1, ?2, ?3, ?4)",
        params![item.id, request.topic_id, request.operation_id, now_ms],
    )?;
    transaction.execute(
        "UPDATE inbox_items SET state = 'converted', updated_at = ?2, revision = revision + 1
         WHERE id = ?1",
        params![item.id, now_ms],
    )?;
    topics::record(
        transaction,
        ActivityKind::InboxConverted,
        &item.id,
        Some(operation),
        now_ms,
    )?;
    conversion(transaction, &request.operation_id, true)
}

/// Public entry point the lead wires into the Inbox conversion menu.
pub fn convert_inbox_item(
    connection: &mut Connection,
    request: InboxToTopic,
    now_ms: i64,
) -> Result<InboxTopicConversion> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let result = convert_inbox_item_in(&transaction, request, now_ms)?;
    transaction.commit()?;
    Ok(result)
}
