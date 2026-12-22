use crate::{
    backup::{copy_no_overwrite, persist_manifest, sha256_file, Manifest, TransferState},
    recycle::{send_to_recycle_bin, MutationLock},
};
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
};
use tauri::Manager;

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Report {
    pub processed: usize,
    pub skipped: usize,
    pub bytes: u64,
    pub stage: String,
    pub errors: Vec<String>,
}

fn manifest_dir(app: &tauri::AppHandle) -> Option<PathBuf> {
    app.path()
        .app_local_data_dir()
        .ok()
        .map(|d| d.join("transfers"))
}

fn copy_verified_manifest(manifest: &mut Manifest) -> Result<Report, String> {
    if manifest.stage != "backup_verified" {
        return Err("A cópia verificada exige um diário no estágio de backup verificado.".into());
    }
    let backup_root = Path::new(&manifest.backup);
    let target_root = Path::new(&manifest.target);
    let staging = target_root.join(format!(".drives-tmp-{}", manifest.id));
    fs::create_dir_all(&staging)
        .map_err(|_| "Não foi possível criar a área temporária no destino.".to_owned())?;

    let mut report = Report::default();
    let mut staged_pairs: Vec<(PathBuf, PathBuf, u64)> = Vec::new();

    for entry in &manifest.files {
        let bkp_file = backup_root.join(&entry.relative_path);
        let dst_file = target_root.join(&entry.relative_path);
        let tmp_file = staging.join(&entry.relative_path);
        if dst_file.exists() {
            let _ = fs::remove_dir_all(&staging);
            return Err(format!(
                "Conflito no destino: {} já existe. Nenhum arquivo foi sobrescrito.",
                dst_file.display()
            ));
        }
        let bkp_hash = sha256_file(&bkp_file)
            .map_err(|_| format!("Backup inacessível: {}.", bkp_file.display()))?;
        if bkp_hash != entry.sha256 {
            let _ = fs::remove_dir_all(&staging);
            return Err(format!(
                "Divergência no backup para {}. Transferência cancelada.",
                entry.relative_path
            ));
        }
        copy_no_overwrite(&bkp_file, &tmp_file).map_err(|_| {
            let _ = fs::remove_dir_all(&staging);
            format!(
                "Falha ao copiar {} (verifique espaço livre).",
                entry.relative_path
            )
        })?;
        let tmp_hash = sha256_file(&tmp_file).map_err(|_| {
            let _ = fs::remove_dir_all(&staging);
            format!("Falha ao reler {}.", entry.relative_path)
        })?;
        if tmp_hash != entry.sha256 {
            let _ = fs::remove_dir_all(&staging);
            return Err(format!(
                "Hash divergente na área temporária para {}.",
                entry.relative_path
            ));
        }
        staged_pairs.push((tmp_file, dst_file, entry.bytes));
    }

    for (tmp_file, dst_file, bytes) in staged_pairs {
        if let Some(parent) = dst_file.parent() {
            fs::create_dir_all(parent)
                .map_err(|_| format!("Não foi possível criar pasta {}.", parent.display()))?;
        }
        if dst_file.exists() {
            return Err(format!(
                "Conflito detectado ao publicar {}.",
                dst_file.display()
            ));
        }
        fs::rename(&tmp_file, &dst_file)
            .map_err(|_| format!("Falha ao publicar {}.", dst_file.display()))?;
        report.processed += 1;
        report.bytes = report.bytes.saturating_add(bytes);
    }

    let _ = fs::remove_dir_all(&staging);
    manifest.stage = "copied_verified".into();
    report.stage = manifest.stage.clone();
    Ok(report)
}

fn recycle_originals_with(
    manifest: &mut Manifest,
    mut recycle_fn: impl FnMut(&Path) -> Result<(), String>,
) -> Result<Report, String> {
    if manifest.stage != "copied_verified" {
        return Err(
            "A retirada dos originais exige que a cópia verificada tenha sido concluída.".into(),
        );
    }
    let source_root = Path::new(&manifest.source);
    let target_root = Path::new(&manifest.target);
    let mut report = Report::default();

    for entry in &manifest.files {
        let src_file = source_root.join(&entry.relative_path);
        let dst_file = target_root.join(&entry.relative_path);

        // Se o destino divergir ou sumir, preserva todos os originais restantes.
        let dst_ok = sha256_file(&dst_file).is_ok_and(|h| h == entry.sha256);
        if !dst_ok {
            report.skipped += 1;
            report.errors.push(format!(
                "Destino ausente ou divergente para {}. Originais preservados.",
                entry.relative_path
            ));
            break;
        }
        // Só envia à Lixeira se o original ainda corresponder exatamente ao manifesto.
        let src_ok = sha256_file(&src_file).is_ok_and(|h| h == entry.sha256);
        if !src_ok {
            report.skipped += 1;
            report.errors.push(format!(
                "Original ausente ou alterado após o backup: {}.",
                entry.relative_path
            ));
            continue;
        }
        match recycle_fn(&src_file) {
            Ok(()) => {
                report.processed += 1;
                report.bytes = report.bytes.saturating_add(entry.bytes);
            }
            Err(message) => {
                report.skipped += 1;
                report.errors.push(message);
            }
        }
    }

    manifest.stage = if report.skipped == 0 {
        "originals_recycled".into()
    } else {
        "originals_partial".into()
    };
    report.stage = manifest.stage.clone();
    Ok(report)
}

