use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::windows::{ffi::OsStrExt, fs::MetadataExt},
    path::{Component, Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::{Manager, State};
use windows_sys::Win32::{
    Foundation::INVALID_HANDLE_VALUE,
    Storage::FileSystem::{
        FindClose, FindFirstStreamW, FindNextStreamW, FindStreamInfoStandard,
        FILE_ATTRIBUTE_ENCRYPTED, FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS,
        FILE_ATTRIBUTE_RECALL_ON_OPEN, FILE_ATTRIBUTE_REPARSE_POINT, WIN32_FIND_STREAM_DATA,
    },
};

const BLOCKED_ATTRS: u32 = FILE_ATTRIBUTE_REPARSE_POINT
    | FILE_ATTRIBUTE_OFFLINE
    | FILE_ATTRIBUTE_RECALL_ON_OPEN
    | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS
    | FILE_ATTRIBUTE_ENCRYPTED;

const K256: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

struct Sha256 {
    state: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_len: u64,
}

impl Sha256 {
    fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            buf: [0; 64],
            buf_len: 0,
            total_len: 0,
        }
    }

    fn compress(state: &mut [u32; 8], block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K256[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
        state[4] = state[4].wrapping_add(e);
        state[5] = state[5].wrapping_add(f);
        state[6] = state[6].wrapping_add(g);
        state[7] = state[7].wrapping_add(h);
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total_len = self.total_len.wrapping_add(data.len() as u64);
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                Self::compress(&mut self.state, &block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            Self::compress(&mut self.state, &block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    fn finalize_hex(mut self) -> String {
        let bit_len = self.total_len.wrapping_mul(8);
        self.update(&[0x80]);
        if self.buf_len > 56 {
            let pad = [0u8; 64];
            let need = 64 - self.buf_len;
            self.update(&pad[..need]);
        }
        let pad = [0u8; 56];
        let need = 56 - self.buf_len;
        if need > 0 {
            self.update(&pad[..need]);
        }
        self.update(&bit_len.to_be_bytes());
        let mut out = String::with_capacity(64);
        for word in self.state {
            use std::fmt::Write;
            let _ = write!(&mut out, "{word:08x}");
        }
        out
    }
}

pub(crate) fn sha256_file(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let read = file.read(&mut buf)?;
        if read == 0 {
            break;
        }
        hasher.update(&buf[..read]);
    }
    Ok(hasher.finalize_hex())
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ManifestFile {
    pub relative_path: String,
    pub bytes: u64,
    pub modified_secs: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Manifest {
    pub id: String,
    pub source: String,
    pub target: String,
    pub backup: String,
    pub stage: String,
    pub total_bytes: u64,
    pub file_count: usize,
    pub created_secs: u64,
    pub warnings: Vec<String>,
    pub files: Vec<ManifestFile>,
}

#[derive(Default)]
pub(crate) struct TransferState {
    next_id: AtomicU64,
    pub selections: Mutex<HashMap<String, PathBuf>>,
    pub manifests: Mutex<HashMap<String, Manifest>>,
}

fn normalize_lower(path: &Path) -> String {
    let s = path.to_string_lossy().replace('/', "\\");
    let trimmed = s.trim_end_matches('\\');
    trimmed.to_ascii_lowercase()
}

fn paths_overlap(a: &Path, b: &Path) -> bool {
    let la = normalize_lower(a);
    let lb = normalize_lower(b);
    if la == lb {
        return true;
    }
    let a_prefix = format!("{la}\\");
    let b_prefix = format!("{lb}\\");
    la.starts_with(&b_prefix) || lb.starts_with(&a_prefix)
}

pub(crate) fn check_non_overlapping(
    source: &Path,
    target: &Path,
    backup: &Path,
) -> Result<(), String> {
    if paths_overlap(source, target) {
        return Err("Origem e destino não podem se sobrepor.".into());
    }
    if paths_overlap(source, backup) {
        return Err("Origem e pasta de backup não podem se sobrepor.".into());
    }
    if paths_overlap(target, backup) {
        return Err("Destino e pasta de backup não podem se sobrepor.".into());
    }
    Ok(())
}

fn is_managed_program_path(path: &Path) -> bool {
    let lower = normalize_lower(path);
    for needle in [
        "\\program files",
        "\\program files (x86)",
        "\\windows\\",
        "\\windowsapps",
        "\\steamlibrary",
        "\\steamapps",
    ] {
        if lower.contains(needle) || lower.ends_with("\\windows") {
            return true;
        }
    }
    false
}

fn has_alternate_data_stream(path: &Path) -> bool {
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    // Consulta apenas nomes de fluxos do arquivo local; o handle é fechado sempre.
    unsafe {
        let mut data: WIN32_FIND_STREAM_DATA = std::mem::zeroed();
        let handle = FindFirstStreamW(
            wide.as_ptr(),
            FindStreamInfoStandard,
            (&mut data as *mut WIN32_FIND_STREAM_DATA).cast(),
            0,
        );
        if handle == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut has_extra = false;
        loop {
            let len = data
                .cStreamName
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(data.cStreamName.len());
            let name = String::from_utf16_lossy(&data.cStreamName[..len]);
            if !name.eq_ignore_ascii_case("::$DATA") {
                has_extra = true;
                break;
            }
            if FindNextStreamW(handle, (&mut data as *mut WIN32_FIND_STREAM_DATA).cast()) == 0 {
                break;
            }
        }
        FindClose(handle);
        has_extra
    }
}

fn validate_local_folder(path: &Path) -> Result<(), String> {
    let raw = path.to_string_lossy();
    if raw.starts_with("\\\\") {
        return Err("Caminhos de rede (UNC) não são suportados.".into());
    }
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err("Caminho relativo com '..' não é permitido.".into());
    }
    let meta =
        fs::symlink_metadata(path).map_err(|_| format!("Pasta inacessível: {}", path.display()))?;
    if !meta.is_dir() {
        return Err(format!("O caminho não é uma pasta: {}", path.display()));
    }
    if (meta.file_attributes() & BLOCKED_ATTRS) != 0 {
        return Err(format!(
            "Pasta bloqueada (link, placeholder ou criptografada): {}",
            path.display()
        ));
    }
    Ok(())
}

fn drive_letter(path: &Path) -> Option<char> {
    let s = path.to_string_lossy();
    let bytes = s.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' {
        Some((bytes[0] as char).to_ascii_uppercase())
    } else {
        None
    }
}

fn collect_source_files(
    root: &Path,
    current: &Path,
    out: &mut Vec<(PathBuf, u64, u64)>,
) -> Result<(), String> {
    let entries = fs::read_dir(current)
        .map_err(|_| format!("Não foi possível ler a pasta: {}", current.display()))?;
    for entry in entries {
        let entry = entry.map_err(|_| "Falha ao enumerar arquivos de origem.".to_owned())?;
        let path = entry.path();
        let meta = fs::symlink_metadata(&path)
            .map_err(|_| format!("Falha ao consultar metadados: {}", path.display()))?;
        let attrs = meta.file_attributes();
        if (attrs & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
            return Err(format!(
                "Transferência bloqueada: link ou junção detectada em {}.",
                path.display()
            ));
        }
        if (attrs
            & (FILE_ATTRIBUTE_OFFLINE
                | FILE_ATTRIBUTE_RECALL_ON_OPEN
                | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS))
            != 0
        {
            return Err(format!(
                "Transferência bloqueada: arquivo de nuvem não local em {}.",
                path.display()
            ));
        }
        if (attrs & FILE_ATTRIBUTE_ENCRYPTED) != 0 {
            return Err(format!(
                "Transferência bloqueada: arquivo criptografado (EFS) em {}.",
                path.display()
            ));
        }
        if meta.is_dir() {
            collect_source_files(root, &path, out)?;
        } else if meta.is_file() {
            if has_alternate_data_stream(&path) {
                return Err(format!(
                    "Transferência bloqueada: fluxo alternativo (ADS) detectado em {}.",
                    path.display()
                ));
            }
            let rel = path
                .strip_prefix(root)
                .map_err(|_| "Falha ao calcular caminho relativo.".to_owned())?
                .to_path_buf();
            let modified_secs = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs());
            out.push((rel, meta.len(), modified_secs));
        }
    }
    Ok(())
}

pub(crate) fn copy_no_overwrite(src: &Path, dst: &Path) -> io::Result<()> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut reader = File::open(src)?;
    let mut writer = OpenOptions::new().write(true).create_new(true).open(dst)?;
    io::copy(&mut reader, &mut writer)?;
    writer.flush()
}

