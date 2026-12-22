use crate::scan;
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs, io,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, SystemTime},
};
use tauri::Manager;
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_SYSTEM,
};

const SEVEN_DAYS: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const MAX_TEMP_ITEMS: usize = 500;
const MAX_CACHE_ITEMS: usize = 500;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Candidate {
    pub id: String,
    pub path: String,
    pub reason: String,
    pub category: String,
    pub age_seconds: u64,
    pub bytes: u64,
    pub eligible: bool,
    pub uncertain: bool,
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub(crate) struct StoredCandidate {
    pub path: PathBuf,
    pub identity: (u64, u64),
    pub eligible: bool,
}

#[derive(Default)]
pub(crate) struct CleanupState {
    pub preview: Mutex<HashMap<String, StoredCandidate>>,
}

pub(crate) fn eligible_at_age(age: Duration) -> bool {
    age > SEVEN_DAYS
}

fn is_protected_name(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "cookies"
            | "cookies-journal"
            | "login data"
            | "login data-journal"
            | "web data"
            | "web data-journal"
            | "passwords"
            | "bookmarks"
            | "history"
            | "history-journal"
            | "sessions"
            | "session storage"
            | "local storage"
            | "preferences"
            | "secure preferences"
            | "saves"
            | "saved games"
            | "downloads"
            | "documents"
            | "documentos"
            | "desktop"
            | "pictures"
            | "videos"
            | "music"
            | "microsoft"
            | "windows"
            | "packages"
            | "temp"
            | "google"
            | "mozilla"
    )
}

fn has_protected_ancestor(path: &Path, root: &Path) -> bool {
    let Ok(rel) = path.strip_prefix(root) else {
        return true;
    };
    rel.components().any(|component| {
        component
            .as_os_str()
            .to_str()
            .is_some_and(is_protected_name)
    })
}

fn is_reparse_or_system(meta: &fs::Metadata) -> bool {
    let attrs = meta.file_attributes();
    (attrs & (FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_SYSTEM)) != 0
}

fn file_age(meta: &fs::Metadata, now: SystemTime) -> Option<Duration> {
    let modified = meta.modified().ok()?;
    now.duration_since(modified).ok()
}

fn browser_running(target_exe: &str) -> bool {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
        System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
            TH32CS_SNAPPROCESS,
        },
    };
    // Snapshot apenas para leitura de nomes de processo; o handle é sempre fechado.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return true; // Falha fechada: assume aberto para evitar tocar cache em uso.
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snapshot, &mut entry);
        let mut found = false;
        while ok != 0 {
            let len = entry
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
            if name.eq_ignore_ascii_case(target_exe) {
                found = true;
                break;
            }
            ok = Process32NextW(snapshot, &mut entry);
        }
        CloseHandle(snapshot);
        found
    }
}

