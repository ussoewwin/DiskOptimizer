// Native Rust Deep System Cleanup engine:
// 1. Glary Utilities bloated logs
// 2. Rust Cargo caches (git / registry, preserving bin)
// 3. Python package caches (pip / uv)
// 4. General / AI caches (~/.cache)
// 5. Orphaned Windows Installer MSI/MSP files (0.1s direct Registry LocalPackage cross-check)
// 6. Windows WinSxS component store cleanup via DISM

use std::collections::HashSet;
use std::ffi::OsString;
use std::io::Read;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::MetadataExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;

use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE,
    KEY_READ, KEY_WOW64_64KEY, REG_EXPAND_SZ, REG_SZ,
};

pub const CLEANUP_COUNT: usize = 6;

#[derive(Clone, Debug, Default)]
pub struct CleanupItemStats {
    pub files: usize,
    pub bytes: u64,
    pub protected: usize,
}

#[derive(Clone, Debug)]
pub enum CleanupEvent {
    Log(String),
    Progress(f32),
    ItemDone {
        idx: usize,
        deleted_files: usize,
        freed_bytes: u64,
    },
    Finished {
        total_files: usize,
        total_bytes: u64,
    },
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn from_wide_slice(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    OsString::from_wide(&buf[..end]).to_string_lossy().to_string()
}

fn reg_query_string(hkey: HKEY, value_name: &str) -> Option<String> {
    let wname = wide(value_name);
    let mut reg_type: u32 = 0;
    let mut byte_len: u32 = 0;
    let status = unsafe {
        RegQueryValueExW(
            hkey,
            wname.as_ptr(),
            std::ptr::null_mut(),
            &mut reg_type,
            std::ptr::null_mut(),
            &mut byte_len,
        )
    };
    if status != ERROR_SUCCESS || byte_len == 0 {
        return None;
    }
    if reg_type != REG_SZ && reg_type != REG_EXPAND_SZ {
        return None;
    }
    let mut buf: Vec<u16> = vec![0u16; (byte_len as usize + 1) / 2];
    let status = unsafe {
        RegQueryValueExW(
            hkey,
            wname.as_ptr(),
            std::ptr::null_mut(),
            &mut reg_type,
            buf.as_mut_ptr() as *mut u8,
            &mut byte_len,
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let s = from_wide_slice(&buf);
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

/// Fast direct registry scan of ALL active Windows Installer LocalPackage paths
/// across every user SID under Installer\UserData (machine S-1-5-18 + all per-user S-1-5-21-*).
pub fn get_registered_installer_packages() -> HashSet<String> {
    let mut registered = HashSet::new();
    let access = KEY_READ | KEY_WOW64_64KEY;
    let user_data_root = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Installer\UserData";

    let mut sids: Vec<String> = Vec::new();
    let w_ud = wide(user_data_root);
    let mut h_ud: HKEY = std::ptr::null_mut();
    if unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, w_ud.as_ptr(), 0, access, &mut h_ud) }
        == ERROR_SUCCESS
    {
        let mut idx: u32 = 0;
        loop {
            let mut name_buf = [0u16; 256];
            let mut name_len = name_buf.len() as u32;
            let st = unsafe {
                RegEnumKeyExW(
                    h_ud,
                    idx,
                    name_buf.as_mut_ptr(),
                    &mut name_len,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            };
            if st != ERROR_SUCCESS {
                break;
            }
            idx += 1;
            let sid = OsString::from_wide(&name_buf[..name_len as usize])
                .to_string_lossy()
                .to_string();
            if !sid.is_empty() {
                sids.push(sid);
            }
        }
        unsafe {
            RegCloseKey(h_ud);
        }
    }
    if sids.is_empty() {
        sids.push("S-1-5-18".to_string());
    }

    for sid in sids {
        let root_paths = [
            format!(r"{}\{}\Products", user_data_root, sid),
            format!(r"{}\{}\Patches", user_data_root, sid),
        ];

        for root_sub in root_paths {
            let wroot = wide(&root_sub);
            let mut hroot: HKEY = std::ptr::null_mut();
            let st =
                unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, wroot.as_ptr(), 0, access, &mut hroot) };
            if st != ERROR_SUCCESS {
                continue;
            }

            let mut idx: u32 = 0;
            loop {
                let mut name_buf = [0u16; 256];
                let mut name_len = name_buf.len() as u32;
                let st = unsafe {
                    RegEnumKeyExW(
                        hroot,
                        idx,
                        name_buf.as_mut_ptr(),
                        &mut name_len,
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                    )
                };
                if st != ERROR_SUCCESS {
                    break;
                }
                idx += 1;

                let sub_name = OsString::from_wide(&name_buf[..name_len as usize])
                    .to_string_lossy()
                    .to_string();

                // 1. Products\*\InstallProperties -> LocalPackage
                let prop_sub = format!(r"{}\{}\InstallProperties", root_sub, sub_name);
                let wprop = wide(&prop_sub);
                let mut hprop: HKEY = std::ptr::null_mut();
                if unsafe {
                    RegOpenKeyExW(HKEY_LOCAL_MACHINE, wprop.as_ptr(), 0, access, &mut hprop)
                } == ERROR_SUCCESS
                {
                    if let Some(val) = reg_query_string(hprop, "LocalPackage") {
                        registered.insert(normalize_win_path(&val));
                    }
                    unsafe {
                        RegCloseKey(hprop);
                    }
                }

                // 2. Patches\* -> LocalPackage
                let patch_sub = format!(r"{}\{}", root_sub, sub_name);
                let wpatch = wide(&patch_sub);
                let mut hpatch: HKEY = std::ptr::null_mut();
                if unsafe {
                    RegOpenKeyExW(HKEY_LOCAL_MACHINE, wpatch.as_ptr(), 0, access, &mut hpatch)
                } == ERROR_SUCCESS
                {
                    if let Some(val) = reg_query_string(hpatch, "LocalPackage") {
                        registered.insert(normalize_win_path(&val));
                    }
                    unsafe {
                        RegCloseKey(hpatch);
                    }
                }
            }

            unsafe {
                RegCloseKey(hroot);
            }
        }
    }

    registered
}

pub(crate) fn decode_console_bytes(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_string();
    }
    use windows_sys::Win32::Globalization::{MultiByteToWideChar, CP_OEMCP};
    let len = unsafe {
        MultiByteToWideChar(
            CP_OEMCP,
            0,
            bytes.as_ptr(),
            bytes.len() as i32,
            std::ptr::null_mut(),
            0,
        )
    };
    if len <= 0 {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    let mut wbuf = vec![0u16; len as usize];
    let written = unsafe {
        MultiByteToWideChar(
            CP_OEMCP,
            0,
            bytes.as_ptr(),
            bytes.len() as i32,
            wbuf.as_mut_ptr(),
            len,
        )
    };
    if written > 0 {
        OsString::from_wide(&wbuf[..written as usize])
            .to_string_lossy()
            .into_owned()
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

fn normalize_win_path(p: &str) -> String {
    p.trim().replace('/', "\\").to_lowercase()
}

fn user_home() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Users\Public"))
}

fn appdata_roaming() -> PathBuf {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| user_home().join("AppData").join("Roaming"))
}

fn appdata_local() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| user_home().join("AppData").join("Local"))
}

