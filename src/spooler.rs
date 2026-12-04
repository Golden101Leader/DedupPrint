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
pub fn install_virtual_printer(route_id: Option<&str>, gate_name: &str, listen_port: u16, source_printer: &str) -> String {
    let target_name = gate_name.trim();
    if !crate::settings::valid_gate_queue_name(target_name) {
        return if crate::settings::is_en() { "Invalid virtual printer name (ASCII letters, digits, space, . _ -, max 64 chars)." } else { "اسم الطابعة الوهمية غير صالح (يُسمح بالأحرف الإنجليزية والأرقام والمسافة و . _ - بحد أقصى 64 حرفاً)." }.into();
    }
    if listen_port == 0 {
        return if crate::settings::is_en() { "Invalid local port number." } else { "رقم المنفذ المحلي غير صالح." }.into();
    }

    let src = source_printer.trim();
    if src.is_empty() {
        return if crate::settings::is_en() { "Please select a Driver Source printer from the list first." } else { "يرجى اختيار الطابعة المصدر من القائمة أولاً لأخذ تعريفها (الدرايفر)." }.into();
    }
    if src.eq_ignore_ascii_case(target_name) {
        return if crate::settings::is_en() { "Cannot select the virtual printer itself as the driver source." } else { "لا يمكن اختيار الطابعة الوهمية نفسها كطابعة مصدر للتعريف." }.into();
    }

    // Persist chosen virtual printer name / port / source onto matching route if present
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
    let outp_str = outp.to_string_lossy().replace('\'', "''");
    let qname = target_name.replace('\'', "''");
    let src_esc = src.replace('\'', "''");
    let en = crate::settings::is_en();
    let not_found_msg = if en {
        format!("Selected printer ({}) was not found or has no driver installed.", src_esc)
    } else {
        format!("لم يُعثر على الطابعة المحددة ({}) أو لا يوجد لها تعريف مثبت.", src_esc)
    };
    let ok_prefix = if en {
        format!("OK: Virtual printer ({}) created/updated on port ", qname)
    } else {
        format!("OK: تم إنشاء/تحديث الطابعة الوهمية ({}) على المنفذ ", qname)
    };
    let ok_mid = if en {
        format!(" using driver from ({}): ", src_esc)
    } else {
        format!(" باستخدام تعريف الطابعة ({}): ", src_esc)
    };

    let script = format!(
        "$ErrorActionPreference='Stop'\n\
         $out='{out}'\n\
         try {{\n\
           $prn = Get-Printer | Where-Object {{ $_.Name -eq '{src}' }} | Select-Object -First 1\n\
           if (-not $prn -or -not $prn.DriverName) {{ throw '{not_found_msg}' }}\n\
           $drvName = $prn.DriverName\n\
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
        port = listen_port,
        not_found_msg = not_found_msg,
        ok_prefix = ok_prefix,
        ok_mid = ok_mid
    );

    let utf16: Vec<u8> = script.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    let enc = B64.encode(&utf16);
    let args = format!("-NoProfile -NonInteractive -WindowStyle Hidden -EncodedCommand {}", enc);

    let launch = format!(
        "Start-Process -FilePath 'powershell.exe' -ArgumentList '{}' -Verb RunAs -WindowStyle Hidden -Wait",
        args
    );
    let _ = run_ps_hidden(&launch);

    let res = fs::read_to_string(&outp)
        .map(|s| s.trim_start_matches('\u{FEFF}').trim().to_string())
        .unwrap_or_else(|_| if crate::settings::is_en() { "UAC canceled or setup produced no output." } else { "تم إلغاء UAC أو لم تُنتج عملية التهيئة نتيجة." }.into());
    let _ = fs::remove_file(&outp);
    crate::log::add_bi("GATE", &format!("[{}] تهيئة الطابعة الوهمية: {}", target_name, res), &format!("[{}] Virtual printer setup: {}", target_name, res));
    res
}

static TASK_INSTALLED: std::sync::atomic::AtomicBool = AtomicBool::new(false);
static TASK_CHECKED: std::sync::atomic::AtomicBool = AtomicBool::new(false);

pub fn is_scheduled_task_installed() -> bool {
    if !TASK_CHECKED.swap(true, Ordering::Relaxed) {
        refresh_scheduled_task_status();
    }
    TASK_INSTALLED.load(Ordering::Relaxed)
}

