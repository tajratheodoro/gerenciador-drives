use crate::volumes::{list_volumes, Volume};
use base64::prelude::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::Read,
    os::windows::{ffi::OsStrExt, process::CommandExt},
    path::Path,
    process::{Command, Stdio},
    sync::Mutex,
    thread,
    time::{Duration, Instant},
};
use tauri::Manager;
use windows_sys::Win32::Storage::FileSystem::{
    GetVolumeNameForVolumeMountPointW, GetVolumePathNameW,
};

use crate::scan;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

#[derive(Default)]
pub(crate) struct InventoryLock {
    refresh: Mutex<()>,
    targets: Mutex<BTreeMap<String, Target>>,
    pub(crate) entries: Mutex<Vec<AppEntry>>,
    active: Mutex<Option<(String, Arc<AtomicBool>)>>,
}

#[derive(Clone)]
struct Target {
    path: String,
    volume: String,
    identity: (u64, u64),
}

#[derive(Serialize)]
pub(crate) struct Measurement {
    bytes: u64,
    skipped: u64,
}

const CHANGED: &str = "A pasta está inacessível ou mudou. Atualize o inventário.";

fn targets(entries: &[AppEntry]) -> BTreeMap<String, Target> {
    entries
        .iter()
        .filter_map(|e| {
            let ([path], [volume]) = (e.paths.as_slice(), e.volume_ids.as_slice()) else {
                return None;
            };
            if e.bytes.is_some() || Path::new(path).parent().is_none() {
                return None;
            }
            let identity = scan::identity(Path::new(path)).ok()?;
            Some((
                e.id.clone(),
                Target {
                    path: path.clone(),
                    volume: volume.clone(),
                    identity,
                },
            ))
        })
        .collect()
}

fn measure(target: &Target, cancel: &AtomicBool) -> Result<Measurement, String> {
    let root = Path::new(&target.path);
    if root.parent().is_none()
        || volume_for(&target.path, &list_volumes()?).as_ref() != Some(&target.volume)
    {
        return Err(CHANGED.into());
    }
    // Proteger os ancestrais contra troca de pasta durante a descida.
    let mut guards = Vec::new();
    for dir in root.ancestors().collect::<Vec<_>>().into_iter().rev() {
        guards.push(scan::guard_folder(dir).map_err(|_| CHANGED)?);
    }
    if scan::identity(root).ok() != Some(target.identity) {
        return Err(CHANGED.into());
    }
    let report = scan::scan(root, cancel, &scan::Progress::default())?;
    if report.entries[0].identity != target.identity
        || scan::identity(root).ok() != Some(target.identity)
    {
        return Err(CHANGED.into());
    }
    Ok(Measurement {
        bytes: report.allocated,
        skipped: report.skipped,
    })
}

#[tauri::command]
pub(crate) async fn measure_app(
    id: String,
    state: tauri::State<'_, InventoryLock>,
) -> Result<Measurement, String> {
    let target = state
        .targets
        .lock()
        .map_err(|_| ERROR)?
        .get(&id)
        .cloned()
        .ok_or(CHANGED)?;
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut active = state.active.lock().map_err(|_| ERROR)?;
        if active.is_some() {
            return Err("Já existe uma medição em andamento.".into());
        }
        *active = Some((id, cancel.clone()));
    }
    let result = tauri::async_runtime::spawn_blocking(move || measure(&target, &cancel)).await;
    *state.active.lock().map_err(|_| ERROR)? = None;
    result.map_err(|_| ERROR.to_owned())?
}

#[tauri::command]
pub(crate) fn cancel_measure(
    id: String,
    state: tauri::State<'_, InventoryLock>,
) -> Result<(), String> {
    if let Some((key, flag)) = state.active.lock().map_err(|_| ERROR)?.as_ref() {
        if *key == id {
            flag.store(true, Ordering::Relaxed);
        }
    }
    Ok(())
}

#[derive(Deserialize)]
struct RawInventory {
    entries: Vec<RawEntry>,
    warnings: Vec<String>,
}

#[derive(Deserialize)]
struct RawEntry {
    id: String,
    name: String,
    source: String,
    game: bool,
    version: Option<String>,
    path: Option<String>,
    bytes: Option<u64>,
    icon: Option<String>,
}

#[derive(Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AppEntry {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) source: String,
    game: bool,
    version: Option<String>,
    paths: Vec<String>,
    volume_ids: Vec<String>,
    bytes: Option<u64>,
    icon: Option<String>,
    size_source: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct Inventory {
    entries: Vec<AppEntry>,
    warnings: Vec<String>,
    volumes: Vec<Volume>,
}

