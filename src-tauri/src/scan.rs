use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashSet},
    ffi::OsString,
    fs::{self, File, OpenOptions, ReadDir},
    io,
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::Path,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
};
use windows_sys::Win32::Storage::FileSystem::*;

pub(crate) struct Report {
    pub entries: Vec<Entry>,
    pub allocated: u64,
    pub logical: u64,
    pub skipped: u64,
    pub duplicates: u64,
    pub largest: Vec<usize>,
}
pub(crate) struct Entry {
    pub parent: Option<usize>,
    pub name: OsString,
    pub folder: bool,
    pub allocated: u64,
    pub logical: u64,
    pub children: Vec<usize>,
    pub identity: (u64, u64),
}

const EXCLUDED: u32 = FILE_ATTRIBUTE_REPARSE_POINT
    | FILE_ATTRIBUTE_OFFLINE
    | FILE_ATTRIBUTE_RECALL_ON_OPEN
    | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;

pub(crate) fn inspect(path: &Path) -> io::Result<(File, Entry)> {
    let file = OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .custom_flags(
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL,
        )
        .open(path)?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // O handle permanece válido e a estrutura recebe os metadados da mesma abertura.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err(io::Error::last_os_error());
    }
    if info.dwFileAttributes & EXCLUDED != 0 {
        return Err(io::Error::other("Item não local ou redirecionado."));
    }
    let folder = info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0;
    let mut size = FILE_STANDARD_INFO::default();
    if !folder
        && unsafe {
            GetFileInformationByHandleEx(
                file.as_raw_handle(),
                FileStandardInfo,
                (&mut size as *mut FILE_STANDARD_INFO).cast(),
                std::mem::size_of_val(&size) as u32,
            )
        } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok((
        file,
        Entry {
            name: path.file_name().unwrap_or_default().to_owned(),
            parent: None,
            folder,
            logical: size.EndOfFile as u64,
            allocated: size.AllocationSize as u64,
            identity: (
                info.dwVolumeSerialNumber.into(),
                (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
            ),
            children: Vec::new(),
        },
    ))
}

pub(crate) fn identity(path: &Path) -> io::Result<(u64, u64)> {
    Ok(inspect(path)?.1.identity)
}

pub(crate) fn guard_folder(path: &Path) -> io::Result<File> {
    let (file, entry) = inspect(path)?;
    if !entry.folder {
        return Err(io::Error::other("Pasta inválida."));
    }
    Ok(file)
}

struct Frame {
    index: usize,
    iter: ReadDir,
    // Sem FILE_SHARE_DELETE, os ancestrais não podem ser renomeados durante a descida.
    _guard: File,
}

#[derive(Default)]
pub(crate) struct Progress {
    pub items: AtomicU64,
    pub allocated: AtomicU64,
}