pub fn refresh_scheduled_task_status() -> bool {
    #[cfg(windows)]
    {
        let ps = "if (Get-ScheduledTask -TaskName 'DedupPrint_AutoStart' -ErrorAction SilentlyContinue) { 'YES' } else { 'NO' }";
        let installed = run_ps_hidden(ps).map(|s| s.trim() == "YES").unwrap_or(false);
        TASK_INSTALLED.store(installed, Ordering::Relaxed);
        TASK_CHECKED.store(true, Ordering::Relaxed);
        installed
    }
    #[cfg(not(windows))]
    {
        TASK_CHECKED.store(true, Ordering::Relaxed);
        false
    }
}

/// Installs a Windows Task Scheduler task (At Logon for all users, 15s delay, no 72h limit, battery-safe, auto-restart on failure).
pub fn install_scheduled_task() -> String {
    let exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(e) => return if crate::settings::is_en() { format!("Could not resolve current executable path: {}", e) } else { format!("تعذر تحديد مسار البرنامج الحالي: {}", e) },
    };
    let exe_str = exe.to_string_lossy().replace('\'', "''");
    let dir_str = exe
        .parent()
        .map(|p| p.to_string_lossy().replace('\'', "''"))
        .unwrap_or_default();

    let id: u64 = rand::random();
    let outp = std::env::temp_dir().join(format!("dedupprint_task_{:016x}.txt", id));
    let outp_str = outp.to_string_lossy().replace('\'', "''");
    let task_ok_msg = if crate::settings::is_en() {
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

    let utf16: Vec<u8> = script.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    let enc = B64.encode(&utf16);
    let args = format!("-NoProfile -NonInteractive -WindowStyle Hidden -EncodedCommand {}", enc);
    let launch = format!(
        "Start-Process -FilePath 'powershell.exe' -ArgumentList '{}' -Verb RunAs -WindowStyle Hidden -Wait",
        args
    );
    let _ = run_ps_hidden(&launch);

    let res = fs::read_to_string(&outp)
        .map(|s| s.trim_start_matches('\u{FEFF}').trim().to_string())
        .unwrap_or_else(|_| if crate::settings::is_en() { "UAC canceled or task installation produced no output." } else { "تم إلغاء UAC أو لم تُنتج عملية التثبيت نتيجة." }.into());
    let _ = fs::remove_file(&outp);
    let _ = refresh_scheduled_task_status();
    crate::log::add_bi("GATE", &format!("جدولة ويندوز (Task Scheduler): {}", res), &format!("Windows Task Scheduler: {}", res));
    res
}

/// Removes the Windows Task Scheduler task with UAC elevation.
pub fn remove_scheduled_task() -> String {
    let id: u64 = rand::random();
    let outp = std::env::temp_dir().join(format!("dedupprint_taskrm_{:016x}.txt", id));
    let outp_str = outp.to_string_lossy().replace('\'', "''");
    let task_rm_ok = if crate::settings::is_en() {
        "OK: Scheduled task (DedupPrint_AutoStart) removed successfully."
    } else {
        "OK: تم حذف المهمة المجدولة (DedupPrint_AutoStart) بنجاح."
    };
    let task_rm_none = if crate::settings::is_en() {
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

    let utf16: Vec<u8> = script.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    let enc = B64.encode(&utf16);
    let args = format!("-NoProfile -NonInteractive -WindowStyle Hidden -EncodedCommand {}", enc);
    let launch = format!(
        "Start-Process -FilePath 'powershell.exe' -ArgumentList '{}' -Verb RunAs -WindowStyle Hidden -Wait",
        args
    );
    let _ = run_ps_hidden(&launch);

    let res = fs::read_to_string(&outp)
        .map(|s| s.trim_start_matches('\u{FEFF}').trim().to_string())
        .unwrap_or_else(|_| if crate::settings::is_en() { "UAC canceled or task removal produced no output." } else { "تم إلغاء UAC أو لم تُنتج عملية الحذف نتيجة." }.into());
    let _ = fs::remove_file(&outp);
    let _ = refresh_scheduled_task_status();
    crate::log::add_bi("GATE", &format!("إزالة جدولة ويندوز: {}", res), &format!("Removed Windows Task Scheduler: {}", res));
    res
}
