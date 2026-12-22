use crate::{
    scan::{self, Report},
    volumes,
};
use serde::Serialize;
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex,
    },
};
use std::{sync::OnceLock, time::Instant};
use tauri::State;

const STALE: &str = "O volume ou item mudou. Atualize os discos e analise novamente.";
const FAILED: &str = "Não foi possível concluir a análise.";

#[derive(Default)]
pub(crate) struct Jobs {
    next: AtomicU64,
    current: Mutex<Option<Arc<Job>>>,
}

struct Job {
    id: String,
    volume: String,
    mount: String,
    cancel: AtomicBool,
    progress: scan::Progress,
    used: u64,
    started: Instant,
    finished: OnceLock<Instant>,
    result: Mutex<Outcome>,
}

enum Outcome {
    Running,
    Done(Arc<Report>),
    Cancelled,
    Failed(String),
}

impl Jobs {
    fn find(&self, id: &str) -> Result<Arc<Job>, String> {
        self.current
            .lock()
            .map_err(|_| FAILED)?
            .as_ref()
            .filter(|job| job.id == id)
            .cloned()
            .ok_or_else(|| "Análise encerrada.".to_owned())
    }
}

fn resolve(id: &str) -> Result<String, String> {
    volumes::list_volumes()?
        .into_iter()
        .find(|v| v.id == id && v.total.is_some_and(|n| n > 0))
        .map(|v| v.mount)
        .ok_or_else(|| STALE.to_owned())
}

impl Job {
    fn report(&self) -> Result<Arc<Report>, String> {
        match &*self.result.lock().map_err(|_| FAILED)? {
            Outcome::Done(report) => Ok(report.clone()),
            _ => Err("Resultado indisponível.".to_owned()),
        }
    }

    fn run(&self) -> Result<Report, String> {
        let root = Path::new(&self.volume);
        let report = scan::scan(root, &self.cancel, &self.progress)?;
        if resolve(&self.volume)? != self.mount
            || scan::identity(root).ok() != Some(report.entries[0].identity)
        {
            return Err(STALE.into());
        }
        Ok(report)
    }
}

fn checked_mount(volume_id: &str, expected: &str) -> Result<(String, u64), String> {
    let v = volumes::list_volumes()?
        .into_iter()
        .find(|v| v.id == volume_id && v.mount == expected)
        .ok_or(STALE)?;
    let total = v.total.filter(|t| *t > 0).ok_or(STALE)?;
    Ok((v.mount, total.saturating_sub(v.free.ok_or(STALE)?)))
}

#[tauri::command]
pub(crate) async fn start_scan(
    volume_id: String,
    expected_mount: String,
    jobs: State<'_, Jobs>,
) -> Result<String, String> {
    // Nunca aceitar um caminho enviado pela interface como raiz de leitura.
    let (volume, (mount, used)) = tauri::async_runtime::spawn_blocking(move || {
        checked_mount(&volume_id, &expected_mount).map(|mount| (volume_id, mount))
    })
    .await
    .map_err(|_| FAILED)??;
    let mut current = jobs.current.lock().map_err(|_| FAILED)?;
    if let Some(j) = current.as_ref() {
        if matches!(*j.result.lock().map_err(|_| FAILED)?, Outcome::Running) {
            // Permitir recuperar a tarefa depois de recarregar a interface.
            if j.volume == volume && j.mount == mount {
                return Ok(j.id.clone());
            }
            return Err(format!(
                "Já existe uma análise em {}. Volte a esse volume para acompanhá-la.",
                j.mount
            ));
        }
    }
    let id = jobs.next.fetch_add(1, Ordering::Relaxed).to_string();
    let job = Arc::new(Job {
        id: id.clone(),
        volume,
        mount,
        cancel: AtomicBool::new(false),
        progress: scan::Progress::default(),
        used,
        started: Instant::now(),
        finished: OnceLock::new(),
        result: Mutex::new(Outcome::Running),
    });
    *current = Some(job.clone());
    tauri::async_runtime::spawn(async move {
        let worker = job.clone();
        let result = tauri::async_runtime::spawn_blocking(move || worker.run()).await;
        if let Ok(mut outcome) = job.result.lock() {
            let _ = job.finished.set(Instant::now());
            *outcome = if job.cancel.load(Ordering::Relaxed) {
                Outcome::Cancelled
            } else {
                match result {
                    Ok(Ok(report)) => Outcome::Done(Arc::new(report)),
                    Ok(Err(message)) => Outcome::Failed(message),
                    Err(_) => Outcome::Failed(FAILED.into()),
                }
            };
        }
    });
    Ok(id)
}

#[tauri::command]
pub(crate) fn cancel_scan(id: String, jobs: State<'_, Jobs>) -> Result<(), String> {
    jobs.find(&id)?.cancel.store(true, Ordering::Relaxed);
    Ok(())
}

