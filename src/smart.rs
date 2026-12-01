// Native Win32 S.M.A.R.T. and physical drive health engine (NVMe, SATA/ATA, USB SAT).
#![allow(non_snake_case)]

use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver};

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, GetLogicalDrives, FILE_GENERIC_READ, FILE_GENERIC_WRITE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::IO::DeviceIoControl;

const IOCTL_STORAGE_QUERY_PROPERTY: u32 = 0x002D_1400;
const IOCTL_STORAGE_GET_DEVICE_NUMBER: u32 = 0x002D_1080;
const IOCTL_DISK_GET_LENGTH_INFO: u32 = 0x0007_405C;
const IOCTL_ATA_PASS_THROUGH: u32 = 0x0004_D02C;
const IOCTL_SCSI_MINIPORT: u32 = 0x0004_D008;
const IOCTL_SCSI_PASS_THROUGH_DIRECT: u32 = 0x0004_D014;
const SMART_RCV_DRIVE_DATA: u32 = 0x0007_C088;

const PROPERTY_STANDARD_QUERY: u32 = 0;
const STORAGE_DEVICE_PROPERTY: u32 = 0;
const STORAGE_DEVICE_SEEK_PENALTY_PROPERTY: u32 = 7;
const STORAGE_ADAPTER_PROTOCOL_SPECIFIC_PROPERTY: u32 = 49;
const STORAGE_DEVICE_PROTOCOL_SPECIFIC_PROPERTY: u32 = 50;

const PROTOCOL_TYPE_NVME: u32 = 3;
const NVME_DATA_TYPE_IDENTIFY: u32 = 1;
const NVME_DATA_TYPE_LOG_PAGE: u32 = 2;

const ATA_FLAGS_DATA_IN: u16 = 0x02;
const SCSI_IOCTL_DATA_OUT: u8 = 0;
const SCSI_IOCTL_DATA_IN: u8 = 1;
const SCSI_IOCTL_DATA_UNSPECIFIED: u8 = 2;

// ------------------------------------------------------------------ SetupAPI / CfgMgr32 for PCIe Link Speed & Width

#[repr(C)]
#[derive(Clone, Copy)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct DevPropKey {
    fmtid: Guid,
    pid: u32,
}

#[repr(C)]
struct SpDevinfoData {
    cb_size: u32,
    class_guid: Guid,
    dev_inst: u32,
    reserved: usize,
}

#[repr(C)]
struct SpDeviceInterfaceData {
    cb_size: u32,
    interface_class_guid: Guid,
    flags: u32,
    reserved: usize,
}

const GUID_DEVINTERFACE_DISK: Guid = Guid {
    data1: 0x53F5_6307,
    data2: 0xB6BF,
    data3: 0x11D0,
    data4: [0x94, 0xF2, 0x00, 0xA0, 0xC9, 0x1E, 0xFB, 0x8B],
};

const PCI_DEVPROP_FMTID: Guid = Guid {
    data1: 0x3AB2_2E31,
    data2: 0x8264,
    data3: 0x4B4E,
    data4: [0x9A, 0xF5, 0xA8, 0xD2, 0xD8, 0xE3, 0x3E, 0x62],
};

const DEVPKEY_PCI_CURRENT_LINK_SPEED: DevPropKey = DevPropKey { fmtid: PCI_DEVPROP_FMTID, pid: 9 };
const DEVPKEY_PCI_CURRENT_LINK_WIDTH: DevPropKey = DevPropKey { fmtid: PCI_DEVPROP_FMTID, pid: 10 };
const DEVPKEY_PCI_MAX_LINK_SPEED: DevPropKey = DevPropKey { fmtid: PCI_DEVPROP_FMTID, pid: 11 };
const DEVPKEY_PCI_MAX_LINK_WIDTH: DevPropKey = DevPropKey { fmtid: PCI_DEVPROP_FMTID, pid: 12 };

const DIGCF_PRESENT: u32 = 0x0000_0002;
const DIGCF_DEVICEINTERFACE: u32 = 0x0000_0010;

#[link(name = "setupapi")]
extern "system" {
    fn SetupDiGetClassDevsW(
        class_guid: *const Guid,
        enumerator: *const u16,
        hwnd_parent: *mut std::ffi::c_void,
        flags: u32,
    ) -> *mut std::ffi::c_void;
    fn SetupDiEnumDeviceInterfaces(
        device_info_set: *mut std::ffi::c_void,
        device_info_data: *const SpDevinfoData,
        interface_class_guid: *const Guid,
        member_index: u32,
        device_interface_data: *mut SpDeviceInterfaceData,
    ) -> i32;
    fn SetupDiGetDeviceInterfaceDetailW(
        device_info_set: *mut std::ffi::c_void,
        device_interface_data: *const SpDeviceInterfaceData,
        device_interface_detail_data: *mut u8,
        device_interface_detail_data_size: u32,
        required_size: *mut u32,
        device_info_data: *mut SpDevinfoData,
    ) -> i32;
    fn SetupDiDestroyDeviceInfoList(device_info_set: *mut std::ffi::c_void) -> i32;
}

#[link(name = "cfgmgr32")]
extern "system" {
    fn CM_Get_Parent(pdn_dev_inst: *mut u32, dn_dev_inst: u32, ul_flags: u32) -> u32;
    fn CM_Get_DevNode_PropertyW(
        dn_dev_inst: u32,
        property_key: *const DevPropKey,
        property_type: *mut u32,
        property_buffer: *mut u8,
        property_buffer_size: *mut u32,
        ul_flags: u32,
    ) -> u32;
}

fn cm_get_u32_prop(dev_inst: u32, key: &DevPropKey) -> Option<u32> {
    let mut prop_type = 0u32;
    let mut val = 0u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    let cr = unsafe {
        CM_Get_DevNode_PropertyW(
            dev_inst,
            key as *const _,
            &mut prop_type,
            &mut val as *mut u32 as *mut u8,
            &mut size,
            0,
        )
    };
    if cr == 0 && val > 0 {
        Some(val)
    } else {
        None
    }
}

fn query_pcie_link_for_devinst(mut dev_inst: u32) -> Option<String> {
    // Walk up from Disk devnode -> NVMe PCI Controller devnode (typically 1-2 hops)
    for _ in 0..4 {
        let mut parent = 0u32;
        if unsafe { CM_Get_Parent(&mut parent, dev_inst, 0) } != 0 || parent == 0 {
            break;
        }
        dev_inst = parent;
        if let (Some(cur_spd), Some(cur_w)) = (
            cm_get_u32_prop(dev_inst, &DEVPKEY_PCI_CURRENT_LINK_SPEED),
            cm_get_u32_prop(dev_inst, &DEVPKEY_PCI_CURRENT_LINK_WIDTH),
        ) {
            let max_spd = cm_get_u32_prop(dev_inst, &DEVPKEY_PCI_MAX_LINK_SPEED).unwrap_or(cur_spd);
            let max_w = cm_get_u32_prop(dev_inst, &DEVPKEY_PCI_MAX_LINK_WIDTH).unwrap_or(cur_w);
            return Some(format!(
                "PCIe {}.0 x{} | PCIe {}.0 x{}",
                cur_spd, cur_w, max_spd, max_w
            ));
        }
    }
    None
}