fn dir_targets_for(idx: usize) -> Vec<PathBuf> {
    let home = user_home();
    match idx {
        0 => vec![appdata_roaming()
            .join("GlarySoft")
            .join("Glary Utilities")
            .join("Log")],
        1 => vec![
            home.join(".cargo").join("git"),
            home.join(".cargo").join("registry"),
        ],
        2 => vec![
            appdata_local().join("pip").join("cache"),
            appdata_local().join("uv"),
        ],
        3 => vec![home.join(".cache")],
        _ => Vec::new(),
    }
}

fn measure_dir(path: &Path) -> (usize, u64) {
    if !path.exists() {
        return (0, 0);
    }
    let mut files = 0usize;
    let mut bytes = 0u64;
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for entry in rd.flatten() {
                if let Ok(ft) = entry.file_type() {
                    if ft.is_symlink() {
                        continue;
                    }
                    if ft.is_dir() {
                        // Skip NTFS junctions / reparse points to avoid escaping or infinite loops
                        if let Ok(md) = std::fs::symlink_metadata(entry.path()) {
                            if (md.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
                                continue;
                            }
                        }
                        stack.push(entry.path());
                    } else if ft.is_file() {
                        files += 1;
                        if let Ok(md) = entry.metadata() {
                            bytes = bytes.saturating_add(md.len());
                        }
                    }
                }
            }
        }
    }
    (files, bytes)
}

