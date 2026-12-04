#[cfg(windows)]
mod win {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    use std::ptr;

    #[repr(C)]
    struct DocInfo1W {
        p_doc_name: *const u16,
        p_output_file: *const u16,
        p_data_type: *const u16,
    }

    #[link(name = "winspool")]
    extern "system" {
        fn OpenPrinterW(name: *const u16, ph: *mut isize, pdef: *const u8) -> i32;
        fn ClosePrinter(h: isize) -> i32;
        fn StartDocPrinterW(h: isize, level: u32, pdoc: *const DocInfo1W) -> u32;
        fn EndDocPrinter(h: isize) -> i32;
        fn StartPagePrinter(h: isize) -> i32;
        fn EndPagePrinter(h: isize) -> i32;
        fn WritePrinter(h: isize, pbuf: *const u8, cb: u32, written: *mut u32) -> i32;
        fn GetPrinterDriverW(h: isize, env: *const u16, level: u32, pbuf: *mut u8, cb: u32, needed: *mut u32) -> i32;
    }

    fn wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    pub fn installed() -> Vec<String> {
        let gates = crate::settings::get().all_gate_names_lower();
        let out = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", "Get-Printer | Select-Object -ExpandProperty Name"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        let Ok(o) = out else { return Vec::new() };
        String::from_utf8_lossy(&o.stdout)
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty() && !gates.iter().any(|g| g == &l.to_lowercase()))
            .collect()
    }

    pub fn driver_version(name: &str) -> u32 {
        let w = wide(name);
        let mut h: isize = 0;
        unsafe {
            if OpenPrinterW(w.as_ptr(), &mut h, ptr::null()) == 0 { return 0; }
            let mut need: u32 = 0;
            GetPrinterDriverW(h, ptr::null(), 2, ptr::null_mut(), 0, &mut need);
            let mut ver = 0u32;
            if need >= 4 {
                let mut buf = vec![0u8; need as usize];
                if GetPrinterDriverW(h, ptr::null(), 2, buf.as_mut_ptr(), need, &mut need) != 0 {
                    ver = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
                }
            }
            ClosePrinter(h);
            ver
        }
    }

    pub fn port_of(name: &str) -> String {
        let out = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", "Get-Printer | ForEach-Object { $_.Name + '|' + $_.PortName }"])
            .output();
        let Ok(o) = out else { return String::new() };
        for line in String::from_utf8_lossy(&o.stdout).lines() {
            if let Some((n, p)) = line.split_once('|') {
                if n.trim().eq_ignore_ascii_case(name) {
                    return p.trim().to_string();
                }
            }
        }
        String::new()
    }

    pub fn send_raw(printer: &str, data: &[u8]) -> (bool, String) {
        let ver = driver_version(printer);
        if ver >= 4 {
            return (false, super::v4_msg(printer));
        }
        let wp = wide(printer);
        let wdoc = wide("DedupPrint");
        let wraw = wide("RAW");
        let mut h: isize = 0;
        unsafe {
            if OpenPrinterW(wp.as_ptr(), &mut h, ptr::null()) == 0 {
                return (false, if crate::settings::is_en() { "Failed to open printer via OpenPrinterW" } else { "تعذر فتح الطابعة عبر OpenPrinterW" }.into());
            }
            let di = DocInfo1W { p_doc_name: wdoc.as_ptr(), p_output_file: ptr::null(), p_data_type: wraw.as_ptr() };
            if StartDocPrinterW(h, 1, &di) == 0 {
                ClosePrinter(h);
                return (false, if crate::settings::is_en() { "StartDocPrinterW failed" } else { "فشل StartDocPrinterW" }.into());
            }
            if StartPagePrinter(h) == 0 {
                EndDocPrinter(h);
                ClosePrinter(h);
                return (false, if crate::settings::is_en() { "StartPagePrinter failed" } else { "فشل StartPagePrinter" }.into());
            }
            let mut ok = true;
            for chunk in data.chunks(65536) {
                let mut written: u32 = 0;
                if WritePrinter(h, chunk.as_ptr(), chunk.len() as u32, &mut written) == 0 || written as usize != chunk.len() {
                    ok = false;
                    break;
                }
            }
            EndPagePrinter(h);
            EndDocPrinter(h);
            ClosePrinter(h);
            if ok { (true, "OK".into()) } else { (false, if crate::settings::is_en() { "WritePrinter failed" } else { "فشل WritePrinter" }.into()) }
        }
    }
}

pub fn v4_msg(name: &str) -> String {
    if crate::settings::is_en() { format!("Driver '{}' is V4 and does not accept RAW data via winspool (logs Event 824). Use RAW 9100 or LPR 515 to Printer IP.", name) } else { format!("درايفر «{}» من النوع V4 ولا يقبل بيانات RAW عبر winspool (يسجّل حدث 824). استخدم RAW 9100 أو LPR 515 على IP الطابعة.", name) }
}

pub fn installed() -> Vec<String> {
    #[cfg(windows)] { win::installed() }
    #[cfg(not(windows))] { Vec::new() }
}

pub fn check_target(name: &str) -> Result<(), String> {
    let n = name.trim();
    if n.is_empty() { return Err(if crate::settings::is_en() { "Select a printer from the list." } else { "اختر طابعة من القائمة." }.into()); }
    let n_low = n.to_lowercase();
    if crate::settings::get().all_gate_names_lower().iter().any(|g| g == &n_low) {
        return Err(if crate::settings::is_en() { "Cannot select a virtual gate printer as the target (loopback cycle)." } else { "لا يمكن اختيار إحدى طابعات البوابة الوهمية كوجهة طباعة (حلقة مغلقة)." }.into());
    }
    let list = installed();
    if !list.iter().any(|p| p.eq_ignore_ascii_case(n)) {
        return Err(if crate::settings::is_en() { format!("Printer is not installed on this PC: {}", n) } else { format!("الطابعة غير مثبتة على هذا الجهاز: {}", n) });
    }
    #[cfg(windows)]
    {
        let port = win::port_of(n);
        if port.contains("127.0.0.1") || port.to_lowercase().contains("localhost") {
            return Err(if crate::settings::is_en() { format!("This printer uses local port {} and would loop back to the gate.", port) } else { format!("هذه الطابعة منفذها {} (محلي) وستعيد الطباعة للبوابة نفسها.", port) });
        }
    }
    Ok(())
}

pub fn advice(name: &str) -> String {
    #[cfg(windows)]
    {
        let v = win::driver_version(name);
        if v >= 4 { return if crate::settings::is_en() { format!("⚠ {} (Driver: V{})", v4_msg(name), v) } else { format!("⚠ {} (إصدار الدرايفر: V{})", v4_msg(name), v) }; }
        return if crate::settings::is_en() { format!("Printer '{}' installed (V{} driver) and accepts Windows RAW.", name, v) } else { format!("الطابعة «{}» مثبتة (درايفر V{}) وتقبل RAW عبر ويندوز.", name, v) };
    }
    #[cfg(not(windows))]
    { if crate::settings::is_en() { format!("Printer '{}'", name) } else { format!("الطابعة «{}»", name) } }
}

pub fn send(printer: &str, data: &[u8]) -> (bool, String) {
    #[cfg(windows)] { win::send_raw(printer, data) }
    #[cfg(not(windows))] { let _ = (printer, data); (false, "Windows only".into()) }
}