/// Map physical disk index -> formatted PCIe link mode (e.g. "PCIe 4.0 x4 | PCIe 4.0 x4").
fn map_pcie_links_to_physical_disks() -> HashMap<u32, String> {
    #[repr(C)]
    struct StorageDeviceNumber {
        device_type: u32,
        device_number: u32,
        partition_number: u32,
    }

    let mut map = HashMap::new();
    let hdev = unsafe {
        SetupDiGetClassDevsW(
            &GUID_DEVINTERFACE_DISK,
            std::ptr::null(),
            std::ptr::null_mut(),
            DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
        )
    };
    if hdev.is_null() || hdev == INVALID_HANDLE_VALUE {
        return map;
    }

    let mut idx = 0u32;
    loop {
        let mut iface = SpDeviceInterfaceData {
            cb_size: std::mem::size_of::<SpDeviceInterfaceData>() as u32,
            interface_class_guid: GUID_DEVINTERFACE_DISK,
            flags: 0,
            reserved: 0,
        };
        let ok = unsafe {
            SetupDiEnumDeviceInterfaces(
                hdev,
                std::ptr::null(),
                &GUID_DEVINTERFACE_DISK,
                idx,
                &mut iface,
            )
        };
        if ok == 0 {
            break;
        }
        idx += 1;

        let mut req_size = 0u32;
        unsafe {
            SetupDiGetDeviceInterfaceDetailW(
                hdev,
                &iface,
                std::ptr::null_mut(),
                0,
                &mut req_size,
                std::ptr::null_mut(),
            );
        }
        if req_size < 8 {
            continue;
        }

        let mut detail_buf = vec![0u8; req_size as usize];
        // On x64 Windows, SP_DEVICE_INTERFACE_DETAIL_DATA_W.cbSize is 8 (DWORD + WCHAR[1] + 2 padding)
        let cb_size: u32 = if std::mem::size_of::<usize>() == 8 { 8 } else { 6 };
        detail_buf[0..4].copy_from_slice(&cb_size.to_le_bytes());

        let mut devinfo = SpDevinfoData {
            cb_size: std::mem::size_of::<SpDevinfoData>() as u32,
            class_guid: GUID_DEVINTERFACE_DISK,
            dev_inst: 0,
            reserved: 0,
        };
        let ok2 = unsafe {
            SetupDiGetDeviceInterfaceDetailW(
                hdev,
                &iface,
                detail_buf.as_mut_ptr(),
                req_size,
                std::ptr::null_mut(),
                &mut devinfo,
            )
        };
        if ok2 == 0 {
            continue;
        }

        // DevicePath starts at byte offset 4 as UTF-16LE null-terminated string
        let path_u16: Vec<u16> = detail_buf[4..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        let handle = unsafe {
            CreateFileW(
                path_u16.as_ptr(),
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE || handle.is_null() {
            continue;
        }
        let _guard = HandleGuard(handle);

        let mut sdn = StorageDeviceNumber {
            device_type: 0,
            device_number: 0,
            partition_number: 0,
        };
        let mut returned = 0u32;
        let ok3 = unsafe {
            DeviceIoControl(
                handle,
                IOCTL_STORAGE_GET_DEVICE_NUMBER,
                std::ptr::null(),
                0,
                &mut sdn as *mut _ as *mut _,
                std::mem::size_of::<StorageDeviceNumber>() as u32,
                &mut returned,
                std::ptr::null_mut(),
            )
        };
        if ok3 != 0 && sdn.device_type == 7 {
            if let Some(link) = query_pcie_link_for_devinst(devinfo.dev_inst) {
                map.insert(sdn.device_number, link);
            }
        }
    }

    unsafe {
        SetupDiDestroyDeviceInfoList(hdev);
    }
    map
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HealthStatus {
    Good,
    Caution,
    Bad,
    Unknown,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AttrStatus {
    Normal,
    Caution,
    Bad,
}

#[derive(Clone, Debug)]
pub struct SmartAttribute {
    pub id: u8,
    pub name: String,
    pub current: Option<u8>,
    pub worst: Option<u8>,
    pub threshold: Option<u8>,
    pub raw_value: u64,
    pub raw_hex: String,
    pub raw_display: String,
    pub status: AttrStatus,
}

#[derive(Clone, Debug)]
pub struct SmartDrive {
    pub disk_index: u32,
    pub letters: Vec<String>,
    pub model: String,
    pub firmware: String,
    pub serial: String,
    pub capacity_bytes: u64,
    pub interface: String,
    pub transfer_mode: String,
    pub standard: String,
    pub features: String,
    pub rotation: String,
    pub is_nvme: bool,
    pub is_ssd: bool,
    pub health: HealthStatus,
    pub health_pct: Option<u8>,
    pub temp_c: Option<i32>,
    pub power_on_hours: Option<u64>,
    pub power_cycles: Option<u64>,
    pub host_reads_gb: Option<u64>,
    pub host_writes_gb: Option<u64>,
    pub smart_supported: bool,
    pub apm_supported: bool,
    pub apm_enabled: bool,
    pub apm_level: Option<u8>,
    pub aam_supported: bool,
    pub aam_enabled: bool,
    pub aam_level: Option<u8>,
    pub attributes: Vec<SmartAttribute>,
}

#[derive(Clone, Copy, Debug)]
pub struct SmartHistoryPoint {
    pub ts: u64,
    pub temp_c: Option<i32>,
    pub health_pct: Option<u8>,
}

pub fn history_key(d: &SmartDrive) -> String {
    let s: String = d
        .serial
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    if s.is_empty() || s.eq_ignore_ascii_case("NA") {
        format!("disk_{}", d.disk_index)
    } else {
        s
    }
}

fn history_path() -> std::path::PathBuf {
    let base = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    base.join("smart_history.csv")
}

pub fn load_history() -> HashMap<String, Vec<SmartHistoryPoint>> {
    let mut map: HashMap<String, Vec<SmartHistoryPoint>> = HashMap::new();
    let Ok(text) = std::fs::read_to_string(history_path()) else {
        return map;
    };
    for line in text.lines() {
        let mut parts = line.split(',');
        let (Some(ts_s), Some(key), Some(temp_s), Some(health_s)) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let Ok(ts) = ts_s.trim().parse::<u64>() else {
            continue;
        };
        let temp_c = temp_s.trim().parse::<i32>().ok();
        let health_pct = health_s.trim().parse::<u8>().ok();
        let entry = map.entry(key.trim().to_string()).or_default();
        entry.push(SmartHistoryPoint {
            ts,
            temp_c,
            health_pct,
        });
    }
    for v in map.values_mut() {
        if v.len() > 500 {
            let drain = v.len() - 500;
            v.drain(0..drain);
        }
    }
    map
}

pub fn record_history(
    drives: &[SmartDrive],
    history: &mut HashMap<String, Vec<SmartHistoryPoint>>,
) {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if now == 0 {
        return;
    }
    let mut changed = false;
    for d in drives {
        if d.temp_c.is_none() && d.health_pct.is_none() {
            continue;
        }
        let key = history_key(d);
        let entry = history.entry(key).or_default();
        let should_add = entry
            .last()
            .map(|last| now.saturating_sub(last.ts) >= 10)
            .unwrap_or(true);
        if should_add {
            entry.push(SmartHistoryPoint {
                ts: now,
                temp_c: d.temp_c,
                health_pct: d.health_pct,
            });
            if entry.len() > 500 {
                let drain = entry.len() - 500;
                entry.drain(0..drain);
            }
            changed = true;
        }
    }
    if changed {
        let mut out = String::new();
        for (key, pts) in history.iter() {
            for pt in pts {
                let ts_s = pt.ts;
                let t_s = pt.temp_c.map(|v| v.to_string()).unwrap_or_default();
                let h_s = pt.health_pct.map(|v| v.to_string()).unwrap_or_default();
                out.push_str(&format!("{},{},{},{}\n", ts_s, key, t_s, h_s));
            }
        }
        let _ = std::fs::write(history_path(), out);
    }
}

/// Execute ATA SET FEATURES (0xEF) with no data transfer for AAM / APM control.
fn ata_set_features(disk_index: u32, subcommand: u8, sector_count: u8) -> Result<(), String> {
    let dev_path = format!(r"\\.\PhysicalDrive{}", disk_index);
    let h = open_device(&dev_path, FILE_GENERIC_READ | FILE_GENERIC_WRITE)
        .ok_or_else(|| format!("Failed to open {}", dev_path))?;
    let _guard = HandleGuard(h);

    let hdr_size = std::mem::size_of::<AtaPassThroughEx>();
    let mut hdr = AtaPassThroughEx {
        length: hdr_size as u16,
        ata_flags: 0, // no data transfer
        path_id: 0,
        target_id: 0,
        lun: 0,
        reserved_as_uchar: 0,
        data_transfer_length: 0,
        time_out_value: 5,
        reserved_as_ulong: 0,
        data_buffer_offset: hdr_size,
        previous_task_file: [0; 8],
        current_task_file: [0; 8],
    };
    hdr.current_task_file[0] = subcommand;
    hdr.current_task_file[1] = sector_count;
    hdr.current_task_file[5] = 0xA0;
    hdr.current_task_file[6] = 0xEF; // SET FEATURES

    let mut returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            h,
            IOCTL_ATA_PASS_THROUGH,
            &mut hdr as *mut _ as *mut _,
            hdr_size as u32,
            &mut hdr as *mut _ as *mut _,
            hdr_size as u32,
            &mut returned,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        return Err("IOCTL_ATA_PASS_THROUGH (SET FEATURES) failed".to_string());
    }
    // ATA status register bit 0 == ERR
    if (hdr.current_task_file[6] & 0x01) != 0 {
        return Err(format!(
            "Drive rejected SET FEATURES (err=0x{:02X})",
            hdr.current_task_file[0]
        ));
    }
    Ok(())
}

/// Set or disable Advanced Power Management (APM: level 0x01..=0xFE, None = disable).
pub fn set_apm(disk_index: u32, level: Option<u8>) -> Result<(), String> {
    match level {
        Some(v) => ata_set_features(disk_index, 0x05, v.clamp(0x01, 0xFE)),
        None => ata_set_features(disk_index, 0x85, 0),
    }
}

/// Set or disable Automatic Acoustic Management (AAM: level 0x80..=0xFE, None = disable).
pub fn set_aam(disk_index: u32, level: Option<u8>) -> Result<(), String> {
    match level {
        Some(v) => ata_set_features(disk_index, 0x42, v.clamp(0x80, 0xFE)),
        None => ata_set_features(disk_index, 0xC2, 0),
    }
}

impl SmartDrive {
    pub fn letters_display(&self) -> String {
        if self.letters.is_empty() {
            format!("Disk {}", self.disk_index)
        } else {
            self.letters.join(" ")
        }
    }

    pub fn capacity_display(&self) -> String {
        let gb = self.capacity_bytes as f64 / 1_000_000_000.0;
        if gb >= 1000.0 {
            format!("{:.1} GB ({:.2} TB)", gb, gb / 1000.0)
        } else if gb >= 1.0 {
            format!("{:.1} GB", gb)
        } else {
            "N/A".to_string()
        }
    }
}

pub fn scan_async() -> Receiver<Vec<SmartDrive>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let list = enumerate_smart_drives();
        let _ = tx.send(list);
    });
    rx
}

pub fn format_report(d: &SmartDrive) -> String {
    let mut out = String::new();
    out.push_str(&format!("Model          : {}\r\n", d.model));
    out.push_str(&format!("Drive Letters  : {}\r\n", d.letters_display()));
    out.push_str(&format!("Firmware       : {}\r\n", d.firmware));
    out.push_str(&format!("Serial Number  : {}\r\n", d.serial));
    out.push_str(&format!("Capacity       : {}\r\n", d.capacity_display()));
    out.push_str(&format!("Interface      : {}\r\n", d.interface));
    out.push_str(&format!("Transfer Mode  : {}\r\n", d.transfer_mode));
    out.push_str(&format!("Standard       : {}\r\n", d.standard));
    out.push_str(&format!("Rotation Rate  : {}\r\n", d.rotation));
    if !d.features.is_empty() {
        out.push_str(&format!("Features       : {}\r\n", d.features));
    }
    let health_str = match (d.health, d.health_pct) {
        (HealthStatus::Good, Some(p)) => format!("Good ({}%)", p),
        (HealthStatus::Good, None) => "Good".to_string(),
        (HealthStatus::Caution, Some(p)) => format!("Caution ({}%)", p),
        (HealthStatus::Caution, None) => "Caution".to_string(),
        (HealthStatus::Bad, Some(p)) => format!("Bad ({}%)", p),
        (HealthStatus::Bad, None) => "Bad".to_string(),
        (HealthStatus::Unknown, _) => "Unknown".to_string(),
    };
    out.push_str(&format!("Health Status  : {}\r\n", health_str));
    if let Some(t) = d.temp_c {
        out.push_str(&format!("Temperature    : {} C\r\n", t));
    }
    if let Some(c) = d.power_cycles {
        out.push_str(&format!("Power On Count : {} count\r\n", c));
    }
    if let Some(h) = d.power_on_hours {
        out.push_str(&format!("Power On Hours : {} hours\r\n", h));
    }
    if let Some(r) = d.host_reads_gb {
        out.push_str(&format!("Total Host Reads  : {} GB\r\n", r));
    }
    if let Some(w) = d.host_writes_gb {
        out.push_str(&format!("Total Host Writes : {} GB\r\n", w));
    }
    if !d.attributes.is_empty() {
        out.push_str("\r\n-- S.M.A.R.T. Attributes --\r\n");
        if d.is_nvme {
            out.push_str("ID  Attribute Name                             Raw Value\r\n");
            for a in &d.attributes {
                out.push_str(&format!(
                    "{:02X}  {:<42} {}\r\n",
                    a.id, a.name, a.raw_display
                ));
            }
        } else {
            out.push_str("ID  Cur Wor Thr  Raw Values       Attribute Name\r\n");
            for a in &d.attributes {
                out.push_str(&format!(
                    "{:02X}  {:>3} {:>3} {:>3}  {:012X}     {}\r\n",
                    a.id,
                    a.current.unwrap_or(0),
                    a.worst.unwrap_or(0),
                    a.threshold.unwrap_or(0),
                    a.raw_value,
                    a.name
                ));
            }
        }
    }
    out
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn open_device(path: &str, access: u32) -> Option<HANDLE> {
    let w = wide(path);
    let h = unsafe {
        CreateFileW(
            w.as_ptr(),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        )
    };
    if h == INVALID_HANDLE_VALUE || h.is_null() {
        None
    } else {
        Some(h)
    }
}

struct HandleGuard(HANDLE);
impl Drop for HandleGuard {
    fn drop(&mut self) {
        if self.0 != INVALID_HANDLE_VALUE && !self.0.is_null() {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

/// Map physical disk index -> sorted list of logical drive letters ("C:", "D:", ...).
fn map_letters_to_physical_disks() -> HashMap<u32, Vec<String>> {
    #[repr(C)]
    struct StorageDeviceNumber {
        device_type: u32,
        device_number: u32,
        partition_number: u32,
    }

    let mut map: HashMap<u32, Vec<String>> = HashMap::new();
    let mask = unsafe { GetLogicalDrives() };
    for i in 0..26u32 {
        if (mask & (1 << i)) == 0 {
            continue;
        }
        let ch = (b'A' + i as u8) as char;
        let path = format!(r"\\.\{}:", ch);
        let Some(h) = open_device(&path, 0) else {
            continue;
        };
        let _guard = HandleGuard(h);
        let mut sdn = StorageDeviceNumber {
            device_type: 0,
            device_number: 0,
            partition_number: 0,
        };
        let mut returned = 0u32;
        let ok = unsafe {
            DeviceIoControl(
                h,
                IOCTL_STORAGE_GET_DEVICE_NUMBER,
                std::ptr::null(),
                0,
                &mut sdn as *mut _ as *mut _,
                std::mem::size_of::<StorageDeviceNumber>() as u32,
                &mut returned,
                std::ptr::null_mut(),
            )
        };
        if ok != 0 && sdn.device_type == 7 {
            // FILE_DEVICE_DISK == 7
            map.entry(sdn.device_number)
                .or_default()
                .push(format!("{}:", ch));
        }
    }
    map
}

#[derive(Default)]
struct BasicStorageDesc {
    vendor: String,
    product: String,
    revision: String,
    serial: String,
    bus_type: u32,
}

fn read_cstr(buf: &[u8], offset: u32) -> String {
    let off = offset as usize;
    if off == 0 || off >= buf.len() {
        return String::new();
    }
    let slice = &buf[off..];
    let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
    String::from_utf8_lossy(&slice[..end]).trim().to_string()
}

fn query_basic_descriptor(h: HANDLE) -> Option<BasicStorageDesc> {
    #[repr(C)]
    struct StoragePropertyQuery {
        property_id: u32,
        query_type: u32,
        additional_parameters: [u8; 1],
    }

    let query = StoragePropertyQuery {
        property_id: STORAGE_DEVICE_PROPERTY,
        query_type: PROPERTY_STANDARD_QUERY,
        additional_parameters: [0],
    };
    let mut buf = vec![0u8; 4096];
    let mut returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            h,
            IOCTL_STORAGE_QUERY_PROPERTY,
            &query as *const _ as *const _,
            std::mem::size_of::<StoragePropertyQuery>() as u32,
            buf.as_mut_ptr() as *mut _,
            buf.len() as u32,
            &mut returned,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 || returned < 40 {
        return None;
    }
    let vendor_off = u32::from_le_bytes(buf[12..16].try_into().ok()?);
    let product_off = u32::from_le_bytes(buf[16..20].try_into().ok()?);
    let rev_off = u32::from_le_bytes(buf[20..24].try_into().ok()?);
    let serial_off = u32::from_le_bytes(buf[24..28].try_into().ok()?);
    let bus_type = u32::from_le_bytes(buf[28..32].try_into().ok()?);

    Some(BasicStorageDesc {
        vendor: read_cstr(&buf, vendor_off),
        product: read_cstr(&buf, product_off),
        revision: read_cstr(&buf, rev_off),
        serial: read_cstr(&buf, serial_off),
        bus_type,
    })
}

fn query_disk_length(h: HANDLE) -> u64 {
    let mut length: i64 = 0;
    let mut returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            h,
            IOCTL_DISK_GET_LENGTH_INFO,
            std::ptr::null(),
            0,
            &mut length as *mut _ as *mut _,
            std::mem::size_of::<i64>() as u32,
            &mut returned,
            std::ptr::null_mut(),
        )
    };
    if ok != 0 && length > 0 {
        length as u64
    } else {
        0
    }
}

fn query_is_ssd_seek_penalty(h: HANDLE) -> bool {
    #[repr(C)]
    struct StoragePropertyQuery {
        property_id: u32,
        query_type: u32,
        additional_parameters: [u8; 1],
    }
    #[repr(C)]
    struct SeekPenaltyDesc {
        version: u32,
        size: u32,
        incurs_seek_penalty: u8,
    }
    let query = StoragePropertyQuery {
        property_id: STORAGE_DEVICE_SEEK_PENALTY_PROPERTY,
        query_type: PROPERTY_STANDARD_QUERY,
        additional_parameters: [0],
    };
    let mut desc = SeekPenaltyDesc {
        version: 0,
        size: 0,
        incurs_seek_penalty: 0,
    };
    let mut returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            h,
            IOCTL_STORAGE_QUERY_PROPERTY,
            &query as *const _ as *const _,
            std::mem::size_of::<StoragePropertyQuery>() as u32,
            &mut desc as *mut _ as *mut _,
            std::mem::size_of::<SeekPenaltyDesc>() as u32,
            &mut returned,
            std::ptr::null_mut(),
        )
    };
    if ok != 0 && returned as usize >= std::mem::size_of::<SeekPenaltyDesc>() {
        desc.incurs_seek_penalty == 0
    } else {
        false
    }
}

fn bus_type_name(bus: u32) -> &'static str {
    match bus {
        1 => "SCSI",
        2 => "ATAPI",
        3 => "ATA",
        7 => "USB",
        8 => "RAID",
        10 => "SAS",
        11 => "Serial ATA",
        14 => "Virtual",
        17 => "NVM Express",
        18 => "SCM",
        _ => "Unknown",
    }
}

// ------------------------------------------------------------------ NVMe IOCTL

#[repr(C)]
struct StorageProtocolSpecificData {
    protocol_type: u32,
    data_type: u32,
    protocol_data_request_value: u32,
    protocol_data_request_sub_value: u32,
    protocol_data_offset: u32,
    protocol_data_length: u32,
    fixed_protocol_return_data: u32,
    protocol_data_request_sub_value2: u32,
    protocol_data_request_sub_value3: u32,
    protocol_data_request_sub_value4: u32,
}

#[repr(C)]
struct StorageProtocolQueryHeader {
    property_id: u32,
    query_type: u32,
    protocol_specific: StorageProtocolSpecificData,
}