// A pasta informada é a única evidência de localização. Um ícone pode estar
// no cache do instalador, inclusive em outro volume.
fn volume_for(path: &str, volumes: &[Volume]) -> Option<String> {
    let wide: Vec<u16> = std::ffi::OsStr::new(path)
        .encode_wide()
        .chain(Some(0))
        .collect();
    let mut mount = vec![0u16; wide.len().max(261)];
    let mut guid = [0u16; 64];
    // Os caminhos são terminados em NUL e ambos os buffers vivem até o retorno.
    unsafe {
        if GetVolumePathNameW(wide.as_ptr(), mount.as_mut_ptr(), mount.len() as u32) == 0
            || GetVolumeNameForVolumeMountPointW(
                mount.as_ptr(),
                guid.as_mut_ptr(),
                guid.len() as u32,
            ) == 0
        {
            return None;
        }
    }
    let id = String::from_utf16_lossy(guid.split(|n| *n == 0).next()?);
    volumes
        .iter()
        .find(|v| v.id.eq_ignore_ascii_case(&id))
        .map(|v| v.id.clone())
}

fn normalize(raw: Vec<RawEntry>, resolve: impl Fn(&str) -> Option<String>) -> Vec<AppEntry> {
    let mut entries = BTreeMap::<String, AppEntry>::new();
    for item in raw {
        if item.id.trim().is_empty() || item.name.trim().is_empty() {
            continue;
        }
        let id = item.id.to_lowercase();
        let entry = entries.entry(id.clone()).or_insert_with(|| AppEntry {
            id,
            ..Default::default()
        });
        let prefer = entry.name.is_empty() || item.source == "Steam";
        if prefer {
            entry.name = item.name.trim().to_owned();
            entry.source = item.source.clone();
        }
        entry.game |= item.game;
        if let Some(version) = item.version.filter(|v| !v.trim().is_empty()) {
            if prefer || entry.version.is_none() {
                entry.version = Some(version);
            }
        }
        if let Some(bytes) = item.bytes.filter(|n| *n > 0) {
            if prefer || entry.bytes.is_none() {
                entry.bytes = Some(bytes);
                entry.size_source = Some(
                    match item.source.as_str() {
                        "Steam" => "Manifesto Steam",
                        "Registro" => "Estimativa do Registro",
                        _ => "Informado pelo pacote",
                    }
                    .to_owned(),
                );
            }
        }
        if entry.icon.is_none() {
            entry.icon = item
                .icon
                .filter(|s| s.starts_with("data:image/png;base64,") && s.len() <= 65536);
        }
        if let Some(path) = item.path.filter(|p| !p.is_empty()) {
            if entry.paths.iter().any(|p| p.eq_ignore_ascii_case(&path)) {
                continue;
            }
            if let Some(volume) = resolve(&path) {
                if !entry.volume_ids.contains(&volume) {
                    entry.volume_ids.push(volume);
                }
            }
            entry.paths.push(path);
        }
    }
    let mut items = entries.into_values().collect::<Vec<_>>();
    items.sort_by_cached_key(|e| e.name.to_lowercase());
    items
}

const ERROR: &str = "Não foi possível ler os aplicativos do Windows.";

// Executar somente o script incorporado. Nenhum nome de aplicativo, caminho
// do inventário ou argumento da interface é interpolado no comando.
fn collect() -> Result<RawInventory, String> {
    let script = include_str!("inventory.ps1");
    let bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let encoded = BASE64_STANDARD.encode(bytes);
    if encoded.len() > 32000 {
        return Err(ERROR.into());
    }
    let root = std::env::var_os("SystemRoot").ok_or(ERROR)?;
    let system = Path::new(&root).join("System32");
    let mut child = Command::new(system.join(r"WindowsPowerShell\v1.0\powershell.exe"))
        .current_dir(system)
        .args([
            "-NoLogo",
            "-NonInteractive",
            "-NoProfile",
            "-EncodedCommand",
            &encoded,
        ])
        .creation_flags(0x08000000)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| ERROR)?;
    let output = child.stdout.take().ok_or(ERROR)?;
    let reader = thread::spawn(move || {
        let mut data = Vec::new();
        output
            .take(64 * 1024 * 1024)
            .read_to_end(&mut data)
            .map(|_| data)
    });
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(None) if start.elapsed() < Duration::from_secs(90) => {
                thread::sleep(Duration::from_millis(100))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(ERROR.into());
            }
        }
    }
    let data = reader.join().map_err(|_| ERROR)?.map_err(|_| ERROR)?;
    serde_json::from_slice(&data).map_err(|_| ERROR.into())
}

// Duas gerações locais de identificadores e nomes, sem ícones nem caminhos.
// Uma leitura incompleta nunca substitui a última referência válida.
fn remember(dir: &Path, entries: &[AppEntry]) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    let file = dir.join("inventory.json");
    let previous = dir.join("inventory-previous.json");
    let temp = dir.join("inventory-new.json");
    let compact: BTreeMap<_, _> = entries.iter().map(|e| (&e.id, &e.name)).collect();
    let data = serde_json::to_vec(&compact)?;
    if fs::read(&file).ok().as_ref() == Some(&data) {
        return Ok(());
    }
    fs::write(&temp, data)?;
    if file.is_file() {
        fs::rename(&file, previous)?;
    }
    fs::rename(temp, file)
}

