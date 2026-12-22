mod apps;
mod backup;
mod cleanup;
mod jobs;
mod monitor;
mod recycle;
mod scan;
mod transfer;
mod uninstall;
mod volumes;

#[tauri::command]
async fn list_volumes() -> Result<Vec<volumes::Volume>, String> {
    tauri::async_runtime::spawn_blocking(volumes::list_volumes)
        .await
        .map_err(|_| "A consulta de volumes foi interrompida.".to_owned())?
}

pub fn run() {
    tauri::Builder::default()
        .manage(apps::InventoryLock::default())
        .manage(backup::TransferState::default())
        .manage(cleanup::CleanupState::default())
        .manage(recycle::MutationLock::default())
        .manage(monitor::MonitorState::default())
        .manage(jobs::Jobs::default())
        .invoke_handler(tauri::generate_handler![
            list_volumes,
            apps::list_apps,
            apps::measure_app,
            apps::cancel_measure,
            backup::register_transfer_path,
            backup::prepare_transfer,
            backup::list_transfers,
            transfer::copy_verified,
            transfer::recycle_originals,
            transfer::restore,
            monitor::sample,
            uninstall::uninstall,
            cleanup::preview_cleanup,
            recycle::recycle_selected,
            jobs::start_scan,
            jobs::cancel_scan,
            jobs::scan_status,
            jobs::scan_page,
            jobs::reveal_item,
            jobs::close_scan
        ])
        .run(tauri::generate_context!())
        .expect("Não foi possível iniciar o Gerenciador de Drives");
}
