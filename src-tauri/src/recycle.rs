use crate::{
    cleanup::{CleanupState, StoredCandidate},
    scan, volumes,
};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    os::windows::ffi::OsStrExt,
    path::Path,
    sync::Mutex,
};
use tauri::Manager;

#[derive(Default)]
pub(crate) struct MutationLock(pub(crate) Mutex<()>);

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Report {
    pub sent: usize,
    pub skipped: usize,
    pub sent_bytes: u64,
    pub free_delta: Option<i64>,
    pub errors: Vec<String>,
}

fn recycle_batch(
    ids: &[String],
    preview: &HashMap<String, StoredCandidate>,
    mut send: impl FnMut(&Path) -> Result<(), String>,
) -> Report {
    let mut report = Report::default();
    let mut seen = HashSet::new();

    for id in ids {
        if !seen.insert(id.as_str()) {
            continue;
        }
        let Some(candidate) = preview.get(id) else {
            report.skipped += 1;
            continue;
        };
        if !candidate.eligible || candidate.path.parent().is_none() {
            report.skipped += 1;
            continue;
        }
        let Ok((_, current)) = scan::inspect(&candidate.path) else {
            report.skipped += 1;
            report.errors.push(format!(
                "Ignorado (alterado, link ou inacessível): {}",
                candidate.path.display()
            ));
            continue;
        };
        if current.folder || current.identity != candidate.identity {
            report.skipped += 1;
            report.errors.push(format!(
                "Ignorado (identidade modificada após prévia): {}",
                candidate.path.display()
            ));
            continue;
        }
        match send(&candidate.path) {
            Ok(()) => {
                report.sent += 1;
                report.sent_bytes = report
                    .sent_bytes
                    .saturating_add(current.allocated.max(current.logical));
            }
            Err(message) => {
                report.skipped += 1;
                report.errors.push(message);
            }
        }
    }
    report
}

// Nunca recorre à exclusão permanente: apenas FO_DELETE com FOF_ALLOWUNDO.
pub(crate) fn send_to_recycle_bin(path: &Path) -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::{
        SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FO_DELETE,
        SHFILEOPSTRUCTW,
    };

    if path.parent().is_none() {
        return Err("Caminho raiz não pode ser enviado à Lixeira.".into());
    }
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    if wide.contains(&0) {
        return Err("Caminho inválido.".into());
    }
    // SHFileOperationW exige terminação dupla em NUL.
    wide.push(0);
    wide.push(0);

    let mut op = SHFILEOPSTRUCTW {
        hwnd: std::ptr::null_mut(),
        wFunc: FO_DELETE,
        pFrom: wide.as_ptr(),
        pTo: std::ptr::null(),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT) as u16,
        fAnyOperationsAborted: 0,
        hNameMappings: std::ptr::null_mut(),
        lpszProgressTitle: std::ptr::null(),
    };
    let status = unsafe { SHFileOperationW(&mut op) };
    if status == 0 && op.fAnyOperationsAborted == 0 {
        Ok(())
    } else {
        Err(format!(
            "A Lixeira não aceitou o item (código {status}): {}",
            path.display()
        ))
    }
}

fn total_free_bytes() -> Option<u64> {
    let vols = volumes::list_volumes().ok()?;
    let sum = vols.into_iter().filter_map(|v| v.free).sum::<u64>();
    Some(sum)
}

