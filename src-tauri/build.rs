fn main() {
    #[cfg(feature = "desktop")]
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "get_settings",
            "update_settings",
            "open_external_url",
            "get_tasks",
            "get_archived_tasks",
            "get_task_history",
            "create_task",
            "edit_task",
            "set_task_status",
            "set_task_stage",
            "archive_task",
            "duplicate_task",
            "add_task_dependency",
            "remove_task_dependency",
            "move_tasks",
            "reschedule_tasks",
            "set_tasks_status",
            "archive_tasks",
            "restore_task",
            "delete_tasks",
            "create_area",
            "edit_area",
            "reorder_areas",
            "set_area_archived",
            "create_list",
            "edit_list",
            "reorder_lists",
            "set_list_archived",
        ]),
    ))
    .expect("generate Homebase application permissions");
}
