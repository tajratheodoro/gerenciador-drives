mod volumes;

#[tauri::command]
async fn list_volumes() -> Result<Vec<volumes::Volume>, String> {
    tauri::async_runtime::spawn_blocking(volumes::list_volumes)
        .await
        .map_err(|_| "A consulta de volumes foi interrompida.".to_owned())?
}

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![list_volumes])
        .run(tauri::generate_context!())
        .expect("Não foi possível iniciar o Gerenciador de Drives");
}
