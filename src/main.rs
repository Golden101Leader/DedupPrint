#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod drivers;
mod fingerprint;
mod gate;
mod integrity;
mod log;
mod raw_printer;
mod settings;
mod snmp;
mod spooler;
mod transport;
mod tray;
mod webui;
mod xlsx;

use std::sync::Arc;

#[cfg(windows)]
mod single_instance {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;

    const ERROR_ALREADY_EXISTS: u32 = 183;
    const EVENT_MODIFY_STATE: u32 = 0x0002;
    const INFINITE: u32 = 0xFFFF_FFFF;

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateMutexW(attr: *const u8, initial: i32, name: *const u16) -> isize;
        fn GetLastError() -> u32;
        fn CreateEventW(attr: *const u8, manual: i32, initial: i32, name: *const u16) -> isize;
        fn OpenEventW(access: u32, inherit: i32, name: *const u16) -> isize;
        fn SetEvent(h: isize) -> i32;
        fn WaitForSingleObject(h: isize, ms: u32) -> u32;
    }

    fn wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    pub fn acquire_or_signal(is_tray_arg: bool) -> Option<isize> {
        let mname = wide(r"Local\DedupPrint_Single");
        let ename = wide(r"Local\DedupPrint_Show");
        unsafe {
            let h = CreateMutexW(ptr::null(), 1, mname.as_ptr());
            if h == 0 || GetLastError() == ERROR_ALREADY_EXISTS {
                if !is_tray_arg {
                    let ev = OpenEventW(EVENT_MODIFY_STATE, 0, ename.as_ptr());
                    if ev != 0 { SetEvent(ev); }
                }
                return None;
            }
            let ev = CreateEventW(ptr::null(), 0, 0, ename.as_ptr());
            Some(ev)
        }
    }

    pub fn wait_show_loop(ev: isize, port: u16) {
        if ev == 0 { return; }
        std::thread::spawn(move || loop {
            unsafe { WaitForSingleObject(ev, INFINITE); }
            crate::tray::open_panel(port);
        });
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if spooler::maybe_run_elevated_worker(&args) {
        return;
    }
    let is_tray = args.iter().any(|a| a == "--tray");

    #[cfg(windows)]
    let show_evt = match single_instance::acquire_or_signal(is_tray) {
        Some(ev) => ev,
        None => return,
    };

    settings::load();
    settings::sync_auto_start_if_missing();
    log::prune_dumps_now();

    let gate_srv = gate::GateServer::new();
    let snmp_mon = snmp::SnmpMonitor::new();
    let spool_grd = spooler::SpoolerGuard::new();

    gate_srv.start();
    snmp_mon.start();
    spool_grd.start();

    let g_exit = Arc::clone(&gate_srv);
    let s_exit = Arc::clone(&snmp_mon);
    let p_exit = Arc::clone(&spool_grd);
    let on_exit: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
        g_exit.stop();
        s_exit.stop();
        p_exit.stop();
        std::process::exit(0);
    });

    let ui_port = webui::start(Arc::clone(&gate_srv), Arc::clone(&snmp_mon), on_exit);

    #[cfg(windows)]
    single_instance::wait_show_loop(show_evt, ui_port);

    if !is_tray || !settings::has_password() {
        tray::open_panel(ui_port);
    }

    #[cfg(windows)]
    tray::win_tray::run_message_loop(ui_port);

    #[cfg(not(windows))]
    loop { std::thread::sleep(std::time::Duration::from_secs(60)); }
}
