// Internationalization tables - faithful port of the C# I18n class.
// All strings and placeholder formats are identical to the original.

pub type Lang = usize;

pub const LANG_NAMES: [&str; 6] = ["Japanese", "English", "ChineseSimp", "ChineseTrad", "French", "Spanish"];
pub const LANG_LABELS: [&str; 6] = ["日本語", "English", "简体中文", "繁體中文", "Français", "Español"];

pub fn lang_index(name: &str) -> Lang {
    LANG_NAMES.iter().position(|n| n.eq_ignore_ascii_case(name)).unwrap_or(0)
}

/// Argument for placeholder substitution.
pub enum Arg {
    S(String),
    F(f64),
    I(i64),
}

impl From<String> for Arg {
    fn from(v: String) -> Self {
        Arg::S(v)
    }
}
impl From<&str> for Arg {
    fn from(v: &str) -> Self {
        Arg::S(v.to_string())
    }
}
impl From<f64> for Arg {
    fn from(v: f64) -> Self {
        Arg::F(v)
    }
}
impl From<i64> for Arg {
    fn from(v: i64) -> Self {
        Arg::I(v)
    }
}
impl From<u64> for Arg {
    fn from(v: u64) -> Self {
        Arg::I(v as i64)
    }
}
impl From<usize> for Arg {
    fn from(v: usize) -> Self {
        Arg::I(v as i64)
    }
}