#[tauri::command]
pub(crate) async fn recycle_selected(
    ids: Vec<String>,
    app: tauri::AppHandle,
) -> Result<Report, String> {
    if ids.is_empty() {
        return Err("Selecione ao menos um item para enviar à Lixeira.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let mutation = app.state::<MutationLock>();
        let _guard = mutation
            .0
            .try_lock()
            .map_err(|_| "Já existe uma operação de alteração em andamento.".to_owned())?;

        let cleanup = app.state::<CleanupState>();
        let snapshot = cleanup
            .preview
            .lock()
            .map_err(|_| "Não foi possível consultar a prévia de limpeza.".to_owned())?
            .clone();

        let before = total_free_bytes();
        let mut report = recycle_batch(&ids, &snapshot, send_to_recycle_bin);
        let after = total_free_bytes();
        if let (Some(b), Some(a)) = (before, after) {
            report.free_delta = Some(
                i128::from(a)
                    .saturating_sub(i128::from(b))
                    .clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64,
            );
        }

        // Remove da prévia apenas os IDs processados para evitar reenvio acidental.
        if let Ok(mut preview) = cleanup.preview.lock() {
            for id in &ids {
                preview.remove(id);
            }
        }
        Ok(report)
    })
    .await
    .map_err(|_| "A limpeza foi interrompida.".to_owned())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::PathBuf, process::Command, time::SystemTime};

    fn unique_dir(label: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "drives-recycle-{label}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn recycle_skips_when_unavailable() {
        let root = unique_dir("unavailable");
        let file = root.join("item.tmp");
        fs::write(&file, vec![1u8; 4096]).unwrap();
        let (_, entry) = scan::inspect(&file).unwrap();
        let mut preview = HashMap::new();
        preview.insert(
            "cln-1".into(),
            StoredCandidate {
                path: file.clone(),
                identity: entry.identity,
                eligible: true,
            },
        );

        let report = recycle_batch(&["cln-1".into()], &preview, |_| {
            Err("Lixeira indisponível.".into())
        });
        assert_eq!(report.sent, 0);
        assert_eq!(report.skipped, 1);
        assert!(file.exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn recycle_skips_item_replaced_by_different_file_or_junction() {
        let root = unique_dir("replaced");
        let file = root.join("item.tmp");
        let target_dir = root.join("target");
        fs::create_dir(&target_dir).unwrap();
        fs::write(&file, vec![2u8; 4096]).unwrap();
        let (_, original) = scan::inspect(&file).unwrap();

        let mut preview = HashMap::new();
        preview.insert(
            "cln-1".into(),
            StoredCandidate {
                path: file.clone(),
                identity: original.identity,
                eligible: true,
            },
        );

        // Substitui o arquivo por uma junção com o mesmo nome.
        fs::remove_file(&file).unwrap();
        let _ = Command::new("cmd")
            .args([
                "/C",
                "mklink",
                "/J",
                file.to_str().unwrap(),
                target_dir.to_str().unwrap(),
            ])
            .output()
            .unwrap();

        let report = recycle_batch(&["cln-1".into()], &preview, |_| Ok(()));
        assert_eq!(report.sent, 0);
        assert_eq!(report.skipped, 1);

        let _ = fs::remove_dir(&file);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn recycle_skips_non_eligible_and_unknown_ids() {
        let root = unique_dir("guard");
        let file = root.join("uncertain.tmp");
        fs::write(&file, b"keep").unwrap();
        let (_, entry) = scan::inspect(&file).unwrap();
        let mut preview = HashMap::new();
        preview.insert(
            "cln-1".into(),
            StoredCandidate {
                path: file.clone(),
                identity: entry.identity,
                eligible: false,
            },
        );

        let report = recycle_batch(&["cln-1".into(), "unknown".into()], &preview, |_| Ok(()));
        assert_eq!(report.sent, 0);
        assert_eq!(report.skipped, 2);
        assert!(file.exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn recycle_sends_valid_eligible_file() {
        let root = unique_dir("ok");
        let file = root.join("cache.tmp");
        fs::write(&file, vec![3u8; 4096]).unwrap();
        let (_, entry) = scan::inspect(&file).unwrap();
        let mut preview = HashMap::new();
        preview.insert(
            "cln-1".into(),
            StoredCandidate {
                path: file.clone(),
                identity: entry.identity,
                eligible: true,
            },
        );

        let mut called = Vec::new();
        let report = recycle_batch(&["cln-1".into()], &preview, |p| {
            called.push(p.to_path_buf());
            Ok(())
        });
        assert_eq!(report.sent, 1);
        assert_eq!(report.skipped, 0);
        assert!(report.sent_bytes >= 4096);
        assert_eq!(called, vec![file]);
        fs::remove_dir_all(root).unwrap();
    }
}