fn collect_files(
    root: &Path,
    category: &str,
    reason: &str,
    min_age_required: bool,
    now: SystemTime,
    limit: usize,
    next_id: &mut usize,
    candidates: &mut Vec<Candidate>,
    stored: &mut HashMap<String, StoredCandidate>,
) {
    let Ok(root_meta) = fs::symlink_metadata(root) else {
        return;
    };
    if !root_meta.is_dir() || is_reparse_or_system(&root_meta) {
        return;
    }
    let mut stack = vec![root.to_path_buf()];
    let mut seen_dirs = HashSet::new();
    let mut added = 0usize;

    while let Some(dir) = stack.pop() {
        if added >= limit {
            break;
        }
        let Ok(dir_id) = scan::identity(&dir) else {
            continue;
        };
        if !seen_dirs.insert(dir_id) {
            continue;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for item in entries.flatten() {
            if added >= limit {
                break;
            }
            let path = item.path();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if is_reparse_or_system(&meta) || has_protected_ancestor(&path, root) {
                continue;
            }
            if meta.is_dir() {
                stack.push(path);
                continue;
            }
            if !meta.is_file() {
                continue;
            }
            let Some(age) = file_age(&meta, now) else {
                continue;
            };
            if min_age_required && !eligible_at_age(age) {
                continue;
            }
            let Ok((_, entry)) = scan::inspect(&path) else {
                continue;
            };
            if entry.folder {
                continue;
            }
            let id = format!("cln-{}", *next_id);
            *next_id += 1;
            added += 1;
            stored.insert(
                id.clone(),
                StoredCandidate {
                    path: path.clone(),
                    identity: entry.identity,
                    eligible: true,
                },
            );
            candidates.push(Candidate {
                id,
                path: path.to_string_lossy().into_owned(),
                reason: reason.to_owned(),
                category: category.to_owned(),
                age_seconds: age.as_secs(),
                bytes: entry.allocated.max(entry.logical),
                eligible: true,
                uncertain: false,
            });
        }
    }
}

fn scan_browser_cache(
    browser_name: &str,
    user_data_dir: &Path,
    running: bool,
    now: SystemTime,
    next_id: &mut usize,
    candidates: &mut Vec<Candidate>,
    stored: &mut HashMap<String, StoredCandidate>,
) {
    if running {
        return;
    }
    let Ok(meta) = fs::symlink_metadata(user_data_dir) else {
        return;
    };
    if !meta.is_dir() || is_reparse_or_system(&meta) {
        return;
    }
    let Ok(profiles) = fs::read_dir(user_data_dir) else {
        return;
    };
    let category = format!("Cache do {browser_name}");
    let reason = format!("Cache de disco do {browser_name} fechado.");
    for profile in profiles.flatten() {
        let name = profile.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if !(name_str.eq_ignore_ascii_case("Default") || name_str.starts_with("Profile ")) {
            continue;
        }
        let profile_path = profile.path();
        let Ok(pmeta) = fs::symlink_metadata(&profile_path) else {
            continue;
        };
        if !pmeta.is_dir() || is_reparse_or_system(&pmeta) {
            continue;
        }
        let cache_data = profile_path.join("Cache").join("Cache_Data");
        let target = if cache_data.is_dir() {
            cache_data
        } else {
            profile_path.join("Cache")
        };
        collect_files(
            &target,
            &category,
            &reason,
            false,
            now,
            MAX_CACHE_ITEMS,
            next_id,
            candidates,
            stored,
        );
    }
}

fn read_inventory_map(path: &Path) -> io::Result<BTreeMap<String, String>> {
    let raw = fs::read(path)?;
    serde_json::from_slice(&raw).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

fn folder_summary(path: &Path, now: SystemTime) -> Option<(u64, u64, (u64, u64))> {
    let (_, root_entry) = scan::inspect(path).ok()?;
    if !root_entry.folder {
        return None;
    }
    let meta = fs::symlink_metadata(path).ok()?;
    let age = file_age(&meta, now).map_or(0, |d| d.as_secs());
    let mut bytes = 0u64;
    let mut stack = vec![path.to_path_buf()];
    let mut visited = 0usize;
    while let Some(dir) = stack.pop() {
        if visited >= 200 {
            break;
        }
        visited += 1;
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for item in entries.flatten() {
            let p = item.path();
            let Ok(m) = fs::symlink_metadata(&p) else {
                continue;
            };
            if is_reparse_or_system(&m) {
                continue;
            }
            if m.is_dir() {
                stack.push(p);
            } else if m.is_file() {
                bytes = bytes.saturating_add(m.len());
            }
        }
    }
    Some((bytes, age, root_entry.identity))
}

fn scan_uncertain_residues(
    inventory_dir: &Path,
    roots: &[&Path],
    now: SystemTime,
    next_id: &mut usize,
    candidates: &mut Vec<Candidate>,
    stored: &mut HashMap<String, StoredCandidate>,
) {
    let Ok(previous) = read_inventory_map(&inventory_dir.join("inventory-previous.json")) else {
        return;
    };
    let Ok(current) = read_inventory_map(&inventory_dir.join("inventory.json")) else {
        return;
    };
    let removed_names: HashSet<String> = previous
        .iter()
        .filter(|(id, _)| !current.contains_key(*id))
        .map(|(_, name)| name.trim().to_ascii_lowercase())
        .filter(|name| name.len() >= 4 && !is_protected_name(name))
        .collect();
    if removed_names.is_empty() {
        return;
    }
    for root in roots {
        let Ok(entries) = fs::read_dir(root) else {
            continue;
        };
        for item in entries.flatten() {
            let path = item.path();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if !meta.is_dir() || is_reparse_or_system(&meta) {
                continue;
            }
            let Some(name) = item.file_name().to_str().map(|s| s.to_ascii_lowercase()) else {
                continue;
            };
            if is_protected_name(&name) || !removed_names.contains(&name) {
                continue;
            }
            let Some((bytes, age_seconds, identity)) = folder_summary(&path, now) else {
                continue;
            };
            let id = format!("cln-{}", *next_id);
            *next_id += 1;
            stored.insert(
                id.clone(),
                StoredCandidate {
                    path: path.clone(),
                    identity,
                    eligible: false,
                },
            );
            candidates.push(Candidate {
                id,
                path: path.to_string_lossy().into_owned(),
                reason: "Possível resíduo de aplicativo removido. Ausência de registro exige inspeção manual."
                    .into(),
                category: "Resíduos incertos".into(),
                age_seconds,
                bytes,
                eligible: false,
                uncertain: true,
            });
        }
    }
}

fn build_preview(
    temp_dir: Option<&Path>,
    local_appdata: Option<&Path>,
    appdata: Option<&Path>,
    inventory_dir: Option<&Path>,
    edge_running: bool,
    chrome_running: bool,
    now: SystemTime,
) -> (Vec<Candidate>, HashMap<String, StoredCandidate>) {
    let mut candidates = Vec::new();
    let mut stored = HashMap::new();
    let mut next_id = 1usize;

    if let Some(temp) = temp_dir {
        collect_files(
            temp,
            "Temporários",
            "Arquivo temporário do usuário com mais de sete dias.",
            true,
            now,
            MAX_TEMP_ITEMS,
            &mut next_id,
            &mut candidates,
            &mut stored,
        );
    }

    if let Some(local) = local_appdata {
        scan_browser_cache(
            "Edge",
            &local.join("Microsoft").join("Edge").join("User Data"),
            edge_running,
            now,
            &mut next_id,
            &mut candidates,
            &mut stored,
        );
        scan_browser_cache(
            "Chrome",
            &local.join("Google").join("Chrome").join("User Data"),
            chrome_running,
            now,
            &mut next_id,
            &mut candidates,
            &mut stored,
        );
    }

    if let Some(inv_dir) = inventory_dir {
        let mut roots = Vec::new();
        if let Some(local) = local_appdata {
            roots.push(local);
        }
        if let Some(roaming) = appdata {
            roots.push(roaming);
        }
        scan_uncertain_residues(
            inv_dir,
            &roots,
            now,
            &mut next_id,
            &mut candidates,
            &mut stored,
        );
    }

    candidates.sort_by(|a, b| {
        a.uncertain
            .cmp(&b.uncertain)
            .then_with(|| b.bytes.cmp(&a.bytes))
            .then_with(|| a.path.cmp(&b.path))
    });
    (candidates, stored)
}

#[tauri::command]
pub(crate) async fn preview_cleanup(app: tauri::AppHandle) -> Result<Vec<Candidate>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let temp = std::env::var_os("TEMP")
            .or_else(|| std::env::var_os("TMP"))
            .map(PathBuf::from);
        let local_appdata = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
        let appdata = std::env::var_os("APPDATA").map(PathBuf::from);
        let inventory_dir = app.path().app_local_data_dir().ok();
        let edge_running = browser_running("msedge.exe");
        let chrome_running = browser_running("chrome.exe");
        let (candidates, stored) = build_preview(
            temp.as_deref(),
            local_appdata.as_deref(),
            appdata.as_deref(),
            inventory_dir.as_deref(),
            edge_running,
            chrome_running,
            SystemTime::now(),
        );
        let state = app.state::<CleanupState>();
        let mut guard = state
            .preview
            .lock()
            .map_err(|_| "Não foi possível atualizar a prévia de limpeza.".to_owned())?;
        *guard = stored;
        Ok(candidates)
    })
    .await
    .map_err(|_| "A verificação rápida foi interrompida.".to_owned())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn unique_temp(label: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "drives-cleanup-{label}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn set_modified_age(path: &Path, age: Duration) {
        let target = SystemTime::now() - age;
        let file = fs::OpenOptions::new().write(true).open(path).unwrap();
        file.set_modified(target).unwrap();
    }

    #[test]
    fn cleanup_age_threshold_strictly_over_seven_days() {
        assert!(!eligible_at_age(Duration::from_secs(604800)));
        assert!(eligible_at_age(Duration::from_secs(604801)));
    }

    #[test]
    fn cleanup_filters_temp_age_protected_names_and_junctions() {
        let root = unique_temp("temp");
        let temp = root.join("Temp");
        fs::create_dir_all(temp.join("Downloads")).unwrap();
        let old_file = temp.join("velho.tmp");
        let recent_file = temp.join("recente.tmp");
        let protected_file = temp.join("Downloads").join("arquivo.tmp");
        let outside = root.join("externo");
        fs::create_dir_all(&outside).unwrap();
        let outside_file = outside.join("salvo.tmp");

        for file in [&old_file, &recent_file, &protected_file, &outside_file] {
            fs::write(file, vec![7u8; 4096]).unwrap();
        }
        set_modified_age(&old_file, Duration::from_secs(604801 + 3600));
        set_modified_age(&recent_file, Duration::from_secs(604800 - 3600));
        set_modified_age(&protected_file, Duration::from_secs(800_000));
        set_modified_age(&outside_file, Duration::from_secs(800_000));

        let junction = temp.join("atalho");
        let _ = Command::new("cmd")
            .args([
                "/C",
                "mklink",
                "/J",
                junction.to_str().unwrap(),
                outside.to_str().unwrap(),
            ])
            .output()
            .unwrap();

        let (items, stored) =
            build_preview(Some(&temp), None, None, None, true, true, SystemTime::now());
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].path, old_file.to_string_lossy());
        assert!(items[0].eligible);
        assert!(!items[0].uncertain);
        assert!(stored.contains_key(&items[0].id));

        let _ = fs::remove_dir(&junction);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn cleanup_respects_browser_running_and_excludes_profile_data() {
        let root = unique_temp("browser");
        let local = root.join("Local");
        let edge_cache = local
            .join("Microsoft")
            .join("Edge")
            .join("User Data")
            .join("Default")
            .join("Cache")
            .join("Cache_Data");
        let chrome_cache = local
            .join("Google")
            .join("Chrome")
            .join("User Data")
            .join("Default")
            .join("Cache")
            .join("Cache_Data");
        fs::create_dir_all(&edge_cache).unwrap();
        fs::create_dir_all(&chrome_cache).unwrap();
        let edge_cookie = local
            .join("Microsoft")
            .join("Edge")
            .join("User Data")
            .join("Default")
            .join("Cookies");
        fs::write(&edge_cookie, b"secret").unwrap();
        fs::write(edge_cache.join("data_1"), vec![1u8; 4096]).unwrap();
        fs::write(chrome_cache.join("data_1"), vec![1u8; 4096]).unwrap();

        // Com ambos abertos, nenhum cache deve aparecer.
        let (closed_none, _) = build_preview(
            None,
            Some(&local),
            None,
            None,
            true,
            true,
            SystemTime::now(),
        );
        assert!(closed_none.is_empty());

        // Com Edge fechado e Chrome aberto, apenas cache de disco do Edge entra.
        let (edge_only, _) = build_preview(
            None,
            Some(&local),
            None,
            None,
            false,
            true,
            SystemTime::now(),
        );
        assert_eq!(edge_only.len(), 1);
        assert_eq!(edge_only[0].category, "Cache do Edge");
        assert!(edge_only[0].eligible);

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn cleanup_separates_uncertain_residues_as_non_eligible() {
        let root = unique_temp("residues");
        let local = root.join("Local");
        let inv = root.join("Inv");
        fs::create_dir_all(local.join("MeuAppAntigo")).unwrap();
        fs::write(
            local.join("MeuAppAntigo").join("cache.bin"),
            vec![1u8; 2048],
        )
        .unwrap();
        fs::create_dir_all(&inv).unwrap();
        fs::write(
            inv.join("inventory-previous.json"),
            r#"{"app:1":"MeuAppAntigo"}"#,
        )
        .unwrap();
        fs::write(inv.join("inventory.json"), r#"{}"#).unwrap();

        let (items, stored) = build_preview(
            None,
            Some(&local),
            None,
            Some(&inv),
            true,
            true,
            SystemTime::now(),
        );
        assert_eq!(items.len(), 1);
        assert!(!items[0].eligible);
        assert!(items[0].uncertain);
        assert!(!stored[&items[0].id].eligible);

        fs::remove_dir_all(root).unwrap();
    }
}