fn nvme_protocol_query(
    h: HANDLE,
    property_id: u32,
    data_type: u32,
    req_value: u32,
    req_sub_value: u32,
    data_len: usize,
) -> Option<Vec<u8>> {
    // STORAGE_PROPERTY_QUERY (8 bytes header) + STORAGE_PROTOCOL_SPECIFIC_DATA (40 bytes) = 48 bytes
    let header_size = std::mem::size_of::<StorageProtocolQueryHeader>();
    let total_size = header_size + data_len;
    let mut buf = vec![0u8; total_size];

    let hdr = StorageProtocolQueryHeader {
        property_id,
        query_type: PROPERTY_STANDARD_QUERY,
        protocol_specific: StorageProtocolSpecificData {
            protocol_type: PROTOCOL_TYPE_NVME,
            data_type,
            protocol_data_request_value: req_value,
            protocol_data_request_sub_value: req_sub_value,
            protocol_data_offset: std::mem::size_of::<StorageProtocolSpecificData>() as u32,
            protocol_data_length: data_len as u32,
            fixed_protocol_return_data: 0,
            protocol_data_request_sub_value2: 0,
            protocol_data_request_sub_value3: 0,
            protocol_data_request_sub_value4: 0,
        },
    };
    unsafe {
        std::ptr::copy_nonoverlapping(
            &hdr as *const _ as *const u8,
            buf.as_mut_ptr(),
            header_size,
        );
    }

    let mut returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            h,
            IOCTL_STORAGE_QUERY_PROPERTY,
            buf.as_ptr() as *const _,
            total_size as u32,
            buf.as_mut_ptr() as *mut _,
            total_size as u32,
            &mut returned,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 || (returned as usize) < header_size {
        return None;
    }

    // Output starts with STORAGE_PROTOCOL_DATA_DESCRIPTOR:
    // Version(4) + Size(4) + STORAGE_PROTOCOL_SPECIFIC_DATA(40) = 48 bytes
    let desc_data_offset = u32::from_le_bytes(buf[24..28].try_into().ok()?) as usize;
    let desc_data_len = u32::from_le_bytes(buf[28..32].try_into().ok()?) as usize;
    // ProtocolDataOffset is relative to the start of ProtocolSpecificData (byte 8)
    let payload_start = 8usize.saturating_add(desc_data_offset);
    let payload_end = payload_start.saturating_add(desc_data_len);
    if desc_data_len == 0 || payload_end > buf.len() {
        return None;
    }
    Some(buf[payload_start..payload_end].to_vec())
}

fn query_nvme_identify(h: HANDLE) -> Option<Vec<u8>> {
    nvme_protocol_query(
        h,
        STORAGE_ADAPTER_PROTOCOL_SPECIFIC_PROPERTY,
        NVME_DATA_TYPE_IDENTIFY,
        1, // NVME_IDENTIFY_CNS_CONTROLLER
        0,
        4096,
    )
    .or_else(|| {
        nvme_protocol_query(
            h,
            STORAGE_DEVICE_PROTOCOL_SPECIFIC_PROPERTY,
            NVME_DATA_TYPE_IDENTIFY,
            1,
            0,
            4096,
        )
    })
}

fn query_nvme_smart_log(h: HANDLE) -> Option<Vec<u8>> {
    let attempts = [
        (STORAGE_ADAPTER_PROTOCOL_SPECIFIC_PROPERTY, 0u32),
        (STORAGE_ADAPTER_PROTOCOL_SPECIFIC_PROPERTY, 0xFFFF_FFFFu32),
        (STORAGE_DEVICE_PROTOCOL_SPECIFIC_PROPERTY, 0u32),
        (STORAGE_DEVICE_PROTOCOL_SPECIFIC_PROPERTY, 0xFFFF_FFFFu32),
    ];
    for (prop_id, sub_val) in attempts {
        if let Some(data) = nvme_protocol_query(
            h,
            prop_id,
            NVME_DATA_TYPE_LOG_PAGE,
            0x02, // NVME_LOG_PAGE_HEALTH_INFO
            sub_val,
            512,
        ) {
            if data.len() >= 192 {
                return Some(data);
            }
        }
    }
    None
}

fn le_u128(slice: &[u8]) -> u128 {
    let mut arr = [0u8; 16];
    arr.copy_from_slice(&slice[..16]);
    u128::from_le_bytes(arr)
}

fn clean_ascii(slice: &[u8]) -> String {
    let s: String = slice
        .iter()
        .map(|&b| if (0x20..=0x7E).contains(&b) { b as char } else { ' ' })
        .collect();
    s.trim().to_string()
}

fn populate_nvme(h: HANDLE, drive: &mut SmartDrive) -> bool {
    let id_data = query_nvme_identify(h);
    let log_data = query_nvme_smart_log(h);
    apply_nvme_data(id_data, log_data, None, drive)
}

fn is_valid_nvme_identify(buf: &[u8]) -> bool {
    if buf.len() < 72 {
        return false;
    }
    let model = clean_ascii(&buf[24..64]);
    model.len() >= 2 && model.bytes().any(|b| b.is_ascii_alphanumeric())
}

fn is_valid_nvme_smart_log(buf: &[u8]) -> bool {
    if buf.len() < 192 || buf.iter().all(|&b| b == 0) {
        return false;
    }
    let temp_k = u16::from_le_bytes([buf[1], buf[2]]);
    let avail_spare = buf[3];
    // Sanity check: realistic Kelvin temperature (or 0 if sensor absent) and spare <= 100
    (temp_k == 0 || (200..=450).contains(&temp_k)) && avail_spare <= 100
}

fn scsi_direct_exec(
    h: HANDLE,
    cdb: &[u8],
    data_in: u8,
    data: &mut [u8],
) -> bool {
    let mut req = ScsiPassThroughDirectWithSense {
        sptd: ScsiPassThroughDirect {
            length: std::mem::size_of::<ScsiPassThroughDirect>() as u16,
            scsi_status: 0,
            path_id: 0,
            target_id: 0,
            lun: 0,
            cdb_length: cdb.len() as u8,
            sense_info_length: 32,
            data_in,
            data_transfer_length: data.len() as u32,
            time_out_value: 5,
            data_buffer: if data.is_empty() {
                std::ptr::null_mut()
            } else {
                data.as_mut_ptr() as *mut _
            },
            sense_info_offset: std::mem::size_of::<ScsiPassThroughDirect>() as u32,
            cdb: [0; 16],
        },
        sense: [0; 32],
    };
    let n = cdb.len().min(16);
    req.sptd.cdb[..n].copy_from_slice(&cdb[..n]);
    let mut returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            h,
            IOCTL_SCSI_PASS_THROUGH_DIRECT,
            &mut req as *mut _ as *mut _,
            std::mem::size_of::<ScsiPassThroughDirectWithSense>() as u32,
            &mut req as *mut _ as *mut _,
            std::mem::size_of::<ScsiPassThroughDirectWithSense>() as u32,
            &mut returned,
            std::ptr::null_mut(),
        )
    };
    ok != 0 && req.sptd.scsi_status == 0
}

/// Realtek RTL9210 / RTL9210B USB-NVMe bridge (SCSI opcode 0xE4).
fn usb_nvme_rtl9210_admin_read(
    h: HANDLE,
    opcode: u8,
    cdw10: u32,
    nsid: u32,
    len: usize,
) -> Option<Vec<u8>> {
    let mut cdb = [0u8; 16];
    cdb[0] = 0xE4;
    cdb[3] = opcode;
    cdb[4..8].copy_from_slice(&cdw10.to_le_bytes());
    cdb[12..16].copy_from_slice(&nsid.to_le_bytes());
    let mut data = vec![0u8; len];
    if scsi_direct_exec(h, &cdb, SCSI_IOCTL_DATA_IN, &mut data) {
        Some(data)
    } else {
        None
    }
}

/// ASMedia ASM2362 / ASM2364 USB-NVMe bridge (SCSI opcode 0xE6).
fn usb_nvme_asmedia_admin_read(
    h: HANDLE,
    opcode: u8,
    cdw10: u32,
    nsid: u32,
    len: usize,
) -> Option<Vec<u8>> {
    let mut cdb = [0u8; 16];
    cdb[0] = 0xE6;
    cdb[1] = opcode;
    cdb[3..7].copy_from_slice(&cdw10.to_le_bytes());
    cdb[12..16].copy_from_slice(&nsid.to_be_bytes());
    let mut data = vec![0u8; len];
    if scsi_direct_exec(h, &cdb, SCSI_IOCTL_DATA_IN, &mut data) {
        Some(data)
    } else {
        None
    }
}

/// JMicron JMS583 USB-NVMe bridge (SCSI opcode 0xA1: Write payload -> Execute -> Read data).
fn usb_nvme_jms583_admin_read(
    h: HANDLE,
    opcode: u8,
    cdw10: u32,
    nsid: u32,
    len: usize,
) -> Option<Vec<u8>> {
    // 1) Write 512-byte NVMe command payload
    let mut payload = [0u8; 512];
    payload[0..4].copy_from_slice(b"NVME");
    payload[8] = opcode;
    payload[12..16].copy_from_slice(&nsid.to_le_bytes());
    payload[48..52].copy_from_slice(&cdw10.to_le_bytes());

    let mut cdb_wr = [0u8; 12];
    cdb_wr[0] = 0xA1;
    cdb_wr[1] = 0x80; // DMA Out (write command payload)
    cdb_wr[3] = ((512usize >> 16) & 0xFF) as u8;
    cdb_wr[4] = ((512usize >> 8) & 0xFF) as u8;
    cdb_wr[5] = (512usize & 0xFF) as u8;
    if !scsi_direct_exec(h, &cdb_wr, SCSI_IOCTL_DATA_OUT, &mut payload) {
        return None;
    }

    // 2) Execute command
    let mut cdb_ex = [0u8; 12];
    cdb_ex[0] = 0xA1;
    cdb_ex[1] = 0x0F;
    let mut empty = [];
    if !scsi_direct_exec(h, &cdb_ex, SCSI_IOCTL_DATA_UNSPECIFIED, &mut empty) {
        return None;
    }

    // 3) Read response payload
    let mut cdb_rd = [0u8; 12];
    cdb_rd[0] = 0xA1;
    cdb_rd[1] = 0x82; // DMA In (read response)
    cdb_rd[3] = ((len >> 16) & 0xFF) as u8;
    cdb_rd[4] = ((len >> 8) & 0xFF) as u8;
    cdb_rd[5] = (len & 0xFF) as u8;
    let mut data = vec![0u8; len];
    if scsi_direct_exec(h, &cdb_rd, SCSI_IOCTL_DATA_IN, &mut data) {
        Some(data)
    } else {
        None
    }
}

/// Try the 3 major USB-NVMe bridges (Realtek RTL9210, ASMedia ASM236x, JMicron JMS583).
fn populate_usb_nvme(h: HANDLE, drive: &mut SmartDrive) -> bool {
    // Get Log Page CDW10: LID = 0x02 (SMART/Health), NUMDL = (512/4 - 1) = 127 = 0x7F -> 0x007F_0002
    const SMART_CDW10: u32 = 0x007F_0002;
    const IDENT_CDW10: u32 = 0x0000_0001; // CNS = 1 (Controller)

    type BridgeFn = fn(HANDLE, u8, u32, u32, usize) -> Option<Vec<u8>>;
    let bridges: [(&str, BridgeFn); 3] = [
        ("USB (NVMe / RTL9210)", usb_nvme_rtl9210_admin_read),
        ("USB (NVMe / ASM236x)", usb_nvme_asmedia_admin_read),
        ("USB (NVMe / JMS583)", usb_nvme_jms583_admin_read),
    ];

    for (iface_name, func) in bridges {
        let log_data = func(h, 0x02, SMART_CDW10, 0xFFFF_FFFF, 512)
            .filter(|b| is_valid_nvme_smart_log(b))
            .or_else(|| func(h, 0x02, SMART_CDW10, 0, 512).filter(|b| is_valid_nvme_smart_log(b)));
        let id_data = func(h, 0x06, IDENT_CDW10, 0, 4096).filter(|b| is_valid_nvme_identify(b));

        if log_data.is_some() || id_data.is_some() {
            return apply_nvme_data(id_data, log_data, Some(iface_name), drive);
        }
    }
    false
}

