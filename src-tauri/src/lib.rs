mod backups;
mod cloud;
mod content;
mod db;
mod existing_server;
mod files;
mod java;
mod launcher_import;
mod loaders;
mod models;
mod modpacks;
mod modrinth;
mod properties;
mod servers;
mod state;
mod updater;
mod util;

use state::AppState;
use std::time::Duration;
use tauri::{Emitter, Manager};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .map_err(|e| format!("Could not resolve app data directory: {e}"))?;
            let state = AppState::new(data_dir)?;
            app.manage(state.clone());
            util::start_log_batcher(app.handle().clone());
            updater::cleanup_old_update_files();

            // Launch servers that are configured to start automatically.
            let app_handle = app.handle().clone();
            let state_for_boot = state.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_millis(1800)).await;
                for cfg in state_for_boot.list_servers() {
                    if cfg.auto_start && !state_for_boot.is_active(&cfg.id) {
                        if let Err(e) = cloud::start_server_checked(
                            app_handle.clone(),
                            state_for_boot.clone(),
                            cfg.id.clone(),
                        )
                        .await
                        {
                            util::emit_error(
                                &app_handle,
                                Some(&cfg.id),
                                &format!("Auto-start failed for {}: {e}", cfg.name),
                            );
                            let _ = app_handle.emit(
                                "server-status",
                                util::StatusEvent {
                                    server_id: cfg.id.clone(),
                                    status: "stopped".into(),
                                    exit_code: None,
                                },
                            );
                        }
                    }
                }
            });

            backups::spawn_scheduler(app.handle().clone(), state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            servers::suggest_port,
            servers::get_meta,
            servers::probe_java_cmd,
            servers::get_game_versions,
            servers::get_loader_builds,
            servers::list_servers,
            servers::create_server,
            servers::update_server,
            servers::delete_server,
            servers::start_server,
            servers::stop_server,
            servers::kill_server,
            servers::restart_server,
            servers::send_command,
            servers::get_logs,
            servers::get_runtime,
            servers::get_runtimes,
            servers::get_server_stats,
            servers::get_disk_usage,
            servers::open_server_path,
            servers::open_data_dir,
            servers::open_external_url,
            properties::read_properties,
            properties::write_properties,
            files::list_dir,
            files::read_text_file,
            files::write_text_file,
            files::create_dir,
            files::delete_path,
            files::rename_path,
            files::copy_local_file,
            files::copy_file_out,
            content::list_content,
            content::modrinth_install,
            content::modrinth_search,
            content::modrinth_project,
            content::modrinth_versions,
            content::toggle_content,
            content::remove_content,
            content::import_local_content,
            content::check_updates,
            modpacks::inspect_mrpack,
            launcher_import::scan_launcher_instances,
            launcher_import::scan_launcher_folder,
            launcher_import::analyze_launcher_instance,
            existing_server::inspect_existing_server,
            existing_server::import_existing_server,
            backups::create_backup,
            backups::list_backups,
            backups::restore_backup,
            backups::delete_backup,
            backups::copy_backup_out,
            backups::list_tasks,
            backups::save_task,
            backups::delete_task,
            backups::run_task_now,
            cloud::cloud_get_account,
            cloud::cloud_create_workspace,
            cloud::cloud_join_workspace,
            cloud::cloud_get_workspace,
            cloud::cloud_rotate_invite,
            cloud::cloud_revoke_device,
            cloud::cloud_sign_out,
            cloud::cloud_overview,
            cloud::cloud_publish_server,
            cloud::cloud_delete_remote_server,
            cloud::cloud_server_detail,
            cloud::cloud_download_server,
            cloud::cloud_sync_now,
            cloud::cloud_resolve_conflict,
            cloud::cloud_unlink_server,
            cloud::cloud_detect_saves_dirs,
            cloud::cloud_checkout_world,
            cloud::cloud_checkin_world,
            cloud::cloud_cancel_checkout,
            updater::update_check,
            updater::update_install,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Fable Servers");
}
