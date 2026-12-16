fn main() {
    #[cfg(feature = "desktop")]
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "get_settings",
            "update_settings",
            "open_external_url",
            "list_backups",
            "create_backup",
            "restore_backup",
            "reveal_backups",
            "get_tasks",
            "create_task",
            "edit_task",
            "set_task_status",
            "archive_task",
            "search",
        ]),
    ))
    .expect("generate Homebase application permissions");
}