fn apply_nvme_data(
    id_data: Option<Vec<u8>>,
    log_data: Option<Vec<u8>>,
    interface_override: Option<&str>,
    drive: &mut SmartDrive,
) -> bool {
    if id_data.is_none() && log_data.is_none() {
        return false;
    }
    drive.is_nvme = true;
    drive.is_ssd = true;
    drive.interface = interface_override.unwrap_or("NVM Express").to_string();
    drive.rotation = "SSD".to_string();
    drive.features = "S.M.A.R.T., TRIM, VolatileWriteCache".to_string();

    if let Some(id) = id_data {
        if id.len() >= 84 {
            let serial = clean_ascii(&id[4..24]);
            let model = clean_ascii(&id[24..64]);
            let fw = clean_ascii(&id[64..72]);
            if !serial.is_empty() {
                drive.serial = serial;
            }
            if !model.is_empty() {
                drive.model = model;
            }
            if !fw.is_empty() {
                drive.firmware = fw;
            }
            let ver = u32::from_le_bytes(id[80..84].try_into().unwrap_or([0; 4]));
            if ver > 0 {
                let maj = (ver >> 16) & 0xFFFF;
                let min = (ver >> 8) & 0xFF;
                let ter = ver & 0xFF;
                if ter > 0 {
                    drive.standard = format!("NVM Express {}.{}.{}", maj, min, ter);
                } else {
                    drive.standard = format!("NVM Express {}.{}", maj, min);
                }
            } else {
                drive.standard = "NVM Express".to_string();
            }
        }
    } else if drive.standard.is_empty() {
        drive.standard = "NVM Express".to_string();
    }
    if drive.transfer_mode.is_empty() || drive.transfer_mode == "N/A" {
        drive.transfer_mode = "PCIe / NVMe".to_string();
    }

    if let Some(log) = log_data {
        drive.smart_supported = true;
        let crit_warn = log[0];
        let temp_k = u16::from_le_bytes([log[1], log[2]]);
        let temp_c = if temp_k >= 200 && temp_k <= 450 {
            Some(temp_k as i32 - 273)
        } else {
            None
        };
        let avail_spare = log[3];
        let spare_thresh = log[4];
        let pct_used = log[5];
        let data_read = le_u128(&log[32..48]);
        let data_written = le_u128(&log[48..64]);
        let host_read_cmds = le_u128(&log[64..80]);
        let host_write_cmds = le_u128(&log[80..96]);
        let busy_time = le_u128(&log[96..112]);
        let power_cycles = le_u128(&log[112..128]);
        let power_on_hours = le_u128(&log[128..144]);
        let unsafe_shutdowns = le_u128(&log[144..160]);
        let media_errors = le_u128(&log[160..176]);
        let err_log_entries = le_u128(&log[176..192]);

        let health_pct = 100u8.saturating_sub(pct_used);
        drive.health_pct = Some(health_pct);
        drive.temp_c = temp_c;
        drive.power_cycles = Some(power_cycles as u64);
        drive.power_on_hours = Some(power_on_hours as u64);
        // 1 Data Unit = 1,000 * 512 bytes = 512,000 bytes; 1 GiB = 1,073,741,824 bytes
        let read_gib = (data_read * 512_000) / 1_073_741_824;
        let write_gib = (data_written * 512_000) / 1_073_741_824;
        drive.host_reads_gb = Some(read_gib as u64);
        drive.host_writes_gb = Some(write_gib as u64);

        drive.health = if crit_warn != 0 || avail_spare < spare_thresh || health_pct == 0 {
            HealthStatus::Bad
        } else if health_pct <= 10 || media_errors > 0 {
            HealthStatus::Caution
        } else {
            HealthStatus::Good
        };

        let mut attrs = Vec::with_capacity(24);
        attrs.push(SmartAttribute {
            id: 0x01,
            name: attr_name(1, true, 0x01).to_string(),
            current: None,
            worst: None,
            threshold: None,
            raw_value: crit_warn as u64,
            raw_hex: format!("{:016X}", crit_warn),
            raw_display: format!("0x{:02X}", crit_warn),
            status: if crit_warn != 0 { AttrStatus::Bad } else { AttrStatus::Normal },
        });
        attrs.push(SmartAttribute {
            id: 0x02,
            name: attr_name(1, true, 0x02).to_string(),
            current: None,
            worst: None,
            threshold: None,
            raw_value: temp_k as u64,
            raw_hex: format!("{:016X}", temp_k),
            raw_display: match temp_c {
                Some(c) => format!("{} °C ({} K)", c, temp_k),
                None => format!("{} K", temp_k),
            },
            status: match temp_c {
                Some(c) if c >= 70 => AttrStatus::Bad,
                Some(c) if c >= 55 => AttrStatus::Caution,
                _ => AttrStatus::Normal,
            },
        });
        attrs.push(SmartAttribute {
            id: 0x03,
            name: attr_name(1, true, 0x03).to_string(),
            current: None,
            worst: None,
            threshold: None,
            raw_value: avail_spare as u64,
            raw_hex: format!("{:016X}", avail_spare),
            raw_display: format!("{}%", avail_spare),
            status: if avail_spare < spare_thresh {
                AttrStatus::Bad
            } else if avail_spare <= spare_thresh.saturating_add(10) {
                AttrStatus::Caution
            } else {
                AttrStatus::Normal
            },
        });
        attrs.push(SmartAttribute {
            id: 0x04,
            name: attr_name(1, true, 0x04).to_string(),
            current: None,
            worst: None,
            threshold: None,
            raw_value: spare_thresh as u64,
            raw_hex: format!("{:016X}", spare_thresh),
            raw_display: format!("{}%", spare_thresh),
            status: AttrStatus::Normal,
        });
        attrs.push(SmartAttribute {
            id: 0x05,
            name: attr_name(1, true, 0x05).to_string(),
            current: None,
            worst: None,
            threshold: None,
            raw_value: pct_used as u64,
            raw_hex: format!("{:016X}", pct_used),
            raw_display: format!("{}%", pct_used),
            status: if pct_used >= 100 {
                AttrStatus::Bad
            } else if pct_used >= 90 {
                AttrStatus::Caution
            } else {
                AttrStatus::Normal
            },
        });
        attrs.push(SmartAttribute {
            id: 0x06,
            name: attr_name(1, true, 0x06).to_string(),
            current: None,
            worst: None,
            threshold: None,
            raw_value: data_read as u64,
            raw_hex: format!("{:016X}", data_read),
            raw_display: format!(
                "{} ({} GB)",
                fmt_u128_commas(data_read),
                fmt_u128_commas(read_gib)
            ),
            status: AttrStatus::Normal,
        });
        attrs.push(SmartAttribute {
            id: 0x07,
            name: attr_name(1, true, 0x07).to_string(),
            current: None,
            worst: None,
            threshold: None,
            raw_value: data_written as u64,
            raw_hex: format!("{:016X}", data_written),
            raw_display: format!(
                "{} ({} GB)",
                fmt_u128_commas(data_written),
                fmt_u128_commas(write_gib)
            ),
            status: AttrStatus::Normal,
        });
        attrs.push(SmartAttribute {
            id: 0x08,
            name: attr_name(1, true, 0x08).to_string(),
            current: None,
            worst: None,
            threshold: None,
            raw_value: host_read_cmds as u64,
            raw_hex: format!("{:016X}", host_read_cmds),
            raw_display: fmt_u128_commas(host_read_cmds),
            status: AttrStatus::Normal,
        });
        attrs.push(SmartAttribute {
            id: 0x09,
            name: attr_name(1, true, 0x09).to_string(),
            current: None,
            worst: None,
            threshold: None,
            raw_value: host_write_cmds as u64,
            raw_hex: format!("{:016X}", host_write_cmds),
            raw_display: fmt_u128_commas(host_write_cmds),
            status: AttrStatus::Normal,
        });
        attrs.push(SmartAttribute {
            id: 0x0A,
            name: attr_name(1, true, 0x0A).to_string(),
            current: None,
            worst: None,
            threshold: None,
            raw_value: busy_time as u64,
            raw_hex: format!("{:016X}", busy_time),
            raw_display: format!("{} min", fmt_u128_commas(busy_time)),
            status: AttrStatus::Normal,
        });
        attrs.push(SmartAttribute {
            id: 0x0B,
            name: attr_name(1, true, 0x0B).to_string(),
            current: None,
            worst: None,
            threshold: None,
            raw_value: power_cycles as u64,
            raw_hex: format!("{:016X}", power_cycles),
            raw_display: fmt_u128_commas(power_cycles),
            status: AttrStatus::Normal,
        });
        attrs.push(SmartAttribute {
            id: 0x0C,
            name: attr_name(1, true, 0x0C).to_string(),
            current: None,
            worst: None,
            threshold: None,
            raw_value: power_on_hours as u64,
            raw_hex: format!("{:016X}", power_on_hours),
            raw_display: format!("{} h", fmt_u128_commas(power_on_hours)),
            status: AttrStatus::Normal,
        });
        attrs.push(SmartAttribute {
            id: 0x0D,
            name: attr_name(1, true, 0x0D).to_string(),
            current: None,
            worst: None,
            threshold: None,
            raw_value: unsafe_shutdowns as u64,
            raw_hex: format!("{:016X}", unsafe_shutdowns),
            raw_display: fmt_u128_commas(unsafe_shutdowns),
            status: AttrStatus::Normal,
        });
        attrs.push(SmartAttribute {
            id: 0x0E,
            name: attr_name(1, true, 0x0E).to_string(),
            current: None,
            worst: None,
            threshold: None,
            raw_value: media_errors as u64,
            raw_hex: format!("{:016X}", media_errors),
            raw_display: fmt_u128_commas(media_errors),
            status: if media_errors > 0 {
                AttrStatus::Caution
            } else {
                AttrStatus::Normal
            },
        });
        attrs.push(SmartAttribute {
            id: 0x0F,
            name: attr_name(1, true, 0x0F).to_string(),
            current: None,
            worst: None,
            threshold: None,
            raw_value: err_log_entries as u64,
            raw_hex: format!("{:016X}", err_log_entries),
            raw_display: fmt_u128_commas(err_log_entries),
            status: AttrStatus::Normal,
        });

        // NVMe 1.2+ extended health fields
        if log.len() >= 200 {
            let warn_time = u32::from_le_bytes(log[192..196].try_into().unwrap_or([0; 4])) as u64;
            let crit_time = u32::from_le_bytes(log[196..200].try_into().unwrap_or([0; 4])) as u64;
            attrs.push(SmartAttribute {
                id: 0x10,
                name: attr_name(1, true, 0x10).to_string(),
                current: None,
                worst: None,
                threshold: None,
                raw_value: warn_time,
                raw_hex: format!("{:016X}", warn_time),
                raw_display: format!("{} min", fmt_u128_commas(warn_time as u128)),
                status: AttrStatus::Normal,
            });
            attrs.push(SmartAttribute {
                id: 0x11,
                name: attr_name(1, true, 0x11).to_string(),
                current: None,
                worst: None,
                threshold: None,
                raw_value: crit_time,
                raw_hex: format!("{:016X}", crit_time),
                raw_display: format!("{} min", fmt_u128_commas(crit_time as u128)),
                status: if crit_time > 0 { AttrStatus::Caution } else { AttrStatus::Normal },
            });
        }
        if log.len() >= 216 {
            for s in 0..8usize {
                let off = 200 + s * 2;
                let k = u16::from_le_bytes([log[off], log[off + 1]]);
                if k > 0 {
                    let id = 0x12 + s as u8;
                    let c = k as i32 - 273;
                    attrs.push(SmartAttribute {
                        id,
                        name: attr_name(1, true, id).to_string(),
                        current: None,
                        worst: None,
                        threshold: None,
                        raw_value: k as u64,
                        raw_hex: format!("{:016X}", k),
                        raw_display: format!("{} °C ({} K)", c, k),
                        status: if c >= 70 {
                            AttrStatus::Bad
                        } else if c >= 55 {
                            AttrStatus::Caution
                        } else {
                            AttrStatus::Normal
                        },
                    });
                }
            }
        }
        if log.len() >= 232 {
            let tm1_cnt = u32::from_le_bytes(log[216..220].try_into().unwrap_or([0; 4])) as u64;
            let tm2_cnt = u32::from_le_bytes(log[220..224].try_into().unwrap_or([0; 4])) as u64;
            let tm1_sec = u32::from_le_bytes(log[224..228].try_into().unwrap_or([0; 4])) as u64;
            let tm2_sec = u32::from_le_bytes(log[228..232].try_into().unwrap_or([0; 4])) as u64;
            for (id, val) in [(0x1A, tm1_cnt), (0x1B, tm2_cnt), (0x1C, tm1_sec), (0x1D, tm2_sec)] {
                attrs.push(SmartAttribute {
                    id,
                    name: attr_name(1, true, id).to_string(),
                    current: None,
                    worst: None,
                    threshold: None,
                    raw_value: val,
                    raw_hex: format!("{:016X}", val),
                    raw_display: fmt_u128_commas(val as u128),
                    status: AttrStatus::Normal,
                });
            }
        }

        drive.attributes = attrs;
    }

    true
}

// ------------------------------------------------------------------ ATA / SATA / SAT

#[repr(C)]
struct AtaPassThroughEx {
    length: u16,
    ata_flags: u16,
    path_id: u8,
    target_id: u8,
    lun: u8,
    reserved_as_uchar: u8,
    data_transfer_length: u32,
    time_out_value: u32,
    reserved_as_ulong: u32,
    data_buffer_offset: usize,
    previous_task_file: [u8; 8],
    current_task_file: [u8; 8],
}

fn ata_pass_through_read512(
    h: HANDLE,
    features: u8,
    sector_count: u8,
    lba_low: u8,
    lba_mid: u8,
    lba_high: u8,
    command: u8,
) -> Option<[u8; 512]> {
    let hdr_size = std::mem::size_of::<AtaPassThroughEx>();
    let total = hdr_size + 512;
    let mut buf = vec![0u8; total];

    let mut hdr = AtaPassThroughEx {
        length: hdr_size as u16,
        ata_flags: ATA_FLAGS_DATA_IN,
        path_id: 0,
        target_id: 0,
        lun: 0,
        reserved_as_uchar: 0,
        data_transfer_length: 512,
        time_out_value: 5,
        reserved_as_ulong: 0,
        data_buffer_offset: hdr_size,
        previous_task_file: [0; 8],
        current_task_file: [0; 8],
    };
    hdr.current_task_file[0] = features;
    hdr.current_task_file[1] = sector_count;
    hdr.current_task_file[2] = lba_low;
    hdr.current_task_file[3] = lba_mid;
    hdr.current_task_file[4] = lba_high;
    hdr.current_task_file[5] = 0xA0; // device
    hdr.current_task_file[6] = command;

    unsafe {
        std::ptr::copy_nonoverlapping(
            &hdr as *const _ as *const u8,
            buf.as_mut_ptr(),
            hdr_size,
        );
    }

    let mut returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            h,
            IOCTL_ATA_PASS_THROUGH,
            buf.as_ptr() as *const _,
            total as u32,
            buf.as_mut_ptr() as *mut _,
            total as u32,
            &mut returned,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 || (returned as usize) < total {
        return None;
    }
    let mut out = [0u8; 512];
    out.copy_from_slice(&buf[hdr_size..hdr_size + 512]);
    Some(out)
}

#[repr(C, packed)]
struct IdeRegs {
    features: u8,
    sector_count: u8,
    sector_number: u8,
    cyl_low: u8,
    cyl_high: u8,
    drive_head: u8,
    command: u8,
    reserved: u8,
}

#[repr(C, packed)]
struct SendCmdInParams {
    buffer_size: u32,
    ir_drive_regs: IdeRegs,
    drive_number: u8,
    reserved: [u8; 3],
    dw_reserved: [u32; 4],
    buffer: [u8; 1],
}

