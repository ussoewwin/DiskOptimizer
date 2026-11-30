// Windows drive enumeration via Win32 APIs (equivalent of System.IO.DriveInfo usage).
#![allow(non_snake_case)]

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_MORE_DATA, GetLastError, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FindClose, FindFirstFileW, GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives,
    GetVolumeInformationW, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    WIN32_FIND_DATAW,
};
use windows_sys::Win32::System::IO::DeviceIoControl;

/// DRIVE_FIXED (3) and DRIVE_REMOTE (4) from Win32.
const DRIVE_FIXED: u32 = 3;
const DRIVE_REMOTE: u32 = 4;

#[derive(Clone, Debug)]
pub struct Drive {
    pub letter: String, // "C:"
    pub name: String,
    pub fs: String,
    pub total: u64,
    pub free: u64,
    pub used_percent: f64,
    pub is_ssd: bool,
    pub is_network: bool,
    pub checked: bool,
    pub action: String, // "trim" | "defrag" | "freespace"
    pub label: String,
}

fn is_local_filesystem(fs: &str) -> bool {
    matches!(
        fs.trim().to_ascii_uppercase().as_str(),
        "NTFS" | "FAT32" | "FAT" | "EXFAT" | "REFS"
    )
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    OsString::from_wide(&buf[..end]).to_string_lossy().to_string()
}

/// Query Windows storage stack natively via IOCTL_STORAGE_QUERY_PROPERTY
/// (StorageDeviceSeekPenaltyProperty) to distinguish SSD (no seek penalty) from HDD.
fn detect_is_ssd(letter_char: char) -> bool {
    const IOCTL_STORAGE_QUERY_PROPERTY: u32 = 0x002D_1400;
    const STORAGE_DEVICE_SEEK_PENALTY_PROPERTY: u32 = 7;
    const PROPERTY_STANDARD_QUERY: u32 = 0;

    #[repr(C)]
    struct StoragePropertyQuery {
        property_id: u32,
        query_type: u32,
        additional_parameters: [u8; 1],
    }

    #[repr(C)]
    struct DeviceSeekPenaltyDescriptor {
        version: u32,
        size: u32,
        incurs_seek_penalty: u8,
    }

    let dev_path = wide(&format!(r"\\.\{}:", letter_char));
    let handle = unsafe {
        CreateFileW(
            dev_path.as_ptr(),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE || handle.is_null() {
        return true;
    }

    let query = StoragePropertyQuery {
        property_id: STORAGE_DEVICE_SEEK_PENALTY_PROPERTY,
        query_type: PROPERTY_STANDARD_QUERY,
        additional_parameters: [0],
    };
    let mut desc = DeviceSeekPenaltyDescriptor {
        version: 0,
        size: 0,
        incurs_seek_penalty: 0,
    };
    let mut returned: u32 = 0;

    let ok = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_STORAGE_QUERY_PROPERTY,
            &query as *const _ as *const _,
            std::mem::size_of::<StoragePropertyQuery>() as u32,
            &mut desc as *mut _ as *mut _,
            std::mem::size_of::<DeviceSeekPenaltyDescriptor>() as u32,
            &mut returned,
            std::ptr::null_mut(),
        )
    };
    unsafe {
        CloseHandle(handle);
    }

    if ok != 0 && returned as usize >= std::mem::size_of::<DeviceSeekPenaltyDescriptor>() {
        desc.incurs_seek_penalty == 0
    } else {
        // Fallback when virtual/RAID controller does not expose seek penalty
        true
    }
}

/// Enumerate fixed and network drives with native SSD/HDD/NET detection.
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
        if dtype != DRIVE_FIXED && dtype != DRIVE_REMOTE {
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

        let vol_str = from_wide(&vol_name);
        let fs_str = from_wide(&fs_name);
        let used = total.saturating_sub(total_free);
        let used_percent = if total > 0 {
            used as f64 / total as f64 * 100.0
        } else {
            0.0
        };
        // Detect standard SMB/mapped network drives (DRIVE_REMOTE) as well as
        // cloud/virtual network mount drivers (AirLiveDrive, RaiDrive, rclone, WinFsp, Dokan, etc.)
        // that expose a non-local filesystem name while reporting DRIVE_FIXED.
        let is_network = dtype == DRIVE_REMOTE
            || (!fs_str.is_empty() && !is_local_filesystem(&fs_str));
        let is_ssd = if is_network {
            false
        } else {
            detect_is_ssd(letter_char)
        };

        out.push(Drive {
            letter: format!("{}:", letter_char),
            name: vol_str,
            fs: fs_str,
            total,
            free: total_free,
            used_percent,
            is_ssd,
            is_network,
            checked: !is_network,
            action: if is_ssd { "trim".to_string() } else { "defrag".to_string() },
            label: String::new(),
        });
    }
    out
}

