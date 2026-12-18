use base64::{engine::general_purpose::STANDARD as B64, Engine};
use std::fs;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[cfg(windows)]
pub fn run_ps_hidden_pub(script: &str) -> Option<String> { run_ps_hidden(script) }

fn run_ps_hidden(script: &str) -> Option<String> {
    let utf16: Vec<u8> = script.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    let enc = B64.encode(&utf16);
    let mut cmd = Command::new("powershell.exe");
    cmd.args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-EncodedCommand", &enc]);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd.output().ok()?;
    Some(String::from_utf8_lossy(&out.stdout).to_string())
}

pub struct SpoolerGuard {
    stop: AtomicBool,
}

impl SpoolerGuard {
    pub fn new() -> Arc<Self> {
        Arc::new(Self { stop: AtomicBool::new(false) })
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn start(self: &Arc<Self>) {
        let me = Arc::clone(self);
        std::thread::spawn(move || {
            let mut last_rec_id: Option<u64> = None;
            let mut warned = false;
            while !me.stop.load(Ordering::Relaxed) {
                #[cfg(windows)]
                {
                    // 1) Read PrintService/Operational by monotonic EventRecordID
                    let ps_evt = match last_rec_id {
                        None => "try { (Get-WinEvent -LogName 'Microsoft-Windows-PrintService/Operational' -MaxEvents 1 -ErrorAction Stop).RecordId } catch { 'ERR' }".to_string(),
                        Some(id) => format!(
                            "try {{ Get-WinEvent -LogName 'Microsoft-Windows-PrintService/Operational' -FilterXPath '*[System[EventRecordID>{}]]' -ErrorAction Stop | Sort-Object RecordId | ForEach-Object {{ $_.RecordId.ToString() + '|' + $_.Id.ToString() + '|' + (($_.Message -replace '[\\r\\n]+',' ').Substring(0, [Math]::Min(200, ($_.Message -replace '[\\r\\n]+',' ').Length))) }} }} catch {{ '' }}",
                            id
                        ),
                    };
                    if let Some(out) = run_ps_hidden(&ps_evt) {
                        let trimmed = out.trim();
                        if last_rec_id.is_none() {
                            if let Ok(rid) = trimmed.parse::<u64>() {
                                last_rec_id = Some(rid);
                            } else if trimmed == "ERR" && !warned {
                                warned = true;
                                crate::log::add_bi("WIN-SPOOLER", "سجل PrintService/Operational غير مفعّل بعد (يُفعّل تلقائياً بزر التهيئة).", "PrintService/Operational log not enabled yet (auto-enabled on virtual printer install).");
                            } else {
                                last_rec_id = Some(0);
                            }
                        } else {
                            for line in trimmed.lines() {
                                let parts: Vec<&str> = line.splitn(3, '|').collect();
                                if parts.len() == 3 {
                                    if let Ok(rid) = parts[0].parse::<u64>() {
                                        if last_rec_id.map(|cur| rid > cur).unwrap_or(true) {
                                            last_rec_id = Some(rid);
                                        }
                                        crate::log::add_bi("WIN-SPOOLER", &format!("حدث {}: {}", parts[1], parts[2]), &format!("Event {}: {}", parts[1], parts[2]));
                                    }
                                }
                            }
                        }
                    }

                    // 2) Clean stuck jobs across all configured virtual printers (and target Windows printers if used)
                    let s = crate::settings::get();
                    if s.spooler_guard {
                        let mut prefixes: Vec<String> = Vec::new();
                        for r in s.effective_routes() {
                            let g = r.gate_queue_name.trim();
                            if !g.is_empty() { prefixes.push(g.replace('\'', "''")); }
                            if r.use_windows_printer() {
                                let w = r.windows_printer_name.trim();
                                if !w.is_empty() { prefixes.push(w.replace('\'', "''")); }
                            }
                        }
                        if !prefixes.is_empty() {
                            let arr = prefixes.iter().map(|p| format!("'{}'", p)).collect::<Vec<_>>().join(",");
                            let ps_clean = format!(
                                "$max = {}; $names = @({}); Get-CimInstance Win32_PrintJob -ErrorAction SilentlyContinue | ForEach-Object {{ \
                                 $n = $_.Name; $match = $false; foreach ($p in $names) {{ if ($n.StartsWith($p, [StringComparison]::OrdinalIgnoreCase)) {{ $match = $true; break }} }}; \
                                 if ($match) {{ \
                                 $st = if ($_.JobStatus) {{ $_.JobStatus }} else {{ $_.Status }}; \
                                 $age = ((Get-Date) - $_.TimeSubmitted).TotalMinutes; \
                                 if (($st -match 'Error|Offline|Paper') -or ($age -gt $max)) {{ \
                                 try {{ Remove-CimInstance -InputObject $_ -ErrorAction Stop; Write-Output ('DEL|' + $n + '|' + $st + '|' + [int]$age) }} catch {{}} }} }} }}",
                                s.spooler_max_age_minutes.max(1), arr
                            );
                            if let Some(out) = run_ps_hidden(&ps_clean) {
                                for line in out.lines() {
                                    let p: Vec<&str> = line.splitn(4, '|').collect();
                                    if p.len() == 4 && p[0] == "DEL" {
                                        crate::log::add_bi("WIN-SPOOLER", &format!("حذف مهمة عالقة: {} | الحالة: {} | العمر: {} د", p[1], p[2], p[3]), &format!("Removed stuck job: {} | Status: {} | Age: {}m", p[1], p[2], p[3]));
                                    }
                                }
                            }
                        }
                    }
                }

                for _ in 0..40 {
                    if me.stop.load(Ordering::Relaxed) { break; }
                    std::thread::sleep(Duration::from_millis(500));
                }
            }
        });
    }
}

/// Installs or updates a virtual gate printer on 127.0.0.1:{listen_port} using the driver of a manually chosen installed printer.
/// Runs via PowerShell -EncodedCommand (zero .ps1 file on disk) with UAC elevation.
#[cfg(windows)]
mod win_uac {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;