fn scan_orphaned_installers() -> (CleanupItemStats, Vec<(PathBuf, u64)>) {
    let registered = get_registered_installer_packages();
    let mut stats = CleanupItemStats {
        files: 0,
        bytes: 0,
        protected: registered.len(),
    };
    let mut orphans = Vec::new();
    let dir = Path::new(r"C:\Windows\Installer");
    if let Ok(rd) = std::fs::read_dir(dir) {
        for entry in rd.flatten() {
            let path = entry.path();
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase());
            if !matches!(ext.as_deref(), Some("msi") | Some("msp")) {
                continue;
            }
            let norm = normalize_win_path(&path.to_string_lossy());
            if registered.contains(&norm) {
                continue;
            }
            if let Ok(md) = entry.metadata() {
                if md.is_file() {
                    let sz = md.len();
                    stats.files += 1;
                    stats.bytes = stats.bytes.saturating_add(sz);
                    orphans.push((path, sz));
                }
            }
        }
    }
    orphans.sort_by(|a, b| b.1.cmp(&a.1));
    (stats, orphans)
}

/// Scan all 6 cleanup categories on a background thread.
pub fn scan_async() -> Receiver<Vec<CleanupItemStats>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let mut out = vec![CleanupItemStats::default(); CLEANUP_COUNT];
        for idx in 0..4 {
            let mut f_sum = 0usize;
            let mut b_sum = 0u64;
            for p in dir_targets_for(idx) {
                let (f, b) = measure_dir(&p);
                f_sum += f;
                b_sum = b_sum.saturating_add(b);
            }
            out[idx] = CleanupItemStats {
                files: f_sum,
                bytes: b_sum,
                protected: 0,
            };
        }
        let (inst_stats, _) = scan_orphaned_installers();
        out[4] = inst_stats;

        // WinSxS: DISM managed store (do not enumerate 28k subdirs just for preview)
        let winsxs = Path::new(r"C:\Windows\WinSxS");
        let count = std::fs::read_dir(winsxs)
            .map(|rd| rd.count())
            .unwrap_or(0);
        out[5] = CleanupItemStats {
            files: count,
            bytes: 0,
            protected: 0,
        };

        let _ = tx.send(out);
    });
    rx
}

fn clean_dir_contents(
    path: &Path,
    label: &str,
    cancel: &Arc<AtomicBool>,
    tx: &Sender<CleanupEvent>,
    base_prog: f32,
    step_span: f32,
) -> (usize, u64) {
    if !path.exists() || cancel.load(Ordering::Relaxed) {
        return (0, 0);
    }
    let mut dirs_post: Vec<PathBuf> = Vec::new();
    let mut stack = vec![path.to_path_buf()];
    let mut deleted = 0usize;
    let mut freed = 0u64;
    let mut last_emit = Instant::now();
    let mut pulse = 0.05f32;

    while let Some(dir) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for entry in rd.flatten() {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let p = entry.path();
                if let Ok(ft) = entry.file_type() {
                    if ft.is_symlink() {
                        if std::fs::remove_file(&p).is_ok() || std::fs::remove_dir(&p).is_ok() {
                            deleted += 1;
                        }
                        continue;
                    }
                    if ft.is_dir() {
                        // Never recurse into NTFS junctions / mount points
                        if let Ok(md) = std::fs::symlink_metadata(&p) {
                            if (md.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
                                let _ = std::fs::remove_dir(&p);
                                continue;
                            }
                        }
                        dirs_post.push(p.clone());
                        stack.push(p);
                    } else if ft.is_file() {
                        let sz = entry.metadata().map(|m| m.len()).unwrap_or(0);
                        let mut removed = std::fs::remove_file(&p).is_ok();
                        if !removed {
                            // Retry once after clearing read-only attribute only when needed
                            if let Ok(mut perms) = std::fs::metadata(&p).map(|m| m.permissions()) {
                                if perms.readonly() {
                                    perms.set_readonly(false);
                                    let _ = std::fs::set_permissions(&p, perms);
                                    removed = std::fs::remove_file(&p).is_ok();
                                }
                            }
                        }
                        if removed {
                            deleted += 1;
                            freed = freed.saturating_add(sz);
                        }
                    }
                }

                if last_emit.elapsed() >= Duration::from_millis(250) {
                    last_emit = Instant::now();
                    pulse = (pulse + 0.06).min(0.92);
                    let _ = tx.send(CleanupEvent::Progress(base_prog + step_span * pulse));
                    let _ = tx.send(CleanupEvent::Log(format!(
                        "  ... {}: {} files removed ({:.1} MB)",
                        label,
                        deleted,
                        freed as f64 / (1024.0 * 1024.0)
                    )));
                }
            }
        }
    }

    // Remove empty directories deepest-first (keep root `path` itself)
    if !cancel.load(Ordering::Relaxed) {
        dirs_post.sort_by(|a, b| b.as_os_str().len().cmp(&a.as_os_str().len()));
        for d in dirs_post {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let _ = std::fs::remove_dir(&d);
        }
    }

    (deleted, freed)
}