pub(crate) fn persist_manifest(manifest: &Manifest, dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|_| "Não foi possível preparar o diário local.".to_owned())?;
    let file = dir.join(format!("{}.json", manifest.id));
    let data = serde_json::to_vec_pretty(manifest)
        .map_err(|_| "Falha ao serializar manifesto.".to_owned())?;
    fs::write(&file, data).map_err(|_| "Falha ao persistir manifesto.".to_owned())
}

pub(crate) fn load_persisted_manifests(dir: &Path) -> Vec<Manifest> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                return None;
            }
            let data = fs::read(path).ok()?;
            serde_json::from_slice(&data).ok()
        })
        .collect()
}

pub(crate) fn prepare_transfer_with_space(
    journal_id: String,
    source: &Path,
    target: &Path,
    backup: &Path,
    target_free: Option<u64>,
    backup_free: Option<u64>,
    manifest_dir: Option<&Path>,
) -> Result<Manifest, String> {
    check_non_overlapping(source, target, backup)?;
    validate_local_folder(source)?;
    validate_local_folder(target)?;
    validate_local_folder(backup)?;
    if is_managed_program_path(source) {
        return Err(
            "Pastas gerenciadas pelo Windows, instaladores ou launchers não podem ser transferidas por este fluxo."
                .into(),
        );
    }

    let mut items = Vec::new();
    collect_source_files(source, source, &mut items)?;
    if items.is_empty() {
        return Err("A pasta de origem não contém arquivos comuns para transferir.".into());
    }

    let total_bytes = items
        .iter()
        .fold(0u64, |acc, (_, b, _)| acc.saturating_add(*b));
    if let Some(free) = backup_free {
        if free < total_bytes {
            return Err("Espaço insuficiente no volume de backup.".into());
        }
    }
    if let Some(free) = target_free {
        if free < total_bytes {
            return Err("Espaço insuficiente no volume de destino.".into());
        }
    }

    // Nunca sobrescrever arquivos já existentes no destino.
    for (rel, _, _) in &items {
        if target.join(rel).exists() {
            return Err(format!(
                "Conflito no destino: já existe {}.",
                target.join(rel).display()
            ));
        }
    }

    let mut warnings = Vec::new();
    if drive_letter(source).is_some() && drive_letter(source) == drive_letter(backup) {
        warnings.push(
            "Origem e backup estão na mesma unidade física/letra. Recomenda-se usar outro dispositivo.".into(),
        );
    }
    warnings.push(
        "Os arquivos publicados no destino herdarão as permissões da pasta de destino.".into(),
    );

    let backup_root = backup.join(&journal_id);
    fs::create_dir_all(&backup_root)
        .map_err(|_| "Não foi possível criar a pasta do backup verificado.".to_owned())?;

    let mut manifest_files = Vec::with_capacity(items.len());
    for (rel, bytes, modified_secs) in items {
        let src_path = source.join(&rel);
        let bkp_path = backup_root.join(&rel);
        let src_hash = sha256_file(&src_path)
            .map_err(|_| format!("Falha ao calcular SHA-256 de {}.", src_path.display()))?;
        copy_no_overwrite(&src_path, &bkp_path)
            .map_err(|_| format!("Falha ao copiar para o backup: {}.", bkp_path.display()))?;
        // Reler integralmente o backup para confirmar integridade byte a byte.
        let bkp_hash = sha256_file(&bkp_path)
            .map_err(|_| format!("Falha ao verificar backup: {}.", bkp_path.display()))?;
        if src_hash != bkp_hash {
            return Err(format!(
                "Divergência de integridade no backup para {}.",
                rel.display()
            ));
        }
        manifest_files.push(ManifestFile {
            relative_path: rel.to_string_lossy().into_owned(),
            bytes,
            modified_secs,
            sha256: src_hash,
        });
    }

    let created_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let manifest = Manifest {
        id: journal_id,
        source: source.to_string_lossy().into_owned(),
        target: target.to_string_lossy().into_owned(),
        backup: backup_root.to_string_lossy().into_owned(),
        stage: "backup_verified".into(),
        total_bytes,
        file_count: manifest_files.len(),
        created_secs,
        warnings,
        files: manifest_files,
    };

    if let Some(dir) = manifest_dir {
        persist_manifest(&manifest, dir)?;
    }

    Ok(manifest)
}

