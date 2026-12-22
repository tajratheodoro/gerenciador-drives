mod apps;
mod cleanup;
mod jobs;
mod scan;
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
        .manage(cleanup::CleanupState::default())
        .manage(jobs::Jobs::default())
        .invoke_handler(tauri::generate_handler![
            list_volumes,
            apps::list_apps,
            apps::measure_app,
            apps::cancel_measure,
            cleanup::preview_cleanup,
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
