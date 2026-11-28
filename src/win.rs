// Windows drive enumeration via Win32 APIs (equivalent of System.IO.DriveInfo usage).
#![allow(non_snake_case)]

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;

use windows_sys::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
};

/// DRIVE_FIXED from Win32 (value 3).
const DRIVE_FIXED: u32 = 3;

#[derive(Clone, Debug)]
pub struct Drive {
    pub letter: String, // "C:"
    pub name: String,
    pub fs: String,
    pub total: u64,
    pub free: u64,
    pub used_percent: f64,
    pub is_ssd: bool,
    pub checked: bool,
    pub action: String, // "trim" | "defrag" | "freespace"
    pub label: String,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    OsString::from_wide(&buf[..end]).to_string_lossy().to_string()
}

/// Enumerate fixed drives, mirroring MainWindow.GetDrivesInfo (IsSSD is true in the original).
pub fn enumerate_drives() -> Vec<Drive> {
    let mut out = Vec::new();
    let mask = unsafe { GetLogicalDrives() };
    for i in 0..26u32 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let letter_char = (b'A' + i as u8) as char;
        let root = format!("{}:\\", letter_char);
        let wroot = wide(&root);
        let dtype = unsafe { GetDriveTypeW(wroot.as_ptr()) };
        if dtype != DRIVE_FIXED {
            continue;
        }
        let mut free_avail: u64 = 0;
        let mut total: u64 = 0;
        let mut total_free: u64 = 0;
        let ok = unsafe {
            GetDiskFreeSpaceExW(
                wroot.as_ptr(),
                &mut free_avail as *mut u64,
                &mut total as *mut u64,
                &mut total_free as *mut u64,
            )
        };
        if ok == 0 || total == 0 {
            continue;
        }

        let mut vol_name = [0u16; 261];
        let mut fs_name = [0u16; 261];
        let mut serial: u32 = 0;
        let mut max_comp: u32 = 0;
        let mut flags: u32 = 0;
        unsafe {
            GetVolumeInformationW(
                wroot.as_ptr(),
                vol_name.as_mut_ptr(),
                vol_name.len() as u32,
                &mut serial as *mut u32,
                &mut max_comp as *mut u32,
                &mut flags as *mut u32,
                fs_name.as_mut_ptr(),
                fs_name.len() as u32,
            );
        }

        let used = total.saturating_sub(total_free);
        let used_percent = if total > 0 {
            used as f64 / total as f64 * 100.0
        } else {
            0.0
        };
        // Original sets IsSSD = true unconditionally.
        let is_ssd = true;

        out.push(Drive {
            letter: format!("{}:", letter_char),
            name: from_wide(&vol_name),
            fs: from_wide(&fs_name),
            total,
            free: total_free,
            used_percent,
            is_ssd,
            checked: true,
            action: if is_ssd { "trim".to_string() } else { "defrag".to_string() },
            label: String::new(),
        });
    }
    out
}

/// Refresh capacity figures for existing drives without blocking the caller.
/// The original C# path calls DriveInfo for every drive, which blocks for seconds on
/// network shares (WebDav / Kobo). Results arrive on the channel when ready.
pub fn refresh_capacities_async(letters: Vec<String>) -> std::sync::mpsc::Receiver<Vec<(u64, u64, f64)>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut out: Vec<(u64, u64, f64)> = Vec::with_capacity(letters.len());
        for letter in letters {
            let root = format!("{}\\", letter.trim_end_matches(':'));
            let wroot = wide(&root);
            let mut free_avail: u64 = 0;
            let mut total: u64 = 0;
            let mut total_free: u64 = 0;
            let ok = unsafe {
                GetDiskFreeSpaceExW(
                    wroot.as_ptr(),
                    &mut free_avail as *mut u64,
                    &mut total as *mut u64,
                    &mut total_free as *mut u64,
                )
            };
            if ok != 0 && total > 0 {
                let used = total.saturating_sub(total_free);
                out.push((total, total_free, used as f64 / total as f64 * 100.0));
            } else {
                out.push((0, 0, 0.0));
            }
        }
        let _ = tx.send(out);
    });
    rx
}
/// Refresh capacity figures for existing drives.
pub fn refresh_capacities(drives: &mut [Drive]) {
    for d in drives.iter_mut() {
        let root = format!("{}\\", d.letter);
        let wroot = wide(&root);
        let mut free_avail: u64 = 0;
        let mut total: u64 = 0;
        let mut total_free: u64 = 0;
        let ok = unsafe {
            GetDiskFreeSpaceExW(
                wroot.as_ptr(),
                &mut free_avail as *mut u64,
                &mut total as *mut u64,
                &mut total_free as *mut u64,
            )
        };
        if ok != 0 && total > 0 {
            d.total = total;
            d.free = total_free;
            let used = total.saturating_sub(total_free);
            d.used_percent = used as f64 / total as f64 * 100.0;
        }
    }
}

/// BFS file enumeration with the same exclusions and cap as the original.
pub fn enumerate_files(root: &str, max_files: usize) -> Vec<String> {
    use std::collections::VecDeque;
    let mut files: Vec<String> = Vec::new();
    let mut queue: VecDeque<std::path::PathBuf> = VecDeque::new();
    queue.push_back(std::path::PathBuf::from(root));
    while let Some(dir) = queue.pop_front() {
        if files.len() >= max_files {
            break;
        }
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for entry in rd.flatten() {
                let path = entry.path();
                if path.is_file() {
                    files.push(path.to_string_lossy().to_string());
                    if files.len() >= max_files {
                        break;
                    }
                }
            }
            if files.len() >= max_files {
                break;
            }
            if let Ok(rd) = std::fs::read_dir(&dir) {
                for entry in rd.flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        let name = path
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default();
                        if name.starts_with('$')
                            || name == "System Volume Information"
                            || name == "WindowsApps"
                        {
                            continue;
                        }
                        queue.push_back(path);
                    }
                }
            }
        }
    }
    files
}