/// Run selected cleanup items sequentially on a background thread with live progress and cancellation.
pub fn run_cleanup_async(
    enabled: [bool; CLEANUP_COUNT],
    cancel: Arc<AtomicBool>,
) -> Receiver<CleanupEvent> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let active_total = enabled.iter().filter(|&&b| b).count().max(1) as f32;
        let step_span = 1.0 / active_total;
        let mut step_done = 0.0f32;
        let mut grand_files = 0usize;
        let mut grand_bytes = 0u64;

        let labels = [
            "Glary Utilities Logs",
            "Rust Cargo Cache (git / registry)",
            "Python Package Cache (pip / uv)",
            "General / AI Cache (~/.cache)",
            "Orphaned Windows Installers (MSI/MSP)",
            "Windows WinSxS Component Store (DISM)",
        ];

        for idx in 0..4 {
            if !enabled[idx] || cancel.load(Ordering::Relaxed) {
                continue;
            }
            let base_prog = step_done / active_total;
            let _ = tx.send(CleanupEvent::Progress((base_prog + 0.01).min(0.99)));
            let _ = tx.send(CleanupEvent::Log(format!("Cleaning {}...", labels[idx])));
            let mut del_f = 0usize;
            let mut del_b = 0u64;
            for p in dir_targets_for(idx) {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let (f, b) = clean_dir_contents(&p, labels[idx], &cancel, &tx, base_prog, step_span);
                del_f += f;
                del_b = del_b.saturating_add(b);
            }
            grand_files += del_f;
            grand_bytes = grand_bytes.saturating_add(del_b);
            step_done += 1.0;
            let _ = tx.send(CleanupEvent::Log(format!(
                "  -> {}: {} files removed ({:.2} GB freed)",
                labels[idx],
                del_f,
                del_b as f64 / (1024.0 * 1024.0 * 1024.0)
            )));
            let _ = tx.send(CleanupEvent::ItemDone {
                idx,
                deleted_files: del_f,
                freed_bytes: del_b,
            });
            let _ = tx.send(CleanupEvent::Progress(step_done / active_total));
        }

        // 4: Orphaned Windows Installer MSI/MSP
        if enabled[4] && !cancel.load(Ordering::Relaxed) {
            let _ = tx.send(CleanupEvent::Log(format!("Checking {}...", labels[4])));
            let (stats, orphans) = scan_orphaned_installers();
            let _ = tx.send(CleanupEvent::Log(format!(
                "  -> Protected active packages: {} | Orphaned found: {}",
                stats.protected,
                orphans.len()
            )));
            let mut del_f = 0usize;
            let mut del_b = 0u64;
            let mut failed = 0usize;
            for (path, sz) in orphans {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                if let Ok(mut perms) = std::fs::metadata(&path).map(|m| m.permissions()) {
                    if perms.readonly() {
                        perms.set_readonly(false);
                        let _ = std::fs::set_permissions(&path, perms);
                    }
                }
                match std::fs::remove_file(&path) {
                    Ok(()) => {
                        del_f += 1;
                        del_b = del_b.saturating_add(sz);
                        if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                            let _ = tx.send(CleanupEvent::Log(format!(
                                "  [{:03}] Removed {} ({:.1} MB)",
                                del_f,
                                name,
                                sz as f64 / (1024.0 * 1024.0)
                            )));
                        }
                    }
                    Err(e) => {
                        failed += 1;
                        if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                            let _ = tx.send(CleanupEvent::Log(format!(
                                "  [Skip] {}: {}",
                                name, e
                            )));
                        }
                    }
                }
            }
            grand_files += del_f;
            grand_bytes = grand_bytes.saturating_add(del_b);
            step_done += 1.0;
            let _ = tx.send(CleanupEvent::Log(format!(
                "  -> Orphaned Installers: {} removed ({:.2} GB freed, {} skipped)",
                del_f,
                del_b as f64 / (1024.0 * 1024.0 * 1024.0),
                failed
            )));
            let _ = tx.send(CleanupEvent::ItemDone {
                idx: 4,
                deleted_files: del_f,
                freed_bytes: del_b,
            });
            let _ = tx.send(CleanupEvent::Progress(step_done / active_total));
        }

        // 5: WinSxS DISM cleanup
        if enabled[5] && !cancel.load(Ordering::Relaxed) {
            let _ = tx.send(CleanupEvent::Log(
                "Running DISM /Online /Cleanup-Image /StartComponentCleanup /ResetBase..."
                    .to_string(),
            ));
            let spawn_res = Command::new("dism.exe")
                .args([
                    "/Online",
                    "/Cleanup-Image",
                    "/StartComponentCleanup",
                    "/ResetBase",
                ])
                .creation_flags(0x08000000) // CREATE_NO_WINDOW
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn();

            match spawn_res {
                Ok(mut child) => {
                    if let Some(mut out) = child.stdout.take() {
                        let mut buf = [0u8; 256];
                        let mut raw_acc: Vec<u8> = Vec::new();
                        let mut last_pct = String::new();
                        while let Ok(n) = out.read(&mut buf) {
                            if n == 0 || cancel.load(Ordering::Relaxed) {
                                break;
                            }
                            raw_acc.extend_from_slice(&buf[..n]);
                            while let Some(pos) = raw_acc.iter().position(|&b| b == b'\r' || b == b'\n') {
                                let line_bytes: Vec<u8> = raw_acc.drain(..=pos).collect();
                                let trimmed_bytes = &line_bytes[..line_bytes.len().saturating_sub(1)];
                                let line = decode_console_bytes(trimmed_bytes).trim().to_string();
                                if line.contains('%') && line != last_pct {
                                    last_pct = line.clone();
                                    let _ = tx.send(CleanupEvent::Log(format!("  [DISM] {}", line)));
                                }
                            }
                        }
                    }
                    if cancel.load(Ordering::Relaxed) {
                        let _ = child.kill();
                    }
                    let status = child.wait();
                    match status {
                        Ok(s) if s.success() => {
                            let _ = tx.send(CleanupEvent::Log(
                                "  -> DISM WinSxS cleanup completed successfully.".to_string(),
                            ));
                        }
                        Ok(s) => {
                            let _ = tx.send(CleanupEvent::Log(format!(
                                "  -> DISM exited with code: {:?}",
                                s.code()
                            )));
                        }
                        Err(e) => {
                            let _ = tx.send(CleanupEvent::Log(format!("  -> DISM wait error: {}", e)));
                        }
                    }
                }
                Err(e) => {
                    let _ = tx.send(CleanupEvent::Log(format!("  -> Failed to start DISM: {}", e)));
                }
            }
            step_done += 1.0;
            let _ = tx.send(CleanupEvent::ItemDone {
                idx: 5,
                deleted_files: 0,
                freed_bytes: 0,
            });
            let _ = tx.send(CleanupEvent::Progress(step_done / active_total));
        }

        if cancel.load(Ordering::Relaxed) {
            let _ = tx.send(CleanupEvent::Log("Cleanup cancelled by user.".to_string()));
        }

        let _ = tx.send(CleanupEvent::Finished {
            total_files: grand_files,
            total_bytes: grand_bytes,
        });
    });
    rx
}
