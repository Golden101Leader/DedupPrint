use std::process::Command;

/// Opens the local authenticated control panel in Edge/Chrome App Mode (native window look, crisp Arabic RTL).
pub fn open_panel(port: u16) {
    let url = format!("http://127.0.0.1:{}/", port);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let candidates = [
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
            r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
            r"C:\Program Files\Google\Chrome\Application\chrome.exe",
            r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
        ];
        for exe in candidates {
            if std::path::Path::new(exe).exists() {
                if Command::new(exe)
                    .args([&format!("--app={}", url), "--window-size=940,720"])
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn()
                    .is_ok()
                {
                    return;
                }
            }
        }
        let _ = Command::new("explorer.exe").arg(&url).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg(&url).spawn();
    }
    #[cfg(target_os = "linux")]
    {
        let _ = Command::new("xdg-open").arg(&url).spawn();
    }
}

pub fn notify(title: &str, msg: &str) {
    if !crate::settings::get().toasts {
        return;
    }
    #[cfg(windows)]
    win_tray::show_balloon(title, msg);
    #[cfg(target_os = "macos")]
    {
        let esc_t = title.replace('"', "'");
        let esc_m = msg.replace('"', "'");
        let script = format!("display notification \"{}\" with title \"{}\"", esc_m, esc_t);
        let _ = Command::new("osascript").args(["-e", &script]).spawn();
    }
    #[cfg(target_os = "linux")]
    {
        let _ = Command::new("notify-send").args([title, msg]).spawn();
    }
}

#[cfg(windows)]
pub mod win_tray {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;
    use std::sync::atomic::{AtomicIsize, AtomicU16, Ordering};

    const WM_USER: u32 = 0x0400;
    const WM_TRAY: u32 = WM_USER + 1;
    const WM_LBUTTONUP: u32 = 0x0202;
    const WM_RBUTTONUP: u32 = 0x0205;
    const NIM_ADD: u32 = 0x0000_0000;
    const NIM_MODIFY: u32 = 0x0000_0001;
    const NIM_DELETE: u32 = 0x0000_0002;
    const NIF_MESSAGE: u32 = 0x0000_0001;
    const NIF_ICON: u32 = 0x0000_0002;
    const NIF_TIP: u32 = 0x0000_0004;
    const NIF_INFO: u32 = 0x0000_0010;
    const NIIF_WARNING: u32 = 0x0000_0002;
    const IDI_SHIELD: usize = 32518;

    static UI_PORT: AtomicU16 = AtomicU16::new(0);
    static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);

    #[repr(C)]
    struct WndClassW {
        style: u32,
        lpfn_wnd_proc: unsafe extern "system" fn(isize, u32, usize, isize) -> isize,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: isize,
        h_icon: isize,
        h_cursor: isize,
        hbr_background: isize,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
    }

    #[repr(C)]
    struct NotifyIconDataW {
        cb_size: u32,
        h_wnd: isize,
        u_id: u32,
        u_flags: u32,
        u_callback_message: u32,
        h_icon: isize,
        sz_tip: [u16; 128],
        dw_state: u32,
        dw_state_mask: u32,
        sz_info: [u16; 256],
        u_timeout_or_version: u32,
        sz_info_title: [u16; 64],
        dw_info_flags: u32,
        guid_item: [u8; 16],
        h_balloon_icon: isize,
    }

    #[repr(C)]
    struct Msg {
        hwnd: isize,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        pt_x: i32,
        pt_y: i32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn RegisterClassW(wc: *const WndClassW) -> u16;
        fn CreateWindowExW(ex: u32, cls: *const u16, name: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: isize, menu: isize, inst: isize, param: *const u8) -> isize;
        fn DefWindowProcW(hwnd: isize, msg: u32, w: usize, l: isize) -> isize;
        fn GetMessageW(msg: *mut Msg, hwnd: isize, min: u32, max: u32) -> i32;
        fn DispatchMessageW(msg: *const Msg) -> isize;
        fn LoadIconW(inst: isize, name: usize) -> isize;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(name: *const u16) -> isize;
    }

    #[link(name = "shell32")]
    extern "system" {
        fn Shell_NotifyIconW(msg: u32, data: *const NotifyIconDataW) -> i32;
    }

    fn wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    fn copy_wide<const N: usize>(dst: &mut [u16; N], s: &str) {
        for (i, u) in s.encode_utf16().take(N.saturating_sub(1)).enumerate() {
            dst[i] = u;
        }
    }

    pub fn show_balloon(title: &str, msg: &str) {
        let hwnd = TRAY_HWND.load(Ordering::Relaxed);
        if hwnd == 0 {
            return;
        }
        unsafe {
            let mut nid: NotifyIconDataW = std::mem::zeroed();
            nid.cb_size = std::mem::size_of::<NotifyIconDataW>() as u32;
            nid.h_wnd = hwnd;
            nid.u_id = 1;
            nid.u_flags = NIF_INFO;
            copy_wide(&mut nid.sz_info_title, title);
            copy_wide(&mut nid.sz_info, msg);
            nid.dw_info_flags = NIIF_WARNING;
            nid.u_timeout_or_version = 4000;
            Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    unsafe extern "system" fn wnd_proc(hwnd: isize, msg: u32, w: usize, l: isize) -> isize {
        if msg == WM_TRAY && (l as u32 == WM_LBUTTONUP || l as u32 == WM_RBUTTONUP) {
            super::open_panel(UI_PORT.load(Ordering::Relaxed));
            return 0;
        }
        DefWindowProcW(hwnd, msg, w, l)
    }

    pub fn run_message_loop(port: u16) {
        UI_PORT.store(port, Ordering::Relaxed);
        unsafe {
            let hinst = GetModuleHandleW(ptr::null());
            let cls = wide("DedupPrintTrayCls");
            let wc = WndClassW {
                style: 0, lpfn_wnd_proc: wnd_proc, cb_cls_extra: 0, cb_wnd_extra: 0,
                h_instance: hinst, h_icon: 0, h_cursor: 0, hbr_background: 0,
                lpsz_menu_name: ptr::null(), lpsz_class_name: cls.as_ptr(),
            };
            RegisterClassW(&wc);
            let hwnd = CreateWindowExW(0, cls.as_ptr(), cls.as_ptr(), 0, 0, 0, 0, 0, 0, 0, hinst, ptr::null());
            TRAY_HWND.store(hwnd, Ordering::Relaxed);
            let mut nid: NotifyIconDataW = std::mem::zeroed();
            nid.cb_size = std::mem::size_of::<NotifyIconDataW>() as u32;
            nid.h_wnd = hwnd;
            nid.u_id = 1;
            nid.u_flags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
            nid.u_callback_message = WM_TRAY;
            nid.h_icon = LoadIconW(0, IDI_SHIELD);
            copy_wide(&mut nid.sz_tip, "DedupPrint");
            Shell_NotifyIconW(NIM_ADD, &nid);
            let mut m = std::mem::zeroed::<Msg>();
            while GetMessageW(&mut m, 0, 0, 0) > 0 {
                DispatchMessageW(&m);
            }
            Shell_NotifyIconW(NIM_DELETE, &nid);
        }
    }
}
