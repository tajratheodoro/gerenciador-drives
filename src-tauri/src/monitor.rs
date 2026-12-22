use crate::volumes;
use serde::Serialize;
use std::{
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::State;

#[derive(Default)]
struct CpuTimes {
    idle: u64,
    kernel: u64,
    user: u64,
}

#[derive(Default)]
pub(crate) struct MonitorState {
    last_cpu: Mutex<Option<CpuTimes>>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DiskSample {
    pub name: String,
    pub active_percent: Option<f64>,
    pub read_bytes_per_sec: Option<u64>,
    pub write_bytes_per_sec: Option<u64>,
    pub temp_c: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Snapshot {
    pub timestamp_ms: u64,
    pub cpu_percent: Option<f64>,
    pub cpu_temp_c: Option<f64>,
    pub ram_used_bytes: Option<u64>,
    pub ram_total_bytes: Option<u64>,
    pub gpu_percent: Option<f64>,
    pub gpu_temp_c: Option<f64>,
    pub disks: Vec<DiskSample>,
}

fn filetime_to_u64(ft: windows_sys::Win32::Foundation::FILETIME) -> u64 {
    (u64::from(ft.dwHighDateTime) << 32) | u64::from(ft.dwLowDateTime)
}

fn compute_cpu_percent(prev: &CpuTimes, curr: &CpuTimes) -> Option<f64> {
    let idle = curr.idle.checked_sub(prev.idle)?;
    let kernel = curr.kernel.checked_sub(prev.kernel)?;
    let user = curr.user.checked_sub(prev.user)?;
    let total = kernel.checked_add(user)?;
    if total == 0 {
        return None;
    }
    let busy = total.saturating_sub(idle);
    let pct = (busy as f64 / total as f64) * 100.0;
    Some(pct.clamp(0.0, 100.0))
}

fn read_cpu_times() -> Option<CpuTimes> {
    use windows_sys::Win32::{Foundation::FILETIME, System::Threading::GetSystemTimes};
    let mut idle = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    let ok = unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) };
    if ok == 0 {
        return None;
    }
    Some(CpuTimes {
        idle: filetime_to_u64(idle),
        kernel: filetime_to_u64(kernel),
        user: filetime_to_u64(user),
    })
}

fn read_memory() -> (Option<u64>, Option<u64>) {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut status = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    let ok = unsafe { GlobalMemoryStatusEx(&mut status) };
    if ok == 0 || status.ullTotalPhys == 0 {
        return (None, None);
    }
    let used = status.ullTotalPhys.saturating_sub(status.ullAvailPhys);
    (Some(used), Some(status.ullTotalPhys))
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

#[tauri::command]
pub(crate) async fn sample(state: State<'_, MonitorState>) -> Result<Snapshot, String> {
    let curr_cpu = read_cpu_times();
    let cpu_percent = {
        let mut last = state
            .last_cpu
            .lock()
            .map_err(|_| "Não foi possível atualizar a leitura de CPU.".to_owned())?;
        let pct = match (last.as_ref(), curr_cpu.as_ref()) {
            (Some(prev), Some(curr)) => compute_cpu_percent(prev, curr),
            _ => None,
        };
        if curr_cpu.is_some() {
            *last = curr_cpu;
        }
        pct
    };
    let (ram_used_bytes, ram_total_bytes) = read_memory();
    let disks = volumes::list_volumes()
        .unwrap_or_default()
        .into_iter()
        .map(|v| DiskSample {
            name: v.mount,
            // Contadores de I/O e temperatura não são preenchidos com zero quando ausentes.
            active_percent: None,
            read_bytes_per_sec: None,
            write_bytes_per_sec: None,
            temp_c: None,
        })
        .collect();

    Ok(Snapshot {
        timestamp_ms: now_ms(),
        cpu_percent,
        cpu_temp_c: None,
        ram_used_bytes,
        ram_total_bytes,
        gpu_percent: None,
        gpu_temp_c: None,
        disks,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_delta_computes_percentage_and_handles_zero_total() {
        let prev = CpuTimes {
            idle: 100,
            kernel: 200,
            user: 100,
        };
        let curr = CpuTimes {
            idle: 150,
            kernel: 250,
            user: 150,
        };
        // total = 100, idle = 50 -> busy = 50%
        assert_eq!(compute_cpu_percent(&prev, &curr), Some(50.0));
        assert_eq!(compute_cpu_percent(&curr, &curr), None);
    }

    #[test]
    fn memory_reading_returns_positive_total_on_windows() {
        let (used, total) = read_memory();
        assert!(total.is_some_and(|t| t > 0));
        assert!(used.is_some_and(|u| u <= total.unwrap()));
    }
}