fn smart_rcv_drive_data_512(
    h: HANDLE,
    disk_index: u32,
    features: u8,
    lba_mid: u8,
    lba_high: u8,
    command: u8,
) -> Option<[u8; 512]> {
    let in_params = SendCmdInParams {
        buffer_size: 512,
        ir_drive_regs: IdeRegs {
            features,
            sector_count: 1,
            sector_number: 1,
            cyl_low: lba_mid,
            cyl_high: lba_high,
            drive_head: 0xA0,
            command,
            reserved: 0,
        },
        drive_number: disk_index as u8,
        reserved: [0; 3],
        dw_reserved: [0; 4],
        buffer: [0],
    };
    // SENDCMDOUTPARAMS = cBufferSize(4) + DRIVERSTATUS(12) + bBuffer(512) = 528 bytes
    let mut out_buf = [0u8; 16 + 512];
    let mut returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            h,
            SMART_RCV_DRIVE_DATA,
            &in_params as *const _ as *const _,
            (std::mem::size_of::<SendCmdInParams>() - 1) as u32,
            out_buf.as_mut_ptr() as *mut _,
            out_buf.len() as u32,
            &mut returned,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 || (returned as usize) < 16 + 512 {
        return None;
    }
    let mut out = [0u8; 512];
    out.copy_from_slice(&out_buf[16..16 + 512]);
    Some(out)
}

#[repr(C)]
struct ScsiPassThroughDirect {
    length: u16,
    scsi_status: u8,
    path_id: u8,
    target_id: u8,
    lun: u8,
    cdb_length: u8,
    sense_info_length: u8,
    data_in: u8,
    data_transfer_length: u32,
    time_out_value: u32,
    data_buffer: *mut std::ffi::c_void,
    sense_info_offset: u32,
    cdb: [u8; 16],
}

#[repr(C)]
struct ScsiPassThroughDirectWithSense {
    sptd: ScsiPassThroughDirect,
    sense: [u8; 32],
}

fn sat16_read512(
    h: HANDLE,
    features: u8,
    sector_count: u8,
    lba_low: u8,
    lba_mid: u8,
    lba_high: u8,
    command: u8,
) -> Option<[u8; 512]> {
    let mut data = [0u8; 512];
    let mut req = ScsiPassThroughDirectWithSense {
        sptd: ScsiPassThroughDirect {
            length: std::mem::size_of::<ScsiPassThroughDirect>() as u16,
            scsi_status: 0,
            path_id: 0,
            target_id: 0,
            lun: 0,
            cdb_length: 16,
            sense_info_length: 32,
            data_in: SCSI_IOCTL_DATA_IN,
            data_transfer_length: 512,
            time_out_value: 5,
            data_buffer: data.as_mut_ptr() as *mut _,
            sense_info_offset: std::mem::size_of::<ScsiPassThroughDirect>() as u32,
            cdb: [0; 16],
        },
        sense: [0; 32],
    };
    // SAT ATA PASS-THROUGH (16)
    req.sptd.cdb[0] = 0x85;
    req.sptd.cdb[1] = 4 << 1; // PIO Data-In
    req.sptd.cdb[2] = 0x0E; // T_DIR=1 (from device), BYT_BLOK=1, T_LENGTH=2 (sector count)
    req.sptd.cdb[4] = features;
    req.sptd.cdb[6] = sector_count;
    req.sptd.cdb[8] = lba_low;
    req.sptd.cdb[10] = lba_mid;
    req.sptd.cdb[12] = lba_high;
    req.sptd.cdb[13] = 0xA0;
    req.sptd.cdb[14] = command;

    let mut returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            h,
            IOCTL_SCSI_PASS_THROUGH_DIRECT,
            &mut req as *mut _ as *mut _,
            std::mem::size_of::<ScsiPassThroughDirectWithSense>() as u32,
            &mut req as *mut _ as *mut _,
            std::mem::size_of::<ScsiPassThroughDirectWithSense>() as u32,
            &mut returned,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 || req.sptd.scsi_status != 0 {
        return None;
    }
    if data.iter().all(|&b| b == 0) {
        return None;
    }
    Some(data)
}

fn ata_read_sector(
    h: HANDLE,
    disk_index: u32,
    is_usb: bool,
    features: u8,
    sector_count: u8,
    lba_low: u8,
    lba_mid: u8,
    lba_high: u8,
    command: u8,
) -> Option<[u8; 512]> {
    if is_usb {
        sat16_read512(h, features, sector_count, lba_low, lba_mid, lba_high, command)
            .or_else(|| {
                ata_pass_through_read512(
                    h,
                    features,
                    sector_count,
                    lba_low,
                    lba_mid,
                    lba_high,
                    command,
                )
            })
    } else {
        ata_pass_through_read512(
            h,
            features,
            sector_count,
            lba_low,
            lba_mid,
            lba_high,
            command,
        )
        .or_else(|| smart_rcv_drive_data_512(h, disk_index, features, lba_mid, lba_high, command))
        .or_else(|| sat16_read512(h, features, sector_count, lba_low, lba_mid, lba_high, command))
    }
}

fn ata_word(buf: &[u8; 512], word_idx: usize) -> u16 {
    let i = word_idx * 2;
    u16::from_le_bytes([buf[i], buf[i + 1]])
}

fn ata_string(buf: &[u8; 512], start_word: usize, word_count: usize) -> String {
    let mut bytes = Vec::with_capacity(word_count * 2);
    for w in start_word..(start_word + word_count) {
        let i = w * 2;
        bytes.push(buf[i + 1]);
        bytes.push(buf[i]);
    }
    clean_ascii(&bytes)
}

fn populate_ata(h: HANDLE, disk_index: u32, is_usb: bool, drive: &mut SmartDrive) -> bool {
    let ident = ata_read_sector(h, disk_index, is_usb, 0, 1, 0, 0, 0, 0xEC);
    let smart_data = ata_read_sector(h, disk_index, is_usb, 0xD0, 1, 1, 0x4F, 0xC2, 0xB0);
    let smart_thresh = ata_read_sector(h, disk_index, is_usb, 0xD1, 1, 1, 0x4F, 0xC2, 0xB0);
    apply_ata_sectors(ident, smart_data, smart_thresh, drive)
}