fn restore_from_manifest(manifest: &Manifest, folder: &Path) -> Result<Report, String> {
    if !folder.is_dir() {
        return Err("A pasta de restauração precisa existir e estar acessível.".into());
    }
    let mut existing = fs::read_dir(folder)
        .map_err(|_| "Não foi possível ler a pasta de restauração.".to_owned())?;
    if existing.next().is_some() {
        return Err("Escolha uma pasta vazia para restaurar o backup.".into());
    }
    if manifest.files.is_empty() {
        return Err("O manifesto não contém arquivos para restaurar.".into());
    }

    let backup_root = Path::new(&manifest.backup);
    let mut report = Report::default();
    for entry in &manifest.files {
        let bkp_file = backup_root.join(&entry.relative_path);
        let dst_file = folder.join(&entry.relative_path);
        let bkp_hash = sha256_file(&bkp_file)
            .map_err(|_| format!("Backup inacessível: {}.", bkp_file.display()))?;
        if bkp_hash != entry.sha256 {
            return Err(format!(
                "Backup corrompido para {}. Restauração interrompida.",
                entry.relative_path
            ));
        }
        copy_no_overwrite(&bkp_file, &dst_file)
            .map_err(|_| format!("Falha ao restaurar {}.", entry.relative_path))?;
        let restored_hash = sha256_file(&dst_file).map_err(|_| {
            format!(
                "Falha ao conferir arquivo restaurado {}.",
                entry.relative_path
            )
        })?;
        if restored_hash != entry.sha256 {
            return Err(format!(
                "Divergência após restaurar {}.",
                entry.relative_path
            ));
        }
        report.processed += 1;
        report.bytes = report.bytes.saturating_add(entry.bytes);
    }
    report.stage = "restored".into();
    Ok(report)
}

fn get_manifest(app: &tauri::AppHandle, id: &str) -> Result<Manifest, String> {
    let state = app.state::<TransferState>();
    let map = state
        .manifests
        .lock()
        .map_err(|_| "Não foi possível consultar o diário.".to_owned())?;
    map.get(id)
        .cloned()
        .ok_or_else(|| "Diário de transferência não encontrado.".to_owned())
}

fn save_manifest(app: &tauri::AppHandle, manifest: Manifest) -> Result<(), String> {
    if let Some(dir) = manifest_dir(app) {
        persist_manifest(&manifest, &dir)?;
    }
    let state = app.state::<TransferState>();
    state
        .manifests
        .lock()
        .map_err(|_| "Não foi possível atualizar o diário.".to_owned())?
        .insert(manifest.id.clone(), manifest);
    Ok(())
}

#[tauri::command]
pub(crate) async fn copy_verified(id: String, app: tauri::AppHandle) -> Result<Report, String> {
    let mut manifest = get_manifest(&app, &id)?;
    let app_handle = app.clone();
    let (updated, report) = tauri::async_runtime::spawn_blocking(move || {
        let mutation = app_handle.state::<MutationLock>();
        let _guard = mutation
            .0
            .try_lock()
            .map_err(|_| "Já existe uma operação de alteração em andamento.".to_owned())?;
        let report = copy_verified_manifest(&mut manifest)?;
        Ok::<_, String>((manifest, report))
    })
    .await
    .map_err(|_| "A cópia verificada foi interrompida.".to_owned())??;
    save_manifest(&app, updated)?;
    Ok(report)
}

