//! Search commands. Owner: Agent D.

use homebase::{
    search::{self, SearchRequest, SearchResult},
    Result,
};
use tauri::WebviewWindow;

use crate::{authorize, decode, DatabaseWorker, MAIN};

/// Global search (main window only). Read-only, so it emits no change scope.
#[tauri::command]
pub async fn search(
    window: WebviewWindow,
    db: tauri::State<'_, DatabaseWorker>,
    request: serde_json::Value,
) -> Result<Vec<SearchResult>> {
    authorize(window.label(), MAIN)?;
    let request: SearchRequest = decode(request)?;
    db.call(move |connection| search::search(connection, &request))
        .await
}