fn apply_ata_sectors(
    ident: Option<[u8; 512]>,
    smart_data: Option<[u8; 512]>,
    smart_thresh: Option<[u8; 512]>,
    drive: &mut SmartDrive,
) -> bool {
    if ident.is_none() && smart_data.is_none() {
        return false;
    }

    if let Some(id) = ident {
        let serial = ata_string(&id, 10, 10);
        let fw = ata_string(&id, 23, 4);
        let model = ata_string(&id, 27, 20);
        if !serial.is_empty() {
            drive.serial = serial;
        }
        if !fw.is_empty() {
            drive.firmware = fw;
        }
        if !model.is_empty() {
            drive.model = model;
        }
        // Derive capacity from IDENTIFY LBA48 (words 100..103) when OS disk length is unavailable (e.g. RAID member)
        if drive.capacity_bytes == 0 {
            let lba48 = (ata_word(&id, 100) as u64)
                | ((ata_word(&id, 101) as u64) << 16)
                | ((ata_word(&id, 102) as u64) << 32)
                | ((ata_word(&id, 103) as u64) << 48);
            if lba48 > 0 {
                drive.capacity_bytes = lba48.saturating_mul(512);
            }
        }

        // SATA transfer mode
        let sata_cap = ata_word(&id, 76);
        let sata_cur = ata_word(&id, 77);
        let max_mode = if (sata_cap & (1 << 3)) != 0 {
            "SATA/600"
        } else if (sata_cap & (1 << 2)) != 0 {
            "SATA/300"
        } else if (sata_cap & (1 << 1)) != 0 {
            "SATA/150"
        } else {
            ""
        };
        let cur_mode = match (sata_cur >> 1) & 0x07 {
            3 => "SATA/600",
            2 => "SATA/300",
            1 => "SATA/150",
            _ => max_mode,
        };
        if !max_mode.is_empty() {
            drive.transfer_mode = format!("{} | {}", cur_mode, max_mode);
        }

        // ATA standard
        let major = ata_word(&id, 80);
        drive.standard = if (major & (1 << 11)) != 0 {
            "ACS-4".to_string()
        } else if (major & (1 << 10)) != 0 {
            "ACS-3".to_string()
        } else if (major & (1 << 9)) != 0 {
            "ACS-2".to_string()
        } else if (major & (1 << 8)) != 0 {
            "ATA8-ACS".to_string()
        } else if (major & (1 << 7)) != 0 {
            "ATA/ATAPI-7".to_string()
        } else {
            "ATA".to_string()
        };

        // Rotation rate (word 217)
        let rpm = ata_word(&id, 217);
        if rpm == 1 {
            drive.is_ssd = true;
            drive.rotation = "SSD".to_string();
        } else if rpm >= 1000 && rpm != 0xFFFF {
            drive.is_ssd = false;
            drive.rotation = format!("{} RPM", rpm);
        }

        // Features + AAM/APM detection
        let mut feats = Vec::new();
        if (ata_word(&id, 82) & 1) != 0 {
            feats.push("S.M.A.R.T.");
        }
        if (ata_word(&id, 76) & (1 << 8)) != 0 {
            feats.push("NCQ");
        }
        if (ata_word(&id, 169) & 1) != 0 {
            feats.push("TRIM");
        }
        let w83 = ata_word(&id, 83);
        let w86 = ata_word(&id, 86);
        if (w83 & (1 << 3)) != 0 {
            feats.push("APM");
            drive.apm_supported = true;
            drive.apm_enabled = (w86 & (1 << 3)) != 0;
            let apm_val = (ata_word(&id, 91) & 0xFF) as u8;
            if drive.apm_enabled && apm_val > 0 {
                drive.apm_level = Some(apm_val);
            }
        }
        if (w83 & (1 << 9)) != 0 {
            feats.push("AAM");
            drive.aam_supported = true;
            drive.aam_enabled = (w86 & (1 << 9)) != 0;
            let aam_val = (ata_word(&id, 94) & 0xFF) as u8;
            if drive.aam_enabled && aam_val >= 0x80 {
                drive.aam_level = Some(aam_val);
            }
        }
        if !feats.is_empty() {
            drive.features = feats.join(", ");
        }
    }

    if let Some(sd) = smart_data {
        let mut thresh_map: HashMap<u8, u8> = HashMap::new();
        if let Some(th) = smart_thresh {
            for i in 0..30 {
                let off = 2 + i * 12;
                let id = th[off];
                if id != 0 {
                    thresh_map.insert(id, th[off + 1]);
                }
            }
        }

        let mut attrs = Vec::new();
        let mut has_bad = false;
        let mut has_caution = false;

        for i in 0..30 {
            let off = 2 + i * 12;
            let id = sd[off];
            if id == 0 {
                continue;
            }
            let current = sd[off + 3];
            let worst = sd[off + 4];
            let raw = u64::from_le_bytes([
                sd[off + 5],
                sd[off + 6],
                sd[off + 7],
                sd[off + 8],
                sd[off + 9],
                sd[off + 10],
                0,
                0,
            ]);
            let threshold = thresh_map.get(&id).copied().unwrap_or(0);

            // Key summary extraction
            match id {
                0x09 => {
                    drive.power_on_hours = Some(raw & 0xFFFF_FFFF);
                }
                0x0C => {
                    drive.power_cycles = Some(raw & 0xFFFF_FFFF);
                }
                0xC2 => {
                    let t = (raw & 0xFF) as i32;
                    if (0..=110).contains(&t) {
                        drive.temp_c = Some(t);
                    }
                }
                0xBE if drive.temp_c.is_none() => {
                    let t = (raw & 0xFF) as i32;
                    if (0..=110).contains(&t) {
                        drive.temp_c = Some(t);
                    }
                }
                _ => {}
            }

            let status = if threshold > 0 && current <= threshold {
                has_bad = true;
                AttrStatus::Bad
            } else if matches!(id, 0x05 | 0xC5 | 0xC6) && raw > 0 {
                has_caution = true;
                AttrStatus::Caution
            } else {
                AttrStatus::Normal
            };

            attrs.push(SmartAttribute {
                id,
                name: ata_attr_name(id).to_string(),
                current: Some(current),
                worst: Some(worst),
                threshold: Some(threshold),
                raw_value: raw,
                raw_hex: format!("{:012X}", raw),
                raw_display: format!("{:012X}", raw),
                status,
            });
        }

        if !attrs.is_empty() {
            drive.smart_supported = true;
            drive.attributes = attrs;
            if drive.is_ssd {
                apply_sata_ssd_vendor_metrics(drive);
            }
            drive.health = if has_bad || drive.health_pct == Some(0) {
                HealthStatus::Bad
            } else if has_caution || matches!(drive.health_pct, Some(p) if p <= 10) {
                HealthStatus::Caution
            } else {
                HealthStatus::Good
            };
        }
    }

    true
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SataSsdVendor {
    Samsung,
    CrucialMicron,
    WdSanDisk,
    IntelSolidigm,
    Kingston,
    KioxiaToshiba,
    Generic,
}

fn detect_sata_ssd_vendor(model: &str) -> SataSsdVendor {
    let m = model.to_ascii_uppercase();
    if m.contains("SAMSUNG") || m.starts_with("MZ-") || m.starts_with("MZ7") || m.starts_with("PM8") {
        SataSsdVendor::Samsung
    } else if m.contains("CRUCIAL")
        || m.contains("MICRON")
        || m.starts_with("CT")
        || m.starts_with("MTFD")
        || m.contains("MX500")
        || m.contains("BX500")
    {
        SataSsdVendor::CrucialMicron
    } else if m.contains("SANDISK")
        || m.starts_with("SDSS")
        || m.starts_with("WDC ")
        || m.starts_with("WD ")
        || m.contains("WESTERN DIGITAL")
    {
        SataSsdVendor::WdSanDisk
    } else if m.contains("INTEL") || m.contains("SOLIDIGM") || m.starts_with("SSDSC") {
        SataSsdVendor::IntelSolidigm
    } else if m.contains("KINGSTON")
        || m.starts_with("SA400")
        || m.starts_with("KC600")
        || m.starts_with("SUV")
    {
        SataSsdVendor::Kingston
    } else if m.contains("KIOXIA") || m.contains("TOSHIBA") || m.contains("EXCERIA") || m.contains("TR200") {
        SataSsdVendor::KioxiaToshiba
    } else {
        SataSsdVendor::Generic
    }
}

fn find_attr(attrs: &[SmartAttribute], id: u8) -> Option<&SmartAttribute> {
    attrs.iter().find(|a| a.id == id)
}

fn decode_generic_gb_from_raw(raw: u64) -> u64 {
    // Heuristic for generic Phison / SMI / JMicron SATA SSD controllers:
    // - Values > 50_000_000 are typically 512-byte LBAs
    // - Values > 500_000 are typically 32 MiB units
    // - Smaller values are typically direct GiB
    if raw > 50_000_000 {
        ((raw as u128 * 512) / 1_073_741_824) as u64
    } else if raw > 500_000 {
        raw / 32
    } else {
        raw
    }
}

/// Interpret vendor-specific SATA SSD S.M.A.R.T. attributes for remaining life (%) and host reads/writes (GB).
fn apply_sata_ssd_vendor_metrics(drive: &mut SmartDrive) {
    let vendor = detect_sata_ssd_vendor(&drive.model);
    let attrs = &drive.attributes;

    // 1) Remaining Life %
    let life_pct: Option<u8> = match vendor {
        SataSsdVendor::Samsung => find_attr(attrs, 0xB1)
            .and_then(|a| a.current)
            .filter(|&c| c <= 100)
            .or_else(|| find_attr(attrs, 0xE7).and_then(|a| a.current).filter(|&c| c <= 100)),
        SataSsdVendor::CrucialMicron => find_attr(attrs, 0xCA)
            .map(|a| {
                let raw_used = (a.raw_value & 0xFF) as u8;
                if raw_used <= 100 {
                    100u8.saturating_sub(raw_used)
                } else {
                    a.current.unwrap_or(100).min(100)
                }
            })
            .or_else(|| find_attr(attrs, 0xE7).and_then(|a| a.current).filter(|&c| c <= 100)),
        SataSsdVendor::WdSanDisk => find_attr(attrs, 0xE6)
            .and_then(|a| {
                let lo = (a.raw_value & 0xFFFF) as u32;
                if lo > 100 && lo <= 10_000 {
                    // SanDisk / WD stores hundredths of percent used (e.g. 1200 = 12.00% used)
                    Some(100u8.saturating_sub((lo / 100) as u8))
                } else {
                    a.current.filter(|&c| c <= 100)
                }
            })
            .or_else(|| find_attr(attrs, 0xE9).and_then(|a| a.current).filter(|&c| c <= 100))
            .or_else(|| find_attr(attrs, 0xE8).and_then(|a| a.current).filter(|&c| c <= 100)),
        SataSsdVendor::IntelSolidigm => find_attr(attrs, 0xE9)
            .and_then(|a| a.current)
            .filter(|&c| c <= 100)
            .or_else(|| find_attr(attrs, 0xE8).and_then(|a| a.current).filter(|&c| c <= 100)),
        SataSsdVendor::Kingston => find_attr(attrs, 0xE7)
            .and_then(|a| a.current)
            .filter(|&c| c <= 100)
            .or_else(|| find_attr(attrs, 0xE9).and_then(|a| a.current).filter(|&c| c <= 100)),
        SataSsdVendor::KioxiaToshiba => find_attr(attrs, 0xA9)
            .and_then(|a| a.current)
            .filter(|&c| c <= 100)
            .or_else(|| find_attr(attrs, 0xE7).and_then(|a| a.current).filter(|&c| c <= 100))
            .or_else(|| find_attr(attrs, 0xE9).and_then(|a| a.current).filter(|&c| c <= 100)),
        SataSsdVendor::Generic => [0xE7u8, 0xCA, 0xA9, 0xE9, 0xAD, 0xB1]
            .iter()
            .find_map(|&id| find_attr(attrs, id).and_then(|a| a.current).filter(|&c| c <= 100)),
    };
    if let Some(p) = life_pct {
        drive.health_pct = Some(p);
    }

    // 2) Total Host Writes / Reads (GB / GiB)
    let (writes_gb, reads_gb): (Option<u64>, Option<u64>) = match vendor {
        SataSsdVendor::Samsung => (
            find_attr(attrs, 0xF1).map(|a| ((a.raw_value as u128 * 512) / 1_073_741_824) as u64),
            find_attr(attrs, 0xF2).map(|a| ((a.raw_value as u128 * 512) / 1_073_741_824) as u64),
        ),
        SataSsdVendor::CrucialMicron => (
            find_attr(attrs, 0xF6)
                .map(|a| ((a.raw_value as u128 * 512) / 1_073_741_824) as u64)
                .or_else(|| find_attr(attrs, 0xF1).map(|a| decode_generic_gb_from_raw(a.raw_value))),
            find_attr(attrs, 0xF2).map(|a| decode_generic_gb_from_raw(a.raw_value)),
        ),
        SataSsdVendor::IntelSolidigm => (
            find_attr(attrs, 0xF1).map(|a| a.raw_value / 32),
            find_attr(attrs, 0xF2).map(|a| a.raw_value / 32),
        ),
        SataSsdVendor::Kingston | SataSsdVendor::KioxiaToshiba => (
            find_attr(attrs, 0xF1).map(|a| a.raw_value),
            find_attr(attrs, 0xF2).map(|a| a.raw_value),
        ),
        SataSsdVendor::WdSanDisk | SataSsdVendor::Generic => (
            find_attr(attrs, 0xF1).map(|a| decode_generic_gb_from_raw(a.raw_value)),
            find_attr(attrs, 0xF2).map(|a| decode_generic_gb_from_raw(a.raw_value)),
        ),
    };
    if let Some(w) = writes_gb {
        drive.host_writes_gb = Some(w);
    }
    if let Some(r) = reads_gb {
        drive.host_reads_gb = Some(r);
    }
}

fn ata_attr_name(id: u8) -> &'static str {
    match id {
        0x01 => "Read Error Rate",
        0x02 => "Throughput Performance",
        0x03 => "Spin-Up Time",
        0x04 => "Start/Stop Count",
        0x05 => "Reallocated Sectors Count",
        0x07 => "Seek Error Rate",
        0x08 => "Seek Time Performance",
        0x09 => "Power-On Hours",
        0x0A => "Spin Retry Count",
        0x0B => "Recalibration Retries",
        0x0C => "Power Cycle Count",
        0x0D => "Soft Read Error Rate",
        0xA9 => "Remaining Lifetime %",
        0xAA => "Available Reserved Space",
        0xAB => "SSD Program Fail Count",
        0xAC => "SSD Erase Fail Count",
        0xAD => "SSD Wear Leveling Count",
        0xAE => "Unexpected Power Loss Count",
        0xB1 => "Wear Range Delta",
        0xB3 => "Used Reserved Block Count",
        0xB4 => "Unused Reserved Block Count",
        0xB5 => "Program Fail Count Total",
        0xB6 => "Erase Fail Count",
        0xB7 => "SATA Downshift Error Count",
        0xB8 => "End-to-End Error",
        0xBB => "Reported Uncorrectable Errors",
        0xBC => "Command Timeout",
        0xBD => "High Fly Writes",
        0xBE => "Airflow Temperature",
        0xBF => "G-Sense Error Rate",
        0xC0 => "Power-Off Retract Count",
        0xC1 => "Load/Unload Cycle Count",
        0xC2 => "Temperature",
        0xC3 => "Hardware ECC Recovered",
        0xC4 => "Reallocation Event Count",
        0xC5 => "Current Pending Sector Count",
        0xC6 => "Uncorrectable Sector Count",
        0xC7 => "UltraDMA CRC Error Count",
        0xC8 => "Multi-Zone Error Rate",
        0xCA => "Percent Lifetime Remaining",
        0xDC => "Disk Shift",
        0xDE => "Loaded Hours",
        0xDF => "Load/Unload Retry Count",
        0xE1 => "Load/Unload Cycle Count",
        0xE6 => "Drive Life Protection Status",
        0xE7 => "SSD Life Left",
        0xE8 => "Available Reserved Space",
        0xE9 => "Media Wearout Indicator",
        0xEA => "Average Erase Count",
        0xEB => "Good Block Count",
        0xF0 => "Head Flying Hours",
        0xF1 => "Total Host Writes",
        0xF2 => "Total Host Reads",
        0xF6 => "Cumulative Host Sectors Written",
        0xF9 => "NAND Writes",
        0xFA => "Read Error Retry Rate",
        0xFE => "Free Fall Protection",
        _ => "Vendor Specific",
    }
}

fn fmt_u128_commas(n: u128) -> String {
    let s = n.to_string();
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, &b) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(b as char);
    }
    out
}

pub fn enumerate_smart_drives() -> Vec<SmartDrive> {
    let letter_map = map_letters_to_physical_disks();
    let pcie_link_map = map_pcie_links_to_physical_disks();
    let mut drives = Vec::new();

    for disk_index in 0..32u32 {
        let dev_path = format!(r"\\.\PhysicalDrive{}", disk_index);
        let Some(h) = open_device(&dev_path, FILE_GENERIC_READ | FILE_GENERIC_WRITE)
            .or_else(|| open_device(&dev_path, FILE_GENERIC_READ))
            .or_else(|| open_device(&dev_path, 0))
        else {
            continue;
        };
        let _guard = HandleGuard(h);

        let desc = query_basic_descriptor(h).unwrap_or_default();
        // Skip virtual / file-backed disks (BusTypeVirtual = 14, BusTypeFileBackedVirtual = 15)
        if desc.bus_type == 14 || desc.bus_type == 15 {
            continue;
        }
        let capacity_bytes = query_disk_length(h);
        if capacity_bytes == 0 && desc.product.is_empty() {
            continue;
        }

        let is_ssd = desc.bus_type == 17 || query_is_ssd_seek_penalty(h);
        let default_model = if !desc.vendor.is_empty()
            && !desc.product.is_empty()
            && !desc.product.to_ascii_lowercase().starts_with(&desc.vendor.to_ascii_lowercase())
        {
            format!("{} {}", desc.vendor, desc.product)
        } else if !desc.product.is_empty() {
            desc.product.clone()
        } else {
            format!("PhysicalDrive{}", disk_index)
        };

        let mut drive = SmartDrive {
            disk_index,
            letters: letter_map.get(&disk_index).cloned().unwrap_or_default(),
            model: default_model,
            firmware: if desc.revision.is_empty() {
                "N/A".to_string()
            } else {
                desc.revision.clone()
            },
            serial: if desc.serial.is_empty() {
                "N/A".to_string()
            } else {
                desc.serial.clone()
            },
            capacity_bytes,
            interface: bus_type_name(desc.bus_type).to_string(),
            transfer_mode: "N/A".to_string(),
            standard: "N/A".to_string(),
            features: String::new(),
            rotation: if is_ssd {
                "SSD".to_string()
            } else {
                "HDD".to_string()
            },
            is_nvme: desc.bus_type == 17,
            is_ssd,
            health: HealthStatus::Unknown,
            health_pct: None,
            temp_c: None,
            power_on_hours: None,
            power_cycles: None,
            host_reads_gb: None,
            host_writes_gb: None,
            smart_supported: false,
            apm_supported: false,
            apm_enabled: false,
            apm_level: None,
            aam_supported: false,
            aam_enabled: false,
            aam_level: None,
            attributes: Vec::new(),
        };

        if desc.bus_type == 17 {
            populate_nvme(h, &mut drive);
            if let Some(link) = pcie_link_map.get(&disk_index) {
                drive.transfer_mode = link.clone();
            }
        } else {
            let is_usb = desc.bus_type == 7;
            if is_usb {
                // USB drives: try USB-NVMe bridges first if not SATA, or SAT first then USB-NVMe
                if !populate_ata(h, disk_index, true, &mut drive) {
                    if !populate_usb_nvme(h, &mut drive) {
                        populate_nvme(h, &mut drive);
                    }
                }
            } else if !populate_ata(h, disk_index, false, &mut drive) {
                // Fallback: some NVMe drives behind RAID/storage controllers still respond to NVMe query
                if populate_nvme(h, &mut drive) {
                    if let Some(link) = pcie_link_map.get(&disk_index) {
                        drive.transfer_mode = link.clone();
                    }
                }
            }
        }

        drives.push(drive);
    }

    // Step 4: Scan Intel RST / VMD & SAS RAID controllers via CSMI and Intel NVMe miniport IOCTLs
    scan_raid_controllers(&mut drives);

    drives.sort_by(|a, b| {
        let ka = a.letters.first().map(|s| s.as_str()).unwrap_or("~");
        let kb = b.letters.first().map(|s| s.as_str()).unwrap_or("~");
        ka.cmp(kb).then_with(|| a.disk_index.cmp(&b.disk_index))
    });

    drives
}

// ------------------------------------------------------------------ RAID / Controller Pass-Through (CSMI & Intel RST/VMD NVMe)

#[repr(C)]
struct SrbIoControl {
    header_length: u32,
    signature: [u8; 8],
    timeout: u32,
    control_code: u32,
    return_code: u32,
    length: u32,
}

const CC_CSMI_SAS_GET_PHY_INFO: u32 = 20;
const CC_CSMI_SAS_STP_PASSTHRU: u32 = 25;
const CSMI_SAS_STP_READ: u32 = 0x0000_0001;
const CSMI_SAS_STP_PIO: u32 = 0x0000_0010;
const NVME_PASS_THROUGH_SRB_IO_CODE: u32 = 0xE000_2000;

struct CsmiPhyTarget {
    phy_id: u8,
    port_id: u8,
    sas_addr: [u8; 8],
}