#[tauri::command]
pub(crate) async fn close_scan(id: String, jobs: State<'_, Jobs>) -> Result<(), String> {
    let job = jobs.find(&id)?;
    if matches!(*job.result.lock().map_err(|_| FAILED)?, Outcome::Running) {
        return Err("Cancele a análise antes de fechar.".into());
    }
    let mut current = jobs.current.lock().map_err(|_| FAILED)?;
    if current.as_ref().is_some_and(|j| Arc::ptr_eq(j, &job)) {
        *current = None;
    }
    Ok(())
}

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Status {
    elapsed_seconds: u64,
    remaining_seconds: Option<u64>,
    state: &'static str,
    processed: u64,
    allocated: u64,
    logical: u64,
    skipped: u64,
    duplicates: u64,
    error: Option<String>,
}

// O número total de entradas é desconhecido. Projetar pelo espaço contabilizado
// evita uma segunda varredura. Não exibir previsões extremas ou sem amostra útil.
fn estimate(elapsed: u64, items: u64, allocated: u64, used: u64) -> Option<u64> {
    if elapsed < 3 || items < 100 || allocated == 0 || allocated >= used {
        return None;
    }
    let seconds =
        (u128::from(used - allocated) * u128::from(elapsed)).div_ceil(u128::from(allocated));
    (seconds <= 7 * 24 * 3600).then_some(seconds as u64)
}

#[tauri::command]
pub(crate) fn scan_status(id: String, jobs: State<'_, Jobs>) -> Result<Status, String> {
    let job = jobs.find(&id)?;
    let result = job.result.lock().map_err(|_| FAILED)?;
    let mut status = Status {
        processed: job.progress.items.load(Ordering::Relaxed),
        elapsed_seconds: job
            .finished
            .get()
            .copied()
            .unwrap_or_else(Instant::now)
            .duration_since(job.started)
            .as_secs(),
        ..Default::default()
    };
    status.state = match &*result {
        Outcome::Running => {
            status.remaining_seconds = estimate(
                status.elapsed_seconds,
                status.processed,
                job.progress.allocated.load(Ordering::Relaxed),
                job.used,
            );
            "running"
        }
        Outcome::Cancelled => "cancelled",
        Outcome::Failed(message) => {
            status.error = Some(message.clone());
            "failed"
        }
        Outcome::Done(r) => {
            status.allocated = r.allocated;
            status.logical = r.logical;
            status.skipped = r.skipped;
            status.duplicates = r.duplicates;
            "done"
        }
    };
    Ok(status)
}

#[derive(Serialize)]
struct Crumb {
    index: usize,
    name: String,
}
#[derive(Serialize)]
struct Item {
    index: usize,
    name: String,
    folder: bool,
    allocated: u64,
    logical: u64,
    path: String,
}
#[derive(Serialize)]
pub(crate) struct Page {
    trail: Vec<Crumb>,
    items: Vec<Item>,
    total: usize,
}

fn ancestors(report: &Report, index: usize) -> Vec<usize> {
    let mut chain = Vec::new();
    let mut next = Some(index);
    while let Some(i) = next {
        chain.push(i);
        next = report.entries[i].parent;
    }
    chain.reverse();
    chain
}

fn page(
    report: &Report,
    mount: &str,
    folder: usize,
    largest: bool,
    offset: usize,
) -> Result<Page, String> {
    let dir = report
        .entries
        .get(folder)
        .filter(|e| e.folder)
        .ok_or(STALE)?;
    let indices = if largest {
        &report.largest
    } else {
        &dir.children
    };
    let trail = ancestors(report, folder)
        .into_iter()
        .map(|index| Crumb {
            index,
            name: if index == 0 {
                mount.to_owned()
            } else {
                report.entries[index].name.to_string_lossy().into_owned()
            },
        })
        .collect();
    let items = indices
        .iter()
        .skip(offset)
        .take(50)
        .map(|&index| {
            let entry = &report.entries[index];
            let mut path = PathBuf::from(mount);
            for i in ancestors(report, index).into_iter().skip(1) {
                path.push(&report.entries[i].name);
            }
            Item {
                index,
                name: entry.name.to_string_lossy().into_owned(),
                folder: entry.folder,
                allocated: entry.allocated,
                logical: entry.logical,
                path: path.to_string_lossy().into_owned(),
            }
        })
        .collect();
    Ok(Page {
        trail,
        items,
        total: indices.len(),
    })
}

#[tauri::command]
pub(crate) async fn scan_page(
    id: String,
    folder: usize,
    largest: bool,
    offset: usize,
    jobs: State<'_, Jobs>,
) -> Result<Page, String> {
    let job = jobs.find(&id)?;
    let report = job.report()?;
    page(&report, &job.mount, folder, largest, offset)
}