#[tauri::command]
pub(crate) async fn recycle_originals(id: String, app: tauri::AppHandle) -> Result<Report, String> {
    let mut manifest = get_manifest(&app, &id)?;
    let app_handle = app.clone();
    let (updated, report) = tauri::async_runtime::spawn_blocking(move || {
        let mutation = app_handle.state::<MutationLock>();
        let _guard = mutation
            .0
            .try_lock()
            .map_err(|_| "Já existe uma operação de alteração em andamento.".to_owned())?;
        let report = recycle_originals_with(&mut manifest, send_to_recycle_bin)?;
        Ok::<_, String>((manifest, report))
    })
    .await
    .map_err(|_| "A retirada dos originais foi interrompida.".to_owned())??;
    save_manifest(&app, updated)?;
    Ok(report)
}

#[tauri::command]
pub(crate) async fn restore(
    id: String,
    folder_id: String,
    app: tauri::AppHandle,
) -> Result<Report, String> {
    let manifest = get_manifest(&app, &id)?;
    let folder = {
        let state = app.state::<TransferState>();
        let path = state
            .selections
            .lock()
            .map_err(|_| "Não foi possível consultar seleções.".to_owned())?
            .get(&folder_id)
            .cloned()
            .ok_or("Pasta de restauração inválida.")?;
        path
    };
    tauri::async_runtime::spawn_blocking(move || restore_from_manifest(&manifest, &folder))
        .await
        .map_err(|_| "A restauração foi interrompida.".to_owned())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup::prepare_transfer_with_space;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_dir(label: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "drives-transfer-{label}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn transfer_restores_exact_bytes_into_empty_folder() {
        let root = unique_dir("restore");
        let src = root.join("src");
        let dst = root.join("dst");
        let bkp = root.join("bkp");
        let restore_dir = root.join("restored");
        for d in [&src, &dst, &bkp, &restore_dir] {
            fs::create_dir_all(d).unwrap();
        }
        let original_bytes = b"bytes-originais-recuperaveis".to_vec();
        fs::write(src.join("doc.bin"), &original_bytes).unwrap();

        let manifest =
            prepare_transfer_with_space("tr-r1".into(), &src, &dst, &bkp, None, None, None)
                .unwrap();
        let report = restore_from_manifest(&manifest, &restore_dir).unwrap();
        assert_eq!(report.processed, 1);
        let restored = restore_dir.join("doc.bin");
        assert_eq!(std::fs::read(restored).unwrap(), original_bytes);

        // Recusa pasta não vazia para evitar sobrescrita.
        assert!(restore_from_manifest(&manifest, &restore_dir).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn transfer_copies_verified_and_preserves_original_when_target_diverges() {
        let root = unique_dir("copy");
        let src = root.join("src");
        let dst = root.join("dst");
        let bkp = root.join("bkp");
        for d in [&src, &dst, &bkp] {
            fs::create_dir_all(d).unwrap();
        }
        let original_bytes = b"conteudo-seguro".to_vec();
        fs::write(src.join("a.txt"), &original_bytes).unwrap();

        let mut manifest =
            prepare_transfer_with_space("tr-c1".into(), &src, &dst, &bkp, None, None, None)
                .unwrap();
        let copy_report = copy_verified_manifest(&mut manifest).unwrap();
        assert_eq!(copy_report.processed, 1);
        assert_eq!(manifest.stage, "copied_verified");
        assert_eq!(fs::read(dst.join("a.txt")).unwrap(), original_bytes);

        // Se o destino for adulterado, a retirada dos originais para e preserva o original.
        fs::write(dst.join("a.txt"), b"adulterado").unwrap();
        let mut recycled = Vec::new();
        let partial = recycle_originals_with(&mut manifest, |p| {
            recycled.push(p.to_path_buf());
            Ok(())
        })
        .unwrap();
        assert_eq!(partial.processed, 0);
        assert_eq!(partial.skipped, 1);
        assert!(recycled.is_empty());
        assert_eq!(manifest.stage, "originals_partial");

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn transfer_handles_recycle_failure_and_keeps_stage_partial() {
        let root = unique_dir("partial");
        let src = root.join("src");
        let dst = root.join("dst");
        let bkp = root.join("bkp");
        for d in [&src, &dst, &bkp] {
            fs::create_dir_all(d).unwrap();
        }
        fs::write(src.join("a.txt"), b"ok").unwrap();
        let mut manifest =
            prepare_transfer_with_space("tr-p1".into(), &src, &dst, &bkp, None, None, None)
                .unwrap();
        copy_verified_manifest(&mut manifest).unwrap();

        let report =
            recycle_originals_with(&mut manifest, |_| Err("Lixeira indisponível.".into())).unwrap();
        assert_eq!(report.processed, 0);
        assert_eq!(report.skipped, 1);
        assert_eq!(manifest.stage, "originals_partial");
        assert!(src.join("a.txt").exists());
        fs::remove_dir_all(root).unwrap();
    }
}