#[tauri::command]
pub(crate) async fn list_apps(app: tauri::AppHandle) -> Result<Inventory, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<InventoryLock>();
        let _guard = state
            .refresh
            .try_lock()
            .map_err(|_| "Inventário em andamento.")?;
        let RawInventory {
            entries,
            mut warnings,
        } = collect()?;
        let volumes = list_volumes()?;
        let entries = normalize(entries, |p| volume_for(p, &volumes));
        *state.targets.lock().map_err(|_| ERROR)? = targets(&entries);
        *state.entries.lock().map_err(|_| ERROR)? = entries.clone();
        if !entries.is_empty()
            && warnings.is_empty()
            && !app
                .path()
                .app_local_data_dir()
                .is_ok_and(|dir| remember(&dir, &entries).is_ok())
        {
            warnings.push("O histórico local não pôde ser atualizado.".into());
        }
        Ok(Inventory {
            entries,
            warnings,
            volumes,
        })
    })
    .await
    .map_err(|_| ERROR)?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_measure_and_history() {
        let root = std::env::temp_dir().join(format!(
            "apps-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        fs::write(root.join("file.bin"), [1u8; 16384]).unwrap();
        let volumes = list_volumes().unwrap();
        let mut installed = entry("appx:abc", "AppX", root.to_str());
        installed.bytes = None;
        let mut items = normalize(vec![installed], |p| volume_for(p, &volumes));
        let mut target = targets(&items).remove("appx:abc").unwrap();
        assert!(measure(&target, &AtomicBool::new(false)).unwrap().bytes > 0);
        assert!(measure(&target, &AtomicBool::new(true)).is_err());
        target.identity.1 ^= 1;
        assert!(measure(&target, &AtomicBool::new(false)).is_err());
        remember(&root, &items).unwrap();
        let saved = fs::read_to_string(root.join("inventory.json")).unwrap();
        assert_eq!(saved, r#"{"appx:abc":"Jogo"}"#);
        items[0].name = "Novo".into();
        remember(&root, &items).unwrap();
        remember(&root, &items).unwrap();
        assert_eq!(
            fs::read_to_string(root.join("inventory-previous.json")).unwrap(),
            saved
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    #[ignore = "Consulta o Windows local e informa somente contagens"]
    fn apps_local_counts() {
        let data = collect().unwrap();
        let volumes = list_volumes().unwrap();
        let entries = normalize(data.entries, |p| volume_for(p, &volumes));
        assert!(!entries.is_empty());
        for source in ["Registro", "Steam", "AppX"] {
            let rows: Vec<_> = entries.iter().filter(|v| v.source == source).collect();
            println!(
                "{}: {} registros, {} volumes identificados, {} ícones, {} tamanhos, {} versões",
                source,
                rows.len(),
                rows.iter().filter(|v| !v.volume_ids.is_empty()).count(),
                rows.iter().filter(|v| v.icon.is_some()).count(),
                rows.iter().filter(|v| v.bytes.is_some()).count(),
                rows.iter().filter(|v| v.version.is_some()).count()
            );
        }
        println!("Avisos: {}", data.warnings.len());
    }
    fn entry(id: &str, source: &str, path: Option<&str>) -> RawEntry {
        RawEntry {
            id: id.into(),
            name: "Jogo".into(),
            source: source.into(),
            game: source == "Steam",
            version: None,
            path: path.map(str::to_owned),
            bytes: Some(100),
            icon: None,
        }
    }

    #[test]
    fn apps_merge_installations_without_guessing_by_icon() {
        let mut steam = entry("steam:42", "Steam", Some("D:\\Games\\Jogo"));
        steam.bytes = Some(1024);
        let mut appx = entry("appx:pacote", "AppX", None);
        appx.icon = Some("C:\\Icons\\test.exe".into());
        let raw = vec![
            entry("steam:42", "Registro", Some("C:\\Old\\Jogo")),
            steam,
            appx,
            entry("reg:HKLM:Registry32:tool", "Registro", Some("C:\\Tool")),
            entry("reg:HKLM:Registry64:tool", "Registro", Some("D:\\Tool")),
        ];
        let items = normalize(raw, |path| Some(path[..2].to_owned()));
        assert_eq!(items.len(), 4);
        let unknown = items.iter().find(|v| v.source == "AppX").unwrap();
        assert!(unknown.volume_ids.is_empty());
        assert!(unknown.icon.is_none());
        let game = items.iter().find(|v| v.source == "Steam").unwrap();
        assert!(game.game);
        assert_eq!(game.paths.len(), 2);
        assert_eq!(game.volume_ids.len(), 2);
        assert_eq!(game.bytes, Some(1024));
    }
}
