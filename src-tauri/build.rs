fn main() {
    #[cfg(feature = "desktop")]
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "get_settings",
            "update_settings",
            "open_external_url",
            "get_tasks",
            "create_task",
            "edit_task",
            "set_task_status",
            "archive_task",
            "get_inbox",
            "get_capture_destinations",
            "capture_item",
            "convert_inbox_items",
            "archive_inbox_items",
            "tag_inbox_items",
            "set_inbox_item_privacy",
            "upload_attachment",
            "read_attachment",
            "get_notes",
            "create_note",
            "edit_note",
            "archive_note",
            "attach_note_file",
            "get_capture_shortcut",
            "update_capture_shortcut",
            "show_capture_window",
            "hide_capture_window",
        ]),
    ))
    .expect("generate Homebase application permissions");
}
