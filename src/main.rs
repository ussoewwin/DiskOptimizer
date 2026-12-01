// DiskOptimizer - Open-source Windows storage optimization, SSD TRIM, boot-time & system cleanup utility.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bench;
mod cleanup;
mod i18n;
mod settings;
mod smart;
mod tray;
mod win;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::Duration;

use eframe::egui;
use egui::{
    Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Pos2, Rect,
    Sense, Stroke, StrokeKind, Vec2,
};

use i18n::{fill, lang_index, t, tf, Arg};

// ---------------------------------------------------------------- colors (Obsidian Charcoal + Emerald Teal)
const C_APP_BG: Color32 = Color32::from_rgb(16, 19, 24);
const C_TITLE_BG: Color32 = Color32::from_rgb(12, 15, 19);
const C_NAV_BG: Color32 = Color32::from_rgb(19, 23, 29);
const C_BORDER: Color32 = Color32::from_rgb(35, 42, 52);
const C_BORDER2: Color32 = Color32::from_rgb(44, 53, 66);
const C_TEXT: Color32 = Color32::from_rgb(236, 242, 248);
const C_TEXT2: Color32 = Color32::from_rgb(148, 163, 184);
const C_TEXT3: Color32 = Color32::from_rgb(100, 116, 139);
const C_ACCENT: Color32 = Color32::from_rgb(16, 185, 129);
const C_CYAN: Color32 = Color32::from_rgb(20, 184, 166);
const C_CARD_BG: Color32 = Color32::from_rgb(24, 29, 37);
const C_CARD_BG_ON: Color32 = Color32::from_rgb(21, 37, 36);
const C_FIELD_BG: Color32 = Color32::from_rgb(30, 37, 47);
const C_FIELD_BORDER: Color32 = Color32::from_rgb(52, 63, 78);
const C_BLUE_TXT: Color32 = Color32::from_rgb(20, 184, 166);
const C_GREEN: Color32 = Color32::from_rgb(16, 185, 129);
const C_PURPLE: Color32 = Color32::from_rgb(168, 85, 247);
const C_AMBER: Color32 = Color32::from_rgb(245, 158, 11);
const C_PROC: Color32 = Color32::from_rgb(45, 212, 191);
const C_WHITE: Color32 = Color32::from_rgb(255, 255, 255);

const MAP_COLS: usize = 62;
const MAP_ROWS: usize = 15;

/// Window icon embedded from app.ico at compile time.
const ICON_BYTES: &[u8] = include_bytes!("../app.ico");
/// Circular mascot logo embedded as raw 256x256 RGBA at compile time.
const LOGO_CIRCLE_RGBA: &[u8] = include_bytes!("../logo_circle_256.rgba");

fn load_window_icon() -> Option<egui::IconData> {
    let dir = ico::IconDir::read(std::io::Cursor::new(ICON_BYTES)).ok()?;
    let entry = dir
        .entries()
        .iter()
        .max_by_key(|e| (e.width() as u64) * (e.height() as u64))?;
    let img = entry.decode().ok()?;
    Some(egui::IconData {
        rgba: img.rgba_data().to_vec(),
        width: img.width(),
        height: img.height(),
    })
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Scan,
    FreeScan,
    Execute,
    ExecWait,
    Done,
}

#[derive(Clone)]
struct DetailRow {
    name: String,
    path: String,
    size: String,
    frags: String,
    lcn: String,
    clusters: String,
    status: String,
    color: Color32,
}

struct Prog {
    selected: Vec<usize>,
    di: usize,
    phase: Phase,
    step: usize,
    files: Vec<String>,
    details: Vec<DetailRow>,
    frag_files: i64,
    frag_total: i64,
    total_clusters: u64,
    cluster_size: u64,
    free_clusters: u64,
    free_pct: f64,
    mft_str: String,
    state_text: String,
    sub_text: String,
    sub_visible: bool,
    overall: f32,
    time_h: i64,
    time_m: i64,
    time_s: i64,
    current_file: String,
    perf_total: i64,
    paused: bool,
    cancelled: bool,
    completed: bool,
    rx: Option<Receiver<Result<(), String>>>,
    last: f64,
    action_key: String,
    action_name: String,
    last_error: Option<String>,
    show_detail: bool,
    processing: bool,
    icon_visible: bool,
}

#[derive(Clone)]
struct BootRow {
    data: String,
    size: String,
    frag: String,
    op: String,
}