#[tauri::command]
pub(crate) fn register_transfer_path(
    path: String,
    state: State<'_, TransferState>,
) -> Result<String, String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("Informe um caminho local válido.".into());
    }
    let pb = PathBuf::from(trimmed);
    validate_local_folder(&pb)?;
    let id = format!("sel-{}", state.next_id.fetch_add(1, Ordering::Relaxed) + 1);
    state
        .selections
        .lock()
        .map_err(|_| "Não foi possível registrar a seleção.".to_owned())?
        .insert(id.clone(), pb);
    Ok(id)
}

#[tauri::command]
pub(crate) async fn prepare_transfer(
    selection_id: String,
    target_id: String,
    backup_id: String,
    app: tauri::AppHandle,
) -> Result<String, String> {
    let (source, target, backup, journal_id) = {
        let state = app.state::<TransferState>();
        let selections = state
            .selections
            .lock()
            .map_err(|_| "Não foi possível consultar seleções.".to_owned())?;
        let source = selections
            .get(&selection_id)
            .cloned()
            .ok_or("Seleção de origem inválida.")?;
        let target = selections
            .get(&target_id)
            .cloned()
            .ok_or("Seleção de destino inválida.")?;
        let backup = selections
            .get(&backup_id)
            .cloned()
            .ok_or("Seleção de backup inválida.")?;
        let seq = state.next_id.fetch_add(1, Ordering::Relaxed) + 1;
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        (source, target, backup, format!("tr-{ts}-{seq}"))
    };
    let manifest_dir = app
        .path()
        .app_local_data_dir()
        .ok()
        .map(|d| d.join("transfers"));
    let manifest = tauri::async_runtime::spawn_blocking(move || {
        prepare_transfer_with_space(
            journal_id,
            &source,
            &target,
            &backup,
            None,
            None,
            manifest_dir.as_deref(),
        )
    })
    .await
    .map_err(|_| "A preparação do backup foi interrompida.".to_owned())??;

    let id = manifest.id.clone();
    let state = app.state::<TransferState>();
    state
        .manifests
        .lock()
        .map_err(|_| "Não foi possível atualizar o diário local.".to_owned())?
        .insert(id.clone(), manifest);
    Ok(id)
}