fn thousands(n: i64) -> String {
    let neg = n < 0;
    let digits = n.abs().to_string();
    let mut out = String::new();
    let len = digits.len();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (len - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    if neg {
        format!("-{}", out)
    } else {
        out
    }
}

/// Substitute C#-style placeholders: {0}, {1}, {2}, {0:F0}, {0:F1}, {0:F2}, {0:N0}, {0:D2}
pub fn fill(tpl: &str, args: &[Arg]) -> String {
    let mut out = String::new();
    let bytes: Vec<char> = tpl.chars().collect();
    let mut i = 0usize;
    while i < bytes.len() {
        let c = bytes[i];
        if c == '{' {
            if let Some(end) = bytes[i + 1..].iter().position(|&x| x == '}') {
                let inner: String = bytes[i + 1..i + 1 + end].iter().collect();
                i = i + end + 2;
                let mut parts = inner.splitn(2, ':');
                let idx_s = parts.next().unwrap_or("");
                let fmt = parts.next().unwrap_or("");
                if let Ok(idx) = idx_s.trim().parse::<usize>() {
                    if let Some(arg) = args.get(idx) {
                        out.push_str(&match (arg, fmt) {
                            (Arg::F(v), "F0") => format!("{:.0}", v),
                            (Arg::F(v), "F1") => format!("{:.1}", v),
                            (Arg::F(v), "F2") => format!("{:.2}", v),
                            (Arg::I(v), "D2") => format!("{:02}", v),
                            (Arg::I(v), "N0") => thousands(*v),
                            (Arg::I(v), _) => v.to_string(),
                            (Arg::F(v), _) => format!("{}", v),
                            (Arg::S(s), _) => s.clone(),
                        });
                        continue;
                    }
                }
                // Unknown placeholder: keep literally
                out.push('{');
                out.push_str(&inner);
                out.push('}');
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    out
}

pub fn t(lang: Lang, key: &'static str) -> &'static str {
    let table = table_for(lang);
    if let Some((_, v)) = table.iter().find(|(k, _)| *k == key) {
        return v;
    }
    if let Some((_, v)) = EN.iter().find(|(k, _)| *k == key) {
        return v;
    }
    key
}

pub fn tf(lang: Lang, key: &'static str, args: &[Arg]) -> String {
    fill(t(lang, key), args)
}

fn table_for(lang: Lang) -> &'static [(&'static str, &'static str)] {
    match lang {
        0 => JA,
        1 => EN,
        2 => CS,
        3 => CT,
        4 => FR,
        _ => ES,
    }
}

const JA: &[(&str, &str)] = &[
    ("AppTitle", "Smart Defrag Clean"),
    ("TabDisk", "📊  ディスク デフラグ"),
    ("TabBoot", "⏱  ブートタイム デフラグ"),
    ("Ready", "準備完了"),
    ("SmartOpt", "スマート最適化 ▶"),
    ("TrimBtn", "トリミング ▶"),
    ("SelectDrive", "ドライブを選択してください"),
    ("FreeCapFormat", "空き容量: {0:F2} GB/{1:F2} {2}"),
    ("ActionTrim", "トリミング"),
    ("ActionDefrag", "デフラグ"),
    ("MenuTrim", "トリミング (SSD高速化)"),
    ("MenuDefragOpt", "デフラグ＆最適化"),
    ("MenuFreeSpace", "空き領域の最適化"),
    ("MapColor", "マッピング カラー: "),
    ("LegendFree", "空き"),
    ("LegendFrag", "断片化"),
    ("LegendMft", "MFT/システム"),
    ("LegendOpt", "最適化済"),
    ("LegendNorm", "通常データ"),
    ("LegendProc", "処理中"),
    ("BarrierFree", "ディスクマップの色調をバリアフリー設定にする"),
    ("MapTab", "☷ マップ"),
    ("DetailTab", "☰ 詳細"),
    ("TimeLeft", "予想残り時間: {0:D2}:{1:D2}:{2:D2}"),
    ("TotalProg", "全体の進行状況  {0:F0}%"),
    ("BtnPause", "一時停止"),
    ("BtnResume", "再開"),
    ("BtnStop", "停止"),
    ("BtnMoreScan", "もっとスキャン"),
    ("BtnDone", "完了"),
    ("PerfImproved", "{0} 個のパフォーマンスが向上"),
    ("ViewReport", "レポートを表示 〉"),
    ("StateScanning", "状態 ({0}): ディスクおよびファイル分析中..."),
    ("StateMftScan", "状態 ({0}): MFT & クラスター分析中 ({1:F0}%)"),
    ("StateFreeScan", "状態 ({0}): 空き領域解析中 ({1:F0}%)"),
    ("StateExecuting", "状態 ({0}): {1}を実行中..."),
    ("StateExecutingPct", "状態 ({0}): {1} ({2:F0}%)"),
    ("StateDone", "状態 ({0}): {1}が完了"),
    ("SubDone", "パフォーマンス向上のため、{0} を{1}しました。"),
    ("BootSub", "システムの起動前にシステム ファイルをデフラグすることでシステムのパフォーマンスを最大化します。"),
    ("BootTitle", "ブートタイム デフラグ"),
    ("BootEnabled", "有効"),
    ("BootDisabled", "無効"),
    ("SettingsLink", "設定 〉"),
    ("BootPagefile", "ページ ファイルと休止状態ファイルのデフラグ"),
    ("BootMft", "MFT のデフラグ"),
    ("BootSystem", "システム ファイルのデフラグ"),
    ("BootRegistry", "レジストリ ファイルのデフラグ"),
    ("BootSpecified", "指定したファイルのデフラグ"),
    ("BootHistory", "ブートタイム デフラグの履歴"),
    ("ColData", "データ"),
    ("ColSize", "総サイズ"),
    ("ColFrag", "断片"),
    ("ColOp", "操作"),
    ("HistOptimized", "最適化完了"),
    ("HistFragZero", "0 断片 (最適)"),
    ("SettingsTitle", "設定"),
    ("CatGeneral", "基本設定"),
    ("CatDisk", "ディスク デフラグ"),
    ("CatBoot", "ブートタイム デフラグ"),
    ("LblLanguage", "言語 (Language):"),
    ("ChkAutoStart", "Windows 起動時に自動実行する"),
    ("ChkMinTray", "ウィンドウを閉じたときにタスクトレイに最小化する"),
    ("BtnApply", "適用"),
    ("BtnOk", "OK"),
    ("BtnCancel", "キャンセル"),
    ("MenuSettings", "設定"),
    ("MenuExit", "終了"),
    ("ColDetailName", "ファイル / エクステント名"),
    ("ColDetailPath", "パス"),
    ("ColDetailSize", "サイズ"),
    ("ColDetailFrag", "断片数"),
    ("ColDetailLcn", "開始LCN"),
    ("ColDetailClusters", "クラスタ長"),
    ("ColDetailStatus", "状態"),
    ("StatTotalClusters", "総クラスタ: {0:N0}"),
    ("StatClusterSize", "クラスタサイズ: {0} KB"),
    ("StatFragFiles", "断片化: {0} ファイル ({1} 断片)"),
    ("StatMftZone", "MFT/システム: {0}"),
    ("StatFreeClusters", "空きクラスタ: {0:N0} ({1:F1}%)"),
    ("StatusFragmented", "断片化"),
    ("StatusOptimized", "最適化済"),
    ("StatusSystem", "MFT/システム"),
    ("StatusProcessing", "処理中"),
];

const EN: &[(&str, &str)] = &[
    ("AppTitle", "Smart Defrag Clean"),
    ("TabDisk", "📊  Disk Defrag"),
    ("TabBoot", "⏱  Boot Time Defrag"),
    ("Ready", "Ready"),
    ("SmartOpt", "Smart Optimize ▶"),
    ("TrimBtn", "Trim ▶"),
    ("SelectDrive", "Please select a drive"),
    ("FreeCapFormat", "Free: {0:F2} GB/{1:F2} {2}"),
    ("ActionTrim", "Trim"),
    ("ActionDefrag", "Defrag"),
    ("MenuTrim", "Trim (SSD Acceleration)"),
    ("MenuDefragOpt", "Defrag & Optimize"),
    ("MenuFreeSpace", "Free Space Defrag"),
    ("MapColor", "Map Colors: "),
    ("LegendFree", "Free"),
    ("LegendFrag", "Fragmented"),
    ("LegendMft", "MFT/System"),
    ("LegendOpt", "Optimized"),
    ("LegendNorm", "Normal Data"),
    ("LegendProc", "Processing"),
    ("BarrierFree", "Accessibility high-contrast disk map"),
    ("MapTab", "☷ Map"),
    ("DetailTab", "☰ Details"),
    ("TimeLeft", "Time Remaining: {0:D2}:{1:D2}:{2:D2}"),
    ("TotalProg", "Total Progress  {0:F0}%"),
    ("BtnPause", "Pause"),
    ("BtnResume", "Resume"),
    ("BtnStop", "Stop"),
    ("BtnMoreScan", "More Scan"),
    ("BtnDone", "Done"),
    ("PerfImproved", "{0} performance items improved"),
    ("ViewReport", "View Report 〉"),
    ("StateScanning", "Status ({0}): Analyzing disk and files..."),
    ("StateMftScan", "Status ({0}): Analyzing MFT & clusters ({1:F0}%)"),
    ("StateFreeScan", "Status ({0}): Analyzing free space ({1:F0}%)"),
    ("StateExecuting", "Status ({0}): Running {1}..."),
    ("StateExecutingPct", "Status ({0}): {1} ({2:F0}%)"),
    ("StateDone", "Status ({0}): {1} completed"),
    ("SubDone", "Trimmed/Optimized {0} for maximum performance."),
    ("BootSub", "Defragment system files before system startup to maximize system performance."),
    ("BootTitle", "Boot Time Defrag"),
    ("BootEnabled", "On"),
    ("BootDisabled", "Off"),
    ("SettingsLink", "Settings 〉"),
    ("BootPagefile", "Defragment Pagefile and Hibernation files"),
    ("BootMft", "Defragment MFT"),
    ("BootSystem", "Defragment System Files"),
    ("BootRegistry", "Defragment Registry Files"),
    ("BootSpecified", "Defragment Specified Files"),
    ("BootHistory", "Boot Time Defrag History"),
    ("ColData", "Data"),
    ("ColSize", "Total Size"),
    ("ColFrag", "Fragments"),
    ("ColOp", "Action"),
    ("HistOptimized", "Optimized"),
    ("HistFragZero", "0 Fragments (Best)"),
    ("SettingsTitle", "Settings"),
    ("CatGeneral", "General Settings"),
    ("CatDisk", "Disk Defrag"),
    ("CatBoot", "Boot Time Defrag"),
    ("LblLanguage", "Language:"),
    ("ChkAutoStart", "Run automatically at Windows startup"),
    ("ChkMinTray", "Minimize to system tray when closed"),
    ("BtnApply", "Apply"),
    ("BtnOk", "OK"),
    ("BtnCancel", "Cancel"),
    ("MenuSettings", "Settings"),
    ("MenuExit", "Exit"),
    ("ColDetailName", "File / Extent Name"),
    ("ColDetailPath", "Path"),
    ("ColDetailSize", "Size"),
    ("ColDetailFrag", "Fragments"),
    ("ColDetailLcn", "Start LCN"),
    ("ColDetailClusters", "Clusters"),
    ("ColDetailStatus", "Status"),
    ("StatTotalClusters", "Total Clusters: {0:N0}"),
    ("StatClusterSize", "Cluster Size: {0} KB"),
    ("StatFragFiles", "Fragmented: {0} files ({1} frags)"),
    ("StatMftZone", "MFT/System: {0}"),
    ("StatFreeClusters", "Free Clusters: {0:N0} ({1:F1}%)"),
    ("StatusFragmented", "Fragmented"),
    ("StatusOptimized", "Optimized"),
    ("StatusSystem", "MFT/System"),
    ("StatusProcessing", "Processing"),
];

const CS: &[(&str, &str)] = &[
    ("AppTitle", "Smart Defrag Clean"),
    ("TabDisk", "📊  磁盘碎片整理"),
    ("TabBoot", "⏱  开机碎片整理"),
    ("Ready", "就绪"),
    ("SmartOpt", "智能优化 ▶"),
    ("TrimBtn", "Trim ▶"),
    ("SelectDrive", "请选择驱动器"),
    ("FreeCapFormat", "可用空间: {0:F2} GB/{1:F2} {2}"),
    ("ActionTrim", "Trim"),
    ("ActionDefrag", "整理"),
    ("MenuTrim", "Trim (SSD 加速)"),
    ("MenuDefragOpt", "整理并优化"),
    ("MenuFreeSpace", "整理可用空间"),
    ("MapColor", "映射颜色: "),
    ("LegendFree", "可用"),
    ("LegendFrag", "碎片"),
    ("LegendMft", "MFT/系统"),
    ("LegendOpt", "已优化"),
    ("LegendNorm", "正常数据"),
    ("LegendProc", "处理中"),
    ("BarrierFree", "无障碍高对比度磁盘映射"),
    ("MapTab", "☷ 映射"),
    ("DetailTab", "☰ 详细"),
    ("TimeLeft", "预计剩余时间: {0:D2}:{1:D2}:{2:D2}"),
    ("TotalProg", "总进度  {0:F0}%"),
    ("BtnPause", "暂停"),
    ("BtnResume", "继续"),
    ("BtnStop", "停止"),
    ("BtnMoreScan", "更多扫描"),
    ("BtnDone", "完成"),
    ("PerfImproved", "{0} 项性能已提升"),
    ("ViewReport", "查看报告 〉"),
    ("StateScanning", "状态 ({0}): 正在分析磁盘及文件..."),
    ("StateMftScan", "状态 ({0}): MFT 与簇分析中 ({1:F0}%)"),
    ("StateFreeScan", "状态 ({0}): 可用空间分析中 ({1:F0}%)"),
    ("StateExecuting", "状态 ({0}): 正在执行 {1}..."),
    ("StateExecutingPct", "状态 ({0}): {1} ({2:F0}%)"),
    ("StateDone", "状态 ({0}): {1}已完成"),
    ("SubDone", "已优化 {0} 以提升性能。"),
    ("BootSub", "在系统启动前对系统文件进行碎片整理，最大化系统性能。"),
    ("BootTitle", "开机碎片整理"),
    ("BootEnabled", "开启"),
    ("BootDisabled", "关闭"),
    ("SettingsLink", "设置 〉"),
    ("BootPagefile", "整理分页文件和休眠文件"),
    ("BootMft", "整理 MFT"),
    ("BootSystem", "整理系统文件"),
    ("BootRegistry", "整理注册表文件"),
    ("BootSpecified", "整理指定文件"),
    ("BootHistory", "开机碎片整理历史"),
    ("ColData", "数据"),
    ("ColSize", "总大小"),
    ("ColFrag", "碎片"),
    ("ColOp", "操作"),
    ("HistOptimized", "已完成"),
    ("HistFragZero", "0 碎片 (最佳)"),
    ("SettingsTitle", "设置"),
    ("CatGeneral", "常规设置"),
    ("CatDisk", "磁盘碎片整理"),
    ("CatBoot", "开机碎片整理"),
    ("LblLanguage", "语言 (Language):"),
    ("ChkAutoStart", "随 Windows 启动自动运行"),
    ("ChkMinTray", "关闭窗口时最小化到系统托盘"),
    ("BtnApply", "应用"),
    ("BtnOk", "确定"),
    ("BtnCancel", "取消"),
    ("MenuSettings", "设置"),
    ("MenuExit", "退出"),
    ("ColDetailName", "文件 / 区块名称"),
    ("ColDetailPath", "路径"),
    ("ColDetailSize", "大小"),
    ("ColDetailFrag", "碎片数"),
    ("ColDetailLcn", "起始LCN"),
    ("ColDetailClusters", "簇数"),
    ("ColDetailStatus", "状态"),
    ("StatTotalClusters", "总簇数: {0:N0}"),
    ("StatClusterSize", "簇大小: {0} KB"),
    ("StatFragFiles", "碎片: {0} 个文件 ({1} 碎片)"),
    ("StatMftZone", "MFT/系统: {0}"),
    ("StatFreeClusters", "可用簇: {0:N0} ({1:F1}%)"),
    ("StatusFragmented", "碎片"),
    ("StatusOptimized", "已优化"),
    ("StatusSystem", "MFT/系统"),
    ("StatusProcessing", "处理中"),
];

const CT: &[(&str, &str)] = &[
    ("AppTitle", "Smart Defrag Clean"),
    ("TabDisk", "📊  磁碟重組"),
    ("TabBoot", "⏱  開機磁碟重組"),
    ("Ready", "就緒"),
    ("SmartOpt", "智慧最佳化 ▶"),
    ("TrimBtn", "Trim ▶"),
    ("SelectDrive", "請選擇磁碟區"),
    ("FreeCapFormat", "可用空間: {0:F2} GB/{1:F2} {2}"),
    ("ActionTrim", "Trim"),
    ("ActionDefrag", "重組"),
    ("MenuTrim", "Trim (SSD 加速)"),
    ("MenuDefragOpt", "重組並最佳化"),
    ("MenuFreeSpace", "重組可用空間"),
    ("MapColor", "映射顏色: "),
    ("LegendFree", "可用"),
    ("LegendFrag", "分散"),
    ("LegendMft", "MFT/系統"),
    ("LegendOpt", "已最佳化"),
    ("LegendNorm", "一般資料"),
    ("LegendProc", "處理中"),
    ("BarrierFree", "無障礙高對比度磁碟映射"),
    ("MapTab", "☷ 映射"),
    ("DetailTab", "☰ 詳細"),
    ("TimeLeft", "預估剩餘時間: {0:D2}:{1:D2}:{2:D2}"),
    ("TotalProg", "整體進度  {0:F0}%"),
    ("BtnPause", "暫停"),
    ("BtnResume", "繼續"),
    ("BtnStop", "停止"),
    ("BtnMoreScan", "更多掃描"),
    ("BtnDone", "完成"),
    ("PerfImproved", "{0} 項效能已提升"),
    ("ViewReport", "檢視報告 〉"),
    ("StateScanning", "狀態 ({0}): 正在分析磁碟及檔案..."),
    ("StateMftScan", "狀態 ({0}): MFT 與叢集分析中 ({1:F0}%)"),
    ("StateFreeScan", "狀態 ({0}): 可用空間分析中 ({1:F0}%)"),
    ("StateExecuting", "狀態 ({0}): 正在執行 {1}..."),
    ("StateExecutingPct", "狀態 ({0}): {1} ({2:F0}%)"),
    ("StateDone", "狀態 ({0}): {1}已完成"),
    ("SubDone", "已最佳化 {0} 以提升效能。"),
    ("BootSub", "在系統啟動前重組系統檔案以獲得最高系統效能。"),
    ("BootTitle", "開機磁碟重組"),
    ("BootEnabled", "開啟"),
    ("BootDisabled", "關閉"),
    ("SettingsLink", "設定 〉"),
    ("BootPagefile", "重組分頁檔案與休眠檔案"),
    ("BootMft", "重組 MFT"),
    ("BootSystem", "重組系統檔案"),
    ("BootRegistry", "重組登錄檔檔案"),
    ("BootSpecified", "重組指定的檔案"),
    ("BootHistory", "開機磁碟重組歷史記錄"),
    ("ColData", "資料"),
    ("ColSize", "總大小"),
    ("ColFrag", "分散"),
    ("ColOp", "操作"),
    ("HistOptimized", "最佳化完成"),
    ("HistFragZero", "0 分散 (最佳)"),
    ("SettingsTitle", "設定"),
    ("CatGeneral", "一般設定"),
    ("CatDisk", "磁碟重組"),
    ("CatBoot", "開機磁碟重組"),
    ("LblLanguage", "語言 (Language):"),
    ("ChkAutoStart", "隨 Windows 啟動自動執行"),
    ("ChkMinTray", "關閉視窗時最小化至系統匣"),
    ("BtnApply", "套用"),
    ("BtnOk", "確定"),
    ("BtnCancel", "取消"),
    ("MenuSettings", "設定"),
    ("MenuExit", "結束"),
    ("ColDetailName", "檔案 / 區塊名稱"),
    ("ColDetailPath", "路徑"),
    ("ColDetailSize", "大小"),
    ("ColDetailFrag", "碎片數"),
    ("ColDetailLcn", "起始LCN"),
    ("ColDetailClusters", "簇數"),
    ("ColDetailStatus", "狀態"),
    ("StatTotalClusters", "總簇數: {0:N0}"),
    ("StatClusterSize", "簇大小: {0} KB"),
    ("StatFragFiles", "碎片: {0} 個檔案 ({1} 碎片)"),
    ("StatMftZone", "MFT/系統: {0}"),
    ("StatFreeClusters", "可用簇: {0:N0} ({1:F1}%)"),
    ("StatusFragmented", "碎片"),
    ("StatusOptimized", "已最佳化"),
    ("StatusSystem", "MFT/系統"),
    ("StatusProcessing", "處理中"),
];

const FR: &[(&str, &str)] = &[
    ("AppTitle", "Smart Defrag Clean"),
    ("TabDisk", "📊  Défragmentation"),
    ("TabBoot", "⏱  Défrag au Démarrage"),
    ("Ready", "Prêt"),
    ("SmartOpt", "Optimisation Intelligente ▶"),
    ("TrimBtn", "Trim ▶"),
    ("SelectDrive", "Veuillez sélectionner un lecteur"),
    ("FreeCapFormat", "Espace libre: {0:F2} Go/{1:F2} {2}"),
    ("ActionTrim", "Trim"),
    ("ActionDefrag", "Défragmenter"),
    ("MenuTrim", "Trim (Optimisation SSD)"),
    ("MenuDefragOpt", "Défragmenter et optimiser"),
    ("MenuFreeSpace", "Optimiser l'espace libre"),
    ("MapColor", "Couleurs de la carte: "),
    ("LegendFree", "Libre"),
    ("LegendFrag", "Fragmenté"),
    ("LegendMft", "MFT/Système"),
    ("LegendOpt", "Optimisé"),
    ("LegendNorm", "Données normales"),
    ("LegendProc", "En cours"),
    ("BarrierFree", "Carte de disque accessible"),
    ("MapTab", "☷ Carte"),
    ("DetailTab", "☰ Détails"),
    ("TimeLeft", "Temps restant estimé: {0:D2}:{1:D2}:{2:D2}"),
    ("TotalProg", "Progression totale  {0:F0}%"),
    ("BtnPause", "Pause"),
    ("BtnResume", "Reprendre"),
    ("BtnStop", "Arrêter"),
    ("BtnMoreScan", "Scanner encore"),
    ("BtnDone", "Terminé"),
    ("PerfImproved", "{0} éléments de performance améliorés"),
    ("ViewReport", "Afficher le rapport 〉"),
    ("StateScanning", "État ({0}): Analyse des disques et fichiers..."),
    ("StateMftScan", "État ({0}): Analyse MFT & clusters ({1:F0}%)"),
    ("StateFreeScan", "État ({0}): Analyse de l'espace libre ({1:F0}%)"),
    ("StateExecuting", "État ({0}): Exécution de {1}..."),
    ("StateExecutingPct", "État ({0}): {1} ({2:F0}%)"),
    ("StateDone", "État ({0}): {1} terminé"),
    ("SubDone", "Optimisation de {0} terminée pour de meilleures performances."),
    ("BootSub", "Défragmentez les fichiers système avant le démarrage pour maximiser les performances."),
    ("BootTitle", "Défrag au Démarrage"),
    ("BootEnabled", "Activé"),
    ("BootDisabled", "Désactivé"),
    ("SettingsLink", "Paramètres 〉"),
    ("BootPagefile", "Défragmenter le fichier d'échange et de veille"),
    ("BootMft", "Défragmenter MFT"),
    ("BootSystem", "Défragmenter les fichiers système"),
    ("BootRegistry", "Défragmenter le Registre"),
    ("BootSpecified", "Défragmenter les fichiers spécifiés"),
    ("BootHistory", "Historique de défragmentation"),
    ("ColData", "Données"),
    ("ColSize", "Taille totale"),
    ("ColFrag", "Fragments"),
    ("ColOp", "Action"),
    ("HistOptimized", "Optimisé"),
    ("HistFragZero", "0 Fragment (Optimal)"),
    ("SettingsTitle", "Paramètres"),
    ("CatGeneral", "Paramètres généraux"),
    ("CatDisk", "Défragmentation de disque"),
    ("CatBoot", "Défrag au Démarrage"),
    ("LblLanguage", "Langue (Language):"),
    ("ChkAutoStart", "Lancer au démarrage de Windows"),
    ("ChkMinTray", "Réduire dans la barre d'état à la fermeture"),
    ("BtnApply", "Appliquer"),
    ("BtnOk", "OK"),
    ("BtnCancel", "Annuler"),
    ("MenuSettings", "Paramètres"),
    ("MenuExit", "Quitter"),
    ("ColDetailName", "Nom de fichier / Extent"),
    ("ColDetailPath", "Chemin"),
    ("ColDetailSize", "Taille"),
    ("ColDetailFrag", "Fragments"),
    ("ColDetailLcn", "LCN début"),
    ("ColDetailClusters", "Clusters"),
    ("ColDetailStatus", "État"),
    ("StatTotalClusters", "Clusters totaux: {0:N0}"),
    ("StatClusterSize", "Taille cluster: {0} Ko"),
    ("StatFragFiles", "Fragmentés: {0} fichiers ({1} frags)"),
    ("StatMftZone", "MFT/Système: {0}"),
    ("StatFreeClusters", "Clusters libres: {0:N0} ({1:F1}%)"),
    ("StatusFragmented", "Fragmenté"),
    ("StatusOptimized", "Optimisé"),
    ("StatusSystem", "MFT/Système"),
    ("StatusProcessing", "En cours"),
];

const ES: &[(&str, &str)] = &[
    ("AppTitle", "Smart Defrag Clean"),
    ("TabDisk", "📊  Desfragmentar"),
    ("TabBoot", "⏱  Desfragmentar al Iniciar"),
    ("Ready", "Listo"),
    ("SmartOpt", "Optimización Inteligente ▶"),
    ("TrimBtn", "Trim ▶"),
    ("SelectDrive", "Por favor seleccione una unidad"),
    ("FreeCapFormat", "Espacio libre: {0:F2} GB/{1:F2} {2}"),
    ("ActionTrim", "Trim"),
    ("ActionDefrag", "Desfragmentar"),
    ("MenuTrim", "Trim (Optimizar SSD)"),
    ("MenuDefragOpt", "Desfragmentar y optimizar"),
    ("MenuFreeSpace", "Optimizar espacio libre"),
    ("MapColor", "Colores de mapa: "),
    ("LegendFree", "Libre"),
    ("LegendFrag", "Fragmentado"),
    ("LegendMft", "MFT/Sistema"),
    ("LegendOpt", "Optimizado"),
    ("LegendNorm", "Datos normales"),
    ("LegendProc", "Procesando"),
    ("BarrierFree", "Mapa de disco de alto contraste"),
    ("MapTab", "☷ Mapa"),
    ("DetailTab", "☰ Detalles"),
    ("TimeLeft", "Tiempo restante estimado: {0:D2}:{1:D2}:{2:D2}"),
    ("TotalProg", "Progreso total  {0:F0}%"),
    ("BtnPause", "Pausar"),
    ("BtnResume", "Reanudar"),
    ("BtnStop", "Detener"),
    ("BtnMoreScan", "Más escaneos"),
    ("BtnDone", "Completado"),
    ("PerfImproved", "{0} elementos de rendimiento mejorados"),
    ("ViewReport", "Ver informe 〉"),
    ("StateScanning", "Estado ({0}): Analizando disco y archivos..."),
    ("StateMftScan", "Estado ({0}): Analizando MFT y clústeres ({1:F0}%)"),
    ("StateFreeScan", "Estado ({0}): Analizando espacio libre ({1:F0}%)"),
    ("StateExecuting", "Estado ({0}): Ejecutando {1}..."),
    ("StateExecutingPct", "Estado ({0}): {1} ({2:F0}%)"),
    ("StateDone", "Estado ({0}): {1} completado"),
    ("SubDone", "Se optimizó {0} para un rendimiento superior."),
    ("BootSub", "Desfragmente los archivos del sistema antes del inicio para maximizar el rendimiento."),
    ("BootTitle", "Desfragmentar al Iniciar"),
    ("BootEnabled", "Activado"),
    ("BootDisabled", "Desactivado"),
    ("SettingsLink", "Ajustes 〉"),
    ("BootPagefile", "Desfragmentar archivo de paginación e hibernación"),
    ("BootMft", "Desfragmentar MFT"),
    ("BootSystem", "Desfragmentar archivos del sistema"),
    ("BootRegistry", "Desfragmentar archivos de registro"),
    ("BootSpecified", "Desfragmentar archivos especificados"),
    ("BootHistory", "Historial de desfragmentación al iniciar"),
    ("ColData", "Datos"),
    ("ColSize", "Tamaño total"),
    ("ColFrag", "Fragmentos"),
    ("ColOp", "Operación"),
    ("HistOptimized", "Optimizado"),
    ("HistFragZero", "0 Fragmentos (Óptimo)"),
    ("SettingsTitle", "Ajustes"),
    ("CatGeneral", "Ajustes Generales"),
    ("CatDisk", "Desfragmentar Disco"),
    ("CatBoot", "Desfragmentar al Iniciar"),
    ("LblLanguage", "Idioma (Language):"),
    ("ChkAutoStart", "Iniciar automáticamente con Windows"),
    ("ChkMinTray", "Minimizar en la bandeja del sistema al cerrar"),
    ("BtnApply", "Aplicar"),
    ("BtnOk", "Aceptar"),
    ("BtnCancel", "Cancelar"),
    ("MenuSettings", "Ajustes"),
    ("MenuExit", "Salir"),
    ("ColDetailName", "Nombre de archivo / Extensión"),
    ("ColDetailPath", "Ruta"),
    ("ColDetailSize", "Tamaño"),
    ("ColDetailFrag", "Fragmentos"),
    ("ColDetailLcn", "LCN inicial"),
    ("ColDetailClusters", "Clústeres"),
    ("ColDetailStatus", "Estado"),
    ("StatTotalClusters", "Clústeres totales: {0:N0}"),
    ("StatClusterSize", "Tamaño clúster: {0} KB"),
    ("StatFragFiles", "Fragmentados: {0} archivos ({1} frags)"),
    ("StatMftZone", "MFT/Sistema: {0}"),
    ("StatFreeClusters", "Clústeres libres: {0:N0} ({1:F1}%)"),
    ("StatusFragmented", "Fragmentado"),
    ("StatusOptimized", "Optimizado"),
    ("StatusSystem", "MFT/Sistema"),
    ("StatusProcessing", "Procesando"),
];