/// Refresh capacity figures for existing drives on a background thread so
/// slow network shares never block the UI. Results arrive on the channel when ready.
pub fn refresh_capacities_async(letters: Vec<String>) -> std::sync::mpsc::Receiver<Vec<(u64, u64, f64)>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut out: Vec<(u64, u64, f64)> = Vec::with_capacity(letters.len());
        for letter in letters {
            let root = format!("{}:\\", letter.trim_end_matches(':'));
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

/// Read file size directly from the NTFS directory entry via FindFirstFileW so
/// kernel-locked system files (e.g. C:\pagefile.sys, C:\hiberfil.sys) report real sizes.
pub fn file_size_locked(path: &str) -> Option<u64> {
    if let Ok(md) = std::fs::metadata(path) {
        return Some(md.len());
    }
    let wpath = wide(path);
    let mut data: WIN32_FIND_DATAW = unsafe { std::mem::zeroed() };
    let h = unsafe { FindFirstFileW(wpath.as_ptr(), &mut data) };
    if h == INVALID_HANDLE_VALUE || h.is_null() {
        return None;
    }
    unsafe {
        FindClose(h);
    }
    let size = ((data.nFileSizeHigh as u64) << 32) | (data.nFileSizeLow as u64);
    Some(size)
}

/// Query real NTFS file extents via FSCTL_GET_RETRIEVAL_POINTERS.
/// Returns `Some((fragment_count, first_lcn))` or `None` if inaccessible.
pub fn query_file_extents(path: &str) -> Option<(u64, i64)> {
    const FSCTL_GET_RETRIEVAL_POINTERS: u32 = 0x0009_0073;
    const FILE_READ_ATTRIBUTES: u32 = 0x0000_0080;

    let wpath = wide(path);
    let handle = unsafe {
        CreateFileW(
            wpath.as_ptr(),
            FILE_READ_ATTRIBUTES,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE || handle.is_null() {
        return None;
    }

    let mut start_vcn: i64 = 0;
    let mut total_extents: u64 = 0;
    let mut first_lcn: i64 = 0;
    let mut got_first = false;
    // Buffer for RETRIEVAL_POINTERS_BUFFER header (16 bytes) + up to 64 extents (16 bytes each)
    let mut buf = vec![0u8; 16 + 64 * 16];

    for _ in 0..16 {
        let mut returned: u32 = 0;
        let ok = unsafe {
            DeviceIoControl(
                handle,
                FSCTL_GET_RETRIEVAL_POINTERS,
                &start_vcn as *const i64 as *const _,
                std::mem::size_of::<i64>() as u32,
                buf.as_mut_ptr() as *mut _,
                buf.len() as u32,
                &mut returned,
                std::ptr::null_mut(),
            )
        };
        let err = unsafe { GetLastError() };
        if ok == 0 && err != ERROR_MORE_DATA {
            break;
        }
        if (returned as usize) < 16 {
            break;
        }
        let count = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]) as usize;
        if count == 0 {
            break;
        }
        let max_in_buf = ((returned as usize).saturating_sub(16)) / 16;
        let n = count.min(max_in_buf);
        let mut last_next_vcn = start_vcn;
        for k in 0..n {
            let off = 16 + k * 16;
            let (Ok(vcn_b), Ok(lcn_b)) = (
                buf[off..off + 8].try_into(),
                buf[off + 8..off + 16].try_into(),
            ) else {
                break;
            };
            let next_vcn = i64::from_le_bytes(vcn_b);
            let lcn = i64::from_le_bytes(lcn_b);
            if lcn >= 0 {
                total_extents += 1;
                if !got_first {
                    first_lcn = lcn;
                    got_first = true;
                }
            }
            last_next_vcn = next_vcn;
        }
        if ok != 0 {
            break;
        }
        if last_next_vcn <= start_vcn {
            break;
        }
        start_vcn = last_next_vcn;
    }

    unsafe {
        CloseHandle(handle);
    }

    Some((total_extents.max(1), first_lcn.max(0)))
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
