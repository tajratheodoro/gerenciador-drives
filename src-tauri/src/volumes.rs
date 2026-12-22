use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Volume {
    pub(crate) id: String,
    label: String,
    pub(crate) mount: String,
    pub(crate) total: Option<u64>,
    pub(crate) free: Option<u64>,
}

// O Windows retorna uma MULTI_SZ. Uma letra tem prioridade sobre pastas.
// Um único cartão por GUID evita somar o mesmo espaço mais de uma vez.
fn primary_mount(paths: &[u16]) -> Option<String> {
    paths
        .split(|unit| *unit == 0)
        .take_while(|path| !path.is_empty())
        .min_by_key(|path| (path.len(), *path))
        .map(String::from_utf16_lossy)
}

fn volume(id: String, mount: String, label: String, space: Option<(u64, u64)>) -> Volume {
    let (total, free) = space.filter(|(total, free)| free <= total).unzip();
    Volume {
        id,
        label: if label.trim().is_empty() {
            "Sem rótulo".into()
        } else {
            label
        },
        mount,
        total,
        free,
    }
}

#[cfg(not(windows))]
pub fn list_volumes() -> Result<Vec<Volume>, String> {
    Err("A consulta de volumes requer o Windows.".into())
}

#[cfg(windows)]
pub use windows::list_volumes;

#[cfg(windows)]
mod windows {
    use super::*;
    use std::ptr::null_mut;
    use windows_sys::Win32::{
        Foundation::{
            GetLastError, ERROR_MORE_DATA, ERROR_NO_MORE_FILES, HANDLE, INVALID_HANDLE_VALUE,
        },
        Storage::FileSystem::{
            FindFirstVolumeW, FindNextVolumeW, FindVolumeClose, GetDiskFreeSpaceExW,
            GetVolumeInformationW, GetVolumePathNamesForVolumeNameW,
        },
        System::Diagnostics::Debug::{
            GetThreadErrorMode, SetThreadErrorMode, SEM_FAILCRITICALERRORS,
        },
    };

    struct VolumeSearch(HANDLE);

    impl Drop for VolumeSearch {
        fn drop(&mut self) {
            // O identificador pertence exclusivamente a esta busca.
            unsafe {
                FindVolumeClose(self.0);
            }
        }
    }

    struct ErrorMode(u32);

    impl Drop for ErrorMode {
        fn drop(&mut self) {
            // A thread pode ser reutilizada pelo executor.
            unsafe {
                SetThreadErrorMode(self.0, null_mut());
            }
        }
    }

    fn mount_point(name: &[u16]) -> Result<Option<String>, ()> {
        let mut paths = vec![0u16; 512];
        let mut needed = 0;
        loop {
            // name é o GUID terminado em NUL fornecido por Find*VolumeW.
            let ok = unsafe {
                GetVolumePathNamesForVolumeNameW(
                    name.as_ptr(),
                    paths.as_mut_ptr(),
                    paths.len() as u32,
                    &mut needed,
                )
            };
            if ok != 0 {
                return Ok(primary_mount(&paths));
            }
            if unsafe { GetLastError() } != ERROR_MORE_DATA || needed as usize <= paths.len() {
                return Err(());
            }
            paths.resize(needed as usize, 0);
        }
    }

    fn read_volume(name: &[u16]) -> Option<Volume> {
        let id = String::from_utf16_lossy(name.split(|unit| *unit == 0).next()?);
        let mount = match mount_point(name) {
            Ok(mount) => mount?, // Ignorar partições sem montagem visível.
            Err(()) => return Some(volume(id, "Indisponível".into(), String::new(), None)),
        };
        let mut label = [0u16; 261];
        let (mut total, mut free) = (0, 0);
        // Consultar pelo GUID evita misturar dados se a letra for reatribuída.
        // Os buffers vivem até o fim das chamadas síncronas. O espaço considera
        // as cotas do usuário, tanto para a capacidade quanto para o disponível.
        let label_ok = unsafe {
            GetVolumeInformationW(
                name.as_ptr(),
                label.as_mut_ptr(),
                label.len() as u32,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
                0,
            )
        };
        let label = if label_ok != 0 {
            String::from_utf16_lossy(label.split(|unit| *unit == 0).next()?)
        } else {
            String::new()
        };
        let ok = unsafe { GetDiskFreeSpaceExW(name.as_ptr(), &mut free, &mut total, null_mut()) };
        Some(volume(id, mount, label, (ok != 0).then_some((total, free))))
    }

    pub fn list_volumes() -> Result<Vec<Volume>, String> {
        // Evitar diálogos de mídia ausente sem alterar outras threads.
        let mode = unsafe { GetThreadErrorMode() };
        if unsafe { SetThreadErrorMode(mode | SEM_FAILCRITICALERRORS, null_mut()) } == 0 {
            return Err("Não foi possível preparar a consulta de volumes.".into());
        }
        let _restore = ErrorMode(mode);
        let mut name = [0u16; 261];
        let handle = unsafe { FindFirstVolumeW(name.as_mut_ptr(), name.len() as u32) };
        if handle == INVALID_HANDLE_VALUE {
            return if unsafe { GetLastError() } == ERROR_NO_MORE_FILES {
                Ok(Vec::new())
            } else {
                Err("Não foi possível consultar os volumes do Windows.".into())
            };
        }
        let search = VolumeSearch(handle);
        let mut volumes = Vec::new();
        loop {
            if let Some(item) = read_volume(&name) {
                volumes.push(item);
            }
            if unsafe { FindNextVolumeW(search.0, name.as_mut_ptr(), name.len() as u32) } == 0 {
                if unsafe { GetLastError() } != ERROR_NO_MORE_FILES {
                    return Err("A lista de volumes ficou incompleta. Tente novamente.".into());
                }
                break;
            }
        }
        volumes.sort_by(|a, b| a.mount.cmp(&b.mount));
        Ok(volumes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn enumerates_real_windows_volumes_without_duplicate_ids() {
        let volumes = list_volumes().expect("Falha ao enumerar volumes");
        let mut ids = std::collections::HashSet::new();
        assert!(volumes.iter().all(|v| ids.insert(&v.id)));
        assert!(volumes.iter().any(|v| v.total.is_some_and(|n| n > 0)));
    }

    #[test]
    fn selects_one_mount_and_handles_folder_only_volumes() {
        let mount = |paths: &str| primary_mount(&paths.encode_utf16().collect::<Vec<_>>());
        assert_eq!(mount("C:\\Dados\\\0D:\\\0\0").as_deref(), Some("D:\\"));
        assert_eq!(mount("C:\\Vídeos\\\0\0").as_deref(), Some("C:\\Vídeos\\"));
        assert_eq!(mount("\0\0"), None);
    }

    #[test]
    fn distinguishes_full_empty_and_unavailable_with_duplicate_labels() {
        let make = |id: &str, space| volume(id.into(), "D:\\".into(), "Dados".into(), space);
        let full = make("a", Some((1 << 40, 0)));
        let unavailable = make("b", None);
        assert_ne!(full.id, unavailable.id);
        assert_eq!((full.total, full.free), (Some(1 << 40), Some(0)));
        assert_eq!((unavailable.total, unavailable.free), (None, None));
        assert_eq!(make("c", Some((0, 0))).total, Some(0));
        assert_eq!(make("d", Some((1, 2))).free, None);
    }
}