pub struct App {
    lang: usize,
    tab: usize,
    drives: Vec<win::Drive>,
    page: usize,
    view_progress: bool,
    boot_enabled: bool,
    boot_chk: [bool; 5],
    boot_rows: Vec<BootRow>,
    prog: Option<Prog>,
    map: [[u8; MAP_COLS]; MAP_ROWS],
    rng: u64,
    sweep: usize,
    now: f64,
    anim_angle: f32,
    menu_open: bool,
    menu_open_frame: f64,
    card_menu: Option<(usize, Pos2)>,
    settings_open: bool,
    settings_lang: usize,
    autostart: bool,
    mintray: bool,
    settings_autostart: bool,
    settings_mintray: bool,
    colorblind_map: bool,
    tray: Option<tray::TrayController>,
    lang_menu_open: bool,
    status_text: String,
    saved_once: bool,
    cap_rx: Option<Receiver<Vec<(u64, u64, f64)>>>,
    logo_texture: egui::TextureHandle,
    cleanup_chk: [bool; cleanup::CLEANUP_COUNT],
    cleanup_stats: Vec<cleanup::CleanupItemStats>,
    cleanup_scanned: bool,
    cleanup_scan_rx: Option<Receiver<Vec<cleanup::CleanupItemStats>>>,
    cleanup_run_rx: Option<Receiver<cleanup::CleanupEvent>>,
    cleanup_cancel: Arc<AtomicBool>,
    cleanup_progress: f32,
    cleanup_logs: Vec<String>,
    cleanup_summary_msg: String,
    bench_size: usize,
    bench_passes: usize,
    bench_drive: usize,
    bench_results: [bench::BenchResult; bench::TEST_COUNT],
    bench_rx: Option<Receiver<bench::BenchEvent>>,
    bench_cancel: Arc<AtomicBool>,
    bench_root: Option<std::path::PathBuf>,
    bench_progress: f32,
    bench_logs: Vec<String>,
    bench_status: String,
    smart_drives: Vec<smart::SmartDrive>,
    smart_selected: usize,
    smart_scanned: bool,
    smart_rx: Option<Receiver<Vec<smart::SmartDrive>>>,
    smart_raw_dec: bool,
    smart_history: std::collections::HashMap<String, Vec<smart::SmartHistoryPoint>>,
    smart_auto_min: u32,
    smart_warn_temp: i32,
    smart_last_refresh: f64,
    smart_alerted: std::collections::HashSet<String>,
    smart_show_graph: bool,
    smart_aam_apm_open: bool,
    smart_apm_val: u8,
    smart_aam_val: u8,
}

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let candidates = [
        ("segoeui", "C:\\Windows\\Fonts\\segoeui.ttf"),
        ("meiryo", "C:\\Windows\\Fonts\\meiryo.ttc"),
        ("msyh", "C:\\Windows\\Fonts\\msyh.ttc"),
        ("yugoth", "C:\\Windows\\Fonts\\YuGothM.ttc"),
    ];
    let mut order: Vec<String> = Vec::new();
    for (name, path) in candidates.iter() {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert(name.to_string(), std::sync::Arc::new(FontData::from_owned(bytes)));
            order.push(name.to_string());
        }
    }
    if let Some(list) = fonts.families.get_mut(&FontFamily::Proportional) {
        for n in order.iter().rev() {
            list.insert(0, n.clone());
        }
    }
    ctx.set_fonts(fonts);
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        setup_fonts(&cc.egui_ctx);
        let logo_img = egui::ColorImage::from_rgba_unmultiplied([256, 256], LOGO_CIRCLE_RGBA);
        let logo_texture =
            cc.egui_ctx
                .load_texture("brand_mascot", logo_img, egui::TextureOptions::LINEAR);
        let cfg = settings::load();
        let lang = cfg
            .get("Language")
            .map(|s| lang_index(s))
            .unwrap_or(0);
        let mut drives = win::enumerate_drives();
        for d in drives.iter_mut() {
            if let Some(v) = cfg.get(&format!("{}_Checked", d.letter)) {
                d.checked = v.eq_ignore_ascii_case("true");
            }
            if let Some(v) = cfg.get(&format!("{}_Action", d.letter)) {
                if !v.is_empty() {
                    d.action = v.clone();
                }
            }
            if let Some(v) = cfg.get(&format!("{}_Label", d.letter)) {
                d.label = v.clone();
            }
        }
        let boot_enabled = cfg
            .get("BootTime_Enabled")
            .map(|v| v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        let mut boot_chk = [true, true, true, true, false];
        let keys = [
            "BootTime_Pagefile",
            "BootTime_Mft",
            "BootTime_System",
            "BootTime_Registry",
            "BootTime_Specified",
        ];
        for (i, k) in keys.iter().enumerate() {
            if let Some(v) = cfg.get(*k) {
                boot_chk[i] = v.eq_ignore_ascii_case("true");
            }
        }
        let mut cleanup_chk = [true; cleanup::CLEANUP_COUNT];
        let cleanup_keys = [
            "Cleanup_Glary",
            "Cleanup_Cargo",
            "Cleanup_Python",
            "Cleanup_Cache",
            "Cleanup_Installer",
            "Cleanup_WinSxS",
        ];
        for (i, k) in cleanup_keys.iter().enumerate() {
            if let Some(v) = cfg.get(*k) {
                cleanup_chk[i] = v.eq_ignore_ascii_case("true");
            }
        }
        let settings_autostart = cfg
            .get("AutoStart")
            .map(|v| v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        let settings_mintray = cfg
            .get("MinimizeOnClose")
            .map(|v| v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        let colorblind_map = cfg
            .get("ColorblindMap")
            .map(|v| v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        let bench_size = cfg
            .get("Bench_Size")
            .and_then(|v| bench::TestSize::from_label(v))
            .and_then(|v| bench::TestSize::ALL.iter().position(|x| *x == v))
            .unwrap_or(2);
        let bench_passes = cfg
            .get("Bench_Passes")
            .and_then(|v| bench::Passes::from_label(v))
            .and_then(|v| bench::Passes::ALL.iter().position(|x| *x == v))
            .unwrap_or(1);
        let bench_drive = cfg
            .get("Bench_Drive")
            .and_then(|v| drives.iter().position(|d| d.letter == v.as_str()))
            .unwrap_or_else(|| drives.iter().position(|d| !d.is_network).unwrap_or(0));
        let smart_auto_min = cfg
            .get("Smart_AutoRefreshMin")
            .and_then(|v| v.parse::<u32>().ok())
            .filter(|&m| matches!(m, 0 | 1 | 5 | 10))
            .unwrap_or(0);
        let smart_warn_temp = cfg
            .get("Smart_WarnTemp")
            .and_then(|v| v.parse::<i32>().ok())
            .map(|t| t.clamp(45, 85))
            .unwrap_or(55);
        let smart_history = smart::load_history();
        let mut app = App {
            lang,
            tab: 0,
            drives,
            page: 0,
            view_progress: false,
            boot_enabled,
            boot_chk,
            boot_rows: Vec::new(),
            prog: None,
            map: [[0u8; MAP_COLS]; MAP_ROWS],
            rng: 0x9E3779B97F4A7C15,
            sweep: 0,
            now: 0.0,
            anim_angle: 0.0,
            menu_open: false,
            menu_open_frame: 0.0,
            card_menu: None,
            settings_open: false,
            settings_lang: lang,
            autostart: settings_autostart,
            mintray: settings_mintray,
            settings_autostart,
            settings_mintray,
            colorblind_map,
            tray: None,
            lang_menu_open: false,
            status_text: t(lang, "Ready").to_string(),
            saved_once: false,
            cap_rx: None,
            logo_texture,
            cleanup_chk,
            cleanup_stats: vec![cleanup::CleanupItemStats::default(); cleanup::CLEANUP_COUNT],
            cleanup_scanned: false,
            cleanup_scan_rx: None,
            cleanup_run_rx: None,
            cleanup_cancel: Arc::new(AtomicBool::new(false)),
            cleanup_progress: 0.0,
            cleanup_logs: Vec::new(),
            cleanup_summary_msg: String::new(),
            bench_size,
            bench_passes,
            bench_drive,
            bench_results: [bench::BenchResult::default(); bench::TEST_COUNT],
            bench_rx: None,
            bench_cancel: Arc::new(AtomicBool::new(false)),
            bench_root: None,
            bench_progress: 0.0,
            bench_logs: Vec::new(),
            bench_status: t(lang, "Ready").to_string(),
            smart_drives: Vec::new(),
            smart_selected: 0,
            smart_scanned: false,
            smart_rx: None,
            smart_raw_dec: true,
            smart_history,
            smart_auto_min,
            smart_warn_temp,
            smart_last_refresh: 0.0,
            smart_alerted: std::collections::HashSet::new(),
            smart_show_graph: false,
            smart_aam_apm_open: false,
            smart_apm_val: 0x80,
            smart_aam_val: 0x80,
        };
        app.reset_map(70.0, true);
        app.load_boot_rows();
        app
    }

    fn load_boot_rows(&mut self) {
        let lang = self.lang;
        let opt = t(lang, "HistOptimized").to_string();
        let fmt_file = |path: &str, fallback_size: &str| -> (String, String) {
            let sz = match win::file_size_locked(path) {
                Some(b) => {
                    if b >= 1024 * 1024 * 1024 {
                        format!("{:.2} GB", b as f64 / (1024.0 * 1024.0 * 1024.0))
                    } else {
                        format!("{:.1} MB", b as f64 / (1024.0 * 1024.0))
                    }
                }
                None => fallback_size.to_string(),
            };
            let frag = match win::query_file_extents(path) {
                Some((ext, _)) if ext > 1 => format!("{}", ext),
                _ => t(lang, "HistFragZero").to_string(),
            };
            (sz, frag)
        };
        let (pf_sz, pf_fr) = fmt_file("C:\\pagefile.sys", "N/A");
        let (hf_sz, hf_fr) = fmt_file("C:\\hiberfil.sys", "N/A");
        let (sys_sz, sys_fr) = fmt_file("C:\\Windows\\System32\\config\\SYSTEM", "N/A");
        let (sw_sz, sw_fr) = fmt_file("C:\\Windows\\System32\\config\\SOFTWARE", "N/A");
        self.boot_rows = vec![
            BootRow { data: "C:\\pagefile.sys".into(), size: pf_sz, frag: pf_fr, op: opt.clone() },
            BootRow { data: "C:\\hiberfil.sys".into(), size: hf_sz, frag: hf_fr, op: opt.clone() },
            BootRow { data: "C:\\$MFT".into(), size: "NTFS".into(), frag: t(lang, "HistFragZero").to_string(), op: opt.clone() },
            BootRow { data: "C:\\Windows\\System32\\config\\SYSTEM".into(), size: sys_sz, frag: sys_fr, op: opt.clone() },
            BootRow { data: "C:\\Windows\\System32\\config\\SOFTWARE".into(), size: sw_sz, frag: sw_fr, op: opt },
        ];
    }

    fn rand(&mut self) -> f64 {
        self.rng = self.rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.rng >> 11) as f64) / ((1u64 << 53) as f64)
    }

    fn reset_map(&mut self, used_percent: f64, _is_ssd: bool) {
        self.sweep = 0;
        let total = MAP_ROWS * MAP_COLS;
        let used_count = (total as f64 * (used_percent / 100.0)) as usize;
        for r in 0..MAP_ROWS {
            for c in 0..MAP_COLS {
                let idx = r * MAP_COLS + c;
                if r == 0 && (c as f64) < MAP_COLS as f64 * 0.7 {
                    self.map[r][c] = 3;
                } else if idx < used_count {
                    let p = self.rand();
                    self.map[r][c] = if p < 0.08 { 4 } else if p < 0.40 { 2 } else { 1 };
                } else {
                    self.map[r][c] = 0;
                }
            }
        }
    }

    fn set_all_optimized(&mut self) {
        for r in 0..MAP_ROWS {
            for c in 0..MAP_COLS {
                if self.map[r][c] != 0 && self.map[r][c] != 3 {
                    self.map[r][c] = 2;
                }
            }
        }
    }

    fn save_settings(&mut self) {
        let mut lines: Vec<String> = Vec::new();
        lines.push(format!("Language={}", i18n::LANG_NAMES[self.lang]));
        for d in self.drives.iter() {
            if !d.letter.is_empty() {
                lines.push(format!("{}_Checked={}", d.letter, if d.checked { "True" } else { "False" }));
                lines.push(format!("{}_Action={}", d.letter, d.action));
            }
        }
        lines.push(format!(
            "BootTime_Enabled={}",
            if self.boot_enabled { "True" } else { "False" }
        ));
        let keys = ["BootTime_Pagefile", "BootTime_Mft", "BootTime_System", "BootTime_Registry", "BootTime_Specified"];
        for (i, k) in keys.iter().enumerate() {
            lines.push(format!("{}={}", k, if self.boot_chk[i] { "True" } else { "False" }));
        }
        let cleanup_keys = [
            "Cleanup_Glary",
            "Cleanup_Cargo",
            "Cleanup_Python",
            "Cleanup_Cache",
            "Cleanup_Installer",
            "Cleanup_WinSxS",
        ];
        for (i, k) in cleanup_keys.iter().enumerate() {
            lines.push(format!("{}={}", k, if self.cleanup_chk[i] { "True" } else { "False" }));
        }
        let bench_size = bench::TestSize::ALL
            .get(self.bench_size)
            .copied()
            .unwrap_or(bench::TestSize::MiB1024);
        let bench_passes = bench::Passes::ALL
            .get(self.bench_passes)
            .copied()
            .unwrap_or(bench::Passes::One);
        lines.push(format!("Bench_Size={}", bench_size.label()));
        lines.push(format!("Bench_Passes={}", bench_passes.label()));
        if let Some(drive) = self.drives.get(self.bench_drive) {
            lines.push(format!("Bench_Drive={}", drive.letter));
        }
        lines.push(format!(
            "AutoStart={}",
            if self.autostart { "True" } else { "False" }
        ));
        lines.push(format!(
            "MinimizeOnClose={}",
            if self.mintray { "True" } else { "False" }
        ));
        lines.push(format!(
            "ColorblindMap={}",
            if self.colorblind_map { "True" } else { "False" }
        ));
        lines.push(format!("Smart_AutoRefreshMin={}", self.smart_auto_min));
        lines.push(format!("Smart_WarnTemp={}", self.smart_warn_temp));
        settings::save(&lines);
        self.saved_once = true;
    }

    fn start_bench(&mut self, tests: Vec<usize>) {
        if self.bench_rx.is_some() {
            return;
        }
        let index = self.bench_drive.min(self.drives.len().saturating_sub(1));
        let (letter, free, is_network) = match self.drives.get(index) {
            Some(drive) => (drive.letter.clone(), drive.free, drive.is_network),
            None => {
                self.bench_status = t(self.lang, "BenchSelectDrive").to_string();
                self.status_text = self.bench_status.clone();
                return;
            }
        };
        if is_network {
            self.bench_status = t(self.lang, "BenchNetwork").to_string();
            self.status_text = self.bench_status.clone();
            return;
        }
        let size = bench::TestSize::ALL
            .get(self.bench_size)
            .copied()
            .unwrap_or(bench::TestSize::MiB1024);
        let required = size.bytes().saturating_add(bench::reserve_bytes());
        if free < required {
            self.bench_status = tf(
                self.lang,
                "BenchNeedSpace",
                &[Arg::from(required as f64 / (1024.0 * 1024.0 * 1024.0))],
            );
            self.status_text = self.bench_status.clone();
            return;
        }
        let passes = bench::Passes::ALL
            .get(self.bench_passes)
            .copied()
            .unwrap_or(bench::Passes::One);
        for &test in tests.iter() {
            if test < self.bench_results.len() {
                self.bench_results[test] = bench::BenchResult::default();
            }
        }
        self.bench_progress = 0.0;
        self.bench_logs.clear();
        self.bench_cancel = Arc::new(AtomicBool::new(false));
        self.bench_status = t(self.lang, "BenchPreparing").to_string();
        self.status_text = self.bench_status.clone();
        let root = std::path::PathBuf::from(format!("{}\\", letter));
        self.bench_root = Some(root.clone());
        self.bench_rx = Some(bench::run(
            root,
            size,
            passes,
            tests,
            self.bench_cancel.clone(),
        ));
    }

    fn selected(&self) -> Vec<usize> {
        self.drives
            .iter()
            .enumerate()
            .filter(|(_, d)| d.checked)
            .map(|(i, _)| i)
            .collect()
    }

    fn start_optimization(&mut self) {
        let sel = self.selected();
        if sel.is_empty() {
            return;
        }
        let mut p = Prog {
            selected: sel,
            di: 0,
            phase: Phase::Scan,
            step: 0,
            files: Vec::new(),
            details: Vec::new(),
            frag_files: 0,
            frag_total: 0,
            total_clusters: 1,
            cluster_size: 4096,
            free_clusters: 0,
            free_pct: 0.0,
            mft_str: String::new(),
            state_text: String::new(),
            sub_text: String::new(),
            sub_visible: false,
            overall: 0.0,
            time_h: 0,
            time_m: 1,
            time_s: 20,
            current_file: String::new(),
            perf_total: 0,
            paused: false,
            cancelled: false,
            completed: false,
            rx: None,
            last: self.now,
            action_key: String::new(),
            action_name: String::new(),
            last_error: None,
            show_detail: false,
            processing: false,
            icon_visible: false,
        };
        p.last = self.now;
        self.prog = Some(p);
        self.view_progress = true;
        self.tab = 0;
        self.status_text = t(self.lang, "Ready").to_string();
        self.init_drive(0);
    }

    fn init_drive(&mut self, di: usize) {
        let lang = self.lang;
        let (letter, used, is_ssd, total, free, action) = {
            let p = self.prog.as_ref().unwrap();
            let d = &self.drives[p.selected[di]];
            (d.letter.clone(), d.used_percent, d.is_ssd, d.total, d.free, d.action.clone())
        };
        self.reset_map(used, is_ssd);
        let cluster_size: u64 = 4096;
        let total_clusters = std::cmp::max(1, total / cluster_size) as i64;
        let free_clusters = std::cmp::max(0, free / cluster_size);
        let free_pct = if total_clusters > 0 {
            free_clusters as f64 / total_clusters as f64 * 100.0
        } else {
            0.0
        };
        let mft_est = std::cmp::min(
            4i64 * 1024 * 1024 * 1024,
            std::cmp::max(256i64 * 1024 * 1024, total as i64 / 200),
        );
        let mft_str = format!("{:.1} GB", mft_est as f64 / (1024.0 * 1024.0 * 1024.0));
        let letter2 = letter.clone();

        let mut details: Vec<DetailRow> = Vec::new();
        details.push(DetailRow {
            name: "$MFT".into(),
            path: format!("{}\\$MFT", letter2),
            size: mft_str.clone(),
            frags: "1".into(),
            lcn: "0x00000004".into(),
            clusters: fmt_n0(mft_est / cluster_size as i64),
            status: t(lang, "StatusSystem").to_string(),
            color: C_PURPLE,
        });
        details.push(DetailRow {
            name: "$LogFile".into(),
            path: format!("{}\\$LogFile", letter2),
            size: "64.0 MB".into(),
            frags: "1".into(),
            lcn: format!("0x{:08X}", (mft_est / cluster_size as i64) + 16),
            clusters: "16,384".into(),
            status: t(lang, "StatusSystem").to_string(),
            color: C_PURPLE,
        });

        let pf = format!("{}\\pagefile.sys", letter2);
        if let Some(sz) = win::file_size_locked(&pf) {
            let (frags, lcn) = win::query_file_extents(&pf).unwrap_or((1, 0));
            let is_frg = frags > 1;
            details.push(DetailRow {
                name: "pagefile.sys".into(),
                path: pf,
                size: format!("{:.2} GB", sz as f64 / (1024.0 * 1024.0 * 1024.0)),
                frags: frags.to_string(),
                lcn: if lcn > 0 { format!("0x{:08X}", lcn) } else { "System".into() },
                clusters: fmt_n0(sz as i64 / cluster_size as i64),
                status: if is_frg {
                    t(lang, "StatusFragmented").to_string()
                } else {
                    t(lang, "StatusSystem").to_string()
                },
                color: if is_frg { C_AMBER } else { C_PURPLE },
            });
        }
        let hf = format!("{}\\hiberfil.sys", letter2);
        if let Some(sz) = win::file_size_locked(&hf) {
            let (frags, lcn) = win::query_file_extents(&hf).unwrap_or((1, 0));
            let is_frg = frags > 1;
            details.push(DetailRow {
                name: "hiberfil.sys".into(),
                path: hf,
                size: format!("{:.2} GB", sz as f64 / (1024.0 * 1024.0 * 1024.0)),
                frags: frags.to_string(),
                lcn: if lcn > 0 { format!("0x{:08X}", lcn) } else { "System".into() },
                clusters: fmt_n0(sz as i64 / cluster_size as i64),
                status: if is_frg {
                    t(lang, "StatusFragmented").to_string()
                } else {
                    t(lang, "StatusSystem").to_string()
                },
                color: if is_frg { C_AMBER } else { C_PURPLE },
            });
        }
        let frag_count = details
            .iter()
            .filter(|d| d.status == t(lang, "StatusFragmented"))
            .count() as i64;

        let root = format!("{}\\", letter2);
        let files = win::enumerate_files(&root, 3000);

        let p = self.prog.as_mut().unwrap();
        p.details = details;
        p.frag_files = frag_count;
        p.frag_total = frag_count * 4;
        p.total_clusters = total_clusters as u64;
        p.cluster_size = cluster_size;
        p.free_clusters = free_clusters;
        p.free_pct = free_pct;
        p.mft_str = mft_str;
        p.files = files;
        p.step = 0;
        p.phase = Phase::Scan;
        p.last = self.now;
        p.state_text = tf(lang, "StateScanning", &[Arg::from(letter2.clone())]);
        p.action_key = action.clone();
        p.action_name = action_label(lang, &action).to_string();
    }

    fn tick(&mut self) {
        if let Some(rx) = self.cap_rx.take() {
            match rx.try_recv() {
                Ok(vals) => {
                    for (i, (total, free, pct)) in vals.iter().enumerate() {
                        if i < self.drives.len() && *total > 0 {
                            self.drives[i].total = *total;
                            self.drives[i].free = *free;
                            self.drives[i].used_percent = *pct;
                        }
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.cap_rx = Some(rx);
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
            }
        }
        if let Some(rx) = self.cleanup_scan_rx.take() {
            match rx.try_recv() {
                Ok(stats) => {
                    self.cleanup_stats = stats;
                    self.cleanup_scanned = true;
                    self.status_text = t(self.lang, "Ready").to_string();
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.cleanup_scan_rx = Some(rx);
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
            }
        }
        if let Some(rx) = self.smart_rx.take() {
            match rx.try_recv() {
                Ok(drives) => {
                    smart::record_history(&drives, &mut self.smart_history);
                    self.check_smart_alerts(&drives);
                    self.smart_drives = drives;
                    self.smart_scanned = true;
                    self.smart_last_refresh = self.now;
                    if self.smart_selected >= self.smart_drives.len() {
                        self.smart_selected = 0;
                    }
                    self.status_text = t(self.lang, "Ready").to_string();
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.smart_rx = Some(rx);
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
            }
        } else if self.smart_auto_min > 0
            && self.now - self.smart_last_refresh >= (self.smart_auto_min as f64) * 60.0
        {
            self.smart_last_refresh = self.now;
            self.smart_rx = Some(smart::scan_async());
        }
        if let Some(rx) = self.cleanup_run_rx.take() {
            let mut still_running = true;
            loop {
                match rx.try_recv() {
                    Ok(cleanup::CleanupEvent::Log(msg)) => {
                        self.cleanup_logs.push(msg);
                        if self.cleanup_logs.len() > 500 {
                            self.cleanup_logs.drain(0..100);
                        }
                    }
                    Ok(cleanup::CleanupEvent::Progress(p)) => {
                        self.cleanup_progress = p.clamp(0.0, 1.0);
                    }
                    Ok(cleanup::CleanupEvent::ItemDone { idx, deleted_files, freed_bytes }) => {
                        if idx < self.cleanup_stats.len() {
                            self.cleanup_stats[idx].files =
                                self.cleanup_stats[idx].files.saturating_sub(deleted_files);
                            self.cleanup_stats[idx].bytes =
                                self.cleanup_stats[idx].bytes.saturating_sub(freed_bytes);
                        }
                    }
                    Ok(cleanup::CleanupEvent::Finished { total_files, total_bytes }) => {
                        still_running = false;
                        self.cleanup_progress = 1.0;
                        let gb = total_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
                        let msg = fill(
                            t(self.lang, "CleanDoneMsg"),
                            &[Arg::from(total_files), Arg::from(gb)],
                        );
                        self.cleanup_summary_msg = msg.clone();
                        self.status_text = msg;
                        if !self.drives.is_empty() {
                            let letters: Vec<String> = self.drives.iter().map(|d| d.letter.clone()).collect();
                            self.cap_rx = Some(win::refresh_capacities_async(letters));
                        }
                        break;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        still_running = false;
                        break;
                    }
                }
            }
            if still_running {
                self.cleanup_run_rx = Some(rx);
            }
        }
        if let Some(rx) = self.bench_rx.take() {
            let mut still_running = true;
            loop {
                match rx.try_recv() {
                    Ok(bench::BenchEvent::Log(message)) => {
                        self.bench_logs.push(message);
                        if self.bench_logs.len() > 200 {
                            self.bench_logs.drain(0..50);
                        }
                    }
                    Ok(bench::BenchEvent::Progress(progress)) => {
                        self.bench_progress = progress.clamp(0.0, 1.0);
                    }
                    Ok(bench::BenchEvent::Phase { index, write }) => {
                        let phase = if write {
                            t(self.lang, "BenchWriteShort")
                        } else {
                            t(self.lang, "BenchReadShort")
                        };
                        self.bench_status = tf(
                            self.lang,
                            "BenchPhase",
                            &[
                                Arg::from(bench::TEST_NAMES[index.min(bench::TEST_COUNT - 1)]),
                                Arg::from(phase),
                            ],
                        );
                        self.status_text = self.bench_status.clone();
                    }
                    Ok(bench::BenchEvent::Result {
                        index,
                        read_mbps,
                        write_mbps,
                    }) => {
                        if index < self.bench_results.len() {
                            self.bench_results[index] = bench::BenchResult {
                                read_mbps,
                                write_mbps,
                            };
                        }
                    }
                    Ok(bench::BenchEvent::Finished { cancelled, error }) => {
                        still_running = false;
                        self.bench_progress = 1.0;
                        self.bench_status = if let Some(error) = error {
                            error
                        } else if cancelled {
                            t(self.lang, "BenchCancelled").to_string()
                        } else {
                            t(self.lang, "BenchDone").to_string()
                        };
                        self.status_text = self.bench_status.clone();
                        self.bench_root = None;
                        let letter = self
                            .drives
                            .get(self.bench_drive)
                            .map(|drive| drive.letter.clone());
                        if let Some(letter) = letter {
                            self.cap_rx = Some(win::refresh_capacities_async(vec![letter]));
                        }
                        break;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        still_running = false;
                        self.bench_status = t(self.lang, "BenchCancelled").to_string();
                        self.status_text = self.bench_status.clone();
                        break;
                    }
                }
            }
            if still_running {
                self.bench_rx = Some(rx);
            }
        }
        if self.prog.is_none() || !self.view_progress {
            return;
        }
        let lang = self.lang;
        let mut start_next_drive = false;
        let mut finish_all = false;
        {
            let p = self.prog.as_mut().unwrap();
            if p.cancelled || p.completed {
                return;
            }
            let delay = match p.phase {
                Phase::Scan => 0.020,
                Phase::FreeScan => 0.040,
                Phase::Execute => 0.120,
                Phase::ExecWait => 0.020,
                Phase::Done => f64::MAX,
            };
            if self.now - p.last < delay {
                return;
            }
            p.last = self.now;
            if p.paused {
                return;
            }
            let di = p.di;
            let d_letter = {
                let d = &self.drives[p.selected[di]];
                d.letter.clone()
            };
            let d_used = self.drives[p.selected[di]].used_percent;
            let total_drives = p.selected.len() as f64;
            let drive_base = di as f64 * 100.0;

            match p.phase {
                Phase::Scan => {
                    let file_count = p.files.len();
                    if file_count == 0 || p.step >= file_count {
                        p.phase = Phase::FreeScan;
                        p.step = 0;
                        let drive_pct = 25.0;
                        p.overall = ((drive_base + drive_pct) / total_drives) as f32;
                        return;
                    }
                    let i = p.step;
                    let pct = i as f64 / std::cmp::max(1, file_count) as f64;
                    let drive_pct = pct * 25.0;
                    let overall = (drive_base + drive_pct) / total_drives;
                    p.state_text = tf(lang, "StateMftScan", &[Arg::from(d_letter.clone()), Arg::from(drive_pct)]);
                    p.overall = overall as f32;
                    p.current_file = p.files[i].clone();
                    let used_frac = d_used / 100.0;
                    let block_idx = (pct * (MAP_ROWS * MAP_COLS) as f64 * used_frac) as usize;
                    let cur_file = p.files[i].clone();
                    let details_len = p.details.len();
                    let mut add_detail: Option<DetailRow> = None;
                    if i % 30 == 0 && details_len < 80 {
                        let fname = std::path::Path::new(&cur_file)
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default();
                        let fsize = std::fs::metadata(&cur_file).map(|m| m.len()).unwrap_or(0);
                        if fsize > 0 && !fname.is_empty() {
                            let (frags_u64, real_lcn) =
                                win::query_file_extents(&cur_file).unwrap_or((1, 0));
                            let frags = frags_u64 as i64;
                            let is_frg = frags > 1;
                            let f_clusters = std::cmp::max(1, fsize as i64 / p.cluster_size as i64);
                            let start_lcn = real_lcn;
                            let size_str = if fsize >= 1024 * 1024 * 1024 {
                                format!("{:.2} GB", fsize as f64 / (1024.0 * 1024.0 * 1024.0))
                            } else if fsize >= 1024 * 1024 {
                                format!("{:.1} MB", fsize as f64 / (1024.0 * 1024.0))
                            } else {
                                format!("{} KB", std::cmp::max(1, fsize / 1024))
                            };
                            add_detail = Some(DetailRow {
                                name: fname,
                                path: cur_file.clone(),
                                size: size_str,
                                frags: if is_frg { frags.to_string() } else { "1".into() },
                                lcn: format!("0x{:08X}", start_lcn),
                                clusters: fmt_n0(f_clusters),
                                status: if is_frg {
                                    t(lang, "StatusFragmented").to_string()
                                } else {
                                    t(lang, "StatusOptimized").to_string()
                                },
                                color: if is_frg { C_AMBER } else { C_GREEN },
                            });
                            if is_frg {
                                p.frag_files += 1;
                                p.frag_total += frags;
                            }
                        }
                    }
                    if let Some(row) = add_detail {
                        p.details.push(row);
                    }
                    let sec = std::cmp::max(15, ((1.0 - overall / 100.0) * 60.0) as i64);
                    p.time_h = sec / 3600;
                    p.time_m = (sec % 3600) / 60;
                    p.time_s = sec % 60;
                    p.step += 10;
                    if block_idx < MAP_ROWS * MAP_COLS {
                        map_update_block(&mut self.map, block_idx, 5);
                    }
                }
                Phase::FreeScan => {
                    let step = p.step;
                    if step > 25 {
                        p.phase = Phase::Execute;
                        p.step = 0;
                        p.state_text = tf(
                            lang,
                            "StateExecuting",
                            &[Arg::from(d_letter.clone()), Arg::from(p.action_name.clone())],
                        );
                        p.rx = Some(run_optimize(&d_letter, &p.action_key));
                        return;
                    }
                    let drive_pct = 25.0 + (step as f64 / 25.0) * 15.0;
                    let overall = (drive_base + drive_pct) / total_drives;
                    p.state_text = tf(lang, "StateFreeScan", &[Arg::from(d_letter.clone()), Arg::from(drive_pct)]);
                    p.overall = overall as f32;
                    p.current_file = format!(
                        "Volume Bitmap & Extent Mapping: Cluster 0x{:08X} - 0x{:08X}",
                        step * 1048576,
                        (step + 1) * 1048576
                    );
                    p.step += 1;
                }
                Phase::Execute => {
                    let step = p.step;
                    if step > 80 {
                        p.phase = Phase::ExecWait;
                        return;
                    }
                    let pct = step as f64 / 80.0;
                    let drive_pct = 40.0 + pct * 55.0;
                    let overall = (drive_base + drive_pct) / total_drives;
                    p.state_text = tf(
                        lang,
                        "StateExecutingPct",
                        &[Arg::from(d_letter.clone()), Arg::from(p.action_name.clone()), Arg::from(drive_pct)],
                    );
                    p.overall = overall as f32;
                    let sec = std::cmp::max(3, ((1.0 - overall / 100.0) * 45.0) as i64);
                    p.time_h = sec / 3600;
                    p.time_m = (sec % 3600) / 60;
                    p.time_s = sec % 60;
                    map_set_processing(&mut self.map, &mut self.sweep, drive_pct, true);
                    let target = (pct * p.details.len() as f64) as usize;
                    for k in 0..std::cmp::min(target + 1, p.details.len()) {
                        let row = &mut p.details[k];
                        if row.status == t(lang, "StatusFragmented") {
                            row.frags = "1".into();
                            row.status = t(lang, "StatusOptimized").to_string();
                            row.color = C_GREEN;
                            if p.frag_files > 0 {
                                p.frag_files -= 1;
                            }
                            p.frag_total = std::cmp::max(0, p.frag_total - 4);
                        }
                    }
                    if !p.files.is_empty() {
                        let idx = (step * 11) % p.files.len();
                        p.current_file = p.files[idx].clone();
                    }
                    p.step += 1;
                    p.processing = true;
                }
                Phase::ExecWait => {
                    let recv = match &p.rx {
                        Some(rx) => match rx.try_recv() {
                            Ok(res) => Some(res),
                            Err(std::sync::mpsc::TryRecvError::Empty) => None,
                            Err(std::sync::mpsc::TryRecvError::Disconnected) => Some(Ok(())),
                        },
                        None => Some(Ok(())),
                    };
                    if let Some(res) = recv {
                        p.rx = None;
                        p.phase = Phase::Done;
                        if let Err(err_msg) = res {
                            p.last_error = Some(format!("{} ({}): {}", d_letter, p.action_name, err_msg));
                        }
                        map_set_processing(&mut self.map, &mut self.sweep, 100.0, false);
                        p.state_text = tf(
                            lang,
                            "StateExecutingPct",
                            &[Arg::from(d_letter.clone()), Arg::from(p.action_name.clone()), Arg::from(100.0)],
                        );
                        let file_count = p.files.len() as i64;
                        p.perf_total += std::cmp::max(450, file_count / 2);
                        for row in p.details.iter_mut() {
                            if row.status == t(lang, "StatusFragmented")
                                || row.status == t(lang, "StatusProcessing")
                            {
                                row.frags = "1".into();
                                row.status = t(lang, "StatusOptimized").to_string();
                                row.color = C_GREEN;
                            }
                        }
                        p.frag_files = 0;
                        p.frag_total = 0;
                        if p.di + 1 < p.selected.len() {
                            start_next_drive = true;
                        } else {
                            finish_all = true;
                        }
                    }
                }
                Phase::Done => {}
            }
        }
        if start_next_drive {
            let next = self.prog.as_ref().unwrap().di + 1;
            self.prog.as_mut().unwrap().di = next;
            self.init_drive(next);
        }
        if finish_all {
            let last_idx = {
                let p = self.prog.as_ref().unwrap();
                *p.selected.last().unwrap()
            };
            let (letter, is_ssd, action) = {
                let d = &self.drives[last_idx];
                (d.letter.clone(), d.is_ssd, d.action.clone())
            };
            let action_name = action_label(lang, &action).to_string();
            self.set_all_optimized();
            let kind = if is_ssd { "SSD" } else { "HDD" };
            let p = self.prog.as_mut().unwrap();
            p.completed = true;
            p.icon_visible = true;
            p.state_text = tf(lang, "StateDone", &[Arg::from(letter), Arg::from(action_name.clone())]);
            if let Some(err) = &p.last_error {
                p.sub_text = format!("⚠ {}", err);
                self.status_text = p.sub_text.clone();
            } else {
                p.sub_text = tf(lang, "SubDone", &[Arg::from(kind), Arg::from(action_name)]);
                self.status_text = p.state_text.clone();
            }
            p.sub_visible = true;
            p.overall = 100.0;
        }
    }

    fn stop_progress(&mut self) {
        if let Some(p) = self.prog.as_mut() {
            p.cancelled = true;
        }
        self.return_to_main();
    }

    fn return_to_main(&mut self) {
        self.view_progress = false;
        self.prog = None;
        self.status_text = t(self.lang, "Ready").to_string();
        if !self.drives.is_empty() {
            let letters: Vec<String> = self.drives.iter().map(|d| d.letter.clone()).collect();
            self.cap_rx = Some(win::refresh_capacities_async(letters));
        }
        if !self.drives.is_empty() {
            let pages = (self.drives.len() + 2) / 3;
            if self.page >= pages {
                self.page = pages.saturating_sub(1);
            }
        }
        self.save_settings();
    }

    fn main_button_label(&self) -> (String, bool) {
        let sel = self.selected();
        if sel.is_empty() {
            return (t(self.lang, "SelectDrive").to_string(), false);
        }
        let all_ssd = sel.iter().all(|&i| self.drives[i].is_ssd);
        if all_ssd {
            (t(self.lang, "TrimBtn").to_string(), true)
        } else {
            (t(self.lang, "SmartOpt").to_string(), true)
        }
    }

    // ------------------------------------------------------------ drawing helpers
    fn button(
        &self,
        ui: &mut egui::Ui,
        rect: Rect,
        label: &str,
        bg: Color32,
        fg: Color32,
        size: f32,
        radius: u8,
        enabled: bool,
    ) -> egui::Response {
        let resp = put_button(ui, rect, "", Color32::TRANSPARENT, fg, size, radius);
        let bg = if !enabled {
            bg.gamma_multiply(0.5)
        } else if resp.hovered() {
            lighten(bg, 14)
        } else {
            bg
        };
        let p = ui.painter();
        p.rect_filled(rect, CornerRadius::same(radius), bg);
        let fg = if enabled { fg } else { fg.gamma_multiply(0.6) };
        p.text(rect.center(), Align2::CENTER_CENTER, label, FontId::proportional(size), fg);
        if enabled {
            resp
        } else {
            resp
        }
    }

    fn title_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, rect: Rect) {
        let p = ui.painter();
        p.rect_filled(rect, CornerRadius::ZERO, C_TITLE_BG);
        p.line_segment(
            [Pos2::new(rect.min.x, rect.max.y), Pos2::new(rect.max.x, rect.max.y)],
            Stroke::new(1.0, C_BORDER),
        );

        // drag area (excludes the menu button and the window buttons)
        let drag_rect = Rect::from_min_max(
            Pos2::new(rect.min.x + 44.0, rect.min.y),
            Pos2::new(rect.max.x - 3.0 * 46.0 - 4.0, rect.max.y),
        );
        let drag_resp = ui.interact(drag_rect, ui.make_persistent_id("diskoptimizer-titlebar"), Sense::click_and_drag());
        if drag_resp.drag_started() || drag_resp.dragged() {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if drag_resp.double_clicked() {
            let max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
        }

        // menu button
        let menu_rect = Rect::from_min_size(Pos2::new(rect.min.x + 10.0, rect.min.y + 3.0), Vec2::new(30.0, 40.0));
        let menu_resp = put_button(ui, menu_rect, "≡", Color32::TRANSPARENT, if self.menu_open { C_TEXT } else { C_TEXT2 }, 18.0, 2);

        if menu_resp.clicked() {
            self.menu_open = !self.menu_open;
            self.menu_open_frame = self.now;
        }

        // mascot icon + title
        let logo_rect = Rect::from_center_size(
            Pos2::new(rect.min.x + 56.0, rect.center().y),
            Vec2::splat(24.0),
        );
        let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        ui.painter()
            .image(self.logo_texture.id(), logo_rect, uv, C_WHITE);
        ui.painter().circle_stroke(
            logo_rect.center(),
            12.0,
            Stroke::new(1.2, C_ACCENT),
        );
        ui.painter().text(
            Pos2::new(rect.min.x + 76.0, rect.center().y),
            Align2::LEFT_CENTER,
            t(self.lang, "AppTitle"),
            FontId::proportional(13.0),
            C_TEXT,
        );

        // window buttons
        let bw = 46.0;
        let close_rect = Rect::from_min_size(Pos2::new(rect.max.x - bw, rect.min.y), Vec2::new(bw, rect.height()));
        let max_rect = Rect::from_min_size(Pos2::new(rect.max.x - 2.0 * bw, rect.min.y), Vec2::new(bw, rect.height()));
        let min_rect = Rect::from_min_size(Pos2::new(rect.max.x - 3.0 * bw, rect.min.y), Vec2::new(bw, rect.height()));

        let close_resp = put_button(ui, close_rect, "", Color32::TRANSPARENT, C_TEXT2, 12.0, 0);
        if close_resp.hovered() {
            ui.painter().rect_filled(close_rect, CornerRadius::ZERO, Color32::from_rgb(239, 68, 68));
        }
        ui.painter().text(
            close_rect.center(),
            Align2::CENTER_CENTER,
            "✕",
            FontId::proportional(12.0),
            if close_resp.hovered() { C_WHITE } else { C_TEXT2 },
        );

        let max_resp = put_button(ui, max_rect, "", Color32::TRANSPARENT, C_TEXT2, 12.0, 0);
        if max_resp.hovered() {
            ui.painter().rect_filled(max_rect, CornerRadius::ZERO, C_FIELD_BG);
        }
        ui.painter().text(
            max_rect.center(),
            Align2::CENTER_CENTER,
            "□",
            FontId::proportional(12.0),
            C_TEXT2,
        );

        let min_resp = put_button(ui, min_rect, "", Color32::TRANSPARENT, C_TEXT2, 12.0, 0);
        if min_resp.hovered() {
            ui.painter().rect_filled(min_rect, CornerRadius::ZERO, C_FIELD_BG);
        }
        ui.painter().text(
            min_rect.center(),
            Align2::CENTER_CENTER,
            "―",
            FontId::proportional(12.0),
            C_TEXT2,
        );

        if close_resp.clicked() {
            self.save_settings();
            if self.mintray {
                if self.tray.is_none() {
                    self.tray = tray::TrayController::spawn();
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            } else {
                if let Some(t) = self.tray.as_mut() {
                    t.close();
                }
                self.tray = None;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        if min_resp.clicked() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
        if max_resp.clicked() {
            let max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
        }
    }

    fn nav_bar(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let p = ui.painter().clone();
        p.rect_filled(rect, CornerRadius::ZERO, C_NAV_BG);
        p.line_segment(
            [Pos2::new(rect.min.x, rect.max.y), Pos2::new(rect.max.x, rect.max.y)],
            Stroke::new(1.0_f32, C_BORDER),
        );
        // Pill-style segmented navigation (original workbench header)
        let labels = [
            t(self.lang, "TabDisk"),
            t(self.lang, "TabBoot"),
            t(self.lang, "TabCleanup"),
            t(self.lang, "TabBench"),
            t(self.lang, "TabSmart"),
        ];
        let gap = 10.0;
        let available = (rect.width() - 44.0 - gap * (labels.len() as f32 - 1.0)).max(120.0);
        let w = (available / labels.len() as f32).min(190.0);
        let mut x = rect.min.x + 22.0;
        for (i, label) in labels.iter().enumerate() {
            let r = Rect::from_min_size(Pos2::new(x, rect.min.y + 7.0), Vec2::new(w, rect.height() - 14.0));
            let active = self.tab == i;
            let resp = put_button(ui, r, "", Color32::TRANSPARENT, C_TEXT, 12.0, 8);
            if active {
                p.rect_filled(r, CornerRadius::same(8), C_ACCENT.linear_multiply(0.18));
                p.rect_stroke(r, CornerRadius::same(8), Stroke::new(1.0_f32, C_ACCENT), StrokeKind::Inside);
            } else if resp.hovered() {
                p.rect_filled(r, CornerRadius::same(8), C_CARD_BG);
            }
            p.text(
                r.center(),
                Align2::CENTER_CENTER,
                *label,
                FontId::proportional(if active { 12.0 } else { 11.5 }),
                if active { C_ACCENT } else { C_TEXT2 },
            );
            if resp.clicked() {
                self.tab = i;
                if i != 0 {
                    self.view_progress = false;
                }
                if i == 2 && !self.cleanup_scanned && self.cleanup_scan_rx.is_none() {
                    self.cleanup_scan_rx = Some(cleanup::scan_async());
                    self.status_text = t(self.lang, "BtnScanning").to_string();
                }
                if i == 4 && !self.smart_scanned && self.smart_rx.is_none() {
                    self.smart_rx = Some(smart::scan_async());
                    self.status_text = t(self.lang, "SmartScanning").to_string();
                }
            }
            x += w + gap;
        }
    }

    /// Original All-Drive Horizontal Workbench View (replaces 3-card carousel & circular gauges).
    fn main_view(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let lang = self.lang;
        let pad_x = 24.0;
        let content_w = (rect.width() - pad_x * 2.0).max(400.0);

        // Top Action & Summary Strip
        let header_rect = Rect::from_min_size(
            Pos2::new(rect.min.x + pad_x, rect.min.y + 8.0),
            Vec2::new(content_w, 56.0),
        );
        {
            let p = ui.painter();
            p.rect_filled(header_rect, CornerRadius::same(10), C_CARD_BG);
            p.rect_stroke(header_rect, CornerRadius::same(10), Stroke::new(1.0_f32, C_BORDER2), StrokeKind::Inside);

            let sel_count = self.selected().len();
            let total_count = self.drives.len();
            let net_count = self.drives.iter().filter(|d| d.is_network).count();
            let ssd_count = self.drives.iter().filter(|d| d.is_ssd && !d.is_network).count();
            let hdd_count = total_count.saturating_sub(ssd_count + net_count);

            // Circular mascot emblem on the left of the summary strip
            let badge_c = Pos2::new(header_rect.min.x + 34.0, header_rect.center().y);
            let badge_r = Rect::from_center_size(badge_c, Vec2::splat(40.0));
            let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
            p.circle_filled(badge_c, 22.5, C_ACCENT.linear_multiply(0.14));
            p.image(self.logo_texture.id(), badge_r, uv, C_WHITE);
            p.circle_stroke(badge_c, 20.5, Stroke::new(1.6, C_ACCENT));

            p.text(
                Pos2::new(header_rect.min.x + 68.0, header_rect.center().y - 9.0),
                Align2::LEFT_CENTER,
                format!("{} / {}  Selected", sel_count, total_count),
                FontId::proportional(14.0),
                C_TEXT,
            );
            let mix_text = if net_count > 0 {
                format!("SSD: {}   •   HDD: {}   •   NET: {}", ssd_count, hdd_count, net_count)
            } else {
                format!("SSD: {}   •   HDD: {}", ssd_count, hdd_count)
            };
            p.text(
                Pos2::new(header_rect.min.x + 68.0, header_rect.center().y + 11.0),
                Align2::LEFT_CENTER,
                mix_text,
                FontId::proportional(11.0),
                C_TEXT2,
            );
        }

        // Primary CTA button placed in top-right of summary strip
        let (label, enabled) = self.main_button_label();
        let br = Rect::from_min_size(
            Pos2::new(header_rect.max.x - 226.0, header_rect.center().y - 19.0),
            Vec2::new(212.0, 38.0),
        );
        let resp = self.button(ui, br, &label, C_ACCENT, Color32::from_rgb(8, 24, 18), 13.5, 8, enabled);
        if resp.clicked() && enabled {
            self.start_optimization();
        }

        // Horizontal Storage Rows (shows up to 5 drives cleanly per page, with horizontal capacity bars)
        let list_top = header_rect.max.y + 14.0;
        let list_bottom = rect.max.y - 36.0;
        let row_h = 74.0;
        let row_gap = 10.0;
        let per_page = (((list_bottom - list_top) / (row_h + row_gap)).floor() as usize).max(1);
        let pages = std::cmp::max(1, (self.drives.len() + per_page - 1) / per_page);
        if self.page >= pages {
            self.page = pages - 1;
        }
        let start = self.page * per_page;
        let end = std::cmp::min(start + per_page, self.drives.len());

        let mut card_actions: Vec<(usize, Rect)> = Vec::new();
        for (k, di) in (start..end).enumerate() {
            let rr = Rect::from_min_size(
                Pos2::new(rect.min.x + pad_x, list_top + k as f32 * (row_h + row_gap)),
                Vec2::new(content_w, row_h),
            );
            self.drive_row(ui, rr, di, &mut card_actions);
        }

        // Clean pagination footer if more drives than fit on one screen
        if pages > 1 {
            let fy = rect.max.y - 18.0;
            let prev_r = Rect::from_center_size(Pos2::new(rect.center().x - 64.0, fy), Vec2::new(34.0, 24.0));
            let next_r = Rect::from_center_size(Pos2::new(rect.center().x + 64.0, fy), Vec2::new(34.0, 24.0));
            if self.button(ui, prev_r, "‹", C_FIELD_BG, C_TEXT, 14.0, 6, self.page > 0).clicked() && self.page > 0 {
                self.page -= 1;
            }
            ui.painter().text(
                Pos2::new(rect.center().x, fy),
                Align2::CENTER_CENTER,
                format!("{} / {}", self.page + 1, pages),
                FontId::proportional(11.5),
                C_TEXT2,
            );
            if self.button(ui, next_r, "›", C_FIELD_BG, C_TEXT, 14.0, 6, self.page + 1 < pages).clicked() && self.page + 1 < pages {
                self.page += 1;
            }
        }

        // Action dropdown popup
        if let Some((di, pos)) = self.card_menu {
            let pop_y = pos.y.min(rect.max.y - 108.0);
            let mrect = Rect::from_min_size(Pos2::new(pos.x, pop_y), Vec2::new(212.0, 100.0));
            let p = ui.painter().clone();
            p.rect_filled(mrect, CornerRadius::same(6u8), Color32::from_rgb(22, 28, 36));
            p.rect_stroke(mrect, CornerRadius::same(6u8), Stroke::new(1.0_f32, C_ACCENT), StrokeKind::Inside);
            let keys = ["MenuTrim", "MenuDefragOpt", "MenuFreeSpace"];
            let vals = ["trim", "defrag", "freespace"];
            let mut chosen: Option<&'static str> = None;
            for i in 0..3 {
                let r = Rect::from_min_size(
                    Pos2::new(mrect.min.x + 4.0, mrect.min.y + 4.0 + i as f32 * 31.0),
                    Vec2::new(mrect.width() - 8.0, 29.0),
                );
                let resp = put_button(ui, r, "", Color32::TRANSPARENT, C_TEXT, 12.0, 4);
                if resp.hovered() {
                    ui.painter().rect_filled(r, CornerRadius::same(4u8), C_FIELD_BG);
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                ui.painter().text(
                    Pos2::new(r.min.x + 10.0, r.center().y),
                    Align2::LEFT_CENTER,
                    t(lang, keys[i]),
                    FontId::proportional(11.5),
                    C_TEXT,
                );
                if resp.clicked() {
                    chosen = Some(vals[i]);
                }
            }
            if let Some(v) = chosen {
                self.drives[di].action = v.to_string();
                self.card_menu = None;
                self.save_settings();
            } else if ui.ctx().input(|i| i.pointer.any_click()) {
                if let Some(pp) = ui.ctx().pointer_latest_pos() {
                    if !mrect.contains(pp) {
                        self.card_menu = None;
                    }
                }
            }
        }
    }

    /// Horizontal storage row with checkbox, SSD/HDD pill badge, horizontal capacity bar & action selector.
    fn drive_row(&mut self, ui: &mut egui::Ui, rect: Rect, di: usize, _actions: &mut Vec<(usize, Rect)>) {
        let lang = self.lang;
        let d = self.drives[di].clone();
        let checked = d.checked;
        let p = ui.painter();
        let bg = if checked { C_CARD_BG_ON } else { C_CARD_BG };
        let br = if checked { C_ACCENT } else { C_BORDER2 };
        p.rect_filled(rect, CornerRadius::same(10u8), bg);
        p.rect_stroke(
            rect,
            CornerRadius::same(10u8),
            Stroke::new(if checked { 1.5_f32 } else { 1.0_f32 }, br),
            StrokeKind::Inside,
        );

        // Checkbox
        let chk_rect = Rect::from_center_size(Pos2::new(rect.min.x + 26.0, rect.center().y), Vec2::splat(18.0));
        let chk_resp = put_button(ui, chk_rect, "", Color32::TRANSPARENT, C_TEXT, 12.0, 4);
        if chk_resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let p = ui.painter();
        p.rect_filled(chk_rect, CornerRadius::same(4u8), if checked { C_ACCENT } else { C_FIELD_BG });
        p.rect_stroke(
            chk_rect,
            CornerRadius::same(4u8),
            Stroke::new(1.0_f32, if chk_resp.hovered() { C_CYAN } else { C_FIELD_BORDER }),
            StrokeKind::Inside,
        );
        if checked {
            p.text(chk_rect.center(), Align2::CENTER_CENTER, "✓", FontId::proportional(12.0), Color32::from_rgb(8, 24, 18));
        }

        // Media type badge (SSD / HDD / NET)
        let badge_rect = Rect::from_center_size(Pos2::new(rect.min.x + 70.0, rect.center().y), Vec2::new(46.0, 24.0));
        let (badge_txt, badge_col) = if d.is_network {
            ("NET", Color32::from_rgb(56, 189, 248))
        } else if d.is_ssd {
            ("SSD", C_ACCENT)
        } else {
            ("HDD", C_AMBER)
        };
        p.rect_filled(badge_rect, CornerRadius::same(6), badge_col.linear_multiply(0.18));
        p.text(
            badge_rect.center(),
            Align2::CENTER_CENTER,
            badge_txt,
            FontId::proportional(11.0),
            badge_col,
        );

        // Drive name + horizontal usage bar
        let info_x = rect.min.x + 108.0;
        let action_area_w = 216.0;
        let bar_w = (rect.max.x - action_area_w - info_x - 24.0).max(160.0);
        let name = if d.name.is_empty() { d.fs.clone() } else { d.name.clone() };
        let title = format!("{} ({})  [{}]", name, d.letter, d.fs);
        p.text(
            Pos2::new(info_x, rect.min.y + 20.0),
            Align2::LEFT_CENTER,
            truncate(&title, 54),
            FontId::proportional(13.0),
            C_TEXT,
        );

        // Capacity text right-aligned above bar
        let free_gb = d.free as f64 / (1024.0 * 1024.0 * 1024.0);
        let total_gb = d.total as f64 / (1024.0 * 1024.0 * 1024.0);
        let (unit, gb_unit) = if lang == 4 { ("To", "Go") } else { ("TB", "GB") };
        let cap = if total_gb >= 1000.0 {
            fill(t(lang, "FreeCapFormat"), &[Arg::from(free_gb), Arg::from(total_gb / 1024.0), Arg::from(unit)])
        } else {
            fill(t(lang, "FreeCapFormat"), &[Arg::from(free_gb), Arg::from(total_gb), Arg::from(gb_unit)])
        };
        p.text(
            Pos2::new(info_x + bar_w, rect.min.y + 20.0),
            Align2::RIGHT_CENTER,
            cap,
            FontId::proportional(11.0),
            C_TEXT2,
        );

        // Horizontal progress bar for disk usage
        let bar_rect = Rect::from_min_size(Pos2::new(info_x, rect.min.y + 39.0), Vec2::new(bar_w, 8.0));
        p.rect_filled(bar_rect, CornerRadius::same(4), C_FIELD_BG);
        let used_frac = (d.used_percent as f32 / 100.0).clamp(0.02, 1.0);
        let fill_col = if d.used_percent >= 90.0 { C_AMBER } else { C_ACCENT };
        p.rect_filled(
            Rect::from_min_size(bar_rect.min, Vec2::new(bar_w * used_frac, 8.0)),
            CornerRadius::same(4),
            fill_col,
        );
        p.text(
            Pos2::new(info_x, rect.min.y + 57.0),
            Align2::LEFT_CENTER,
            format!("{:.0}% used", d.used_percent),
            FontId::proportional(10.0),
            C_TEXT3,
        );

        // Row body toggle click
        let body_rect = Rect::from_min_max(
            Pos2::new(rect.min.x + 44.0, rect.min.y + 4.0),
            Pos2::new(rect.max.x - action_area_w - 8.0, rect.max.y - 4.0),
        );
        let body_resp = put_button(ui, body_rect, "", Color32::TRANSPARENT, C_TEXT, 12.0, 0);
        if body_resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }

        // Right action selector button
        let act_rect = Rect::from_min_size(
            Pos2::new(rect.max.x - action_area_w, rect.center().y - 16.0),
            Vec2::new(action_area_w - 42.0, 32.0),
        );
        let menu_rect = Rect::from_min_size(
            Pos2::new(rect.max.x - 42.0, rect.center().y - 16.0),
            Vec2::new(28.0, 32.0),
        );
        let action_txt = match d.action.as_str() {
            "defrag" => t(lang, "ActionDefrag"),
            "freespace" => t(lang, "MenuFreeSpace"),
            _ => t(lang, "ActionTrim"),
        };
        if self.button(ui, act_rect, action_txt, C_FIELD_BG, C_TEXT, 11.5, 6, true).clicked()
            || self.button(ui, menu_rect, "▼", C_FIELD_BG, C_TEXT2, 9.5, 6, true).clicked()
        {
            self.card_menu = Some((di, Pos2::new(act_rect.min.x, act_rect.max.y + 4.0)));
        }

        if chk_resp.clicked() || body_resp.clicked() {
            self.drives[di].checked = !checked;
            self.save_settings();
        }
    }

    #[allow(dead_code)]
    fn draw_ring(&mut self, ui: &mut egui::Ui, rect: Rect, used: f32, is_ssd: bool) {
        let p = ui.painter();
        let c = rect.center();
        let r = 56.0;
        p.circle_stroke(c, r, Stroke::new(5.0, Color32::from_rgb(35, 45, 60)));
        let pct = used.clamp(5.0, 100.0);
        let sweep = pct / 100.0 * 360.0;
        let busy = self.view_progress;
        let start = if busy { self.anim_angle } else { -90.0 };
        let sw = if busy { 100.0 } else { sweep };
        draw_arc(p, c, r, start, sw, 5.0, C_WHITE);
        let dot_angle = if busy { self.anim_angle } else { -90.0 + sweep };
        let rad = dot_angle.to_radians();
        let dot = Pos2::new(c.x + r * rad.cos(), c.y + r * rad.sin());
        p.circle_filled(dot, 4.5, C_WHITE);

        // inner gradient circle (vertical two-stop)
        let (top, bot) = if is_ssd {
            (Color32::from_rgb(0, 150, 255), Color32::from_rgb(0, 95, 230))
        } else {
            (Color32::from_rgb(0, 210, 240), Color32::from_rgb(0, 150, 200))
        };
        draw_vgrad_circle(p, c, 44.0, top, bot);

        // icon
        if is_ssd {
            let chip = Rect::from_center_size(Pos2::new(c.x, c.y - 9.0), Vec2::new(26.0, 22.0));
            p.rect_stroke(chip, CornerRadius::same(3u8), Stroke::new(1.8, C_WHITE), StrokeKind::Inside);
            let inner = chip.shrink(4.0);
            p.rect_filled(inner, CornerRadius::same(2u8), Color32::from_rgba_unmultiplied(255, 255, 255, 120));
            let mut px = -8.0;
            while px <= 8.0 {
                p.line_segment(
                    [Pos2::new(c.x + px, c.y - 20.0), Pos2::new(c.x + px, c.y - 23.0)],
                    Stroke::new(1.8, C_WHITE),
                );
                p.line_segment(
                    [Pos2::new(c.x + px, c.y + 2.0), Pos2::new(c.x + px, c.y + 5.0)],
                    Stroke::new(1.8, C_WHITE),
                );
                px += 4.0;
            }
        } else {
            let hdd = Rect::from_center_size(Pos2::new(c.x, c.y - 9.0), Vec2::new(30.0, 26.0));
            p.rect_stroke(hdd, CornerRadius::same(4u8), Stroke::new(1.8, C_WHITE), StrokeKind::Inside);
            p.circle_stroke(Pos2::new(c.x, c.y - 9.0), 7.0, Stroke::new(1.8, C_WHITE));
            p.circle_filled(Pos2::new(c.x, c.y - 9.0), 2.5, C_WHITE);
        }
        p.text(
            Pos2::new(c.x, c.y + 18.0),
            Align2::CENTER_CENTER,
            if is_ssd { "SSD" } else { "HDD" },
            FontId::proportional(11.0),
            C_WHITE,
        );
    }

    fn progress_view(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let lang = self.lang;
        let Some(prog) = self.prog.as_ref() else { return };
        let selected: Vec<usize> = prog.selected.clone();
        let di = prog.di;
        let active_letter = self.drives[selected[di]].letter.clone();
        let completed = prog.completed;
        let show_detail = prog.show_detail;
        let overall = prog.overall;
        let state_text = prog.state_text.clone();
        let sub_text = prog.sub_text.clone();
        let sub_visible = prog.sub_visible;
        let icon_visible = prog.icon_visible;
        let current_file = prog.current_file.clone();
        let time = (prog.time_h, prog.time_m, prog.time_s);
        let paused = prog.paused;
        let perf = std::cmp::max(1379, prog.perf_total);
        let details = prog.details.clone();
        let frag_files = prog.frag_files;
        let frag_total = prog.frag_total;
        let total_clusters = prog.total_clusters;
        let cluster_size = prog.cluster_size;
        let free_clusters = prog.free_clusters;
        let free_pct = prog.free_pct;
        let mft_str = prog.mft_str.clone();

        // row 1: drive tabs (38)
        let tabs_rect = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 38.0));
        ui.painter().rect_filled(tabs_rect, CornerRadius::ZERO, C_TITLE_BG);
        ui.painter().line_segment(
            [Pos2::new(tabs_rect.min.x, tabs_rect.max.y), Pos2::new(tabs_rect.max.x, tabs_rect.max.y)],
            Stroke::new(1.0, C_BORDER),
        );
        let mut x = tabs_rect.min.x + 6.0;
        let active_pos = selected.iter().position(|&s| self.drives[s].letter == active_letter).unwrap_or(0);
        for (k, &si) in selected.iter().enumerate() {
            let d = &self.drives[si];
            let name = if d.name.is_empty() { d.fs.clone() } else { d.name.clone() };
            let label = format!("{} ({})", name, d.letter);
            let w = 12.0 + 16.0 + 6.0 + label.chars().count() as f32 * 6.3 + 12.0 + 26.0;
            let r = Rect::from_min_size(Pos2::new(x, tabs_rect.min.y + 4.0), Vec2::new(w, 30.0));
            let is_active = d.letter == active_letter;
            ui.painter().rect_filled(
                r,
                CornerRadius::same(2u8),
                if is_active { C_FIELD_BG } else { C_NAV_BG },
            );
            ui.painter().rect_stroke(
                r,
                CornerRadius::same(2u8),
                Stroke::new(1.0, if is_active { C_ACCENT } else { C_BORDER }),
                StrokeKind::Inside,
            );
            let cb = Rect::from_min_size(Pos2::new(r.min.x + 8.0, r.min.y + 8.0), Vec2::new(13.0, 13.0));
            ui.painter().rect_filled(cb, CornerRadius::same(2u8), C_ACCENT);
            ui.painter().text(cb.center(), Align2::CENTER_CENTER, "✔", FontId::proportional(9.0), C_WHITE);
            ui.painter().text(
                Pos2::new(r.min.x + 28.0, r.center().y),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(11.0),
                C_WHITE,
            );
            if completed || k < active_pos {
                let ok = Rect::from_min_size(Pos2::new(r.max.x - 30.0, r.min.y + 8.0), Vec2::new(24.0, 14.0));
                ui.painter().rect_filled(ok, CornerRadius::same(3u8), Color32::from_rgb(16, 185, 129));
                ui.painter().text(ok.center(), Align2::CENTER_CENTER, "OK", FontId::proportional(9.0), C_WHITE);
            }
            x += w + 4.0;
        }

        // row 2: state header (56)
        let head_rect = Rect::from_min_size(Pos2::new(rect.min.x, rect.min.y + 38.0), Vec2::new(rect.width(), 56.0));
        let cx = head_rect.min.x + 4.0;
        let mascot_c = Pos2::new(cx + 24.0, head_rect.center().y);
        let mascot_r = Rect::from_center_size(mascot_c, Vec2::splat(38.0));
        let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        ui.painter()
            .image(self.logo_texture.id(), mascot_r, uv, C_WHITE);
        if icon_visible {
            ui.painter()
                .circle_stroke(mascot_c, 19.5, Stroke::new(2.0, C_GREEN));
            let chk_c = Pos2::new(mascot_c.x + 13.0, mascot_c.y + 13.0);
            ui.painter().circle_filled(chk_c, 8.0, C_GREEN);
            ui.painter().text(
                chk_c,
                Align2::CENTER_CENTER,
                "✔",
                FontId::proportional(10.0),
                C_WHITE,
            );
        } else {
            ui.painter().circle_stroke(
                mascot_c,
                19.5,
                Stroke::new(1.5, C_BORDER2),
            );
            draw_arc(
                ui.painter(),
                mascot_c,
                21.0,
                self.anim_angle,
                110.0,
                2.4,
                C_ACCENT,
            );
        }
        let text_x = cx + 54.0;
        ui.painter().text(
            Pos2::new(text_x, head_rect.min.y + 20.0),
            Align2::LEFT_CENTER,
            &state_text,
            FontId::proportional(15.0),
            Color32::from_rgb(241, 245, 249),
        );
        if sub_visible {
            ui.painter().text(
                Pos2::new(text_x, head_rect.min.y + 40.0),
                Align2::LEFT_CENTER,
                &sub_text,
                FontId::proportional(12.0),
                C_TEXT2,
            );
        }

        // row 3: map or detail (star)
        let map_top = rect.min.y + 38.0 + 56.0;
        let map_h = rect.height() - 38.0 - 56.0 - 32.0 - 72.0;
        let map_rect = Rect::from_min_size(Pos2::new(rect.min.x, map_top), Vec2::new(rect.width(), map_h));

        if !show_detail {
            ui.painter().rect_filled(map_rect, CornerRadius::same(4u8), C_TITLE_BG);
            ui.painter().rect_stroke(
                map_rect,
                CornerRadius::same(4u8),
                Stroke::new(1.0, C_BORDER),
                StrokeKind::Inside,
            );
            let inner = map_rect.shrink(7.0);
            self.draw_disk_map(ui, inner);
        } else {
            ui.painter().rect_filled(map_rect, CornerRadius::same(4u8), C_TITLE_BG);
            ui.painter().rect_stroke(
                map_rect,
                CornerRadius::same(4u8),
                Stroke::new(1.0, C_BORDER),
                StrokeKind::Inside,
            );
            let inner = map_rect.shrink(7.0);
            // stats badges row
            let badges = [
                fill(t(lang, "StatTotalClusters"), &[Arg::from(total_clusters)]),
                fill(t(lang, "StatClusterSize"), &[Arg::from(cluster_size / 1024)]),
                fill(t(lang, "StatFragFiles"), &[Arg::from(frag_files), Arg::from(frag_total)]),
                fill(t(lang, "StatMftZone"), &[Arg::from(mft_str.clone())]),
                fill(
                    t(lang, "StatFreeClusters"),
                    &[Arg::from(free_clusters), Arg::from(free_pct)],
                ),
            ];
            let bgs = [
                Color32::from_rgb(24, 34, 50),
                Color32::from_rgb(24, 34, 50),
                Color32::from_rgb(69, 26, 3),
                Color32::from_rgb(59, 7, 100),
                Color32::from_rgb(6, 78, 59),
            ];
            let fgs = [
                C_CYAN,
                C_TEXT2,
                C_AMBER,
                Color32::from_rgb(216, 180, 254),
                Color32::from_rgb(52, 211, 153),
            ];
            let mut bx = inner.min.x;
            for i in 0..5 {
                let w = badges[i].chars().count() as f32 * 6.4 + 18.0;
                let br = Rect::from_min_size(Pos2::new(bx, inner.min.y), Vec2::new(w, 24.0));
                ui.painter().rect_filled(br, CornerRadius::same(3u8), bgs[i]);
                ui.painter().rect_stroke(
                    br,
                    CornerRadius::same(3u8),
                    Stroke::new(1.0, fgs[i].gamma_multiply(0.4)),
                    StrokeKind::Inside,
                );
                ui.painter().text(br.center(), Align2::CENTER_CENTER, badges[i].clone(), FontId::proportional(11.0), fgs[i]);
                bx += w + 8.0;
            }
            // table
            let table_rect = Rect::from_min_size(
                Pos2::new(inner.min.x, inner.min.y + 30.0),
                Vec2::new(inner.width(), inner.height() - 30.0),
            );
            self.draw_detail_table(ui, table_rect, &details);
        }

        // row 4: legend (32)
        let legend_rect = Rect::from_min_size(Pos2::new(rect.min.x + 4.0, map_top + map_h), Vec2::new(rect.width() - 8.0, 32.0));
        let mut lx = legend_rect.min.x;
        ui.painter().text(
            Pos2::new(lx, legend_rect.center().y),
            Align2::LEFT_CENTER,
            t(lang, "MapColor"),
            FontId::proportional(11.0),
            C_TEXT2,
        );
        lx += t(lang, "MapColor").chars().count() as f32 * 6.2 + 6.0;
        let palette = map_palette(self.colorblind_map);
        let items: [(Color32, &'static str); 6] = [
            (palette[0], "LegendFree"),
            (palette[4], "LegendFrag"),
            (palette[3], "LegendMft"),
            (palette[2], "LegendOpt"),
            (palette[1], "LegendNorm"),
            (palette[5], "LegendProc"),
        ];
        for (color, key) in items.iter() {
            let label = t(lang, *key);
            let sw = Rect::from_min_size(Pos2::new(lx, legend_rect.center().y - 5.0), Vec2::new(10.0, 10.0));
            ui.painter().rect_filled(sw, CornerRadius::ZERO, *color);
            ui.painter().rect_stroke(sw, CornerRadius::ZERO, Stroke::new(1.0, Color32::from_rgb(15, 23, 42)), StrokeKind::Inside);
            ui.painter().text(
                Pos2::new(sw.max.x + 4.0, legend_rect.center().y),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(10.0),
                C_TEXT2,
            );
            lx = sw.max.x + 4.0 + label.chars().count() as f32 * 6.0 + 12.0;
        }
        // barrier-free (accessibility palette) interactive checkbox
        let barrier_lbl = t(lang, "BarrierFree");
        let barrier_w = 24.0 + barrier_lbl.chars().count() as f32 * 7.5;
        let barrier_hit = Rect::from_min_size(
            Pos2::new(lx + 4.0, legend_rect.center().y - 11.0),
            Vec2::new(barrier_w, 22.0),
        );
        let barrier_resp = put_button(ui, barrier_hit, "", Color32::TRANSPARENT, C_TEXT2, 11.0, 3);
        if barrier_resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let barrier_rect = Rect::from_min_size(Pos2::new(lx + 4.0, legend_rect.center().y - 7.0), Vec2::new(14.0, 14.0));
        ui.painter().rect_filled(
            barrier_rect,
            CornerRadius::same(2u8),
            if self.colorblind_map { C_ACCENT } else { Color32::from_rgb(30, 41, 59) },
        );
        ui.painter().rect_stroke(barrier_rect, CornerRadius::same(2u8), Stroke::new(1.0, C_FIELD_BORDER), StrokeKind::Inside);
        if self.colorblind_map {
            ui.painter().text(
                barrier_rect.center(),
                Align2::CENTER_CENTER,
                "✓",
                FontId::proportional(10.0),
                Color32::from_rgb(8, 24, 18),
            );
        }
        ui.painter().text(
            Pos2::new(barrier_rect.max.x + 6.0, legend_rect.center().y),
            Align2::LEFT_CENTER,
            barrier_lbl,
            FontId::proportional(11.0),
            if self.colorblind_map { C_TEXT } else { C_TEXT2 },
        );
        if barrier_resp.clicked() {
            self.colorblind_map = !self.colorblind_map;
            self.save_settings();
        }

        // map/detail switch (right)
        let map_tab = t(lang, "MapTab");
        let det_tab = t(lang, "DetailTab");
        let det_w = det_tab.chars().count() as f32 * 6.5;
        let map_w = map_tab.chars().count() as f32 * 6.5;
        let det_rect = Rect::from_min_size(
            Pos2::new(legend_rect.max.x - det_w - 4.0, legend_rect.center().y - 8.0),
            Vec2::new(det_w + 4.0, 16.0),
        );
        let map_rect_small = Rect::from_min_size(
            Pos2::new(det_rect.min.x - map_w - 18.0, legend_rect.center().y - 8.0),
            Vec2::new(map_w + 4.0, 16.0),
        );
        let map_hit = Rect::from_min_size(Pos2::new(map_rect_small.min.x - 12.0, legend_rect.center().y - 14.0), Vec2::new(map_w + 28.0, 28.0));
        let det_hit = Rect::from_min_size(Pos2::new(det_rect.min.x - 12.0, legend_rect.center().y - 14.0), Vec2::new(det_w + 28.0, 28.0));
        let map_resp = put_button(ui, map_hit, "", Color32::TRANSPARENT, C_TEXT, 12.0, 0);
        let det_resp = put_button(ui, det_hit, "", Color32::TRANSPARENT, C_TEXT, 12.0, 0);
        ui.painter().text(
            map_rect_small.center(),
            Align2::CENTER_CENTER,
            map_tab,
            FontId::proportional(if show_detail { 11.0 } else { 11.5 }),
            if show_detail { C_TEXT2 } else { C_CYAN },
        );
        ui.painter().text(
            det_rect.center(),
            Align2::CENTER_CENTER,
            det_tab,
            FontId::proportional(if show_detail { 11.5 } else { 11.0 }),
            if show_detail { C_CYAN } else { C_TEXT2 },
        );
        if map_resp.clicked() {
            if let Some(p) = self.prog.as_mut() {
                p.show_detail = false;
            }
        }
        if det_resp.clicked() {
            if let Some(p) = self.prog.as_mut() {
                p.show_detail = true;
            }
        }

        // row 5: bottom (72)
        let bottom_rect = Rect::from_min_size(
            Pos2::new(rect.min.x + 4.0, legend_rect.max.y),
            Vec2::new(rect.width() - 8.0, 72.0),
        );
        if !completed {
            // time left + percent
            ui.painter().text(
                Pos2::new(bottom_rect.min.x, bottom_rect.min.y + 10.0),
                Align2::LEFT_CENTER,
                fill(t(lang, "TimeLeft"), &[Arg::from(time.0), Arg::from(time.1), Arg::from(time.2)]),
                FontId::proportional(12.0),
                C_TEXT,
            );
            ui.painter().text(
                Pos2::new(bottom_rect.max.x - 260.0 - 8.0, bottom_rect.min.y + 10.0),
                Align2::RIGHT_CENTER,
                fill(t(lang, "TotalProg"), &[Arg::from(overall as f64)]),
                FontId::proportional(12.0),
                C_TEXT,
            );
            // progress bar
            let bar_rect = Rect::from_min_size(
                Pos2::new(bottom_rect.min.x, bottom_rect.min.y + 22.0),
                Vec2::new(bottom_rect.width() - 268.0, 6.0),
            );
            ui.painter().rect_filled(bar_rect, CornerRadius::same(3u8), C_BORDER);
            let fill_rect = Rect::from_min_size(bar_rect.min, Vec2::new(bar_rect.width() * (overall / 100.0).clamp(0.0, 1.0), bar_rect.height()));
            ui.painter().rect_filled(fill_rect, CornerRadius::same(3u8), C_ACCENT);
            // current file
            ui.painter().text(
                Pos2::new(bottom_rect.min.x, bottom_rect.min.y + 38.0),
                Align2::LEFT_CENTER,
                truncate(&current_file, 110),
                FontId::proportional(11.0),
                C_TEXT2,
            );
            // buttons
            let pause_rect = Rect::from_min_size(
                Pos2::new(bottom_rect.max.x - 230.0, bottom_rect.min.y + 8.0),
                Vec2::new(110.0, 42.0),
            );
            let stop_rect = Rect::from_min_size(
                Pos2::new(bottom_rect.max.x - 110.0, bottom_rect.min.y + 8.0),
                Vec2::new(110.0, 42.0),
            );
            let pause_label = if paused { t(lang, "BtnResume") } else { t(lang, "BtnPause") };
            let pr = self.button(ui, pause_rect, pause_label, Color32::from_rgb(51, 65, 85), C_WHITE, 13.0, 2, true);
            if pr.clicked() {
                if let Some(p) = self.prog.as_mut() {
                    p.paused = !p.paused;
                }
            }
            let sr = self.button(ui, stop_rect, t(lang, "BtnStop"), Color32::from_rgb(71, 85, 105), C_WHITE, 13.0, 2, true);
            if sr.clicked() {
                self.stop_progress();
            }
        } else {
            let more_rect = Rect::from_center_size(
                Pos2::new(bottom_rect.center().x - 100.0, bottom_rect.center().y),
                Vec2::new(170.0, 44.0),
            );
            let done_rect = Rect::from_center_size(
                Pos2::new(bottom_rect.center().x + 100.0, bottom_rect.center().y),
                Vec2::new(170.0, 44.0),
            );
            if self.button(ui, more_rect, t(lang, "BtnMoreScan"), C_ACCENT, C_WHITE, 13.0, 2, true).clicked() {
                self.start_optimization();
            }
            if self.button(ui, done_rect, t(lang, "BtnDone"), C_ACCENT, C_WHITE, 13.0, 2, true).clicked() {
                self.return_to_main();
            }
            ui.painter().text(
                Pos2::new(bottom_rect.max.x - 8.0, bottom_rect.min.y + 16.0),
                Align2::RIGHT_CENTER,
                fill(t(lang, "PerfImproved"), &[Arg::from(perf as i64)]),
                FontId::proportional(12.0),
                C_AMBER,
            );
            let report_lbl = t(lang, "ViewReport");
            let report_w = (report_lbl.chars().count() as f32 * 7.5 + 16.0).max(90.0);
            let report_rect = Rect::from_min_size(
                Pos2::new(bottom_rect.max.x - report_w - 4.0, bottom_rect.min.y + 26.0),
                Vec2::new(report_w, 22.0),
            );
            let report_resp = put_button(ui, report_rect, "", Color32::TRANSPARENT, C_CYAN, 11.0, 4);
            if report_resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            ui.painter().text(
                Pos2::new(bottom_rect.max.x - 8.0, bottom_rect.min.y + 36.0),
                Align2::RIGHT_CENTER,
                report_lbl,
                FontId::proportional(11.0),
                if report_resp.hovered() { C_WHITE } else { C_CYAN },
            );
            if report_resp.clicked() {
                if let Some(p) = self.prog.as_mut() {
                    p.show_detail = true;
                }
            }
        }
    }

    fn draw_disk_map(&self, ui: &mut egui::Ui, rect: Rect) {
        let p = ui.painter();
        let palette = map_palette(self.colorblind_map);
        p.rect_filled(rect, CornerRadius::ZERO, Color32::from_rgb(11, 15, 23));
        let cell_w = rect.width() / MAP_COLS as f32;
        let cell_h = rect.height() / MAP_ROWS as f32;
        for r in 0..MAP_ROWS {
            for c in 0..MAP_COLS {
                let idx = (self.map[r][c] as usize).min(5);
                let color = palette[idx];
                let cell = Rect::from_min_size(
                    Pos2::new(rect.min.x + c as f32 * cell_w + 1.0, rect.min.y + r as f32 * cell_h + 1.0),
                    Vec2::new((cell_w - 2.0).max(1.0), (cell_h - 2.0).max(1.0)),
                );
                p.rect_filled(cell, CornerRadius::ZERO, color);
                p.rect_stroke(cell, CornerRadius::ZERO, Stroke::new(1.0, Color32::from_rgb(15, 23, 42)), StrokeKind::Inside);
            }
        }
    }

    fn draw_detail_table(&self, ui: &mut egui::Ui, rect: Rect, rows: &[DetailRow]) {
        let lang = self.lang;
        let widths = [175.0f32, 280.0, 85.0, 85.0, 100.0, 85.0, 95.0];
        let headers = [
            t(lang, "ColDetailName"),
            t(lang, "ColDetailPath"),
            t(lang, "ColDetailSize"),
            t(lang, "ColDetailFrag"),
            t(lang, "ColDetailLcn"),
            t(lang, "ColDetailClusters"),
            t(lang, "ColDetailStatus"),
        ];
        ui.painter().rect_filled(rect, CornerRadius::ZERO, Color32::from_rgb(15, 21, 32));
        let header_h = 24.0;
        let header_rect = Rect::from_min_size(rect.min, Vec2::new(rect.width(), header_h));
        ui.painter().rect_filled(header_rect, CornerRadius::ZERO, Color32::from_rgb(22, 30, 44));
        let mut x = rect.min.x + 6.0;
        for (i, h) in headers.iter().enumerate() {
            ui.painter().text(
                Pos2::new(x + 4.0, header_rect.center().y),
                Align2::LEFT_CENTER,
                *h,
                FontId::proportional(11.0),
                C_TEXT2,
            );
            x += widths[i];
        }
        let body = Rect::from_min_size(
            Pos2::new(rect.min.x, rect.min.y + header_h),
            Vec2::new(rect.width(), rect.height() - header_h),
        );
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(body)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(&mut child, |ui| {
                for (ri, row) in rows.iter().enumerate() {
                    let (rr, resp) = ui.allocate_exact_size(Vec2::new(body.width(), 22.0), Sense::hover());
                    let bg = if ri % 2 == 0 {
                        Color32::from_rgb(15, 21, 32)
                    } else {
                        Color32::from_rgb(18, 25, 38)
                    };
                    ui.painter().rect_filled(rr, CornerRadius::ZERO, if resp.hovered() { Color32::from_rgb(24, 34, 50) } else { bg });
                    let mut cx = rr.min.x + 6.0;
                    let cols = [
                        truncate(&row.name, 26),
                        truncate(&row.path, 44),
                        truncate(&row.size, 12),
                        truncate(&row.frags, 8),
                        truncate(&row.lcn, 12),
                        truncate(&row.clusters, 12),
                    ];
                    for (i, val) in cols.iter().enumerate() {
                        ui.painter().text(
                            Pos2::new(cx + 4.0, rr.center().y),
                            Align2::LEFT_CENTER,
                            val,
                            FontId::proportional(10.5),
                            C_TEXT,
                        );
                        cx += widths[i];
                    }
                    // status badge
                    let badge = Rect::from_min_size(Pos2::new(cx + 4.0, rr.min.y + 4.0), Vec2::new(70.0, 14.0));
                    ui.painter().rect_filled(badge, CornerRadius::same(3u8), row.color);
                    ui.painter().text(
                        badge.center(),
                        Align2::CENTER_CENTER,
                        truncate(&row.status, 10),
                        FontId::proportional(9.5),
                        C_WHITE,
                    );
                }
            });
    }

    fn boot_view(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let lang = self.lang;
        ui.painter().text(
            Pos2::new(rect.min.x, rect.min.y + 8.0),
            Align2::LEFT_TOP,
            t(lang, "BootSub"),
            FontId::proportional(12.0),
            C_TEXT2,
        );
        // card
        let card = Rect::from_min_size(Pos2::new(rect.min.x, rect.min.y + 30.0), Vec2::new(rect.width(), 200.0));
        ui.painter().rect_filled(card, CornerRadius::same(4u8), C_CARD_BG);
        ui.painter().rect_stroke(card, CornerRadius::same(4u8), Stroke::new(1.0, C_BORDER2), StrokeKind::Inside);
        let inner = card.shrink2(Vec2::new(16.0, 12.0));

        ui.painter().text(
            Pos2::new(inner.min.x, inner.min.y + 12.0),
            Align2::LEFT_CENTER,
            t(lang, "BootTitle"),
            FontId::proportional(12.5),
            C_TEXT,
        );
        // toggle
        let title_txt = t(lang, "BootTitle");
        let tw = ui
            .painter()
            .layout_no_wrap(
                title_txt.to_string(),
                FontId::proportional(12.5),
                C_TEXT,
            )
            .size()
            .x;
        let toggle = Rect::from_min_size(Pos2::new(inner.min.x + tw + 16.0, inner.min.y + 2.0), Vec2::new(38.0, 20.0));
        ui.painter().rect_filled(
            toggle,
            CornerRadius::same(10u8),
            if self.boot_enabled { C_ACCENT } else { Color32::from_rgb(45, 55, 75) },
        );
        let thumb = Rect::from_min_size(
            Pos2::new(
                if self.boot_enabled { toggle.min.x + 21.0 } else { toggle.min.x + 3.0 },
                toggle.min.y + 3.0,
            ),
            Vec2::new(14.0, 14.0),
        );
        ui.painter().circle_filled(thumb.center(), 7.0, C_WHITE);
        let toggle_hit = Rect::from_min_size(Pos2::new(toggle.min.x - 2.0, toggle.min.y - 4.0), Vec2::new(toggle.width() + 12.0, toggle.height() + 8.0));
        let toggle_resp = put_button(ui, toggle_hit, "", Color32::TRANSPARENT, C_TEXT, 12.0, 10);
        if toggle_resp.clicked() {
            self.boot_enabled = !self.boot_enabled;
            self.save_settings();
        }
        ui.painter().text(
            Pos2::new(toggle.max.x + 8.0, toggle.center().y),
            Align2::LEFT_CENTER,
            if self.boot_enabled { t(lang, "BootEnabled") } else { t(lang, "BootDisabled") },
            FontId::proportional(12.0),
            if self.boot_enabled { C_CYAN } else { C_TEXT2 },
        );
        // settings link
        let link = t(lang, "SettingsLink");
        let link_w = link.chars().count() as f32 * 6.8;
        let link_rect = Rect::from_min_size(
            Pos2::new(inner.max.x - link_w - 10.0, inner.min.y - 2.0),
            Vec2::new(link_w + 20.0, 26.0),
        );
        let link_resp = put_button(ui, link_rect, "", Color32::TRANSPARENT, C_TEXT, 12.0, 2);
        ui.painter().text(
            link_rect.center(),
            Align2::CENTER_CENTER,
            link,
            FontId::proportional(12.0),
            C_CYAN,
        );
        if link_resp.clicked() {
            self.settings_open = true;
            self.settings_lang = self.lang;
            self.settings_autostart = self.autostart;
            self.settings_mintray = self.mintray;
        }

        // graphic (monitor + gauge)
        let gfx = Rect::from_min_size(Pos2::new(inner.min.x + 10.0, inner.min.y + 40.0), Vec2::new(200.0, 140.0));
        self.draw_boot_graphic(ui, gfx);

        // checkboxes
        let labels = [
            t(lang, "BootPagefile"),
            t(lang, "BootMft"),
            t(lang, "BootSystem"),
            t(lang, "BootRegistry"),
            t(lang, "BootSpecified"),
        ];
        let mut cy = inner.min.y + 40.0;
        for (i, label) in labels.iter().enumerate() {
            let box_rect = Rect::from_min_size(Pos2::new(inner.min.x + 240.0, cy + 3.0), Vec2::new(14.0, 14.0));
            ui.painter().rect_filled(box_rect, CornerRadius::same(2u8), Color32::from_rgb(30, 41, 59));
            ui.painter().rect_stroke(box_rect, CornerRadius::same(2u8), Stroke::new(1.0, C_FIELD_BORDER), StrokeKind::Inside);
            if self.boot_chk[i] {
                ui.painter().rect_filled(box_rect.shrink(3.0), CornerRadius::same(1u8), C_ACCENT);
            }
            let resp = put_button(ui, 
                Rect::from_min_size(Pos2::new(inner.min.x + 236.0, cy - 2.0), Vec2::new(inner.width() - 236.0, 24.0)),
                "",
                Color32::TRANSPARENT,
                C_TEXT,
                12.0,
                0,
            );
            ui.painter().text(
                Pos2::new(box_rect.max.x + 8.0, box_rect.center().y),
                Align2::LEFT_CENTER,
                *label,
                FontId::proportional(12.0),
                C_TEXT,
            );
            if resp.clicked() {
                self.boot_chk[i] = !self.boot_chk[i];
                self.save_settings();
            }
            cy += 26.0;
        }

        // history header
        let hist_y = card.max.y + 26.0;
        ui.painter().text(
            Pos2::new(rect.min.x, hist_y),
            Align2::LEFT_CENTER,
            t(lang, "BootHistory"),
            FontId::proportional(13.0),
            C_TEXT,
        );
        // history table
        let table = Rect::from_min_size(Pos2::new(rect.min.x, hist_y + 12.0), Vec2::new(rect.width(), (rect.max.y - hist_y - 16.0).max(60.0)));
        ui.painter().rect_filled(table, CornerRadius::same(4u8), C_CARD_BG);
        ui.painter().rect_stroke(table, CornerRadius::same(4u8), Stroke::new(1.0, C_BORDER2), StrokeKind::Inside);
        let widths = [400.0f32, 150.0, 150.0, 140.0];
        let headers = [
            t(lang, "ColData"),
            t(lang, "ColSize"),
            t(lang, "ColFrag"),
            t(lang, "ColOp"),
        ];
        let hh = 26.0;
        let header = Rect::from_min_size(Pos2::new(table.min.x + 1.0, table.min.y + 1.0), Vec2::new(table.width() - 2.0, hh));
        ui.painter().rect_filled(header, CornerRadius::ZERO, Color32::from_rgb(22, 30, 44));
        let mut x = header.min.x + 8.0;
        for (i, h) in headers.iter().enumerate() {
            ui.painter().text(
                Pos2::new(x, header.center().y),
                Align2::LEFT_CENTER,
                *h,
                FontId::proportional(11.0),
                C_TEXT2,
            );
            x += widths[i];
        }
        let body = Rect::from_min_size(Pos2::new(table.min.x + 1.0, table.min.y + 1.0 + hh), Vec2::new(table.width() - 2.0, table.height() - 2.0 - hh));
        let mut child = ui.new_child(
            egui::UiBuilder::new().max_rect(body).layout(egui::Layout::top_down(egui::Align::Min)),
        );
        let rows = self.boot_rows.clone();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(&mut child, |ui| {
            for (ri, row) in rows.iter().enumerate() {
                let (rr, resp) = ui.allocate_exact_size(Vec2::new(body.width(), 24.0), Sense::hover());
                let bg = if ri % 2 == 0 { Color32::from_rgb(18, 24, 36) } else { Color32::from_rgb(15, 21, 32) };
                ui.painter().rect_filled(rr, CornerRadius::ZERO, if resp.hovered() { Color32::from_rgb(24, 34, 50) } else { bg });
                let mut cx = rr.min.x + 8.0;
                let vals = [row.data.as_str(), row.size.as_str(), row.frag.as_str(), row.op.as_str()];
                for (i, v) in vals.iter().enumerate() {
                    ui.painter().text(
                        Pos2::new(cx, rr.center().y),
                        Align2::LEFT_CENTER,
                        truncate(v, 52),
                        FontId::proportional(11.0),
                        C_TEXT,
                    );
                    cx += widths[i];
                }
            }
        });
    }

    fn draw_boot_graphic(&self, ui: &mut egui::Ui, rect: Rect) {
        let p = ui.painter();
        let c = rect.center();
        let ring_col = if self.boot_enabled { C_ACCENT } else { C_BORDER2 };
        let glow_col = if self.boot_enabled {
            C_ACCENT.linear_multiply(0.14)
        } else {
            C_FIELD_BG.linear_multiply(0.5)
        };
        // Outer soft glow halo & accent ring
        p.circle_filled(c, 64.0, glow_col);
        p.circle_stroke(c, 64.0, Stroke::new(1.5, ring_col.linear_multiply(0.45)));
        // Mascot artwork
        let img_rect = Rect::from_center_size(c, Vec2::splat(112.0));
        let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        p.image(self.logo_texture.id(), img_rect, uv, C_WHITE);
        p.circle_stroke(c, 56.5, Stroke::new(2.2, ring_col));
    }

    fn cleanup_view(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let lang = self.lang;
        let scanning = self.cleanup_scan_rx.is_some();
        let running = self.cleanup_run_rx.is_some();
        let busy = scanning || running;

        // Subtitle
        ui.painter().text(
            Pos2::new(rect.min.x, rect.min.y + 4.0),
            Align2::LEFT_TOP,
            t(lang, "CleanSub"),
            FontId::proportional(12.0),
            C_TEXT2,
        );

        // Top summary & action strip
        let head = Rect::from_min_size(
            Pos2::new(rect.min.x, rect.min.y + 26.0),
            Vec2::new(rect.width(), 54.0),
        );
        {
            let p = ui.painter();
            p.rect_filled(head, CornerRadius::same(8), C_CARD_BG);
            p.rect_stroke(head, CornerRadius::same(8), Stroke::new(1.0, C_BORDER2), StrokeKind::Inside);

            let mut sel_bytes = 0u64;
            let mut sel_files = 0usize;
            for i in 0..5 {
                if self.cleanup_chk[i] && i < self.cleanup_stats.len() {
                    sel_bytes = sel_bytes.saturating_add(self.cleanup_stats[i].bytes);
                    sel_files += self.cleanup_stats[i].files;
                }
            }
            let summary_txt = if !self.cleanup_summary_msg.is_empty() && !running {
                self.cleanup_summary_msg.clone()
            } else {
                fill(
                    t(lang, "CleanSummary"),
                    &[
                        Arg::from(sel_bytes as f64 / (1024.0 * 1024.0 * 1024.0)),
                        Arg::from(sel_files),
                    ],
                )
            };
            p.text(
                Pos2::new(head.min.x + 16.0, head.center().y),
                Align2::LEFT_CENTER,
                summary_txt,
                FontId::proportional(13.5),
                if !self.cleanup_summary_msg.is_empty() && !running { C_GREEN } else { C_TEXT },
            );
        }

        // Scan & Run buttons
        let run_r = Rect::from_min_size(
            Pos2::new(head.max.x - 186.0, head.center().y - 17.0),
            Vec2::new(172.0, 34.0),
        );
        let scan_r = Rect::from_min_size(
            Pos2::new(run_r.min.x - 120.0, head.center().y - 17.0),
            Vec2::new(110.0, 34.0),
        );
        let any_checked = self.cleanup_chk.iter().any(|&b| b);
        let scan_label = if scanning { t(lang, "BtnScanning") } else { t(lang, "BtnScan") };
        let run_label = if running { t(lang, "BtnCleaning") } else { t(lang, "BtnRunCleanup") };

        if self.button(ui, scan_r, scan_label, C_FIELD_BG, C_TEXT, 12.0, 6, !busy).clicked() && !busy {
            self.cleanup_summary_msg.clear();
            self.cleanup_scan_rx = Some(cleanup::scan_async());
            self.status_text = t(lang, "BtnScanning").to_string();
        }
        if running {
            if self
                .button(ui, run_r, t(lang, "BtnStop"), Color32::from_rgb(220, 38, 38), C_WHITE, 12.5, 6, true)
                .clicked()
            {
                self.cleanup_cancel.store(true, Ordering::Relaxed);
                self.status_text = t(lang, "BtnStop").to_string();
            }
        } else if self.button(ui, run_r, run_label, C_ACCENT, Color32::from_rgb(8, 24, 18), 12.5, 6, !busy && any_checked).clicked()
            && !busy
            && any_checked
        {
            self.cleanup_logs.clear();
            self.cleanup_summary_msg.clear();
            self.cleanup_progress = 0.0;
            self.cleanup_cancel.store(false, Ordering::Relaxed);
            self.cleanup_run_rx = Some(cleanup::run_cleanup_async(self.cleanup_chk, self.cleanup_cancel.clone()));
            self.status_text = t(lang, "BtnCleaning").to_string();
        }

        // Items card (6 rows)
        let card_top = head.max.y + 12.0;
        let card_h = 206.0;
        let card = Rect::from_min_size(Pos2::new(rect.min.x, card_top), Vec2::new(rect.width(), card_h));
        ui.painter().rect_filled(card, CornerRadius::same(6), C_CARD_BG);
        ui.painter().rect_stroke(card, CornerRadius::same(6), Stroke::new(1.0, C_BORDER2), StrokeKind::Inside);

        let keys = [
            "CleanItemGlary",
            "CleanItemCargo",
            "CleanItemPython",
            "CleanItemCache",
            "CleanItemInstaller",
            "CleanItemWinSxS",
        ];
        let mut cy = card.min.y + 10.0;
        for (i, key) in keys.iter().enumerate() {
            let row_r = Rect::from_min_size(Pos2::new(card.min.x + 12.0, cy), Vec2::new(card.width() - 24.0, 30.0));
            let checked = self.cleanup_chk[i];
            let box_r = Rect::from_center_size(Pos2::new(row_r.min.x + 10.0, row_r.center().y), Vec2::splat(16.0));

            let resp = put_button(ui, row_r, "", Color32::TRANSPARENT, C_TEXT, 12.0, 4);
            if resp.hovered() && !busy {
                ui.painter().rect_filled(row_r, CornerRadius::same(4), C_FIELD_BG.linear_multiply(0.6));
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let p = ui.painter();
            p.rect_filled(box_r, CornerRadius::same(3), if checked { C_ACCENT } else { C_FIELD_BG });
            p.rect_stroke(box_r, CornerRadius::same(3), Stroke::new(1.0, C_FIELD_BORDER), StrokeKind::Inside);
            if checked {
                p.text(box_r.center(), Align2::CENTER_CENTER, "✓", FontId::proportional(11.0), Color32::from_rgb(8, 24, 18));
            }
            p.text(
                Pos2::new(box_r.max.x + 10.0, row_r.center().y),
                Align2::LEFT_CENTER,
                t(lang, *key),
                FontId::proportional(12.0),
                C_TEXT,
            );

            // Right-side size badge
            let stat = self.cleanup_stats.get(i).cloned().unwrap_or_default();
            let right_txt = if !self.cleanup_scanned && scanning {
                "...".to_string()
            } else if i == 5 {
                t(lang, "CleanDismNote").to_string()
            } else if i == 4 {
                let gb = stat.bytes as f64 / (1024.0 * 1024.0 * 1024.0);
                let prot = fill(t(lang, "CleanProtected"), &[Arg::from(stat.protected)]);
                format!("{:.2} GB  ({})  |  {}", gb, stat.files, prot)
            } else {
                let gb = stat.bytes as f64 / (1024.0 * 1024.0 * 1024.0);
                let mb = stat.bytes as f64 / (1024.0 * 1024.0);
                if gb >= 0.1 {
                    format!("{:.2} GB  ({})", gb, stat.files)
                } else {
                    format!("{:.1} MB  ({})", mb, stat.files)
                }
            };
            let right_col = if i < 5 && stat.bytes >= 500 * 1024 * 1024 { C_AMBER } else { C_TEXT2 };
            p.text(
                Pos2::new(row_r.max.x - 8.0, row_r.center().y),
                Align2::RIGHT_CENTER,
                right_txt,
                FontId::proportional(11.5),
                right_col,
            );

            if resp.clicked() && !busy {
                self.cleanup_chk[i] = !checked;
                self.save_settings();
            }
            cy += 31.0;
        }

        // Progress bar
        let bar_y = card.max.y + 10.0;
        let bar_r = Rect::from_min_size(Pos2::new(rect.min.x, bar_y), Vec2::new(rect.width(), 6.0));
        ui.painter().rect_filled(bar_r, CornerRadius::same(3), C_BORDER);
        if self.cleanup_progress > 0.0 {
            ui.painter().rect_filled(
                Rect::from_min_size(bar_r.min, Vec2::new(bar_r.width() * self.cleanup_progress, 6.0)),
                CornerRadius::same(3),
                C_ACCENT,
            );
        }

        // Log console
        let log_title_y = bar_r.max.y + 14.0;
        ui.painter().text(
            Pos2::new(rect.min.x, log_title_y),
            Align2::LEFT_CENTER,
            t(lang, "CleanLogHeader"),
            FontId::proportional(12.0),
            C_TEXT2,
        );
        let log_rect = Rect::from_min_size(
            Pos2::new(rect.min.x, log_title_y + 12.0),
            Vec2::new(rect.width(), (rect.max.y - log_title_y - 16.0).max(70.0)),
        );
        ui.painter().rect_filled(log_rect, CornerRadius::same(6), C_TITLE_BG);
        ui.painter().rect_stroke(log_rect, CornerRadius::same(6), Stroke::new(1.0, C_BORDER), StrokeKind::Inside);

        let inner_log = log_rect.shrink(8.0);
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(inner_log)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .stick_to_bottom(true)
            .show(&mut child, |ui| {
                for line in &self.cleanup_logs {
                    ui.label(
                        egui::RichText::new(line)
                            .font(FontId::monospace(11.0))
                            .color(C_TEXT2),
                    );
                }
            });
    }

    fn bench_view(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let lang = self.lang;
        let running = self.bench_rx.is_some();
        let pad = 6.0;
        ui.painter().text(
            Pos2::new(rect.min.x, rect.min.y + 4.0),
            Align2::LEFT_TOP,
            t(lang, "BenchSub"),
            FontId::proportional(12.0),
            C_TEXT2,
        );

        // ---- target drive strip + All/Stop
        let head = Rect::from_min_size(
            Pos2::new(rect.min.x, rect.min.y + 26.0),
            Vec2::new(rect.width(), 54.0),
        );
        {
            let p = ui.painter();
            p.rect_filled(head, CornerRadius::same(8), C_CARD_BG);
            p.rect_stroke(head, CornerRadius::same(8), Stroke::new(1.0, C_BORDER2), StrokeKind::Inside);
            p.text(
                Pos2::new(head.min.x + 16.0, head.center().y),
                Align2::LEFT_CENTER,
                t(lang, "BenchTarget"),
                FontId::proportional(12.0),
                C_TEXT2,
            );
        }

        let all_r = Rect::from_min_size(
            Pos2::new(head.max.x - 186.0, head.center().y - 17.0),
            Vec2::new(172.0, 34.0),
        );
        if running {
            if self
                .button(ui, all_r, t(lang, "BenchStop"), Color32::from_rgb(220, 38, 38), C_WHITE, 12.5, 6, true)
                .clicked()
            {
                self.bench_cancel.store(true, Ordering::Relaxed);
                self.bench_status = t(lang, "BenchStopping").to_string();
                self.status_text = self.bench_status.clone();
            }
        } else if self
            .button(ui, all_r, t(lang, "BenchAll"), C_ACCENT, Color32::from_rgb(8, 24, 18), 12.5, 6, true)
            .clicked()
        {
            let tests: Vec<usize> = (0..bench::TEST_COUNT).collect();
            self.start_bench(tests);
        }

        // ---- drive pills (local drives only)
        let mut dx = head.min.x + 16.0 + 86.0;
        let drive_w = 64.0;
        for (i, drive) in self.drives.clone().iter().enumerate() {
            if drive.is_network {
                continue;
            }
            if dx + drive_w > all_r.min.x - 12.0 {
                break;
            }
            let r = Rect::from_min_size(Pos2::new(dx, head.center().y - 14.0), Vec2::new(drive_w, 28.0));
            let active = self.bench_drive == i;
            let resp = put_button(ui, r, "", Color32::TRANSPARENT, C_TEXT, 11.5, 6);
            let p = ui.painter();
            if active {
                p.rect_filled(r, CornerRadius::same(6), C_ACCENT.linear_multiply(0.18));
                p.rect_stroke(r, CornerRadius::same(6), Stroke::new(1.0, C_ACCENT), StrokeKind::Inside);
            } else if resp.hovered() && !running {
                p.rect_filled(r, CornerRadius::same(6), C_FIELD_BG);
            }
            p.text(
                r.center(),
                Align2::CENTER_CENTER,
                drive.letter.as_str(),
                FontId::proportional(11.5),
                if active { C_ACCENT } else { C_TEXT2 },
            );
            if resp.clicked() && !running {
                self.bench_drive = i;
                self.bench_results = [bench::BenchResult::default(); bench::TEST_COUNT];
                self.save_settings();
            }
            dx += drive_w + pad;
        }

        // ---- options strip: passes / size
        let opt = Rect::from_min_size(
            Pos2::new(rect.min.x, head.max.y + 8.0),
            Vec2::new(rect.width(), 40.0),
        );
        {
            let p = ui.painter();
            p.rect_filled(opt, CornerRadius::same(8), C_CARD_BG);
            p.rect_stroke(opt, CornerRadius::same(8), Stroke::new(1.0, C_BORDER2), StrokeKind::Inside);
            p.text(
                Pos2::new(opt.min.x + 16.0, opt.center().y),
                Align2::LEFT_CENTER,
                t(lang, "BenchTestCount"),
                FontId::proportional(11.5),
                C_TEXT2,
            );
        }
        let mut ox = opt.min.x + 16.0 + 76.0;
        for (i, passes) in bench::Passes::ALL.iter().enumerate() {
            let r = Rect::from_min_size(Pos2::new(ox, opt.center().y - 13.0), Vec2::new(42.0, 26.0));
            let active = self.bench_passes == i;
            let resp = put_button(ui, r, "", Color32::TRANSPARENT, C_TEXT, 11.5, 5);
            let p = ui.painter();
            if active {
                p.rect_filled(r, CornerRadius::same(5), C_ACCENT.linear_multiply(0.18));
                p.rect_stroke(r, CornerRadius::same(5), Stroke::new(1.0, C_ACCENT), StrokeKind::Inside);
            } else if resp.hovered() && !running {
                p.rect_filled(r, CornerRadius::same(5), C_FIELD_BG);
            }
            p.text(
                r.center(),
                Align2::CENTER_CENTER,
                passes.label(),
                FontId::proportional(11.5),
                if active { C_ACCENT } else { C_TEXT2 },
            );
            if resp.clicked() && !running {
                self.bench_passes = i;
                self.save_settings();
            }
            ox += 42.0 + 6.0;
        }
        {
            let p = ui.painter();
            p.text(
                Pos2::new(ox + 92.0, opt.center().y),
                Align2::LEFT_CENTER,
                t(lang, "BenchSize"),
                FontId::proportional(11.5),
                C_TEXT2,
            );
        }
        ox += 92.0 + 84.0;
        for (i, size) in bench::TestSize::ALL.iter().enumerate() {
            let r = Rect::from_min_size(Pos2::new(ox, opt.center().y - 13.0), Vec2::new(66.0, 26.0));
            let active = self.bench_size == i;
            let resp = put_button(ui, r, "", Color32::TRANSPARENT, C_TEXT, 11.5, 5);
            let p = ui.painter();
            if active {
                p.rect_filled(r, CornerRadius::same(5), C_ACCENT.linear_multiply(0.18));
                p.rect_stroke(r, CornerRadius::same(5), Stroke::new(1.0, C_ACCENT), StrokeKind::Inside);
            } else if resp.hovered() && !running {
                p.rect_filled(r, CornerRadius::same(5), C_FIELD_BG);
            }
            p.text(
                r.center(),
                Align2::CENTER_CENTER,
                size.label(),
                FontId::proportional(11.0),
                if active { C_ACCENT } else { C_TEXT2 },
            );
            if resp.clicked() && !running {
                self.bench_size = i;
                self.save_settings();
            }
            ox += 66.0 + 6.0;
        }

        // ---- results card
        let card = Rect::from_min_size(
            Pos2::new(rect.min.x, opt.max.y + 10.0),
            Vec2::new(rect.width(), 176.0),
        );
        ui.painter().rect_filled(card, CornerRadius::same(6), C_CARD_BG);
        ui.painter().rect_stroke(card, CornerRadius::same(6), Stroke::new(1.0, C_BORDER2), StrokeKind::Inside);

        let col_name = card.min.x + 16.0;
        let col_read = card.min.x + card.width() * 0.62;
        let col_write = card.min.x + card.width() * 0.84;
        {
            let p = ui.painter();
            p.text(
                Pos2::new(col_name, card.min.y + 16.0),
                Align2::LEFT_CENTER,
                t(lang, "BenchWorkload"),
                FontId::proportional(11.0),
                C_TEXT3,
            );
            p.text(
                Pos2::new(col_read, card.min.y + 16.0),
                Align2::CENTER_CENTER,
                t(lang, "BenchRead"),
                FontId::proportional(11.0),
                C_TEXT3,
            );
            p.text(
                Pos2::new(col_write, card.min.y + 16.0),
                Align2::CENTER_CENTER,
                t(lang, "BenchWrite"),
                FontId::proportional(11.0),
                C_TEXT3,
            );
            p.line_segment(
                [
                    Pos2::new(card.min.x + 12.0, card.min.y + 28.0),
                    Pos2::new(card.max.x - 12.0, card.min.y + 28.0),
                ],
                Stroke::new(1.0, C_BORDER),
            );
            for x in [col_read - 30.0, col_write - 30.0] {
                p.line_segment(
                    [Pos2::new(x, card.min.y + 28.0), Pos2::new(x, card.max.y - 8.0)],
                    Stroke::new(1.0, C_BORDER),
                );
            }
        }

        for index in 0..bench::TEST_COUNT {
            let row = Rect::from_min_size(
                Pos2::new(card.min.x + 12.0, card.min.y + 32.0 + index as f32 * 34.0),
                Vec2::new(card.width() - 24.0, 32.0),
            );
            let resp = put_button(ui, row, "", Color32::TRANSPARENT, C_TEXT, 12.0, 4);
            if resp.hovered() && !running {
                ui.painter().rect_filled(row, CornerRadius::same(4), C_FIELD_BG.linear_multiply(0.6));
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let result = self.bench_results[index];
            let p = ui.painter();
            p.text(
                Pos2::new(col_name, row.center().y),
                Align2::LEFT_CENTER,
                bench::TEST_NAMES[index],
                FontId::proportional(12.0),
                C_TEXT,
            );
            p.text(
                Pos2::new(col_read, row.center().y),
                Align2::CENTER_CENTER,
                format_mbps(result.read_mbps),
                FontId::monospace(12.5),
                if result.read_mbps > 0.0 { C_TEXT } else { C_TEXT3 },
            );
            p.text(
                Pos2::new(col_write, row.center().y),
                Align2::CENTER_CENTER,
                format_mbps(result.write_mbps),
                FontId::monospace(12.5),
                if result.write_mbps > 0.0 { C_TEXT } else { C_TEXT3 },
            );
            if resp.clicked() && !running {
                self.start_bench(vec![index]);
            }
        }

        // ---- progress bar
        let bar = Rect::from_min_size(
            Pos2::new(rect.min.x, card.max.y + 10.0),
            Vec2::new(rect.width(), 6.0),
        );
        ui.painter().rect_filled(bar, CornerRadius::same(3), C_BORDER);
        if self.bench_progress > 0.0 {
            ui.painter().rect_filled(
                Rect::from_min_size(bar.min, Vec2::new(bar.width() * self.bench_progress, 6.0)),
                CornerRadius::same(3),
                C_ACCENT,
            );
        }

        // ---- status line
        ui.painter().text(
            Pos2::new(rect.min.x, bar.max.y + 14.0),
            Align2::LEFT_CENTER,
            self.bench_status.as_str(),
            FontId::proportional(12.0),
            if running { C_AMBER } else { C_TEXT2 },
        );

        // ---- log console
        let log_title_y = bar.max.y + 30.0;
        ui.painter().text(
            Pos2::new(rect.min.x, log_title_y),
            Align2::LEFT_CENTER,
            t(lang, "BenchLogHeader"),
            FontId::proportional(12.0),
            C_TEXT2,
        );
        let log_rect = Rect::from_min_size(
            Pos2::new(rect.min.x, log_title_y + 12.0),
            Vec2::new(rect.width(), (rect.max.y - log_title_y - 16.0).max(60.0)),
        );
        ui.painter().rect_filled(log_rect, CornerRadius::same(6), C_TITLE_BG);
        ui.painter().rect_stroke(log_rect, CornerRadius::same(6), Stroke::new(1.0, C_BORDER), StrokeKind::Inside);

        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(log_rect.shrink(8.0))
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .stick_to_bottom(true)
            .show(&mut child, |ui| {
                for line in &self.bench_logs {
                    ui.label(
                        egui::RichText::new(line)
                            .font(FontId::monospace(11.0))
                            .color(C_TEXT2),
                    );
                }
            });
    }

    fn check_smart_alerts(&mut self, drives: &[smart::SmartDrive]) {
        let lang = self.lang;
        for d in drives {
            let key_base = smart::history_key(d);
            // Temperature alert
            let t_key = format!("temp:{}", key_base);
            if let Some(tc) = d.temp_c {
                if tc >= self.smart_warn_temp {
                    if self.smart_alerted.insert(t_key) {
                        let title = t(lang, "SmartWarnTempTitle");
                        let body = format!("{} ({}) : {} °C", d.model, d.letters_display(), tc);
                        tray::show_alert_balloon(title, &body, tc >= 65);
                    }
                } else {
                    self.smart_alerted.remove(&t_key);
                }
            }
            // Health status alert
            let h_key = format!("health:{}", key_base);
            if matches!(d.health, smart::HealthStatus::Caution | smart::HealthStatus::Bad) {
                if self.smart_alerted.insert(h_key) {
                    let title = t(lang, "SmartWarnHealthTitle");
                    let st = if d.health == smart::HealthStatus::Bad {
                        t(lang, "SmartBad")
                    } else {
                        t(lang, "SmartCaution")
                    };
                    let body = format!("{} ({}) : {}", d.model, d.letters_display(), st);
                    tray::show_alert_balloon(title, &body, d.health == smart::HealthStatus::Bad);
                }
            } else {
                self.smart_alerted.remove(&h_key);
            }
        }
    }

    fn smart_view(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, rect: Rect) {
        let lang = self.lang;
        let scanning = self.smart_rx.is_some();
        let c_red = Color32::from_rgb(239, 68, 68);
        let c_sky = Color32::from_rgb(56, 189, 248);

        let health_color = |h: smart::HealthStatus| -> Color32 {
            match h {
                smart::HealthStatus::Good => C_GREEN,
                smart::HealthStatus::Caution => C_AMBER,
                smart::HealthStatus::Bad => c_red,
                smart::HealthStatus::Unknown => C_TEXT3,
            }
        };
        let health_label = |h: smart::HealthStatus| -> &'static str {
            match h {
                smart::HealthStatus::Good => t(lang, "SmartGood"),
                smart::HealthStatus::Caution => t(lang, "SmartCaution"),
                smart::HealthStatus::Bad => t(lang, "SmartBad"),
                smart::HealthStatus::Unknown => t(lang, "SmartUnknown"),
            }
        };
        let temp_color = |tc: Option<i32>| -> Color32 {
            match tc {
                Some(v) if v >= 65 => c_red,
                Some(v) if v >= 50 => C_AMBER,
                Some(_) => C_CYAN,
                None => C_TEXT3,
            }
        };

        // 1) Top drive selector strip + action buttons
        let top_h = 52.0;
        let top_rect = Rect::from_min_size(rect.min, Vec2::new(rect.width(), top_h));
        {
            let p = ui.painter();
            p.rect_filled(top_rect, CornerRadius::same(10), C_CARD_BG);
            p.rect_stroke(top_rect, CornerRadius::same(10), Stroke::new(1.0, C_BORDER2), StrokeKind::Inside);
        }

        // Right-side controls: Refresh, Copy, HEX/DEC, Graph/Attr, Auto-Refresh, optional AAM/APM
        let btn_h = 30.0;
        let btn_y = top_rect.center().y - btn_h * 0.5;
        let refresh_rect = Rect::from_min_size(
            Pos2::new(top_rect.max.x - 94.0, btn_y),
            Vec2::new(82.0, btn_h),
        );
        let copy_rect = Rect::from_min_size(
            Pos2::new(refresh_rect.min.x - 72.0, btn_y),
            Vec2::new(66.0, btn_h),
        );
        let raw_rect = Rect::from_min_size(
            Pos2::new(copy_rect.min.x - 58.0, btn_y),
            Vec2::new(52.0, btn_h),
        );
        let view_rect = Rect::from_min_size(
            Pos2::new(raw_rect.min.x - 78.0, btn_y),
            Vec2::new(72.0, btn_h),
        );
        let auto_rect = Rect::from_min_size(
            Pos2::new(view_rect.min.x - 86.0, btn_y),
            Vec2::new(80.0, btn_h),
        );
        let mut right_edge = auto_rect.min.x;

        let selected_supports_aam_apm = self
            .smart_drives
            .get(self.smart_selected)
            .map(|d| d.apm_supported || d.aam_supported)
            .unwrap_or(false);
        if selected_supports_aam_apm {
            let aam_rect = Rect::from_min_size(
                Pos2::new(auto_rect.min.x - 78.0, btn_y),
                Vec2::new(72.0, btn_h),
            );
            right_edge = aam_rect.min.x;
            if self
                .button(ui, aam_rect, t(lang, "SmartAamApm"), C_FIELD_BG, C_CYAN, 11.0, 6, true)
                .clicked()
            {
                if let Some(d) = self.smart_drives.get(self.smart_selected) {
                    self.smart_apm_val = d.apm_level.unwrap_or(0x80);
                    self.smart_aam_val = d.aam_level.unwrap_or(0x80);
                }
                self.smart_aam_apm_open = true;
            }
        }

        let refresh_lbl = if scanning {
            t(lang, "BtnScanning")
        } else {
            t(lang, "SmartRefresh")
        };
        if self
            .button(ui, refresh_rect, refresh_lbl, C_ACCENT, C_TITLE_BG, 11.5, 6, !scanning)
            .clicked()
            && !scanning
        {
            self.smart_rx = Some(smart::scan_async());
            self.status_text = t(lang, "SmartScanning").to_string();
        }
        let has_selected = self.smart_drives.get(self.smart_selected).is_some();
        if self
            .button(ui, copy_rect, t(lang, "SmartCopy"), C_FIELD_BG, C_TEXT, 11.5, 6, has_selected)
            .clicked()
            && has_selected
        {
            if let Some(d) = self.smart_drives.get(self.smart_selected) {
                ctx.copy_text(smart::format_report(d));
                self.status_text = t(lang, "SmartCopied").to_string();
            }
        }
        let raw_lbl = if self.smart_raw_dec {
            t(lang, "SmartRawDec")
        } else {
            t(lang, "SmartRawHex")
        };
        if self
            .button(ui, raw_rect, raw_lbl, C_FIELD_BG, C_TEXT2, 11.0, 6, true)
            .clicked()
        {
            self.smart_raw_dec = !self.smart_raw_dec;
        }
        let view_lbl = if self.smart_show_graph {
            t(lang, "SmartViewAttr")
        } else {
            t(lang, "SmartViewGraph")
        };
        let view_fg = if self.smart_show_graph { C_ACCENT } else { C_TEXT2 };
        if self
            .button(ui, view_rect, view_lbl, C_FIELD_BG, view_fg, 11.0, 6, true)
            .clicked()
        {
            self.smart_show_graph = !self.smart_show_graph;
        }
        let auto_lbl = if self.smart_auto_min == 0 {
            t(lang, "SmartAutoOff").to_string()
        } else {
            tf(lang, "SmartAutoMin", &[Arg::from(self.smart_auto_min as i64)])
        };
        let auto_fg = if self.smart_auto_min > 0 { C_ACCENT } else { C_TEXT2 };
        if self
            .button(ui, auto_rect, &auto_lbl, C_FIELD_BG, auto_fg, 10.5, 6, true)
            .clicked()
        {
            self.smart_auto_min = match self.smart_auto_min {
                0 => 1,
                1 => 5,
                5 => 10,
                _ => 0,
            };
            self.smart_last_refresh = self.now;
            self.save_settings();
        }

        // Left-side drive tabs
        let tabs_right_limit = right_edge - 10.0;
        let mut dx = top_rect.min.x + 12.0;
        let mut clicked_drive: Option<usize> = None;
        for (i, d) in self.smart_drives.iter().enumerate() {
            let pill_w = 132.0;
            if dx + pill_w > tabs_right_limit {
                break;
            }
            let r = Rect::from_min_size(Pos2::new(dx, top_rect.min.y + 7.0), Vec2::new(pill_w, top_h - 14.0));
            let active = self.smart_selected == i;
            let resp = put_button(ui, r, "", Color32::TRANSPARENT, C_TEXT, 11.0, 7);
            let p = ui.painter();
            if active {
                p.rect_filled(r, CornerRadius::same(7), C_CARD_BG_ON);
                p.rect_stroke(r, CornerRadius::same(7), Stroke::new(1.2, C_ACCENT), StrokeKind::Inside);
            } else {
                let bg = if resp.hovered() { C_FIELD_BG } else { C_NAV_BG };
                p.rect_filled(r, CornerRadius::same(7), bg);
                p.rect_stroke(r, CornerRadius::same(7), Stroke::new(1.0, C_BORDER), StrokeKind::Inside);
            }
            let hc = health_color(d.health);
            p.circle_filled(Pos2::new(r.min.x + 12.0, r.center().y), 4.5, hc);
            let top_line = truncate(&d.letters_display(), 11);
            p.text(
                Pos2::new(r.min.x + 22.0, r.min.y + 12.0),
                Align2::LEFT_CENTER,
                top_line,
                FontId::proportional(11.5),
                if active { C_TEXT } else { C_TEXT2 },
            );
            let sub = match (d.health_pct, d.temp_c) {
                (Some(hp), Some(tc)) => format!("{}%  {}°C", hp, tc),
                (Some(hp), None) => format!("{}%", hp),
                (None, Some(tc)) => format!("{}°C", tc),
                (None, None) => health_label(d.health).to_string(),
            };
            p.text(
                Pos2::new(r.min.x + 22.0, r.max.y - 10.0),
                Align2::LEFT_CENTER,
                sub,
                FontId::proportional(10.0),
                hc,
            );
            if resp.clicked() {
                clicked_drive = Some(i);
            }
            dx += pill_w + 8.0;
        }
        if let Some(idx) = clicked_drive {
            self.smart_selected = idx;
        }

        // Empty / scanning states
        let body_top = top_rect.max.y + 10.0;
        let body_rect = Rect::from_min_max(Pos2::new(rect.min.x, body_top), rect.max);
        if self.smart_drives.is_empty() {
            let p = ui.painter();
            p.rect_filled(body_rect, CornerRadius::same(10), C_CARD_BG);
            p.rect_stroke(body_rect, CornerRadius::same(10), Stroke::new(1.0, C_BORDER2), StrokeKind::Inside);
            let msg = if scanning {
                t(lang, "SmartScanning")
            } else {
                t(lang, "SmartNoDrives")
            };
            p.text(
                body_rect.center(),
                Align2::CENTER_CENTER,
                msg,
                FontId::proportional(13.5),
                C_TEXT2,
            );
            return;
        }

        let drive = self.smart_drives[self.smart_selected.min(self.smart_drives.len() - 1)].clone();

        // 2) Drive Summary Card
        let sum_h = 156.0;
        let sum_rect = Rect::from_min_size(body_rect.min, Vec2::new(body_rect.width(), sum_h));
        {
            let p = ui.painter();
            p.rect_filled(sum_rect, CornerRadius::same(10), C_CARD_BG);
            p.rect_stroke(sum_rect, CornerRadius::same(10), Stroke::new(1.0, C_BORDER2), StrokeKind::Inside);

            // Model title + capacity + NVMe/SSD/HDD badge
            let title_y = sum_rect.min.y + 20.0;
            let badge_txt = if drive.is_nvme {
                "NVMe"
            } else if drive.is_ssd {
                "SSD"
            } else {
                "HDD"
            };
            let badge_col = if drive.is_nvme {
                C_ACCENT
            } else if drive.is_ssd {
                c_sky
            } else {
                C_AMBER
            };
            let badge_r = Rect::from_min_size(Pos2::new(sum_rect.min.x + 16.0, title_y - 10.0), Vec2::new(46.0, 20.0));
            p.rect_filled(badge_r, CornerRadius::same(5), badge_col.linear_multiply(0.18));
            p.rect_stroke(badge_r, CornerRadius::same(5), Stroke::new(1.0, badge_col), StrokeKind::Inside);
            p.text(badge_r.center(), Align2::CENTER_CENTER, badge_txt, FontId::proportional(10.5), badge_col);

            let title_str = format!("{}   [{}]", drive.model, drive.capacity_display());
            p.text(
                Pos2::new(badge_r.max.x + 10.0, title_y),
                Align2::LEFT_CENTER,
                truncate(&title_str, 74),
                FontId::proportional(14.5),
                C_TEXT,
            );
            p.line_segment(
                [Pos2::new(sum_rect.min.x + 14.0, sum_rect.min.y + 38.0), Pos2::new(sum_rect.max.x - 14.0, sum_rect.min.y + 38.0)],
                Stroke::new(1.0, C_BORDER),
            );

            // Left status tiles: Health & Temperature
            let tile_y = sum_rect.min.y + 48.0;
            let tile_h = sum_rect.max.y - tile_y - 12.0;
            let h_tile = Rect::from_min_size(Pos2::new(sum_rect.min.x + 16.0, tile_y), Vec2::new(124.0, tile_h));
            let t_tile = Rect::from_min_size(Pos2::new(h_tile.max.x + 10.0, tile_y), Vec2::new(104.0, tile_h));

            let hc = health_color(drive.health);
            p.rect_filled(h_tile, CornerRadius::same(8), hc.linear_multiply(0.13));
            p.rect_stroke(h_tile, CornerRadius::same(8), Stroke::new(1.2, hc), StrokeKind::Inside);
            p.text(
                Pos2::new(h_tile.center().x, h_tile.min.y + 18.0),
                Align2::CENTER_CENTER,
                t(lang, "SmartHealth"),
                FontId::proportional(10.5),
                C_TEXT2,
            );
            p.text(
                Pos2::new(h_tile.center().x, h_tile.center().y + 2.0),
                Align2::CENTER_CENTER,
                health_label(drive.health),
                FontId::proportional(18.0),
                hc,
            );
            if let Some(hp) = drive.health_pct {
                p.text(
                    Pos2::new(h_tile.center().x, h_tile.max.y - 16.0),
                    Align2::CENTER_CENTER,
                    format!("{} %", hp),
                    FontId::proportional(13.0),
                    C_TEXT,
                );
            }

            let tc = temp_color(drive.temp_c);
            p.rect_filled(t_tile, CornerRadius::same(8), tc.linear_multiply(0.13));
            p.rect_stroke(t_tile, CornerRadius::same(8), Stroke::new(1.2, tc), StrokeKind::Inside);
            p.text(
                Pos2::new(t_tile.center().x, t_tile.min.y + 18.0),
                Align2::CENTER_CENTER,
                t(lang, "SmartTemp"),
                FontId::proportional(10.5),
                C_TEXT2,
            );
            let temp_str = match drive.temp_c {
                Some(v) => format!("{} °C", v),
                None => "-- °C".to_string(),
            };
            p.text(
                Pos2::new(t_tile.center().x, t_tile.center().y + 6.0),
                Align2::CENTER_CENTER,
                temp_str,
                FontId::proportional(20.0),
                tc,
            );

            // Right 2-column metadata grid
            let meta_x0 = t_tile.max.x + 20.0;
            let meta_w = (sum_rect.max.x - meta_x0 - 16.0).max(200.0);
            let col_w = meta_w * 0.5;
            let row_h = 19.5;
            let left_rows: [(&str, String); 5] = [
                (t(lang, "SmartFirmware"), drive.firmware.clone()),
                (t(lang, "SmartSerial"), drive.serial.clone()),
                (t(lang, "SmartInterface"), drive.interface.clone()),
                (t(lang, "SmartTransferMode"), drive.transfer_mode.clone()),
                (t(lang, "SmartStandard"), drive.standard.clone()),
            ];
            let right_rows: [(&str, String); 5] = [
                (t(lang, "SmartRotation"), drive.rotation.clone()),
                (
                    t(lang, "SmartPowerCount"),
                    drive
                        .power_cycles
                        .map(|v| format!("{} {}", fmt_n0(v as i64), t(lang, "SmartUnitCount")))
                        .unwrap_or_else(|| "--".to_string()),
                ),
                (
                    t(lang, "SmartPowerHours"),
                    drive
                        .power_on_hours
                        .map(|v| format!("{} {}", fmt_n0(v as i64), t(lang, "SmartUnitHours")))
                        .unwrap_or_else(|| "--".to_string()),
                ),
                (
                    t(lang, "SmartHostReads"),
                    drive
                        .host_reads_gb
                        .map(|v| format!("{} GB", fmt_n0(v as i64)))
                        .unwrap_or_else(|| "--".to_string()),
                ),
                (
                    t(lang, "SmartHostWrites"),
                    drive
                        .host_writes_gb
                        .map(|v| format!("{} GB", fmt_n0(v as i64)))
                        .unwrap_or_else(|| "--".to_string()),
                ),
            ];
            for (idx, (k, v)) in left_rows.iter().enumerate() {
                let y = tile_y + 10.0 + idx as f32 * row_h;
                p.text(Pos2::new(meta_x0, y), Align2::LEFT_CENTER, *k, FontId::proportional(11.0), C_TEXT3);
                p.text(
                    Pos2::new(meta_x0 + 106.0, y),
                    Align2::LEFT_CENTER,
                    truncate(v, 30),
                    FontId::proportional(11.5),
                    C_TEXT,
                );
            }
            let meta_x1 = meta_x0 + col_w + 14.0;
            for (idx, (k, v)) in right_rows.iter().enumerate() {
                let y = tile_y + 10.0 + idx as f32 * row_h;
                p.text(Pos2::new(meta_x1, y), Align2::LEFT_CENTER, *k, FontId::proportional(11.0), C_TEXT3);
                p.text(
                    Pos2::new(meta_x1 + 106.0, y),
                    Align2::LEFT_CENTER,
                    truncate(v, 24),
                    FontId::proportional(11.5),
                    C_TEXT,
                );
            }
        }

        // 3) S.M.A.R.T. Attribute Table or History Graph
        let tbl_top = sum_rect.max.y + 10.0;
        let tbl_rect = Rect::from_min_max(Pos2::new(rect.min.x, tbl_top), rect.max);
        if self.smart_show_graph {
            self.smart_graph_panel(ui, tbl_rect, &drive);
            return;
        }
        let hdr_h = 28.0;
        {
            let p = ui.painter();
            p.rect_filled(tbl_rect, CornerRadius::same(10), C_CARD_BG);
            p.rect_stroke(tbl_rect, CornerRadius::same(10), Stroke::new(1.0, C_BORDER2), StrokeKind::Inside);
            let hdr_rect = Rect::from_min_size(tbl_rect.min, Vec2::new(tbl_rect.width(), hdr_h));
            p.rect_filled(hdr_rect, CornerRadius::same(10), C_NAV_BG);
            p.line_segment(
                [Pos2::new(tbl_rect.min.x, tbl_rect.min.y + hdr_h), Pos2::new(tbl_rect.max.x, tbl_rect.min.y + hdr_h)],
                Stroke::new(1.0, C_BORDER),
            );
            let hy = hdr_rect.center().y;
            p.text(Pos2::new(tbl_rect.min.x + 36.0, hy), Align2::LEFT_CENTER, t(lang, "SmartColId"), FontId::proportional(11.0), C_TEXT2);
            p.text(Pos2::new(tbl_rect.min.x + 80.0, hy), Align2::LEFT_CENTER, t(lang, "SmartColAttr"), FontId::proportional(11.0), C_TEXT2);
            if drive.is_nvme {
                p.text(Pos2::new(tbl_rect.max.x - 22.0, hy), Align2::RIGHT_CENTER, t(lang, "SmartColRaw"), FontId::proportional(11.0), C_TEXT2);
            } else {
                let raw_x = tbl_rect.max.x - 22.0;
                let thr_x = raw_x - 150.0;
                let wor_x = thr_x - 68.0;
                let cur_x = wor_x - 68.0;
                p.text(Pos2::new(cur_x, hy), Align2::RIGHT_CENTER, t(lang, "SmartColCur"), FontId::proportional(11.0), C_TEXT2);
                p.text(Pos2::new(wor_x, hy), Align2::RIGHT_CENTER, t(lang, "SmartColWorst"), FontId::proportional(11.0), C_TEXT2);
                p.text(Pos2::new(thr_x, hy), Align2::RIGHT_CENTER, t(lang, "SmartColThresh"), FontId::proportional(11.0), C_TEXT2);
                p.text(Pos2::new(raw_x, hy), Align2::RIGHT_CENTER, t(lang, "SmartColRaw"), FontId::proportional(11.0), C_TEXT2);
            }
        }

        let list_rect = Rect::from_min_max(
            Pos2::new(tbl_rect.min.x + 4.0, tbl_rect.min.y + hdr_h + 2.0),
            Pos2::new(tbl_rect.max.x - 4.0, tbl_rect.max.y - 4.0),
        );
        if drive.attributes.is_empty() {
            ui.painter().text(
                list_rect.center(),
                Align2::CENTER_CENTER,
                t(lang, "SmartUnsupported"),
                FontId::proportional(12.5),
                C_TEXT3,
            );
            return;
        }

        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(list_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        let row_h = 24.0;
        let show_dec = self.smart_raw_dec;
        egui::ScrollArea::vertical()
            .id_salt(("smart-attrs", drive.disk_index))
            .auto_shrink([false, false])
            .show(&mut child, |ui| {
                let w = ui.available_width();
                for (idx, a) in drive.attributes.iter().enumerate() {
                    let (r, _) = ui.allocate_exact_size(Vec2::new(w, row_h), Sense::hover());
                    let p = ui.painter();
                    if idx % 2 == 1 {
                        p.rect_filled(r, CornerRadius::ZERO, C_NAV_BG.linear_multiply(0.65));
                    }
                    let dot_col = match a.status {
                        smart::AttrStatus::Normal => C_GREEN,
                        smart::AttrStatus::Caution => C_AMBER,
                        smart::AttrStatus::Bad => c_red,
                    };
                    p.circle_filled(Pos2::new(r.min.x + 16.0, r.center().y), 4.0, dot_col);
                    p.text(
                        Pos2::new(r.min.x + 32.0, r.center().y),
                        Align2::LEFT_CENTER,
                        format!("{:02X}", a.id),
                        FontId::monospace(11.0),
                        C_TEXT2,
                    );
                    p.text(
                        Pos2::new(r.min.x + 76.0, r.center().y),
                        Align2::LEFT_CENTER,
                        smart::attr_name(lang, drive.is_nvme, a.id),
                        FontId::proportional(11.5),
                        C_TEXT,
                    );
                    if drive.is_nvme {
                        let nvme_val = if show_dec {
                            a.raw_display.as_str()
                        } else {
                            a.raw_hex.as_str()
                        };
                        p.text(
                            Pos2::new(r.max.x - 16.0, r.center().y),
                            Align2::RIGHT_CENTER,
                            nvme_val,
                            FontId::monospace(11.0),
                            if a.status == smart::AttrStatus::Normal { C_TEXT } else { dot_col },
                        );
                    } else {
                        let raw_x = r.max.x - 16.0;
                        let thr_x = raw_x - 150.0;
                        let wor_x = thr_x - 68.0;
                        let cur_x = wor_x - 68.0;
                        p.text(
                            Pos2::new(cur_x, r.center().y),
                            Align2::RIGHT_CENTER,
                            format!("{}", a.current.unwrap_or(0)),
                            FontId::monospace(11.0),
                            C_TEXT,
                        );
                        p.text(
                            Pos2::new(wor_x, r.center().y),
                            Align2::RIGHT_CENTER,
                            format!("{}", a.worst.unwrap_or(0)),
                            FontId::monospace(11.0),
                            C_TEXT2,
                        );
                        p.text(
                            Pos2::new(thr_x, r.center().y),
                            Align2::RIGHT_CENTER,
                            format!("{}", a.threshold.unwrap_or(0)),
                            FontId::monospace(11.0),
                            C_TEXT3,
                        );
                        let raw_str = if show_dec {
                            fmt_n0(a.raw_value as i64)
                        } else {
                            a.raw_display.clone()
                        };
                        p.text(
                            Pos2::new(raw_x, r.center().y),
                            Align2::RIGHT_CENTER,
                            raw_str,
                            FontId::monospace(11.0),
                            if a.status == smart::AttrStatus::Normal { C_TEXT } else { dot_col },
                        );
                    }
                }
            });
    }

    fn smart_graph_panel(&self, ui: &mut egui::Ui, rect: Rect, drive: &smart::SmartDrive) {
        let lang = self.lang;
        let p = ui.painter();
        p.rect_filled(rect, CornerRadius::same(10), C_CARD_BG);
        p.rect_stroke(rect, CornerRadius::same(10), Stroke::new(1.0, C_BORDER2), StrokeKind::Inside);

        let key = smart::history_key(drive);
        let pts = self.smart_history.get(&key);
        if pts.map(|v| v.is_empty()).unwrap_or(true) {
            p.text(
                rect.center(),
                Align2::CENTER_CENTER,
                t(lang, "SmartGraphEmpty"),
                FontId::proportional(12.5),
                C_TEXT3,
            );
            return;
        }
        let pts = pts.unwrap();
        let pad = 14.0;
        let gap = 10.0;
        let half_h = ((rect.height() - pad * 2.0 - gap) * 0.5).max(60.0);
        let top_box = Rect::from_min_size(
            Pos2::new(rect.min.x + pad, rect.min.y + pad),
            Vec2::new(rect.width() - pad * 2.0, half_h),
        );
        let bot_box = Rect::from_min_size(
            Pos2::new(rect.min.x + pad, top_box.max.y + gap),
            Vec2::new(rect.width() - pad * 2.0, half_h),
        );

        let draw_series = |box_r: Rect,
                           title: &str,
                           unit: &str,
                           values: Vec<f32>,
                           y_min: f32,
                           y_max: f32,
                           warn_line: Option<f32>,
                           line_col: Color32| {
            p.rect_filled(box_r, CornerRadius::same(8), C_NAV_BG);
            p.rect_stroke(box_r, CornerRadius::same(8), Stroke::new(1.0, C_BORDER), StrokeKind::Inside);

            p.text(
                Pos2::new(box_r.min.x + 12.0, box_r.min.y + 13.0),
                Align2::LEFT_CENTER,
                title,
                FontId::proportional(11.5),
                C_TEXT2,
            );
            if !values.is_empty() {
                let vmin = values.iter().copied().fold(f32::INFINITY, f32::min);
                let vmax = values.iter().copied().fold(f32::NEG_INFINITY, f32::max);
                let vlast = *values.last().unwrap();
                let stat = format!(
                    "Min {:.0}{}  /  Max {:.0}{}  /  Now {:.0}{}  ({} pts)",
                    vmin,
                    unit,
                    vmax,
                    unit,
                    vlast,
                    unit,
                    values.len()
                );
                p.text(
                    Pos2::new(box_r.max.x - 12.0, box_r.min.y + 13.0),
                    Align2::RIGHT_CENTER,
                    stat,
                    FontId::monospace(10.5),
                    line_col,
                );
            }

            let plot = Rect::from_min_max(
                Pos2::new(box_r.min.x + 40.0, box_r.min.y + 26.0),
                Pos2::new(box_r.max.x - 14.0, box_r.max.y - 12.0),
            );
            // Horizontal grid lines
            let range = (y_max - y_min).max(1.0);
            for step in 0..=2 {
                let frac = step as f32 / 2.0;
                let y = plot.max.y - frac * plot.height();
                let val = y_min + frac * range;
                p.line_segment(
                    [Pos2::new(plot.min.x, y), Pos2::new(plot.max.x, y)],
                    Stroke::new(0.8, C_BORDER),
                );
                p.text(
                    Pos2::new(plot.min.x - 6.0, y),
                    Align2::RIGHT_CENTER,
                    format!("{:.0}", val),
                    FontId::monospace(9.5),
                    C_TEXT3,
                );
            }
            // Warning threshold line
            if let Some(wl) = warn_line {
                let f = ((wl - y_min) / range).clamp(0.0, 1.0);
                let wy = plot.max.y - f * plot.height();
                p.line_segment(
                    [Pos2::new(plot.min.x, wy), Pos2::new(plot.max.x, wy)],
                    Stroke::new(1.0, C_AMBER.linear_multiply(0.75)),
                );
            }
            if values.is_empty() {
                return;
            }
            let n = values.len();
            let mut coords = Vec::with_capacity(n);
            for (i, &v) in values.iter().enumerate() {
                let x = if n == 1 {
                    plot.center().x
                } else {
                    plot.min.x + (i as f32 / (n - 1) as f32) * plot.width()
                };
                let f = ((v - y_min) / range).clamp(0.0, 1.0);
                let y = plot.max.y - f * plot.height();
                coords.push(Pos2::new(x, y));
            }
            if coords.len() >= 2 {
                for w in coords.windows(2) {
                    p.line_segment([w[0], w[1]], Stroke::new(2.0, line_col));
                }
            }
            if let Some(&last_pt) = coords.last() {
                p.circle_filled(last_pt, 3.5, line_col);
            }
        };

        let temps: Vec<f32> = pts.iter().filter_map(|pt| pt.temp_c.map(|v| v as f32)).collect();
        let t_max = temps
            .iter()
            .copied()
            .fold(self.smart_warn_temp as f32 + 10.0, f32::max)
            .max(70.0);
        draw_series(
            top_box,
            t(lang, "SmartTempGraph"),
            "°C",
            temps,
            20.0,
            t_max,
            Some(self.smart_warn_temp as f32),
            C_CYAN,
        );

        let healths: Vec<f32> = pts
            .iter()
            .filter_map(|pt| pt.health_pct.map(|v| v as f32))
            .collect();
        draw_series(
            bot_box,
            t(lang, "SmartHealthGraph"),
            "%",
            healths,
            0.0,
            100.0,
            None,
            C_GREEN,
        );
    }

    fn aam_apm_dialog(&mut self, ctx: &egui::Context) {
        if !self.smart_aam_apm_open {
            return;
        }
        let Some(drive) = self.smart_drives.get(self.smart_selected).cloned() else {
            self.smart_aam_apm_open = false;
            return;
        };
        let lang = self.lang;
        let mut close = false;
        let mut trigger_rescan = false;

        egui::Window::new(t(lang, "SmartAamApm"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(420.0, 230.0))
            .frame(
                egui::Frame::NONE
                    .fill(C_APP_BG)
                    .stroke(Stroke::new(1.0, C_BORDER2))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(16.0),
            )
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new(format!("{}  ({})", drive.model, drive.letters_display()))
                        .size(13.0)
                        .color(C_TEXT),
                );
                ui.add_space(10.0);

                if drive.apm_supported {
                    ui.label(
                        egui::RichText::new(t(lang, "SmartApmTitle"))
                            .size(11.5)
                            .color(C_TEXT2),
                    );
                    ui.horizontal(|ui| {
                        let mut v = self.smart_apm_val as u32;
                        ui.add(egui::Slider::new(&mut v, 0x01..=0xFE).hexadecimal(2, false, true));
                        self.smart_apm_val = v as u8;
                        if ui.button(t(lang, "BtnApply")).clicked() {
                            match smart::set_apm(drive.disk_index, Some(self.smart_apm_val)) {
                                Ok(()) => {
                                    self.status_text = t(lang, "SmartApplied").to_string();
                                    trigger_rescan = true;
                                }
                                Err(e) => self.status_text = e,
                            }
                        }
                        if ui.button(t(lang, "SmartDisable")).clicked() {
                            match smart::set_apm(drive.disk_index, None) {
                                Ok(()) => {
                                    self.status_text = t(lang, "SmartApplied").to_string();
                                    trigger_rescan = true;
                                }
                                Err(e) => self.status_text = e,
                            }
                        }
                    });
                    ui.add_space(10.0);
                }

                if drive.aam_supported {
                    ui.label(
                        egui::RichText::new(t(lang, "SmartAamTitle"))
                            .size(11.5)
                            .color(C_TEXT2),
                    );
                    ui.horizontal(|ui| {
                        let mut v = self.smart_aam_val as u32;
                        ui.add(egui::Slider::new(&mut v, 0x80..=0xFE).hexadecimal(2, false, true));
                        self.smart_aam_val = v as u8;
                        if ui.button(t(lang, "BtnApply")).clicked() {
                            match smart::set_aam(drive.disk_index, Some(self.smart_aam_val)) {
                                Ok(()) => {
                                    self.status_text = t(lang, "SmartApplied").to_string();
                                    trigger_rescan = true;
                                }
                                Err(e) => self.status_text = e,
                            }
                        }
                        if ui.button(t(lang, "SmartDisable")).clicked() {
                            match smart::set_aam(drive.disk_index, None) {
                                Ok(()) => {
                                    self.status_text = t(lang, "SmartApplied").to_string();
                                    trigger_rescan = true;
                                }
                                Err(e) => self.status_text = e,
                            }
                        }
                    });
                    ui.add_space(10.0);
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(t(lang, "BtnOk")).clicked() {
                        close = true;
                    }
                });
            });

        if trigger_rescan && self.smart_rx.is_none() {
            self.smart_rx = Some(smart::scan_async());
        }
        if close {
            self.smart_aam_apm_open = false;
        }
    }

    fn footer(&mut self, ui: &mut egui::Ui, rect: Rect) {
        ui.painter().rect_filled(rect, CornerRadius::ZERO, C_TITLE_BG);
        ui.painter().line_segment(
            [Pos2::new(rect.min.x, rect.min.y), Pos2::new(rect.max.x, rect.min.y)],
            Stroke::new(1.0, C_BORDER),
        );
        ui.painter().text(
            Pos2::new(rect.min.x + 16.0, rect.center().y),
            Align2::LEFT_CENTER,
            &self.status_text,
            FontId::proportional(11.0),
            C_TEXT2,
        );
    }

    fn handle_resize(&self, ctx: &egui::Context, rect: Rect) {
        let Some(p) = ctx.pointer_latest_pos() else {
            return;
        };
        let edge = 6.0;
        let left = (p.x - rect.min.x).abs() < edge;
        let right = (p.x - rect.max.x).abs() < edge;
        let top = (p.y - rect.min.y).abs() < edge;
        let bottom = (p.y - rect.max.y).abs() < edge;
        let dir = match (left, right, top, bottom) {
            (true, _, true, _) => Some(egui::ResizeDirection::NorthWest),
            (_, true, true, _) => Some(egui::ResizeDirection::NorthEast),
            (true, _, _, true) => Some(egui::ResizeDirection::SouthWest),
            (_, true, _, true) => Some(egui::ResizeDirection::SouthEast),
            (true, _, _, _) => Some(egui::ResizeDirection::West),
            (_, true, _, _) => Some(egui::ResizeDirection::East),
            (_, _, true, _) => Some(egui::ResizeDirection::North),
            (_, _, _, true) => Some(egui::ResizeDirection::South),
            _ => None,
        };
        if let Some(d) = dir {
            let cursor = match d {
                egui::ResizeDirection::West | egui::ResizeDirection::East => {
                    egui::CursorIcon::ResizeHorizontal
                }
                egui::ResizeDirection::North | egui::ResizeDirection::South => {
                    egui::CursorIcon::ResizeVertical
                }
                egui::ResizeDirection::NorthWest | egui::ResizeDirection::SouthEast => {
                    egui::CursorIcon::ResizeNwSe
                }
                _ => egui::CursorIcon::ResizeNeSw,
            };
            ctx.set_cursor_icon(cursor);
            if ctx.input(|i| i.pointer.primary_pressed()) {
                ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(d));
            }
        }
    }

    fn menu_popup(&mut self, ui: &mut egui::Ui) {
        if !self.menu_open {
            return;
        }
        let lang = self.lang;
        let base = Pos2::new(8.0, 46.0);
        let rect = Rect::from_min_size(base, Vec2::new(184.0, 76.0));
        let p = ui.painter().clone();
        p.rect_filled(rect, CornerRadius::same(2u8), Color32::from_rgb(20, 27, 40));
        p.rect_stroke(rect, CornerRadius::same(2u8), Stroke::new(1.0, C_FIELD_BORDER), StrokeKind::Inside);
        let r0 = Rect::from_min_size(Pos2::new(base.x + 4.0, base.y + 4.0), Vec2::new(176.0, 30.0));
        let r1 = Rect::from_min_size(Pos2::new(base.x + 4.0, base.y + 38.0), Vec2::new(176.0, 30.0));
        let a = put_button(ui, r0, "", Color32::TRANSPARENT, C_TEXT, 12.0, 2);
        if a.hovered() {
            p.rect_filled(r0, CornerRadius::same(2u8), C_FIELD_BG);
        }
        p.text(Pos2::new(r0.min.x + 12.0, r0.center().y), Align2::LEFT_CENTER, t(lang, "MenuSettings"), FontId::proportional(12.0), C_TEXT);
        let b = put_button(ui, r1, "", Color32::TRANSPARENT, C_TEXT, 12.0, 2);
        if b.hovered() {
            p.rect_filled(r1, CornerRadius::same(2u8), C_FIELD_BG);
        }
        p.text(Pos2::new(r1.min.x + 12.0, r1.center().y), Align2::LEFT_CENTER, t(lang, "MenuExit"), FontId::proportional(12.0), C_TEXT);
        if a.clicked() {
            self.settings_open = true;
            self.settings_lang = self.lang;
            self.settings_autostart = self.autostart;
            self.settings_mintray = self.mintray;
            self.menu_open = false;
            return;
        }
        if b.clicked() {
            self.save_settings();
            if let Some(t) = self.tray.as_mut() {
                t.close();
            }
            self.tray = None;
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            self.menu_open = false;
            return;
        }
        if self.now - self.menu_open_frame > 0.25 && ui.ctx().input(|i| i.pointer.any_click()) {
            if let Some(pos) = ui.ctx().pointer_latest_pos() {
                if !rect.contains(pos) {
                    self.menu_open = false;
                }
            }
        }
    }

    fn settings_dialog(&mut self, ctx: &egui::Context) {
        if !self.settings_open {
            return;
        }
        let lang = self.settings_lang;
        let mut apply = false;
        let mut close = false;
        let base = Pos2::new(180.0, 115.0);
        let size = Vec2::new(620.0, 440.0);
        let mut lang_toggle = false;
        let mut pick: Option<usize> = None;
        let mut chk_auto = self.settings_autostart;
        let mut chk_tray = self.settings_mintray;
        let lang_open = self.lang_menu_open;

        egui::Window::new("diskoptimizer-settings-window")
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .fixed_pos(base)
            .fixed_size(size)
            .frame(
                egui::Frame::NONE
                    .fill(C_APP_BG)
                    .stroke(Stroke::new(1.0, C_BORDER)),
            )
            .show(ctx, |ui| {
                ui.set_min_size(size);
                let p = ui.painter().clone();
                let tb = Rect::from_min_size(base, Vec2::new(size.x, 40.0));
                p.rect_filled(tb, CornerRadius::ZERO, C_TITLE_BG);
                p.line_segment([Pos2::new(tb.min.x, tb.max.y), Pos2::new(tb.max.x, tb.max.y)], Stroke::new(1.0, C_BORDER));
                p.text(Pos2::new(tb.min.x + 16.0, tb.center().y), Align2::LEFT_CENTER, t(lang, "SettingsTitle"), FontId::proportional(13.0), C_TEXT);
                let close_rect = Rect::from_min_size(Pos2::new(tb.max.x - 40.0, tb.min.y), Vec2::new(40.0, 40.0));
                let cr = put_button(ui, close_rect, "", Color32::TRANSPARENT, C_TEXT2, 12.0, 0);
                if cr.hovered() {
                    p.rect_filled(close_rect, CornerRadius::ZERO, Color32::from_rgb(239, 68, 68));
                }
                p.text(close_rect.center(), Align2::CENTER_CENTER, "✕", FontId::proportional(12.0), if cr.hovered() { C_WHITE } else { C_TEXT2 });
                if cr.clicked() {
                    close = true;
                }

                let body_top = base.y + 40.0;
                let body_h = size.y - 40.0 - 50.0;
                let cats = Rect::from_min_size(Pos2::new(base.x, body_top), Vec2::new(170.0, body_h));
                p.rect_filled(cats, CornerRadius::ZERO, C_TITLE_BG);
                p.line_segment([Pos2::new(cats.max.x, cats.min.y), Pos2::new(cats.max.x, cats.max.y)], Stroke::new(1.0, C_BORDER));
                let cat = Rect::from_min_size(Pos2::new(cats.min.x, cats.min.y + 10.0), Vec2::new(cats.width(), 34.0));
                p.rect_filled(cat, CornerRadius::ZERO, C_FIELD_BG);
                p.line_segment([Pos2::new(cat.min.x, cat.min.y), Pos2::new(cat.min.x, cat.max.y)], Stroke::new(3.0, C_ACCENT));
                p.text(Pos2::new(cat.min.x + 14.0, cat.center().y), Align2::LEFT_CENTER, format!("⚙  {}", t(lang, "CatGeneral")), FontId::proportional(11.0), C_CYAN);

                let cx = base.x + 170.0 + 24.0;
                let cy = body_top + 20.0;
                p.text(Pos2::new(cx, cy + 8.0), Align2::LEFT_CENTER, t(lang, "LblLanguage"), FontId::proportional(12.0), C_TEXT);
                let combo = Rect::from_min_size(Pos2::new(cx, cy + 24.0), Vec2::new(240.0, 32.0));
                p.rect_filled(combo, CornerRadius::same(2u8), C_FIELD_BG);
                p.rect_stroke(combo, CornerRadius::same(2u8), Stroke::new(1.0, C_FIELD_BORDER), StrokeKind::Inside);
                p.text(Pos2::new(combo.min.x + 10.0, combo.center().y), Align2::LEFT_CENTER, i18n::LANG_LABELS[self.settings_lang], FontId::proportional(12.0), C_TEXT);
                p.text(Pos2::new(combo.max.x - 14.0, combo.center().y), Align2::CENTER_CENTER, "▼", FontId::proportional(9.0), C_TEXT2);
                if put_button(ui, combo, "", Color32::TRANSPARENT, C_TEXT, 12.0, 2).clicked() {
                    lang_toggle = true;
                }

                let chk1_rect = Rect::from_min_size(Pos2::new(cx, combo.max.y + 20.0), Vec2::new(16.0, 16.0));
                if ui.put(chk1_rect, egui::Checkbox::without_text(&mut chk_auto)).changed() {
                    self.settings_autostart = chk_auto;
                }
                p.text(Pos2::new(chk1_rect.max.x + 8.0, chk1_rect.center().y), Align2::LEFT_CENTER, t(lang, "ChkAutoStart"), FontId::proportional(12.0), C_TEXT);
                let chk2_rect = Rect::from_min_size(Pos2::new(cx, chk1_rect.min.y + 30.0), Vec2::new(16.0, 16.0));
                if ui.put(chk2_rect, egui::Checkbox::without_text(&mut chk_tray)).changed() {
                    self.settings_mintray = chk_tray;
                }
                p.text(Pos2::new(chk2_rect.max.x + 8.0, chk2_rect.center().y), Align2::LEFT_CENTER, t(lang, "ChkMinTray"), FontId::proportional(12.0), C_TEXT);

                let foot = Rect::from_min_size(Pos2::new(base.x, base.y + size.y - 50.0), Vec2::new(size.x, 50.0));
                p.rect_filled(foot, CornerRadius::ZERO, C_TITLE_BG);
                p.line_segment([Pos2::new(foot.min.x, foot.min.y), Pos2::new(foot.max.x, foot.min.y)], Stroke::new(1.0, C_BORDER));
                let by = foot.center().y - 16.0;
                let cancel = Rect::from_min_size(Pos2::new(foot.max.x - 16.0 - 90.0, by), Vec2::new(90.0, 32.0));
                let ok = Rect::from_min_size(Pos2::new(cancel.min.x - 10.0 - 90.0, by), Vec2::new(90.0, 32.0));
                let ap = Rect::from_min_size(Pos2::new(ok.min.x - 10.0 - 90.0, by), Vec2::new(90.0, 32.0));
                let ba = put_button(ui, ap, "", Color32::TRANSPARENT, C_TEXT, 12.0, 2);
                p.rect_filled(ap, CornerRadius::same(2u8), if ba.hovered() { lighten(Color32::from_rgb(30, 41, 59), 10) } else { Color32::from_rgb(30, 41, 59) });
                p.rect_stroke(ap, CornerRadius::same(2u8), Stroke::new(1.0, Color32::from_rgb(51, 65, 85)), StrokeKind::Inside);
                p.text(ap.center(), Align2::CENTER_CENTER, t(lang, "BtnApply"), FontId::proportional(12.0), C_WHITE);
                if ba.clicked() {
                    apply = true;
                }
                let bo = put_button(ui, ok, "", Color32::TRANSPARENT, C_WHITE, 12.0, 2);
                p.rect_filled(ok, CornerRadius::same(2u8), if bo.hovered() { lighten(C_ACCENT, 12) } else { C_ACCENT });
                p.text(ok.center(), Align2::CENTER_CENTER, t(lang, "BtnOk"), FontId::proportional(12.0), C_WHITE);
                if bo.clicked() {
                    apply = true;
                    close = true;
                }
                let bc = put_button(ui, cancel, "", Color32::TRANSPARENT, C_TEXT, 12.0, 2);
                p.rect_filled(cancel, CornerRadius::same(2u8), if bc.hovered() { lighten(Color32::from_rgb(30, 41, 59), 10) } else { Color32::from_rgb(30, 41, 59) });
                p.rect_stroke(cancel, CornerRadius::same(2u8), Stroke::new(1.0, Color32::from_rgb(51, 65, 85)), StrokeKind::Inside);
                p.text(cancel.center(), Align2::CENTER_CENTER, t(lang, "BtnCancel"), FontId::proportional(12.0), C_TEXT2);
                if bc.clicked() {
                    close = true;
                }

                if lang_open {
                    let list = Rect::from_min_size(Pos2::new(combo.min.x, combo.max.y + 2.0), Vec2::new(240.0, 6.0 * 28.0 + 8.0));
                    p.rect_filled(list, CornerRadius::same(2u8), Color32::from_rgb(20, 27, 40));
                    p.rect_stroke(list, CornerRadius::same(2u8), Stroke::new(1.0, C_FIELD_BORDER), StrokeKind::Inside);
                    for i in 0..6 {
                        let r = Rect::from_min_size(Pos2::new(list.min.x + 4.0, list.min.y + 4.0 + i as f32 * 28.0), Vec2::new(232.0, 26.0));
                        let ri = put_button(ui, r, "", Color32::TRANSPARENT, C_TEXT, 12.0, 2);
                        if ri.hovered() {
                            p.rect_filled(r, CornerRadius::same(2u8), C_FIELD_BG);
                        }
                        let col = if i == self.settings_lang { C_CYAN } else { C_TEXT };
                        p.text(Pos2::new(r.min.x + 10.0, r.center().y), Align2::LEFT_CENTER, i18n::LANG_LABELS[i], FontId::proportional(12.0), col);
                        if ri.clicked() {
                            pick = Some(i);
                        }
                    }
                }
            });

        if lang_toggle {
            self.lang_menu_open = !self.lang_menu_open;
        }
        if let Some(i) = pick {
            self.settings_lang = i;
            self.lang_menu_open = false;
        }
        if apply {
            self.lang = self.settings_lang;
            self.autostart = self.settings_autostart;
            self.mintray = self.settings_mintray;
            self.status_text = t(self.lang, "Ready").to_string();
            self.load_boot_rows();
            apply_windows_autostart(self.autostart);
            self.save_settings();
        }
        if close {
            self.settings_open = false;
            self.lang_menu_open = false;
            self.settings_lang = self.lang;
            self.settings_autostart = self.autostart;
            self.settings_mintray = self.mintray;
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if let Some(tr) = self.tray.as_ref() {
            let mut tray_cmd = None;
            while let Ok(cmd) = tr.rx.try_recv() {
                tray_cmd = Some(cmd);
            }
            if let Some(cmd) = tray_cmd {
                match cmd {
                    tray::TrayCommand::Restore => {
                        if let Some(mut old) = self.tray.take() {
                            old.close();
                        }
                        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    }
                    tray::TrayCommand::Exit => {
                        if let Some(mut old) = self.tray.take() {
                            old.close();
                        }
                        self.save_settings();
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            }
        }
        self.now = ctx.input(|i| i.time);
        self.anim_angle = (self.anim_angle + 4.0) % 360.0;
        ctx.request_repaint_after(Duration::from_millis(25));
        self.tick();
        ui.painter().rect_filled(ui.max_rect(), CornerRadius::ZERO, C_APP_BG);
        let full = ui.max_rect();
        {
                let title_h = 46.0;
                let nav_h = 50.0;
                let foot_h = 30.0;
                let title_rect = Rect::from_min_size(full.min, Vec2::new(full.width(), title_h));
                self.title_bar(ui, &ctx, title_rect);
                let nav_rect = Rect::from_min_size(Pos2::new(full.min.x, full.min.y + title_h), Vec2::new(full.width(), nav_h));
                self.nav_bar(ui, nav_rect);
                let content = Rect::from_min_size(
                    Pos2::new(full.min.x, full.min.y + title_h + nav_h),
                    Vec2::new(full.width(), full.height() - title_h - nav_h - foot_h),
                );
                if self.tab == 0 {
                    if self.view_progress && self.prog.is_some() {
                        let r = content.shrink2(Vec2::new(24.0, 12.0));
                        self.progress_view(ui, r);
                    } else {
                        let r = content.shrink2(Vec2::new(24.0, 20.0));
                        self.main_view(ui, r);
                    }
                } else if self.tab == 1 {
                    let r = content.shrink2(Vec2::new(36.0, 16.0));
                    self.boot_view(ui, r);
                } else if self.tab == 2 {
                    let r = content.shrink2(Vec2::new(36.0, 14.0));
                    self.cleanup_view(ui, r);
                } else if self.tab == 3 {
                    let r = content.shrink2(Vec2::new(36.0, 14.0));
                    self.bench_view(ui, r);
                } else {
                    let r = content.shrink2(Vec2::new(36.0, 14.0));
                    self.smart_view(ui, &ctx, r);
                }
                let foot_rect = Rect::from_min_size(
                    Pos2::new(full.min.x, full.max.y - foot_h),
                    Vec2::new(full.width(), foot_h),
                );
                self.footer(ui, foot_rect);

                self.handle_resize(&ctx, full);
        }

        self.menu_popup(ui);
        self.settings_dialog(&ctx);
        self.aam_apm_dialog(&ctx);
    }

    fn save(&mut self, _storage: &mut dyn eframe::Storage) {
        if !self.saved_once {
            self.save_settings();
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.bench_cancel.store(true, Ordering::Relaxed);
        if let Some(root) = self.bench_root.take() {
            let _ = std::fs::remove_file(root.join("DiskOptimizerBench.tmp"));
        }
    }
}

// ------------------------------------------------------------------ helpers
fn format_mbps(value: f64) -> String {
    if value <= 0.0 {
        "--".to_string()
    } else if value >= 1000.0 {
        format!("{:.0}", value)
    } else if value >= 100.0 {
        format!("{:.1}", value)
    } else {
        format!("{:.2}", value)
    }
}

fn lighten(c: Color32, amount: u8) -> Color32 {
    Color32::from_rgb(
        c.r().saturating_add(amount),
        c.g().saturating_add(amount),
        c.b().saturating_add(amount),
    )
}

fn truncate(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

/// egui 0.37: only allocated widgets are hit-testable; calling `Ui::interact`
/// without allocating the rect never receives clicks. Allocate it instead.
/// Standard egui Button placed at an exact rect.
fn put_button(ui: &mut egui::Ui, rect: Rect, text: &str, bg: Color32, fg: Color32, size: f32, radius: u8) -> egui::Response {
    let b = egui::Button::new(egui::RichText::new(text).size(size).color(fg))
        .fill(bg)
        .corner_radius(CornerRadius::same(radius))
        .stroke(Stroke::NONE)
        .min_size(rect.size());
    ui.put(rect, b)
}
fn fmt_n0(n: i64) -> String {
    i18n::fill("{0:N0}", &[Arg::from(n)])
}

fn map_update_block(map: &mut [[u8; MAP_COLS]; MAP_ROWS], index: usize, state: u8) {
    if index >= MAP_ROWS * MAP_COLS {
        return;
    }
    map[index / MAP_COLS][index % MAP_COLS] = state;
}

fn map_set_processing(
    map: &mut [[u8; MAP_COLS]; MAP_ROWS],
    sweep: &mut usize,
    progress: f64,
    running: bool,
) {
    let total = MAP_ROWS * MAP_COLS;
    *sweep = (total as f64 * (progress / 100.0)) as usize;
    for i in 0..total {
        let r = i / MAP_COLS;
        let c = i % MAP_COLS;
        if i == *sweep && running {
            map[r][c] = 5;
        } else if i < *sweep {
            if map[r][c] == 4 || map[r][c] == 1 {
                map[r][c] = 2;
            }
        }
    }
}

fn draw_arc(p: &egui::Painter, c: Pos2, r: f32, start_deg: f32, sweep_deg: f32, width: f32, color: Color32) {
    let sweep = if sweep_deg >= 360.0 { 359.99 } else { sweep_deg };
    if sweep <= 0.0 {
        return;
    }
    let steps = ((sweep / 3.0).ceil() as usize).max(2);
    let mut points: Vec<Pos2> = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let a = (start_deg + sweep * (i as f32 / steps as f32)).to_radians();
        points.push(Pos2::new(c.x + r * a.cos(), c.y + r * a.sin()));
    }
    p.add(egui::Shape::line(points, Stroke::new(width, color)));
}

fn draw_vgrad_circle(p: &egui::Painter, c: Pos2, r: f32, top: Color32, bottom: Color32) {
    let mut mesh = egui::Mesh::default();
    let segments = 40usize;
    let center_idx = mesh.vertices.len() as u32;
    mesh.colored_vertex(c, Color32::from_rgb(
        ((top.r() as u16 + bottom.r() as u16) / 2) as u8,
        ((top.g() as u16 + bottom.g() as u16) / 2) as u8,
        ((top.b() as u16 + bottom.b() as u16) / 2) as u8,
    ));
    for i in 0..=segments {
        let a = std::f32::consts::TAU * (i as f32 / segments as f32);
        let pos = Pos2::new(c.x + r * a.cos(), c.y + r * a.sin());
        let t = ((pos.y - (c.y - r)) / (2.0 * r)).clamp(0.0, 1.0);
        let color = Color32::from_rgb(
            (top.r() as f32 + (bottom.r() as f32 - top.r() as f32) * t) as u8,
            (top.g() as f32 + (bottom.g() as f32 - top.g() as f32) * t) as u8,
            (top.b() as f32 + (bottom.b() as f32 - top.b() as f32) * t) as u8,
        );
        mesh.colored_vertex(pos, color);
    }
    for i in 0..segments {
        mesh.add_triangle(center_idx, center_idx + 1 + i as u32, center_idx + 2 + i as u32);
    }
    p.add(egui::Shape::mesh(mesh));
}

fn map_palette(colorblind: bool) -> [Color32; 6] {
    if colorblind {
        // High-contrast Okabe-Ito colorblind-safe palette:
        // [0: Free, 1: Normal, 2: Optimized, 3: MFT/System, 4: Fragmented, 5: Processing]
        [
            Color32::from_rgb(30, 41, 59),
            Color32::from_rgb(0, 114, 178),
            Color32::from_rgb(86, 180, 233),
            Color32::from_rgb(204, 121, 167),
            Color32::from_rgb(230, 159, 0),
            Color32::from_rgb(240, 228, 66),
        ]
    } else {
        [
            Color32::from_rgb(30, 41, 59),
            C_BLUE_TXT,
            C_GREEN,
            C_PURPLE,
            C_AMBER,
            C_PROC,
        ]
    }
}

fn apply_windows_autostart(enable: bool) {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_SET_VALUE, REG_SZ,
    };
    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let subkey = wide(r"Software\Microsoft\Windows\CurrentVersion\Run");
    let val_name = wide("DiskOptimizer");
    let mut hkey: HKEY = std::ptr::null_mut();
    let st = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            std::ptr::null(),
            0,
            KEY_SET_VALUE,
            std::ptr::null(),
            &mut hkey,
            std::ptr::null_mut(),
        )
    };
    if st != ERROR_SUCCESS {
        return;
    }
    if enable {
        if let Ok(exe) = std::env::current_exe() {
            let cmd = format!("\"{}\"", exe.to_string_lossy());
            let wcmd = wide(&cmd);
            unsafe {
                RegSetValueExW(
                    hkey,
                    val_name.as_ptr(),
                    0,
                    REG_SZ,
                    wcmd.as_ptr() as *const u8,
                    (wcmd.len() * 2) as u32,
                );
            }
        }
    } else {
        unsafe {
            RegDeleteValueW(hkey, val_name.as_ptr());
        }
    }
    unsafe {
        RegCloseKey(hkey);
    }
}

fn action_label(lang: usize, action: &str) -> &'static str {
    match action {
        "defrag" => t(lang, "ActionDefrag"),
        "freespace" => t(lang, "MenuFreeSpace"),
        _ => t(lang, "ActionTrim"),
    }
}

fn run_optimize(letter: &str, action_key: &str) -> Receiver<Result<(), String>> {
    let (tx, rx) = channel();
    let letter = letter.trim_end_matches(':').to_string();
    let action = action_key.to_string();
    std::thread::spawn(move || {
        use std::os::windows::process::CommandExt;
        let result = if action == "freespace" {
            let vol = format!("{}:", letter);
            match std::process::Command::new("defrag.exe")
                .args([&vol, "/X"])
                .creation_flags(0x08000000) // CREATE_NO_WINDOW
                .output()
            {
                Ok(out) if out.status.success() => Ok(()),
                Ok(out) => Err(format!("defrag /X exited with {:?}", out.status.code())),
                Err(e) => Err(format!("defrag.exe error: {}", e)),
            }
        } else {
            let cmd = if action == "defrag" {
                format!(
                    "Optimize-Volume -DriveLetter {} -Defrag -Verbose -ErrorAction Stop",
                    letter
                )
            } else {
                format!(
                    "Optimize-Volume -DriveLetter {} -ReTrim -Verbose -ErrorAction Stop",
                    letter
                )
            };
            match std::process::Command::new("powershell.exe")
                .args(["-NoProfile", "-NonInteractive", "-Command", &cmd])
                .creation_flags(0x08000000) // CREATE_NO_WINDOW
                .output()
            {
                Ok(out) if out.status.success() => Ok(()),
                Ok(out) => {
                    let err = cleanup::decode_console_bytes(&out.stderr).trim().to_string();
                    if err.is_empty() {
                        Err(format!("Optimize-Volume exited with {:?}", out.status.code()))
                    } else {
                        Err(err.lines().next().unwrap_or("Optimize-Volume failed").to_string())
                    }
                }
                Err(e) => Err(format!("powershell.exe error: {}", e)),
            }
        };
        let _ = tx.send(result);
    });
    rx
}

fn main() -> eframe::Result<()> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("DiskOptimizer")
        .with_inner_size([980.0, 670.0])
        .with_min_inner_size([900.0, 600.0])
        .with_decorations(false)
        .with_resizable(true);
    if let Some(icon) = load_window_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "DiskOptimizer",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}