fn validated_path(
    report: &Report,
    root: &Path,
    mount: &str,
    index: usize,
) -> Result<PathBuf, String> {
    if index == 0 || index >= report.entries.len() {
        return Err(STALE.into());
    }
    let mut path = root.to_owned();
    let mut display = PathBuf::from(mount);
    for i in ancestors(report, index) {
        let item = &report.entries[i];
        if i != 0 {
            path.push(&item.name);
            display.push(&item.name);
        }
        if scan::identity(&path).ok() != Some(item.identity) {
            return Err(STALE.into());
        }
    }
    if scan::identity(&display).ok() != Some(report.entries[index].identity) {
        return Err(STALE.into());
    }
    Ok(display)
}

#[tauri::command]
pub(crate) async fn reveal_item(
    id: String,
    index: usize,
    jobs: State<'_, Jobs>,
) -> Result<(), String> {
    let job = jobs.find(&id)?;
    tauri::async_runtime::spawn_blocking(move || {
        let report = job.report()?;
        if resolve(&job.volume)? != job.mount {
            return Err(STALE.into());
        }
        let path = validated_path(&report, Path::new(&job.volume), &job.mount, index)?;
        show_in_explorer(&path)
    })
    .await
    .map_err(|_| FAILED)?
}

// Apenas seleciona o item no Explorador. Não executar o arquivo ou interpretar argumentos.
fn show_in_explorer(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::{
        System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED},
        UI::Shell::{ILCreateFromPathW, ILFree, SHOpenFolderAndSelectItems},
    };
    let name: Vec<_> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    // A thread possui sua própria inicialização COM. O PIDL fica vivo até o retorno da seleção.
    let ok = unsafe {
        if CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32) < 0 {
            return Err(FAILED.into());
        }
        let item = ILCreateFromPathW(name.as_ptr());
        let success =
            !item.is_null() && SHOpenFolderAndSelectItems(item, 0, std::ptr::null(), 0) >= 0;
        if !item.is_null() {
            ILFree(item);
        }
        CoUninitialize();
        success
    };
    if ok {
        Ok(())
    } else {
        Err("O Explorador não conseguiu selecionar este item.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn estimate_requires_sample_and_remaining_bytes() {
        assert_eq!(estimate(2, 500, 200, 1000), None);
        assert_eq!(estimate(5, 500, 0, 1000), None);
        assert_eq!(estimate(10, 500, 250, 1000), Some(30));
        assert_eq!(estimate(10, 500, 1000, 1000), None);
    }

    #[test]
    #[ignore = "Abre o Explorador do Windows e seleciona o plano da v1"]
    fn scan_reveal_plan() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let report = scan::scan(
            &root.join("docs"),
            &AtomicBool::new(false),
            &scan::Progress::default(),
        )
        .unwrap();
        let index = report
            .entries
            .iter()
            .position(|entry| entry.name == "2026-12-21-v1.md")
            .unwrap();
        let mount = root.join("docs");
        let file = validated_path(&report, &mount, mount.to_str().unwrap(), index).unwrap();
        show_in_explorer(&file).unwrap();
    }

    #[test]
    fn scan_real_root_by_guid() {
        let volume = volumes::list_volumes()
            .unwrap()
            .into_iter()
            .find(|v| v.total.is_some_and(|n| n > 0))
            .unwrap();
        let root = Path::new(&volume.id);
        assert!(scan::identity(root).is_ok());
        assert!(std::fs::read_dir(root).is_ok());
        assert_eq!(resolve(&volume.id).unwrap(), volume.mount);
        assert!(checked_mount(&volume.id, "outra-montagem").is_err());
    }

    #[test]
    fn scan_pages_and_refuses_replaced_items() {
        let root = std::env::temp_dir().join(format!(
            "drive-page-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        for n in 0..51 {
            std::fs::write(root.join(format!("item-{n}")), vec![0; 8192 + n * 4096]).unwrap();
        }
        let report =
            scan::scan(&root, &AtomicBool::new(false), &scan::Progress::default()).unwrap();
        let mount = root.to_str().unwrap();
        let largest = page(&report, mount, 0, true, 0).unwrap();
        assert_eq!(largest.items.len(), 50);
        assert!(largest
            .items
            .windows(2)
            .all(|p| p[0].allocated >= p[1].allocated));
        assert_eq!(page(&report, mount, 0, false, 50).unwrap().items.len(), 1);
        assert!(page(&report, mount, 999, false, 0).is_err());
        let index = largest.items[0].index;
        let file = validated_path(&report, &root, mount, index).unwrap();
        std::fs::rename(&file, root.join("original")).unwrap();
        std::fs::write(&file, b"new").unwrap();
        assert!(validated_path(&report, &root, mount, index).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn scan_rejects_paths_and_stale_ids() {
        assert!(resolve("C:\\").is_err());
        let jobs = Jobs::default();
        assert!(jobs.find("old").is_err());
    }
}