#[tauri::command]
pub(crate) fn list_transfers(app: tauri::AppHandle) -> Result<Vec<Manifest>, String> {
    let state = app.state::<TransferState>();
    let mut map = state
        .manifests
        .lock()
        .map_err(|_| "Não foi possível listar transferências.".to_owned())?;
    if let Ok(dir) = app.path().app_local_data_dir() {
        for manifest in load_persisted_manifests(&dir.join("transfers")) {
            map.entry(manifest.id.clone()).or_insert(manifest);
        }
    }
    let mut items: Vec<Manifest> = map.values().cloned().collect();
    items.sort_by(|a, b| b.created_secs.cmp(&a.created_secs));
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_dir(label: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "drives-backup-{label}-{}-{}",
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
    fn sha256_matches_nist_vector() {
        let mut h = Sha256::new();
        h.update(b"abc");
        assert_eq!(
            h.finalize_hex(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn backup_rejects_nested_destination() {
        let source = Path::new("C:\\Source");
        let nested = Path::new("C:\\Source\\Sub");
        let backup = Path::new("D:\\Backup");
        assert!(check_non_overlapping(source, nested, backup).is_err());
        assert!(check_non_overlapping(source, backup, nested).is_err());
        assert!(check_non_overlapping(source, Path::new("D:\\Dest"), Path::new("E:\\Bkp")).is_ok());
    }

    #[test]
    fn backup_blocks_existing_destination_and_insufficient_space() {
        let root = unique_dir("conflicts");
        let src = root.join("src");
        let dst = root.join("dst");
        let bkp = root.join("bkp");
        fs::create_dir_all(&src).unwrap();
        fs::create_dir_all(&dst).unwrap();
        fs::create_dir_all(&bkp).unwrap();
        fs::write(src.join("doc.txt"), b"hello world").unwrap();

        // Espaço insuficiente no backup.
        assert!(prepare_transfer_with_space(
            "j1".into(),
            &src,
            &dst,
            &bkp,
            Some(100),
            Some(2),
            None
        )
        .is_err());
        // Conflito no destino.
        fs::write(dst.join("doc.txt"), b"existing").unwrap();
        assert!(
            prepare_transfer_with_space("j2".into(), &src, &dst, &bkp, None, None, None).is_err()
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn backup_blocks_managed_program_paths_and_ads() {
        assert!(is_managed_program_path(Path::new("C:\\Program Files\\App")));
        assert!(is_managed_program_path(Path::new(
            "D:\\SteamLibrary\\steamapps"
        )));
        assert!(!is_managed_program_path(Path::new(
            "C:\\Users\\Demo\\Fotos"
        )));

        let root = unique_dir("ads");
        let src = root.join("src");
        let dst = root.join("dst");
        let bkp = root.join("bkp");
        fs::create_dir_all(&src).unwrap();
        fs::create_dir_all(&dst).unwrap();
        fs::create_dir_all(&bkp).unwrap();
        let file = src.join("nota.txt");
        fs::write(&file, b"conteudo").unwrap();
        let ads_path = format!("{}:oculto", file.display());
        if fs::write(&ads_path, b"extra").is_ok() {
            assert!(prepare_transfer_with_space(
                "j-ads".into(),
                &src,
                &dst,
                &bkp,
                None,
                None,
                None
            )
            .is_err());
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn backup_verifies_sha256_and_persists_manifest() {
        let root = unique_dir("verified");
        let src = root.join("src");
        let dst = root.join("dst");
        let bkp = root.join("bkp");
        let journal_dir = root.join("journal");
        fs::create_dir_all(src.join("sub")).unwrap();
        fs::create_dir_all(&dst).unwrap();
        fs::create_dir_all(&bkp).unwrap();
        fs::write(src.join("sub").join("foto.bin"), b"dados-verificados-123").unwrap();

        let manifest = prepare_transfer_with_space(
            "tr-test-1".into(),
            &src,
            &dst,
            &bkp,
            Some(1024),
            Some(1024),
            Some(&journal_dir),
        )
        .unwrap();
        assert_eq!(manifest.stage, "backup_verified");
        assert_eq!(manifest.file_count, 1);
        assert!(journal_dir.join("tr-test-1.json").exists());
        assert_eq!(
            fs::read(bkp.join("tr-test-1").join("sub").join("foto.bin")).unwrap(),
            b"dados-verificados-123"
        );
        fs::remove_dir_all(root).unwrap();
    }
}
