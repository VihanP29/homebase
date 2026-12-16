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
            "get_layout",
            "save_layout",
            "reset_layout",
            "get_navigation",
            "save_navigation",
        ]),
    ))
    .expect("generate Homebase application permissions");
}