pub(crate) fn scan(
    root: &Path,
    cancel: &AtomicBool,
    progress: &Progress,
) -> Result<Report, String> {
    let check = || {
        if cancel.load(Ordering::Relaxed) {
            Err("Análise cancelada.".to_owned())
        } else {
            Ok(())
        }
    };
    check()?;
    let (guard, entry) = inspect(root).map_err(|_| "Não foi possível validar a raiz.")?;
    if !entry.folder {
        return Err("A raiz não é uma pasta.".into());
    }
    let serial = entry.identity.0;
    let mut seen = HashSet::from([entry.identity]);
    let mut entries = vec![entry];
    let mut stack = vec![Frame {
        index: 0,
        iter: fs::read_dir(root).map_err(|_| "Não foi possível ler a raiz.")?,
        _guard: guard,
    }];
    let mut skipped = 0;
    let mut duplicates = 0;
    let mut top = BinaryHeap::new();
    while let Some(frame) = stack.last_mut() {
        check()?;
        let parent = frame.index;
        let Some(item) = frame.iter.next() else {
            stack.pop();
            let mut children = std::mem::take(&mut entries[parent].children);
            children.sort_unstable_by_key(|&i| (Reverse(entries[i].allocated), i));
            entries[parent].children = children;
            if let Some(up) = entries[parent].parent {
                entries[up].allocated += entries[parent].allocated;
                entries[up].logical += entries[parent].logical;
            }
            continue;
        };
        progress.items.fetch_add(1, Ordering::Relaxed);
        let Ok(item) = item else {
            skipped += 1;
            continue;
        };
        if !item
            .metadata()
            .is_ok_and(|m| m.file_attributes() & EXCLUDED == 0)
        {
            skipped += 1;
            continue;
        }
        let path = item.path();
        let Ok((guard, mut entry)) = inspect(&path) else {
            skipped += 1;
            continue;
        };
        if entry.identity.0 != serial {
            skipped += 1;
            continue;
        }
        if !seen.insert(entry.identity) {
            duplicates += 1;
            continue;
        }
        let index = entries.len();
        entry.parent = Some(parent);
        if entry.folder {
            match fs::read_dir(path) {
                Ok(iter) => stack.push(Frame {
                    index,
                    iter,
                    _guard: guard,
                }),
                Err(_) => {
                    skipped += 1;
                    continue;
                }
            }
        } else {
            entries[parent].allocated += entry.allocated;
            progress
                .allocated
                .fetch_add(entry.allocated, Ordering::Relaxed);
            entries[parent].logical += entry.logical;
            top.push(Reverse((entry.allocated, index)));
            if top.len() > 50 {
                top.pop();
            }
        }
        entries[parent].children.push(index);
        entries.push(entry);
    }
    check()?;
    Ok(Report {
        allocated: entries[0].allocated,
        logical: entries[0].logical,
        entries,
        skipped,
        duplicates,
        largest: top
            .into_sorted_vec()
            .into_iter()
            .map(|Reverse((_, i))| i)
            .collect(),
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, process::Command, time::SystemTime};

    fn temp_root() -> std::path::PathBuf {
        let stamp = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("scan-{stamp}-{:?}", std::thread::current().id()));
        fs::create_dir(&root).unwrap();
        root
    }

    #[test]
    fn scan_largest_and_folder_totals() {
        let root = temp_root();
        let dir = root.join("dados");
        fs::create_dir(&dir).unwrap();
        for i in 1..=53 {
            fs::write(dir.join(i.to_string()), vec![1; 4096 * i]).unwrap();
        }
        fs::write(root.join("vazio"), []).unwrap();
        let progress = Progress::default();
        let report = scan(&root, &AtomicBool::new(false), &progress).unwrap();
        assert_eq!(progress.items.load(Ordering::Relaxed), 55);
        assert_eq!(progress.allocated.load(Ordering::Relaxed), report.allocated);
        assert_eq!(report.logical, 4096 * 53 * 54 / 2);
        let entries = &report.entries;
        let folder = &entries[entries[0].children[0]];
        assert_eq!(folder.name, "dados");
        assert_eq!(folder.children.len(), 53);
        assert_eq!(folder.logical, report.logical);
        assert_eq!(folder.allocated, report.allocated);
        let sizes = |indices: &[usize]| {
            indices
                .iter()
                .map(|&i| entries[i].allocated)
                .collect::<Vec<_>>()
        };
        let children = sizes(&folder.children);
        assert!(children.windows(2).all(|w| w[0] >= w[1]));
        assert_eq!(children.iter().sum::<u64>(), report.allocated);
        assert_eq!(sizes(&report.largest), children[..50]);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn scan_links_and_junction() {
        let root = temp_root();
        let dir = root.join("pasta");
        fs::create_dir(&dir).unwrap();
        let file = dir.join("dados");
        fs::write(&file, [1u8; 16384]).unwrap();
        let progress = Progress::default();
        let run = || scan(&root, &AtomicBool::new(false), &Progress::default()).unwrap();
        let single_file_allocated = run().allocated;
        assert!(single_file_allocated > 0);
        fs::hard_link(&file, root.join("link1")).unwrap();
        fs::hard_link(&file, dir.join("link2")).unwrap();
        assert!(Command::new("cmd.exe")
            .current_dir(&dir)
            .args(["/d", "/c", "mklink", "/J", "loop", ".."])
            .status()
            .unwrap()
            .success());
        let report = run();
        assert_eq!(report.allocated, single_file_allocated);
        assert_eq!(report.logical, 16384);
        assert_eq!(report.duplicates, 2);
        assert_eq!(report.skipped, 1);
        assert_eq!(report.largest.len(), 1);
        assert_eq!(
            report.entries[report.largest[0]].identity,
            identity(&file).unwrap()
        );
        assert!(identity(&dir.join("loop")).is_err());
        assert!(scan(&root, &AtomicBool::new(true), &progress).is_err());
        fs::remove_dir(dir.join("loop")).unwrap();
        fs::remove_dir_all(root).unwrap();
    }
}
