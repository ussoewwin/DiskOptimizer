// Native Win32 system tray icon (Shell_NotifyIconW) for minimize-to-tray support.
#![allow(non_snake_case)]

use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_ERROR, NIIF_WARNING,
    NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    DispatchMessageW, FindWindowW, GetCursorPos, GetMessageW, LoadIconW, PostMessageW,
    PostQuitMessage, RegisterClassW, SetForegroundWindow, ShowWindow, TrackPopupMenu,
    TranslateMessage, HWND_MESSAGE, IDI_APPLICATION, MF_STRING, MSG, SW_RESTORE, SW_SHOW,
    TPM_BOTTOMALIGN, TPM_LEFTALIGN, WM_APP, WM_CLOSE, WM_COMMAND, WM_DESTROY, WM_LBUTTONDBLCLK,
    WM_LBUTTONUP, WM_RBUTTONUP, WNDCLASSW,
};

const WM_TRAY_CALLBACK: u32 = WM_APP + 1;
const ID_TRAY_SHOW: usize = 1001;
const ID_TRAY_EXIT: usize = 1002;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    Restore,
    Exit,
}

static TRAY_TX: OnceLock<std::sync::Mutex<Option<Sender<TrayCommand>>>> = OnceLock::new();

pub struct TrayController {
    hwnd: isize,
    pub rx: Receiver<TrayCommand>,
}

impl TrayController {
    pub fn spawn() -> Option<Self> {
        let (tx, rx) = channel::<TrayCommand>();
        let (hwnd_tx, hwnd_rx) = channel::<isize>();

        {
            let lock = TRAY_TX.get_or_init(|| std::sync::Mutex::new(None));
            if let Ok(mut guard) = lock.lock() {
                *guard = Some(tx);
            }
        }

        std::thread::spawn(move || unsafe {
            let hinst = GetModuleHandleW(std::ptr::null());
            let class_name = wide("DiskOptimizerTrayClass");

            let wc = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(tray_wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinst,
                hIcon: std::ptr::null_mut(),
                hCursor: std::ptr::null_mut(),
                hbrBackground: std::ptr::null_mut(),
                lpszMenuName: std::ptr::null(),
                lpszClassName: class_name.as_ptr(),
            };
            RegisterClassW(&wc);

            let hwnd = CreateWindowExW(
                0,
                class_name.as_ptr(),
                class_name.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                std::ptr::null_mut(),
                hinst,
                std::ptr::null(),
            );
            if hwnd.is_null() {
                let _ = hwnd_tx.send(0);
                return;
            }

            // Load embedded executable icon (resource ID 1 from winresource), fallback to default app icon
            let mut hicon = LoadIconW(hinst, 1usize as *const u16);
            if hicon.is_null() {
                hicon = LoadIconW(std::ptr::null_mut(), IDI_APPLICATION);
            }

            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = hwnd;
            nid.uID = 1;
            nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
            nid.uCallbackMessage = WM_TRAY_CALLBACK;
            nid.hIcon = hicon;
            let tip = wide("DiskOptimizer");
            for (dst, &src) in nid.szTip.iter_mut().zip(tip.iter()) {
                *dst = src;
            }

            Shell_NotifyIconW(NIM_ADD, &nid);
            let _ = hwnd_tx.send(hwnd as isize);

            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            Shell_NotifyIconW(NIM_DELETE, &nid);
        });

        let hwnd = hwnd_rx.recv().ok()?;
        if hwnd == 0 {
            None
        } else {
            Some(Self { hwnd, rx })
        }
    }

    pub fn close(&mut self) {
        if self.hwnd != 0 {
            unsafe {
                PostMessageW(self.hwnd as HWND, WM_CLOSE, 0, 0);
            }
            self.hwnd = 0;
        }
    }
}

impl Drop for TrayController {
    fn drop(&mut self) {
        self.close();
    }
}