/// Query CSMI SAS/SATA PHY table on `\\.\ScsiN:` (Intel RST, LSI/Broadcom, Marvell, HighPoint).
fn csmi_get_phy_targets(h: HANDLE) -> Vec<CsmiPhyTarget> {
    // SRB_IO_CONTROL(28) + CSMI_SAS_PHY_INFO (4 + 32 * 80 = 2564 bytes)
    let hdr_size = std::mem::size_of::<SrbIoControl>();
    let body_size = 4 + 32 * 80;
    let total = hdr_size + body_size;
    let mut buf = vec![0u8; total];

    let srb = SrbIoControl {
        header_length: hdr_size as u32,
        signature: *b"CSMISAS\0",
        timeout: 10,
        control_code: CC_CSMI_SAS_GET_PHY_INFO,
        return_code: 0,
        length: body_size as u32,
    };
    unsafe {
        std::ptr::copy_nonoverlapping(&srb as *const _ as *const u8, buf.as_mut_ptr(), hdr_size);
    }

    let mut returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            h,
            IOCTL_SCSI_MINIPORT,
            buf.as_ptr() as *const _,
            total as u32,
            buf.as_mut_ptr() as *mut _,
            total as u32,
            &mut returned,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 || (returned as usize) < hdr_size + 4 {
        return Vec::new();
    }
    let ret_code = u32::from_le_bytes(buf[20..24].try_into().unwrap_or([1; 4]));
    if ret_code != 0 {
        return Vec::new();
    }

    let num_phys = buf[hdr_size].min(32) as usize;
    let mut targets = Vec::new();
    for i in 0..num_phys {
        // Each CSMI_SAS_PHY_ENTITY is 80 bytes:
        // [0..28] Identify, [28] bPortIdentifier, [29] bNegotiatedLinkRate, [30] bMinimumLinkRate,
        // [31] bMaximumLinkRate, [32] bPhyChangeCount, [33] bAutoDiscover, [34] bPhyFeatures,
        // [35] bReserved, [36..64] Attached (CSMI_SAS_IDENTIFY: [36]=bDeviceType, [37]=bRestricted,
        // [38]=bInitiatorPortProtocol, [39]=bTargetPortProtocol, [40..48]=bRestricted2,
        // [48..56]=bSASAddress, [56]=bPhyIdentifier)
        let off = hdr_size + 4 + i * 80;
        if off + 80 > buf.len() {
            break;
        }
        let port_id = buf[off + 28];
        let attached_dev_type = buf[off + 36];
        let attached_target_proto = buf[off + 39];
        // Attached end device (1) with STP/SATA protocol bit (0x04 or 0x01)
        if attached_dev_type == 0 {
            continue;
        }
        if (attached_target_proto & 0x05) == 0 && attached_target_proto != 0 {
            continue;
        }
        let mut sas_addr = [0u8; 8];
        sas_addr.copy_from_slice(&buf[off + 48..off + 56]);
        let phy_id = buf[off + 56];
        if sas_addr.iter().all(|&b| b == 0) {
            continue;
        }
        targets.push(CsmiPhyTarget {
            phy_id,
            port_id,
            sas_addr,
        });
    }
    targets
}

/// Send a 512-byte PIO Data-In SATA FIS via CSMI STP Pass-Through (`CC_CSMI_SAS_STP_PASSTHRU`).
fn csmi_stp_read512(
    h: HANDLE,
    target: &CsmiPhyTarget,
    features: u8,
    sector_count: u8,
    lba_low: u8,
    lba_mid: u8,
    lba_high: u8,
    command: u8,
) -> Option<[u8; 512]> {
    // SRB_IO_CONTROL (28)
    // + CSMI_SAS_STP_PASSTHRU (40 bytes):
    //   [0] bPhyIdentifier, [1] bPortIdentifier, [2] bConnectionRate, [3] bReserved,
    //   [4..12] bDestinationSASAddress, [12..16] bReserved2,
    //   [16..36] bCommandFIS (20 bytes), [36..40] uFlags (u32 LE), [40..44] uDataLength (u32 LE) -> 44 bytes!
    // + CSMI_SAS_STP_PASSTHRU_STATUS (36 bytes):
    //   [0] bConnectionStatus, [1..4] bReserved, [4..24] bStatusFIS (20 bytes),
    //   [24..28] uSCR[0], [28..32] uDataBytes, [32..36] uReserved -> 32 bytes (standard CSMI 0.81: 1+3+20+4+4 = 32)
    // + bDataBuffer (512 bytes)
    let hdr_size = std::mem::size_of::<SrbIoControl>();
    let req_size = 44usize;
    let status_size = 32usize;
    let body_size = req_size + status_size + 512;
    let total = hdr_size + body_size;
    let mut buf = vec![0u8; total];

    let srb = SrbIoControl {
        header_length: hdr_size as u32,
        signature: *b"CSMISAS\0",
        timeout: 10,
        control_code: CC_CSMI_SAS_STP_PASSTHRU,
        return_code: 0,
        length: body_size as u32,
    };
    unsafe {
        std::ptr::copy_nonoverlapping(&srb as *const _ as *const u8, buf.as_mut_ptr(), hdr_size);
    }

    let p = hdr_size;
    buf[p] = target.phy_id;
    buf[p + 1] = target.port_id;
    buf[p + 2] = 0; // negotiated rate
    buf[p + 4..p + 12].copy_from_slice(&target.sas_addr);

    // Register Host-to-Device FIS (0x27)
    let fis = p + 16;
    buf[fis] = 0x27; // FIS Type: Register H2D
    buf[fis + 1] = 0x80; // Command bit set
    buf[fis + 2] = command;
    buf[fis + 3] = features;
    buf[fis + 4] = lba_low;
    buf[fis + 5] = lba_mid;
    buf[fis + 6] = lba_high;
    buf[fis + 7] = 0xA0; // Device
    buf[fis + 12] = sector_count;

    let flags = CSMI_SAS_STP_READ | CSMI_SAS_STP_PIO;
    buf[p + 36..p + 40].copy_from_slice(&flags.to_le_bytes());
    buf[p + 40..p + 44].copy_from_slice(&512u32.to_le_bytes());

    let mut returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            h,
            IOCTL_SCSI_MINIPORT,
            buf.as_ptr() as *const _,
            total as u32,
            buf.as_mut_ptr() as *mut _,
            total as u32,
            &mut returned,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 || (returned as usize) < total {
        return None;
    }
    let ret_code = u32::from_le_bytes(buf[20..24].try_into().unwrap_or([1; 4]));
    if ret_code != 0 {
        return None;
    }
    let data_off = hdr_size + req_size + status_size;
    let slice = &buf[data_off..data_off + 512];
    if slice.iter().all(|&b| b == 0) {
        return None;
    }
    let mut out = [0u8; 512];
    out.copy_from_slice(slice);
    Some(out)
}

/// Intel RST / VMD NVMe Miniport Pass-Through (`Signature = "IntelNvm"`, `NVME_PASS_THROUGH_SRB_IO_CODE`).
fn intel_vmd_nvme_admin_read(
    h: HANDLE,
    opcode: u8,
    cdw10: u32,
    nsid: u32,
    len: usize,
) -> Option<Vec<u8>> {
    // SRB_IO_CONTROL (28)
    // + NVME_PASS_THROUGH_IOCTL fixed header (after SRB_IO_CONTROL):
    //   VendorSpecific[6] (24 bytes) + NVMeCmd[16] (64 bytes) + CplEntry[4] (16 bytes)
    //   + Direction (4 bytes: 2 = NVME_FROM_DEV_TO_HOST) + QueueId (4 bytes)
    //   + DataBufferLen (4 bytes) + MetaDataLen (4 bytes) + ReturnBufferLen (4 bytes)
    //   = 124 bytes -> total header = 28 + 124 = 152 bytes
    let srb_size = std::mem::size_of::<SrbIoControl>();
    let ioctl_extra = 124usize;
    let hdr_total = srb_size + ioctl_extra;
    let total = hdr_total + len;
    let mut buf = vec![0u8; total];

    let srb = SrbIoControl {
        header_length: srb_size as u32,
        signature: *b"IntelNvm",
        timeout: 10,
        control_code: NVME_PASS_THROUGH_SRB_IO_CODE,
        return_code: 0,
        length: (ioctl_extra + len) as u32,
    };
    unsafe {
        std::ptr::copy_nonoverlapping(&srb as *const _ as *const u8, buf.as_mut_ptr(), srb_size);
    }

    // NVMeCmd starts at srb_size + 24 (64 bytes = 16 u32s)
    let cmd_off = srb_size + 24;
    buf[cmd_off..cmd_off + 4].copy_from_slice(&(opcode as u32).to_le_bytes()); // CDW0
    buf[cmd_off + 4..cmd_off + 8].copy_from_slice(&nsid.to_le_bytes()); // CDW1 (NSID)
    buf[cmd_off + 40..cmd_off + 44].copy_from_slice(&cdw10.to_le_bytes()); // CDW10

    // Direction (2 = From Device to Host) at srb_size + 24 + 64 + 16 = srb_size + 104
    let dir_off = srb_size + 104;
    buf[dir_off..dir_off + 4].copy_from_slice(&2u32.to_le_bytes()); // Direction = FROM_DEV_TO_HOST
    buf[dir_off + 4..dir_off + 8].copy_from_slice(&0u32.to_le_bytes()); // QueueId = 0 (Admin)
    buf[dir_off + 8..dir_off + 12].copy_from_slice(&(len as u32).to_le_bytes()); // DataBufferLen
    buf[dir_off + 12..dir_off + 16].copy_from_slice(&0u32.to_le_bytes()); // MetaDataLen
    buf[dir_off + 16..dir_off + 20].copy_from_slice(&(total as u32).to_le_bytes()); // ReturnBufferLen

    let mut returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            h,
            IOCTL_SCSI_MINIPORT,
            buf.as_ptr() as *const _,
            total as u32,
            buf.as_mut_ptr() as *mut _,
            total as u32,
            &mut returned,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 || (returned as usize) < hdr_total + 192.min(len) {
        return None;
    }
    let ret_code = u32::from_le_bytes(buf[20..24].try_into().unwrap_or([1; 4]));
    if ret_code != 0 {
        return None;
    }
    Some(buf[hdr_total..total].to_vec())
}

fn merge_or_push_raid_drive(drives: &mut Vec<SmartDrive>, candidate: SmartDrive) {
    let cand_serial = candidate.serial.trim().to_ascii_uppercase();
    if !cand_serial.is_empty() && cand_serial != "N/A" {
        if let Some(existing) = drives
            .iter_mut()
            .find(|d| d.serial.trim().to_ascii_uppercase() == cand_serial)
        {
            // Enrich existing PhysicalDrive if it lacked S.M.A.R.T. (e.g. behind Intel VMD/RST)
            if !existing.smart_supported && candidate.smart_supported {
                let saved_letters = existing.letters.clone();
                let saved_idx = existing.disk_index;
                let saved_cap = existing.capacity_bytes;
                *existing = candidate;
                existing.letters = saved_letters;
                existing.disk_index = saved_idx;
                if existing.capacity_bytes == 0 {
                    existing.capacity_bytes = saved_cap;
                }
            }
            return;
        }
    }
    drives.push(candidate);
}

fn scan_raid_controllers(drives: &mut Vec<SmartDrive>) {
    let mut synthetic_idx = 100u32;

    for scsi_port in 0..16u32 {
        let scsi_path = format!(r"\\.\Scsi{}:", scsi_port);
        let Some(h) = open_device(&scsi_path, FILE_GENERIC_READ | FILE_GENERIC_WRITE) else {
            continue;
        };
        let _guard = HandleGuard(h);

        // 1) CSMI SAS/SATA RAID member drives (Intel RST / LSI / Marvell)
        let phys = csmi_get_phy_targets(h);
        for target in phys {
            let ident = csmi_stp_read512(h, &target, 0, 1, 0, 0, 0, 0xEC);
            let smart_data = csmi_stp_read512(h, &target, 0xD0, 1, 1, 0x4F, 0xC2, 0xB0);
            let smart_thresh = csmi_stp_read512(h, &target, 0xD1, 1, 1, 0x4F, 0xC2, 0xB0);
            if ident.is_none() && smart_data.is_none() {
                continue;
            }
            let mut d = SmartDrive {
                disk_index: synthetic_idx,
                letters: vec![format!("RAID {}:{}", scsi_port, target.phy_id)],
                model: format!("RAID Member (Scsi{}:Phy{})", scsi_port, target.phy_id),
                firmware: "N/A".to_string(),
                serial: "N/A".to_string(),
                capacity_bytes: 0,
                interface: "Serial ATA (CSMI RAID)".to_string(),
                transfer_mode: "N/A".to_string(),
                standard: "N/A".to_string(),
                features: String::new(),
                rotation: "HDD".to_string(),
                is_nvme: false,
                is_ssd: false,
                health: HealthStatus::Unknown,
                health_pct: None,
                temp_c: None,
                power_on_hours: None,
                power_cycles: None,
                host_reads_gb: None,
                host_writes_gb: None,
                smart_supported: false,
                apm_supported: false,
                apm_enabled: false,
                apm_level: None,
                aam_supported: false,
                aam_enabled: false,
                aam_level: None,
                attributes: Vec::new(),
            };
            if apply_ata_sectors(ident, smart_data, smart_thresh, &mut d) {
                synthetic_idx += 1;
                merge_or_push_raid_drive(drives, d);
            }
        }

        // 2) Intel RST / VMD NVMe Miniport Pass-Through (`IntelNvm`)
        const SMART_CDW10: u32 = 0x007F_0002;
        const IDENT_CDW10: u32 = 0x0000_0001;
        let log_data = intel_vmd_nvme_admin_read(h, 0x02, SMART_CDW10, 0xFFFF_FFFF, 512)
            .filter(|b| is_valid_nvme_smart_log(b))
            .or_else(|| {
                intel_vmd_nvme_admin_read(h, 0x02, SMART_CDW10, 0, 512)
                    .filter(|b| is_valid_nvme_smart_log(b))
            });
        let id_data = intel_vmd_nvme_admin_read(h, 0x06, IDENT_CDW10, 0, 4096)
            .filter(|b| is_valid_nvme_identify(b));
        if log_data.is_some() || id_data.is_some() {
            let mut d = SmartDrive {
                disk_index: synthetic_idx,
                letters: vec![format!("VMD Scsi{}", scsi_port)],
                model: format!("NVMe (Scsi{})", scsi_port),
                firmware: "N/A".to_string(),
                serial: "N/A".to_string(),
                capacity_bytes: 0,
                interface: "NVM Express (Intel RST/VMD)".to_string(),
                transfer_mode: "PCIe / NVMe".to_string(),
                standard: "NVM Express".to_string(),
                features: String::new(),
                rotation: "SSD".to_string(),
                is_nvme: true,
                is_ssd: true,
                health: HealthStatus::Unknown,
                health_pct: None,
                temp_c: None,
                power_on_hours: None,
                power_cycles: None,
                host_reads_gb: None,
                host_writes_gb: None,
                smart_supported: false,
                apm_supported: false,
                apm_enabled: false,
                apm_level: None,
                aam_supported: false,
                aam_enabled: false,
                aam_level: None,
                attributes: Vec::new(),
            };
            if apply_nvme_data(
                id_data,
                log_data,
                Some("NVM Express (Intel RST/VMD)"),
                &mut d,
            ) {
                synthetic_idx += 1;
                merge_or_push_raid_drive(drives, d);
            }
        }
    }
}