    const SEE_MASK_NOCLOSEPROCESS: u32 = 0x0000_0040;
    const SW_HIDE: i32 = 0;

    #[repr(C)]
    struct ShellExecuteInfoW {
        cb_size: u32,
        f_mask: u32,
        hwnd: isize,
        lp_verb: *const u16,
        lp_file: *const u16,
        lp_parameters: *const u16,
        lp_directory: *const u16,
        n_show: i32,
        h_inst_app: isize,
        lp_id_list: *mut u8,
        lp_class: *const u16,
        hkey_class: isize,
        dw_hot_key: u32,
        h_icon_or_monitor: isize,
        h_process: isize,
    }

    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteExW(p_exec_info: *mut ShellExecuteInfoW) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn WaitForSingleObject(h: isize, ms: u32) -> u32;
        fn CloseHandle(h: isize) -> i32;
    }

    fn wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    /// Launches the current GUI binary with UAC elevation (`runas`) and waits for it
    /// to finish — zero console window or PowerShell flash.
    pub fn run_self_elevated(flag: &str, req_file: &std::path::Path) -> bool {
        let exe = match std::env::current_exe() {
            Ok(p) => p.to_string_lossy().to_string(),
            Err(_) => return false,
        };
        let params_str = format!("{} \"{}\"", flag, req_file.to_string_lossy());
        let verb = wide("runas");
        let file = wide(&exe);
        let params = wide(&params_str);
        let mut sei = ShellExecuteInfoW {
            cb_size: std::mem::size_of::<ShellExecuteInfoW>() as u32,
            f_mask: SEE_MASK_NOCLOSEPROCESS,
            hwnd: 0,
            lp_verb: verb.as_ptr(),
            lp_file: file.as_ptr(),
            lp_parameters: params.as_ptr(),
            lp_directory: ptr::null(),
            n_show: SW_HIDE,
            h_inst_app: 0,
            lp_id_list: ptr::null_mut(),
            lp_class: ptr::null(),
            hkey_class: 0,
            dw_hot_key: 0,
            h_icon_or_monitor: 0,
            h_process: 0,
        };
        unsafe {
            if ShellExecuteExW(&mut sei) == 0 {
                return false;
            }
            if sei.h_process != 0 {
                WaitForSingleObject(sei.h_process, 90_000);
                CloseHandle(sei.h_process);
            }
            true
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct InstallPrinterReq {
    name: String,
    port: u16,
    src: String,
    out: String,
    en: bool,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct InstallTaskReq {
    exe: String,
    dir: String,
    out: String,
    en: bool,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct HidePrinterReq {
    name: String,
    out: String,
    en: bool,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct RestorePrinterReq {
    name: String,
    driver_name: String,
    port_name: String,
    out: String,
    en: bool,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct RemoveTaskReq {
    out: String,
    en: bool,
}

fn valid_temp_out(out: &str) -> bool {
    let p = std::path::Path::new(out);
    let tmp = std::env::temp_dir();
    if p.parent() != Some(tmp.as_path()) {
        return false;
    }
    p.file_name()
        .and_then(|n| n.to_str())
        .map(|n| n.starts_with("dedupprint_") && n.ends_with(".txt"))
        .unwrap_or(false)
}

/// Runs inside the elevated GUI worker process (`#![windows_subsystem = "windows"]`).
/// Executes strictly scoped admin tasks using `CREATE_NO_WINDOW` (0ms console flash).
pub fn maybe_run_elevated_worker(args: &[String]) -> bool {
    if args.len() < 3 {
        return false;
    }
    let flag = args[1].as_str();
    let req_path = std::path::Path::new(&args[2]);
    match flag {
        "--elevated-install-printer" => {
            if let Ok(raw) = fs::read_to_string(req_path) {
                let _ = fs::remove_file(req_path);
                if let Ok(req) = serde_json::from_str::<InstallPrinterReq>(&raw) {
                    if valid_temp_out(&req.out)
                        && crate::settings::valid_gate_queue_name(&req.name)
                        && req.port >= 1024
                        && !req.src.trim().is_empty()
                    {
                        exec_install_printer_script(&req);
                    }
                }
            }
            true
        }
        "--elevated-install-task" => {
            if let Ok(raw) = fs::read_to_string(req_path) {
                let _ = fs::remove_file(req_path);
                if let Ok(req) = serde_json::from_str::<InstallTaskReq>(&raw) {
                    if valid_temp_out(&req.out) && !req.exe.trim().is_empty() {
                        exec_install_task_script(&req);
                    }
                }
            }
            true
        }
        "--elevated-remove-task" => {
            if let Ok(raw) = fs::read_to_string(req_path) {
                let _ = fs::remove_file(req_path);
                if let Ok(req) = serde_json::from_str::<RemoveTaskReq>(&raw) {
                    if valid_temp_out(&req.out) { exec_remove_task_script(&req); }
                }
            }
            true
        }
        "--elevated-hide-printer" => {
            if let Ok(raw) = fs::read_to_string(req_path) {
                let _ = fs::remove_file(req_path);
                if let Ok(req) = serde_json::from_str::<HidePrinterReq>(&raw) {
                    if valid_temp_out(&req.out) && !req.name.trim().is_empty() { exec_hide_printer_script(&req); }
                }
            }
            true
        }
        "--elevated-restore-printer" => {
            if let Ok(raw) = fs::read_to_string(req_path) {
                let _ = fs::remove_file(req_path);
                if let Ok(req) = serde_json::from_str::<RestorePrinterReq>(&raw) {
                    if valid_temp_out(&req.out) && !req.name.trim().is_empty() { exec_restore_printer_script(&req); }
                }
            }
            true
        }
        _ => false,
    }
}

fn exec_install_printer_script(req: &InstallPrinterReq) {
    let outp_str = req.out.replace('\'', "''");
    let qname = req.name.replace('\'', "''");
    let src_esc = req.src.replace('\'', "''");
    let not_found_msg = if req.en {
        format!("Selected printer ({}) was not found or has no driver installed.", src_esc)
    } else {
        format!("لم يُعثر على الطابعة المحددة ({}) أو لا يوجد لها تعريف مثبت.", src_esc)
    };
    let ok_prefix = if req.en {
        format!("OK: Virtual printer ({}) created/updated on port ", qname)
    } else {
        format!("OK: تم إنشاء/تحديث الطابعة الوهمية ({}) على المنفذ ", qname)
    };
    let ok_mid = if req.en {
        format!(" using driver from ({}): ", src_esc)
    } else {
        format!(" باستخدام تعريف الطابعة ({}): ", src_esc)
    };
    let script = format!(
        "$ErrorActionPreference='Stop'\n\
         $out='{out}'\n\
         try {{\n\
           $srcRaw = '{src}'\n\
           if ($srcRaw.StartsWith('driver:')) {{\n\
             $drvName = $srcRaw.Substring(7)\n\
             if (-not (Get-PrinterDriver -Name $drvName -ErrorAction SilentlyContinue)) {{ throw '{not_found_msg}' }}\n\
           }} elseif ($srcRaw.StartsWith('vault:')) {{\n\
             $vf = $srcRaw.Substring(6)\n\
             $vpath = Join-Path (Join-Path $env:LOCALAPPDATA 'DedupPrint\\drivers') $vf\n\
             if (-not (Test-Path $vpath)) {{ throw '{not_found_msg}' }}\n\
             if ($vf.ToLower().EndsWith('.inf')) {{ pnputil.exe /add-driver $vpath /install | Out-Null }}\n\
             $drvObj = Get-PrinterDriver | Select-Object -First 1\n\
             if (-not $drvObj) {{ throw '{not_found_msg}' }}\n\
             $drvName = $drvObj.Name\n\
           }} else {{\n\
             $prn = Get-Printer | Where-Object {{ $_.Name -eq $srcRaw }} | Select-Object -First 1\n\
             if ($prn -and $prn.DriverName) {{ $drvName = $prn.DriverName }} elseif (Get-PrinterDriver -Name $srcRaw -ErrorAction SilentlyContinue) {{ $drvName = $srcRaw }} else {{ throw '{not_found_msg}' }}\n\
           }}\n\
           $port = 'IP_127.0.0.1_{port}'\n\
           if (-not (Get-PrinterPort -Name $port -ErrorAction SilentlyContinue)) {{ Add-PrinterPort -Name $port -PrinterHostAddress '127.0.0.1' -PortNumber {port} }}\n\
           if (-not (Get-Printer -Name '{name}' -ErrorAction SilentlyContinue)) {{ Add-Printer -Name '{name}' -DriverName $drvName -PortName $port }} else {{ Set-Printer -Name '{name}' -DriverName $drvName -PortName $port }}\n\
           $p = Get-CimInstance -ClassName Win32_Printer | Where-Object {{ $_.Name -eq '{name}' }}\n\
           if ($p) {{ Set-CimInstance -InputObject $p -Property @{{ EnableBIDI=$false }} | Out-Null }}\n\
           wevtutil sl Microsoft-Windows-PrintService/Operational /e:true\n\
           ('{ok_prefix}' + $port + '{ok_mid}' + $drvName) | Out-File $out -Encoding utf8\n\
         }} catch {{\n\
           ('ERROR: ' + $_.Exception.Message) | Out-File $out -Encoding utf8\n\
         }}",
        out = outp_str,
        src = src_esc,
        name = qname,
        port = req.port,
        not_found_msg = not_found_msg,
        ok_prefix = ok_prefix,
        ok_mid = ok_mid
    );
    let _ = run_ps_hidden(&script);
}

fn exec_install_task_script(req: &InstallTaskReq) {
    let outp_str = req.out.replace('\'', "''");
    let exe_str = req.exe.replace('\'', "''");
    let dir_str = req.dir.replace('\'', "''");
    let task_ok_msg = if req.en {
        "OK: Scheduled task (DedupPrint_AutoStart) installed — runs for all users at logon with no time limit and auto-restart."
    } else {
        "OK: تم تثبيت المهمة المجدولة (DedupPrint_AutoStart) بنجاح — تعمل لكل المستخدمين عند تسجيل الدخول بدون حد زمني ومع إعادة تشغيل تلقائي."
    };
    let script = format!(
        "$ErrorActionPreference='Stop'\n\
         $out='{out}'\n\
         try {{\n\
           $act = New-ScheduledTaskAction -Execute '{exe}' -Argument '--tray' -WorkingDirectory '{dir}'\n\
           $trg = New-ScheduledTaskTrigger -AtLogOn\n\
           $trg.Delay = 'PT15S'\n\
           $prn = New-ScheduledTaskPrincipal -GroupId 'BUILTIN\\Users' -RunLevel Limited\n\
           $set = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -StartWhenAvailable -ExecutionTimeLimit ([TimeSpan]::Zero) -RestartCount 999 -RestartInterval (New-TimeSpan -Minutes 1) -MultipleInstances IgnoreNew\n\
           Register-ScheduledTask -TaskName 'DedupPrint_AutoStart' -Description 'DedupPrint print deduplication gateway (All Users, Auto-Restart)' -Action $act -Trigger $trg -Principal $prn -Settings $set -Force | Out-Null\n\
           '{task_ok_msg}' | Out-File $out -Encoding utf8\n\
         }} catch {{\n\
           ('ERROR: ' + $_.Exception.Message) | Out-File $out -Encoding utf8\n\
         }}",
        out = outp_str,
        exe = exe_str,
        dir = dir_str,
        task_ok_msg = task_ok_msg
    );
    let _ = run_ps_hidden(&script);
}

fn exec_remove_task_script(req: &RemoveTaskReq) {
    let outp_str = req.out.replace('\'', "''");
    let task_rm_ok = if req.en {
        "OK: Scheduled task (DedupPrint_AutoStart) removed successfully."
    } else {
        "OK: تم حذف المهمة المجدولة (DedupPrint_AutoStart) بنجاح."
    };
    let task_rm_none = if req.en {
        "OK: Scheduled task does not exist."
    } else {
        "OK: المهمة المجدولة غير موجودة بالفعل."
    };
    let script = format!(
        "$ErrorActionPreference='Stop'\n\
         $out='{out}'\n\
         try {{\n\
           if (Get-ScheduledTask -TaskName 'DedupPrint_AutoStart' -ErrorAction SilentlyContinue) {{\n\
             Unregister-ScheduledTask -TaskName 'DedupPrint_AutoStart' -Confirm:$false\n\
             '{task_rm_ok}' | Out-File $out -Encoding utf8\n\
           }} else {{\n\
             '{task_rm_none}' | Out-File $out -Encoding utf8\n\
           }}\n\
         }} catch {{\n\
           ('ERROR: ' + $_.Exception.Message) | Out-File $out -Encoding utf8\n\
         }}",
        out = outp_str,
        task_rm_ok = task_rm_ok,
        task_rm_none = task_rm_none
    );
    let _ = run_ps_hidden(&script);
}

/// Creates or updates a single virtual printer on `IP_127.0.0.1_<listen_port>`
/// using the driver from `source_printer` (manually chosen by the admin).
/// Uses GUI self-elevation so no CMD/PowerShell window ever flashes.
pub fn install_virtual_printer(route_id: Option<&str>, gate_name: &str, listen_port: u16, source_printer: &str) -> String {
    let target_name = gate_name.trim();
    if !crate::settings::valid_gate_queue_name(target_name) {
        return if crate::settings::is_en() {
            "Invalid virtual printer name (ASCII letters, digits, space, . _ -, max 64 chars)."
        } else {
            "اسم الطابعة الوهمية غير صالح (يُسمح بالأحرف الإنجليزية والأرقام والمسافة و . _ - بحد أقصى 64 حرفاً)."
        }.into();
    }
    if listen_port < 1024 {
        return if crate::settings::is_en() { "Invalid local port number." } else { "رقم المنفذ المحلي غير صالح." }.into();
    }
    let src = source_printer.trim();
    if src.is_empty() {
        return if crate::settings::is_en() {
            "Please select a Driver Source printer from the list first."
        } else {
            "يرجى اختيار الطابعة المصدر من القائمة أولاً لأخذ تعريفها (الدرايفر)."
        }.into();
    }
    if src.eq_ignore_ascii_case(target_name) {
        return if crate::settings::is_en() {
            "Cannot select the virtual printer itself as the driver source."
        } else {
            "لا يمكن اختيار الطابعة الوهمية نفسها كطابعة مصدر للتعريف."
        }.into();
    }

    if let Some(rid) = route_id {
        let mut s = crate::settings::get();
        s.ensure_routes();
        if let Some(r) = s.routes.iter_mut().find(|x| x.id == rid) {
            r.gate_queue_name = target_name.to_string();
            r.listen_port = listen_port;
            r.driver_source_printer = src.to_string();
            crate::settings::set_and_save(s);
        }
    }

    let id: u64 = rand::random();
    let outp = std::env::temp_dir().join(format!("dedupprint_res_{:016x}.txt", id));
    let reqp = std::env::temp_dir().join(format!("dedupprint_req_{:016x}.json", id));
    let req = InstallPrinterReq {
        name: target_name.to_string(),
        port: listen_port,
        src: src.to_string(),
        out: outp.to_string_lossy().to_string(),
        en: crate::settings::is_en(),
    };
    if let Ok(json) = serde_json::to_string(&req) {
        let _ = fs::write(&reqp, json);
    }

    #[cfg(windows)]
    {
        let _ = win_uac::run_self_elevated("--elevated-install-printer", &reqp);
        let _ = fs::remove_file(&reqp);
    }
    #[cfg(not(windows))]
    {
        let _ = fs::remove_file(&reqp);
        let uri = format!("socket://127.0.0.1:{}", listen_port);
        let mut cmd = Command::new("lpadmin");
        cmd.args(["-p", target_name, "-v", &uri, "-E"]);
        if let Some(vf) = src.strip_prefix("vault:") {
            let vpath = crate::drivers::drivers_dir().join(vf);
            cmd.args(["-P", &vpath.to_string_lossy()]);
        } else {
            cmd.args(["-m", "everywhere"]);
        }
        let ok = cmd.status().map(|s| s.success()).unwrap_or(false);
        let msg = if ok {
            if crate::settings::is_en() { format!("OK: CUPS virtual printer ({}) created on {}.", target_name, uri) }
            else { format!("OK: تم إنشاء طابعة CUPS الوهمية ({}) على {}.", target_name, uri) }
        } else {
            if crate::settings::is_en() { "ERROR: lpadmin failed (verify CUPS is running)." }
            else { "ERROR: فشل أمر lpadmin (تأكد من تشغيل خدمة CUPS)." }.into()
        };
        let _ = fs::write(&outp, msg);
    }

    let res = fs::read_to_string(&outp)
        .map(|s| s.trim_start_matches('\u{FEFF}').trim().to_string())
        .unwrap_or_else(|_| if crate::settings::is_en() {
            "UAC canceled or setup produced no output."
        } else {
            "تم إلغاء UAC أو لم تُنتج عملية التهيئة نتيجة."
        }.into());
    let _ = fs::remove_file(&outp);
    crate::log::add_bi(
        "GATE",
        &format!("[{}] تهيئة الطابعة الوهمية: {}", target_name, res),
        &format!("[{}] Virtual printer setup: {}", target_name, res),
    );
    res
}

static SCHEDULED_TASK_INSTALLED: AtomicBool = AtomicBool::new(false);

static TASK_CACHE: std::sync::OnceLock<std::sync::Mutex<Option<(std::time::Instant, bool)>>> = std::sync::OnceLock::new();

pub fn invalidate_task_cache() {
    if let Some(m) = TASK_CACHE.get() {
        if let Ok(mut g) = m.lock() { *g = None; }
    }
}

pub fn is_scheduled_task_installed() -> bool {
    let cell = TASK_CACHE.get_or_init(|| std::sync::Mutex::new(None));
    if let Ok(g) = cell.lock() {
        if let Some((ts, val)) = *g {
            if ts.elapsed() < std::time::Duration::from_secs(60) {
                return val;
            }
        }
    }
    let val = is_scheduled_task_installed_uncached();
    if let Ok(mut g) = cell.lock() {
        *g = Some((std::time::Instant::now(), val));
    }
    val
}

fn is_scheduled_task_installed_uncached() -> bool {
    SCHEDULED_TASK_INSTALLED.load(Ordering::Relaxed)
}

pub fn refresh_scheduled_task_status() -> bool {
    #[cfg(windows)]
    {
        let ps = "if (Get-ScheduledTask -TaskName 'DedupPrint_AutoStart' -ErrorAction SilentlyContinue) { 'YES' } else { 'NO' }";
        let ok = run_ps_hidden(ps)
            .map(|s| s.trim().eq_ignore_ascii_case("YES"))
            .unwrap_or(false);
        SCHEDULED_TASK_INSTALLED.store(ok, Ordering::Relaxed);
        return ok;
    }
    #[cfg(not(windows))]
    false
}

/// Installs an optional Windows Scheduled Task (`DedupPrint_AutoStart`) with UAC elevation
/// via GUI self-elevation (zero console flash).
pub fn install_scheduled_task() -> String {
    invalidate_task_cache();
    let exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(e) => {
            return if crate::settings::is_en() {
                format!("Could not resolve current executable path: {}", e)
            } else {
                format!("تعذر تحديد مسار البرنامج الحالي: {}", e)
            };
        }
    };
    let dir = exe
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| ".".to_string());

    let id: u64 = rand::random();
    let outp = std::env::temp_dir().join(format!("dedupprint_task_{:016x}.txt", id));
    let reqp = std::env::temp_dir().join(format!("dedupprint_treq_{:016x}.json", id));
    let req = InstallTaskReq {
        exe: exe.to_string_lossy().to_string(),
        dir,
        out: outp.to_string_lossy().to_string(),
        en: crate::settings::is_en(),
    };
    if let Ok(json) = serde_json::to_string(&req) {
        let _ = fs::write(&reqp, json);
    }

    #[cfg(windows)]
    let _ = win_uac::run_self_elevated("--elevated-install-task", &reqp);
    let _ = fs::remove_file(&reqp);

    let res = fs::read_to_string(&outp)
        .map(|s| s.trim_start_matches('\u{FEFF}').trim().to_string())
        .unwrap_or_else(|_| if crate::settings::is_en() {
            "UAC canceled or task installation produced no output."
        } else {
            "تم إلغاء UAC أو لم تُنتج عملية التثبيت نتيجة."
        }.into());
    let _ = fs::remove_file(&outp);
    let _ = refresh_scheduled_task_status();
    crate::log::add_bi(
        "GATE",
        &format!("جدولة ويندوز (Task Scheduler): {}", res),
        &format!("Windows Task Scheduler: {}", res),
    );
    res
}

/// Removes the Windows Task Scheduler task with UAC elevation via GUI self-elevation (zero console flash).
pub fn remove_scheduled_task() -> String {
    invalidate_task_cache();
    let id: u64 = rand::random();
    let outp = std::env::temp_dir().join(format!("dedupprint_taskrm_{:016x}.txt", id));
    let reqp = std::env::temp_dir().join(format!("dedupprint_trmreq_{:016x}.json", id));
    let req = RemoveTaskReq {
        out: outp.to_string_lossy().to_string(),
        en: crate::settings::is_en(),
    };
    if let Ok(json) = serde_json::to_string(&req) {
        let _ = fs::write(&reqp, json);
    }

    #[cfg(windows)]
    let _ = win_uac::run_self_elevated("--elevated-remove-task", &reqp);
    let _ = fs::remove_file(&reqp);

    let res = fs::read_to_string(&outp)
        .map(|s| s.trim_start_matches('\u{FEFF}').trim().to_string())
        .unwrap_or_else(|_| if crate::settings::is_en() {
            "UAC canceled or task removal produced no output."
        } else {
            "تم إلغاء UAC أو لم تُنتج عملية الحذف نتيجة."
        }.into());
    let _ = fs::remove_file(&outp);
    let _ = refresh_scheduled_task_status();
    crate::log::add_bi(
        "GATE",
        &format!("جدولة ويندوز (Task Scheduler): {}", res),
        &format!("Windows Task Scheduler: {}", res),
    );
    res
}

fn exec_hide_printer_script(req: &HidePrinterReq) {
    let outp_str = req.out.replace('\'', "''");
    let pname = req.name.replace('\'', "''");
    let ok_msg = if req.en {
        format!("OK: Direct printer queue ({}) hidden (driver preserved in Windows).", pname)
    } else {
        format!("OK: تم إخفاء الطابعة المباشرة ({}) بنجاح مع بقاء التعريف محفوظًا في ويندوز.", pname)
    };
    let script = format!(
        "$ErrorActionPreference='Stop'\n\
         $out='{out}'\n\
         try {{\n\
           Remove-Printer -Name '{name}' -ErrorAction Stop\n\
           '{ok_msg}' | Out-File $out -Encoding utf8\n\
         }} catch {{\n\
           ('ERROR: ' + $_.Exception.Message) | Out-File $out -Encoding utf8\n\
         }}",
        out = outp_str, name = pname, ok_msg = ok_msg
    );
    let _ = run_ps_hidden(&script);
}

fn exec_restore_printer_script(req: &RestorePrinterReq) {
    let outp_str = req.out.replace('\'', "''");
    let pname = req.name.replace('\'', "''");
    let dname = req.driver_name.replace('\'', "''");
    let port = req.port_name.replace('\'', "''");
    let ok_msg = if req.en {
        format!("OK: Direct printer queue ({}) restored successfully.", pname)
    } else {
        format!("OK: تم استعادة الطابعة المباشرة ({}) بنجاح.", pname)
    };
    let script = format!(
        "$ErrorActionPreference='Stop'\n\
         $out='{out}'\n\
         try {{\n\
           Add-Printer -Name '{name}' -DriverName '{drv}' -PortName '{port}' -ErrorAction Stop\n\
           '{ok_msg}' | Out-File $out -Encoding utf8\n\
         }} catch {{\n\
           ('ERROR: ' + $_.Exception.Message) | Out-File $out -Encoding utf8\n\
         }}",
        out = outp_str, name = pname, drv = dname, port = port, ok_msg = ok_msg
    );
    let _ = run_ps_hidden(&script);
}

pub fn remove_os_printer_queue(name: &str) -> String {
    #[cfg(windows)]
    {
        let id: u64 = rand::random();
        let outp = std::env::temp_dir().join(format!("dedupprint_hide_{:016x}.txt", id));
        let reqp = std::env::temp_dir().join(format!("dedupprint_hreq_{:016x}.json", id));
        let req = HidePrinterReq {
            name: name.to_string(),
            out: outp.to_string_lossy().to_string(),
            en: crate::settings::is_en(),
        };
        if let Ok(j) = serde_json::to_string(&req) { let _ = fs::write(&reqp, j); }
        let _ = win_uac::run_self_elevated("--elevated-hide-printer", &reqp);
        let _ = fs::remove_file(&reqp);
        let res = fs::read_to_string(&outp)
            .map(|s| s.trim_start_matches('\u{FEFF}').trim().to_string())
            .unwrap_or_else(|_| if crate::settings::is_en() { "UAC canceled." } else { "تم إلغاء UAC." }.into());
        let _ = fs::remove_file(&outp);
        crate::log::add_bi("GATE", &format!("درع منع التجاوز: {}", res), &format!("Anti-Bypass Shield: {}", res));
        res
    }
    #[cfg(not(windows))]
    {
        let ok = Command::new("lpadmin").args(["-x", name]).status().map(|s| s.success()).unwrap_or(false);
        let res = if ok {
            if crate::settings::is_en() { format!("OK: Hidden CUPS queue ({}).", name) }
            else { format!("OK: تم إخفاء طابعة CUPS ({}).", name) }
        } else {
            if crate::settings::is_en() { "ERROR: lpadmin -x failed (check CUPS permissions)." }
            else { "ERROR: فشل lpadmin -x (تحقق من صلاحيات CUPS)." }.into()
        };
        crate::log::add_bi("GATE", &format!("درع منع التجاوز: {}", res), &format!("Anti-Bypass Shield: {}", res));
        res
    }
}

pub fn restore_os_printer_queue(name: &str, driver_name: &str, port_name: &str) -> String {
    #[cfg(windows)]
    {
        let id: u64 = rand::random();
        let outp = std::env::temp_dir().join(format!("dedupprint_rest_{:016x}.txt", id));
        let reqp = std::env::temp_dir().join(format!("dedupprint_rreq_{:016x}.json", id));
        let req = RestorePrinterReq {
            name: name.to_string(),
            driver_name: driver_name.to_string(),
            port_name: port_name.to_string(),
            out: outp.to_string_lossy().to_string(),
            en: crate::settings::is_en(),
        };
        if let Ok(j) = serde_json::to_string(&req) { let _ = fs::write(&reqp, j); }
        let _ = win_uac::run_self_elevated("--elevated-restore-printer", &reqp);
        let _ = fs::remove_file(&reqp);
        let res = fs::read_to_string(&outp)
            .map(|s| s.trim_start_matches('\u{FEFF}').trim().to_string())
            .unwrap_or_else(|_| if crate::settings::is_en() { "UAC canceled." } else { "تم إلغاء UAC." }.into());
        let _ = fs::remove_file(&outp);
        crate::log::add_bi("GATE", &format!("درع منع التجاوز: {}", res), &format!("Anti-Bypass Shield: {}", res));
        res
    }
    #[cfg(not(windows))]
    {
        let _ = driver_name;
        let ok = Command::new("lpadmin")
            .args(["-p", name, "-v", port_name, "-E", "-m", "everywhere"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        let res = if ok {
            if crate::settings::is_en() { format!("OK: Restored CUPS queue ({}).", name) }
            else { format!("OK: تم استعادة طابعة CUPS ({}).", name) }
        } else {
            if crate::settings::is_en() { "ERROR: lpadmin restore failed." }
            else { "ERROR: فشل استعادة طابعة CUPS." }.into()
        };
        crate::log::add_bi("GATE", &format!("درع منع التجاوز: {}", res), &format!("Anti-Bypass Shield: {}", res));
        res
    }
}
