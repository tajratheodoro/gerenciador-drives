use crate::apps::{AppEntry, InventoryLock};
use serde::Serialize;
use std::os::windows::ffi::OsStrExt;
use tauri::State;

const PROTECTED_PREFIXES: &[&str] = &[
    "appx:microsoft.windowsstore",
    "appx:microsoft.windows.",
    "appx:microsoft.desktopappinstaller",
    "appx:microsoft.ui.",
    "appx:microsoft.vclibs",
    "appx:microsoft.net.",
    "appx:windows.",
    "appx:microsoftwindows.",
    "appx:microsoft.aad.",
    "appx:microsoft.lockapp",
    "appx:microsoft.ecapp",
    "appx:microsoft.creddialoghost",
    "appx:microsoft.win32webviewhost",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LaunchStatus {
    pub launched: bool,
    pub mode: &'static str,
    pub message: String,
}

impl LaunchStatus {
    fn steam(name: &str) -> Self {
        Self {
            launched: true,
            mode: "steam",
            message: format!(
                "Solicitação iniciada no Steam para {name}. Atualize o inventário após concluir a desinstalação."
            ),
        }
    }

    fn settings(name: &str) -> Self {
        Self {
            launched: true,
            mode: "settings",
            message: format!(
                "Configurações do Windows abertas para remover {name} com segurança. Atualize o inventário após concluir."
            ),
        }
    }
}

pub(crate) fn is_protected(id: &str) -> bool {
    let lower = id.trim().to_ascii_lowercase();
    PROTECTED_PREFIXES
        .iter()
        .any(|prefix| lower.starts_with(prefix))
}

fn official_target(entry: &AppEntry) -> Result<(&'static str, String), String> {
    let id = entry.id.trim().to_ascii_lowercase();
    if is_protected(&id) {
        return Err(
            "Este pacote é um componente protegido do Windows e não pode ser removido por aqui."
                .into(),
        );
    }
    if let Some(appid) = id.strip_prefix("steam:") {
        if !appid.is_empty() && appid.bytes().all(|b| b.is_ascii_digit()) {
            return Ok(("steam", format!("steam://uninstall/{appid}")));
        }
        return Err("Identificador Steam inválido.".into());
    }
    if id.starts_with("reg:") || id.starts_with("appx:") {
        return Ok(("settings", "ms-settings:appsfeatures".into()));
    }
    Err("Origem de instalação não suportada para desinstalação direta.".into())
}

fn uninstall_with(
    app_id: &str,
    entries: &[AppEntry],
    mut open_uri: impl FnMut(&str) -> Result<(), String>,
) -> Result<LaunchStatus, String> {
    let normalized = app_id.trim().to_ascii_lowercase();
    if normalized.is_empty() {
        return Err("Identificador de aplicativo inválido.".into());
    }
    if is_protected(&normalized) {
        return Err(
            "Este pacote é um componente protegido do Windows e não pode ser removido por aqui."
                .into(),
        );
    }
    let entry = entries
        .iter()
        .find(|item| item.id.eq_ignore_ascii_case(&normalized))
        .ok_or("Aplicativo não encontrado no inventário atual. Atualize a lista.")?;
    let (mode, uri) = official_target(entry)?;
    open_uri(&uri)?;
    Ok(if mode == "steam" {
        LaunchStatus::steam(&entry.name)
    } else {
        LaunchStatus::settings(&entry.name)
    })
}

// Abre apenas URI oficial validado (steam://uninstall/<id> ou ms-settings:appsfeatures).
// Nenhum comando de shell ou UninstallString arbitrário é interpretado.
fn open_official_uri(uri: &str) -> Result<(), String> {
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};

    let wide_uri: Vec<u16> = std::ffi::OsStr::new(uri)
        .encode_wide()
        .chain(Some(0))
        .collect();
    let op: Vec<u16> = std::ffi::OsStr::new("open")
        .encode_wide()
        .chain(Some(0))
        .collect();
    let code = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            wide_uri.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    } as isize;
    if code > 32 {
        Ok(())
    } else {
        Err("Não foi possível abrir o fluxo oficial de desinstalação.".into())
    }
}

#[tauri::command]
pub(crate) async fn uninstall(
    app_id: String,
    state: State<'_, InventoryLock>,
) -> Result<LaunchStatus, String> {
    let entries = state
        .entries
        .lock()
        .map_err(|_| "Não foi possível consultar o inventário atual.".to_owned())?
        .clone();
    tauri::async_runtime::spawn_blocking(move || {
        uninstall_with(&app_id, &entries, open_official_uri)
    })
    .await
    .map_err(|_| "A solicitação de desinstalação foi interrompida.".to_owned())?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_entry(id: &str, name: &str, source: &str) -> AppEntry {
        let mut entry = AppEntry::default();
        entry.id = id.into();
        entry.name = name.into();
        entry.source = source.into();
        entry
    }

    #[test]
    fn uninstall_blocks_protected_package() {
        let protected_id = "appx:Microsoft.WindowsStore_8wekyb3d8bbwe";
        let entries = vec![sample_entry(protected_id, "Microsoft Store", "AppX")];
        assert!(uninstall_with(protected_id, &entries, |_| Ok(())).is_err());
    }

    #[test]
    fn uninstall_rejects_unknown_and_invalid_ids() {
        let entries = vec![sample_entry("steam:not-a-number", "Inválido", "Steam")];
        assert!(uninstall_with("", &entries, |_| Ok(())).is_err());
        assert!(uninstall_with("reg:HKLM:missing", &entries, |_| Ok(())).is_err());
        assert!(uninstall_with("steam:not-a-number", &entries, |_| Ok(())).is_err());
    }

    #[test]
    fn uninstall_routes_steam_game_to_official_uri() {
        let entries = vec![sample_entry("steam:42", "Corrida", "Steam")];
        let mut opened = String::new();
        let status = uninstall_with("steam:42", &entries, |uri| {
            opened = uri.to_owned();
            Ok(())
        })
        .unwrap();
        assert_eq!(opened, "steam://uninstall/42");
        assert_eq!(status.mode, "steam");
        assert!(status.launched);
    }

    #[test]
    fn uninstall_routes_registry_and_appx_to_windows_settings() {
        let entries = vec![
            sample_entry("reg:HKLM:Registry64:tool", "Ferramenta", "Registro"),
            sample_entry("appx:Contoso.Notas_8wekyb3d8bbwe", "Notas", "AppX"),
        ];
        for id in [
            "reg:HKLM:Registry64:tool",
            "appx:Contoso.Notas_8wekyb3d8bbwe",
        ] {
            let mut opened = String::new();
            let status = uninstall_with(id, &entries, |uri| {
                opened = uri.to_owned();
                Ok(())
            })
            .unwrap();
            assert_eq!(opened, "ms-settings:appsfeatures");
            assert_eq!(status.mode, "settings");
            assert!(status.launched);
        }
    }
}