/// Localized S.M.A.R.T. attribute name (lang: 0=JA, 1=EN, 2=CS, 3=CT, 4=FR, 5=ES).
pub fn attr_name(lang: usize, is_nvme: bool, id: u8) -> &'static str {
    if is_nvme {
        nvme_attr_name_localized(lang, id)
    } else {
        ata_attr_name_localized(lang, id)
    }
}

fn nvme_attr_name_localized(lang: usize, id: u8) -> &'static str {
    match lang {
        0 => match id {
            0x01 => "危険警告",
            0x02 => "総合温度",
            0x03 => "予備領域残量",
            0x04 => "予備領域しきい値",
            0x05 => "使用率",
            0x06 => "総読み込み量 (ホスト)",
            0x07 => "総書き込み量 (ホスト)",
            0x08 => "リードコマンド数 (ホスト)",
            0x09 => "ライトコマンド数 (ホスト)",
            0x0A => "コントローラービジー時間",
            0x0B => "電源投入回数",
            0x0C => "使用時間",
            0x0D => "アンセーフシャットダウン回数",
            0x0E => "データエラー回数",
            0x0F => "エラーログエントリー数",
            0x10 => "警告 (ワーニング) 温度超過時間",
            0x11 => "警告 (クリティカル) 温度超過時間",
            0x12 => "温度センサー1",
            0x13 => "温度センサー2",
            0x14 => "温度センサー3",
            0x15 => "温度センサー4",
            0x16 => "温度センサー5",
            0x17 => "温度センサー6",
            0x18 => "温度センサー7",
            0x19 => "温度センサー8",
            0x1A => "設定温度1超過回数",
            0x1B => "設定温度2超過回数",
            0x1C => "設定温度1超過時間",
            0x1D => "設定温度2超過時間",
            _ => "ベンダー固有",
        },
        2 => match id {
            0x01 => "严重警告",
            0x02 => "综合温度",
            0x03 => "可用备用空间",
            0x04 => "可用备用空间阈值",
            0x05 => "已用寿命百分比",
            0x06 => "主机总读取量",
            0x07 => "主机总写入量",
            0x08 => "主机读取命令数",
            0x09 => "主机写入命令数",
            0x0A => "控制器繁忙时间",
            0x0B => "通电次数",
            0x0C => "通电时间",
            0x0D => "不安全关机次数",
            0x0E => "介质与数据完整性错误",
            0x0F => "错误信息日志项数",
            0x10 => "警告温度超时时间",
            0x11 => "临界温度超时时间",
            0x12 => "温度传感器 1",
            0x13 => "温度传感器 2",
            0x14 => "温度传感器 3",
            0x15 => "温度传感器 4",
            0x16 => "温度传感器 5",
            0x17 => "温度传感器 6",
            0x18 => "温度传感器 7",
            0x19 => "温度传感器 8",
            0x1A => "温控温度1触发次数",
            0x1B => "温控温度2触发次数",
            0x1C => "温控温度1累计时间",
            0x1D => "温控温度2累计时间",
            _ => "厂商特定",
        },
        3 => match id {
            0x01 => "嚴重警告",
            0x02 => "綜合溫度",
            0x03 => "可用備用空間",
            0x04 => "可用備用空間臨界值",
            0x05 => "已用百分比",
            0x06 => "總計讀取 (主機)",
            0x07 => "總計寫入 (主機)",
            0x08 => "主機讀取命令數",
            0x09 => "主機寫入命令數",
            0x0A => "控制器忙碌時間",
            0x0B => "已用次數",
            0x0C => "已用時間",
            0x0D => "不安全關機次數",
            0x0E => "媒體與資料完整性錯誤",
            0x0F => "錯誤資訊日誌項數",
            0x10 => "警告溫度超時時間",
            0x11 => "臨界溫度超時時間",
            0x12 => "溫度感測器 1",
            0x13 => "溫度感測器 2",
            0x14 => "溫度感測器 3",
            0x15 => "溫度感測器 4",
            0x16 => "溫度感測器 5",
            0x17 => "溫度感測器 6",
            0x18 => "溫度感測器 7",
            0x19 => "溫度感測器 8",
            0x1A => "溫控溫度1觸發次數",
            0x1B => "溫控溫度2觸發次數",
            0x1C => "溫控溫度1累計時間",
            0x1D => "溫控溫度2累計時間",
            _ => "廠商特定",
        },
        4 => match id {
            0x01 => "Avertissement critique",
            0x02 => "Température composite",
            0x03 => "Espace de réserve disponible",
            0x04 => "Seuil d'espace de réserve",
            0x05 => "Pourcentage utilisé",
            0x06 => "Unités de données lues",
            0x07 => "Unités de données écrites",
            0x08 => "Commandes de lecture hôte",
            0x09 => "Commandes d'écriture hôte",
            0x0A => "Temps d'occupation du contrôleur",
            0x0B => "Cycles d'alimentation",
            0x0C => "Heures de fonctionnement",
            0x0D => "Arrêts non sécurisés",
            0x0E => "Erreurs d'intégrité média/données",
            0x0F => "Entrées du journal d'erreurs",
            0x10 => "Temps en température d'avertissement",
            0x11 => "Temps en température critique",
            0x12 => "Capteur de température 1",
            0x13 => "Capteur de température 2",
            0x14 => "Capteur de température 3",
            0x15 => "Capteur de température 4",
            0x16 => "Capteur de température 5",
            0x17 => "Capteur de température 6",
            0x18 => "Capteur de température 7",
            0x19 => "Capteur de température 8",
            0x1A => "Transitions température 1",
            0x1B => "Transitions température 2",
            0x1C => "Durée température 1",
            0x1D => "Durée température 2",
            _ => "Spécifique au fabricant",
        },
        5 => match id {
            0x01 => "Advertencia crítica",
            0x02 => "Temperatura compuesta",
            0x03 => "Espacio de reserva disponible",
            0x04 => "Umbral de espacio de reserva",
            0x05 => "Porcentaje utilizado",
            0x06 => "Unidades de datos leídas",
            0x07 => "Unidades de datos escritas",
            0x08 => "Comandos de lectura del host",
            0x09 => "Comandos de escritura del host",
            0x0A => "Tiempo ocupado del controlador",
            0x0B => "Ciclos de encendido",
            0x0C => "Horas de encendido",
            0x0D => "Apagados inseguros",
            0x0E => "Errores de integridad de medios",
            0x0F => "Entradas de registro de errores",
            0x10 => "Tiempo en temperatura de advertencia",
            0x11 => "Tiempo en temperatura crítica",
            0x12 => "Sensor de temperatura 1",
            0x13 => "Sensor de temperatura 2",
            0x14 => "Sensor de temperatura 3",
            0x15 => "Sensor de temperatura 4",
            0x16 => "Sensor de temperatura 5",
            0x17 => "Sensor de temperatura 6",
            0x18 => "Sensor de temperatura 7",
            0x19 => "Sensor de temperatura 8",
            0x1A => "Transiciones de temperatura 1",
            0x1B => "Transiciones de temperatura 2",
            0x1C => "Tiempo en temperatura 1",
            0x1D => "Tiempo en temperatura 2",
            _ => "Específico del fabricante",
        },
        _ => match id {
            0x01 => "Critical Warning",
            0x02 => "Composite Temperature",
            0x03 => "Available Spare",
            0x04 => "Available Spare Threshold",
            0x05 => "Percentage Used",
            0x06 => "Data Units Read",
            0x07 => "Data Units Written",
            0x08 => "Host Read Commands",
            0x09 => "Host Write Commands",
            0x0A => "Controller Busy Time",
            0x0B => "Power Cycles",
            0x0C => "Power On Hours",
            0x0D => "Unsafe Shutdowns",
            0x0E => "Media and Data Integrity Errors",
            0x0F => "Number of Error Information Log Entries",
            0x10 => "Warning Composite Temperature Time",
            0x11 => "Critical Composite Temperature Time",
            0x12 => "Temperature Sensor 1",
            0x13 => "Temperature Sensor 2",
            0x14 => "Temperature Sensor 3",
            0x15 => "Temperature Sensor 4",
            0x16 => "Temperature Sensor 5",
            0x17 => "Temperature Sensor 6",
            0x18 => "Temperature Sensor 7",
            0x19 => "Temperature Sensor 8",
            0x1A => "Thermal Management Temperature 1 Transition Count",
            0x1B => "Thermal Management Temperature 2 Transition Count",
            0x1C => "Total Time For Thermal Management Temperature 1",
            0x1D => "Total Time For Thermal Management Temperature 2",
            _ => "Vendor Specific",
        },
    }
}

fn ata_attr_name_localized(lang: usize, id: u8) -> &'static str {
    if lang == 0 {
        return match id {
            0x01 => "リードエラーレート",
            0x02 => "スループットパフォーマンス",
            0x03 => "スピンアップ時間",
            0x04 => "スタート/ストップ回数",
            0x05 => "代替処理済のセクタ数",
            0x07 => "シークエラーレート",
            0x08 => "シークタイムパフォーマンス",
            0x09 => "使用時間",
            0x0A => "スピンアップ再試行回数",
            0x0B => "キャリブレーション再試行回数",
            0x0C => "電源投入回数",
            0x0D => "ソフトリードエラーレート",
            0xA9 => "寿命残量 (%)",
            0xAA => "予備領域残量",
            0xAB => "プログラム失敗回数",
            0xAC => "消去失敗回数",
            0xAD => "ウェアレベリング回数",
            0xAE => "予期しない電源断回数",
            0xB1 => "ウェアレンジデルタ",
            0xB3 => "使用済予備ブロック数",
            0xB4 => "未使用予備ブロック数",
            0xB5 => "総プログラム失敗回数",
            0xB6 => "消去失敗回数",
            0xB7 => "SATAダウンシフトエラー数",
            0xB8 => "エンドツーエンドエラー",
            0xBB => "回復不能エラー数",
            0xBC => "コマンドタイムアウト",
            0xBD => "ハイフライライト",
            0xBE => "エアフロー温度",
            0xBF => "衝撃検出エラーレート",
            0xC0 => "電源断による磁気ヘッド退避回数",
            0xC1 => "ロード/アンロードサイクル回数",
            0xC2 => "温度",
            0xC3 => "ハードウェアECC回復数",
            0xC4 => "セクタ代替処理発生回数",
            0xC5 => "代替処理保留中のセクタ数",
            0xC6 => "回復不能セクタ数",
            0xC7 => "UltraDMA CRCエラー数",
            0xC8 => "ライトエラーレート",
            0xCA => "寿命残量 (%)",
            0xDC => "ディスクシフト",
            0xDE => "ロード時間",
            0xDF => "ロード/アンロード再試行回数",
            0xE1 => "ロード/アンロードサイクル回数",
            0xE6 => "ドライブ寿命保護ステータス",
            0xE7 => "SSD寿命残量",
            0xE8 => "利用可能予備領域",
            0xE9 => "メディア消耗指標",
            0xEA => "平均消去回数",
            0xEB => "正常ブロック数",
            0xF0 => "ヘッドシーク時間",
            0xF1 => "総書き込み量 (ホスト)",
            0xF2 => "総読み込み量 (ホスト)",
            0xF6 => "ホスト総書き込みセクタ数",
            0xF9 => "NAND総書き込み量",
            0xFA => "リードエラー再試行レート",
            0xFE => "落下保護イベント数",
            _ => "ベンダー固有",
        };
    }
    if lang == 2 {
        return match id {
            0x01 => "读取错误率",
            0x03 => "起转时间",
            0x04 => "启动/停止次数",
            0x05 => "重新映射扇区计数",
            0x07 => "寻道错误率",
            0x09 => "通电时间",
            0x0A => "旋转重试次数",
            0x0C => "通电次数",
            0xAE => "意外断电次数",
            0xBB => "报告的无法纠正错误",
            0xBC => "命令超时",
            0xBE => "气流温度",
            0xC0 => "断电磁头收回次数",
            0xC1 => "加载/卸载周期计数",
            0xC2 => "温度",
            0xC4 => "重映射事件计数",
            0xC5 => "当前待映射扇区计数",
            0xC6 => "无法校正的扇区计数",
            0xC7 => "UltraDMA CRC 错误计数",
            0xE7 => "SSD 剩余寿命",
            0xE9 => "介质磨损指标",
            0xF1 => "主机总写入量",
            0xF2 => "主机总读取量",
            _ => ata_attr_name(id),
        };
    }
    if lang == 3 {
        return match id {
            0x01 => "讀取錯誤率",
            0x03 => "起動時間",
            0x04 => "啟動/停止次數",
            0x05 => "重新配置磁區數",
            0x07 => "搜尋錯誤率",
            0x09 => "已用時間",
            0x0A => "旋轉重試次數",
            0x0C => "已用次數",
            0xAE => "非預期斷電次數",
            0xBB => "回報無法修正的錯誤",
            0xBC => "命令逾時",
            0xBE => "氣流溫度",
            0xC0 => "斷電退回次數",
            0xC1 => "載入/卸載循環次數",
            0xC2 => "溫度",
            0xC4 => "重新配置事件數",
            0xC5 => "目前待處理磁區數",
            0xC6 => "無法修正的磁區數",
            0xC7 => "UltraDMA CRC 錯誤數",
            0xE7 => "SSD 剩餘壽命",
            0xE9 => "媒體磨損指標",
            0xF1 => "總計寫入 (主機)",
            0xF2 => "總計讀取 (主機)",
            _ => ata_attr_name(id),
        };
    }
    ata_attr_name(id)
}