unsafe extern "system" fn tray_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TRAY_CALLBACK => {
            let ev = (lparam & 0xFFFF) as u32;
            if ev == WM_LBUTTONUP || ev == WM_LBUTTONDBLCLK {
                wake_main_window();
                send_cmd(TrayCommand::Restore);
                return 0;
            }
            if ev == WM_RBUTTONUP {
                let menu = CreatePopupMenu();
                if !menu.is_null() {
                    let show_txt = wide("DiskOptimizer");
                    let exit_txt = wide("Exit");
                    AppendMenuW(menu, MF_STRING, ID_TRAY_SHOW, show_txt.as_ptr());
                    AppendMenuW(menu, MF_STRING, ID_TRAY_EXIT, exit_txt.as_ptr());
                    let mut pt = POINT { x: 0, y: 0 };
                    GetCursorPos(&mut pt);
                    SetForegroundWindow(hwnd);
                    TrackPopupMenu(
                        menu,
                        TPM_LEFTALIGN | TPM_BOTTOMALIGN,
                        pt.x,
                        pt.y,
                        0,
                        hwnd,
                        std::ptr::null(),
                    );
                    DestroyMenu(menu);
                }
                return 0;
            }
        }
        WM_COMMAND => {
            let id = wparam & 0xFFFF;
            if id == ID_TRAY_SHOW {
                wake_main_window();
                send_cmd(TrayCommand::Restore);
                return 0;
            }
            if id == ID_TRAY_EXIT {
                wake_main_window();
                send_cmd(TrayCommand::Exit);
                return 0;
            }
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            return 0;
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn send_cmd(cmd: TrayCommand) {
    if let Some(lock) = TRAY_TX.get() {
        if let Ok(guard) = lock.lock() {
            if let Some(tx) = guard.as_ref() {
                let _ = tx.send(cmd);
            }
        }
    }
}

/// Immediately bring the hidden DiskOptimizer viewport back so eframe resumes repainting.
fn wake_main_window() {
    let title = wide("DiskOptimizer");
    unsafe {
        let main_hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
        if !main_hwnd.is_null() {
            ShowWindow(main_hwnd, SW_SHOW);
            ShowWindow(main_hwnd, SW_RESTORE);
            SetForegroundWindow(main_hwnd);
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Show a native Windows notification-area warning/error balloon on a short-lived background thread.
pub fn show_alert_balloon(title: &str, body: &str, is_error: bool) {
    let title_owned = title.to_string();
    let body_owned = body.to_string();
    std::thread::spawn(move || unsafe {
        let hinst = GetModuleHandleW(std::ptr::null());
        let class_name = wide("DiskOptimizerAlertClass");
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(DefWindowProcW),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class_name.as_ptr(),
        };
        RegisterClassW(&wc);

        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            class_name.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            std::ptr::null_mut(),
            hinst,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            return;
        }

        let mut hicon = LoadIconW(hinst, 1usize as *const u16);
        if hicon.is_null() {
            hicon = LoadIconW(std::ptr::null_mut(), IDI_APPLICATION);
        }

        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = 2;
        nid.uFlags = NIF_ICON | NIF_TIP | NIF_INFO;
        nid.hIcon = hicon;
        nid.dwInfoFlags = if is_error { NIIF_ERROR } else { NIIF_WARNING };

        let tip = wide("DiskOptimizer");
        for (dst, &src) in nid.szTip.iter_mut().zip(tip.iter()) {
            *dst = src;
        }
        let wt = wide(&title_owned);
        for (dst, &src) in nid.szInfoTitle.iter_mut().zip(wt.iter()) {
            *dst = src;
        }
        let wb = wide(&body_owned);
        for (dst, &src) in nid.szInfo.iter_mut().zip(wb.iter()) {
            *dst = src;
        }

        Shell_NotifyIconW(NIM_ADD, &nid);
        std::thread::sleep(std::time::Duration::from_secs(8));
        Shell_NotifyIconW(NIM_DELETE, &nid);
        DestroyWindow(hwnd);
    });
}
