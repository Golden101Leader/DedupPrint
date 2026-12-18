use base64::{engine::general_purpose::STANDARD as B64, Engine};
use pbkdf2::pbkdf2_hmac;
use rand::RngCore;
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PrinterRoute {
    pub id: String,
    pub enabled: bool,
    pub gate_queue_name: String,
    pub listen_port: u16,
    pub driver_source_printer: String,
    pub target_mode: String,          // "Ip" | "Windows"
    pub printer_ip: String,
    pub printer_port: u16,
    pub protocol: String,             // "Raw" | "Lpr" | "Ipp"
    pub lpr_port: u16,
    pub lpr_queue: String,
    pub ipp_port: u16,
    pub ipp_path: String,
    pub fallback_enabled: bool,
    pub windows_printer_name: String,
    pub snmp_community: String,
    pub cooldown_minutes: u32,
    pub is_color: bool,
}

impl Default for PrinterRoute {
    fn default() -> Self {
        Self {
            id: "route_1".to_string(),
            enabled: true,
            gate_queue_name: "DedupPrint".to_string(),
            listen_port: 9100,
            driver_source_printer: String::new(),
            target_mode: "Ip".to_string(),
            printer_ip: String::new(),
            printer_port: 9100,
            protocol: "Raw".to_string(),
            lpr_port: 515,
            lpr_queue: "lp".to_string(),
            ipp_port: 631,
            ipp_path: "/ipp/print".to_string(),
            fallback_enabled: false,
            windows_printer_name: String::new(),
            snmp_community: "public".to_string(),
            cooldown_minutes: 0,
            is_color: false,
        }
    }
}

impl PrinterRoute {
    pub fn use_windows_printer(&self) -> bool {
        self.target_mode == "Windows"
    }

    pub fn effective_cooldown(&self, global_mins: u32) -> u32 {
        if self.cooldown_minutes > 0 { self.cooldown_minutes } else { global_mins }
    }

    pub fn active_ip_port(&self) -> u16 {
        match self.protocol.as_str() {
            "Lpr" => self.lpr_port,
            "Ipp" => self.ipp_port,
            _ => self.printer_port,
        }
    }


    pub fn target_label_lang(&self, en: bool) -> String {
        if self.use_windows_printer() {
            if self.windows_printer_name.trim().is_empty() {
                return if en { "Windows printer not selected" } else { "طابعة ويندوز غير محددة" }.to_string();
            }
            return if en {
                format!("Windows Printer: {}", self.windows_printer_name)
            } else {
                format!("طابعة ويندوز: {}", self.windows_printer_name)
            };
        }
        let ip = canonical_ip(&self.printer_ip);
        if ip.is_empty() {
            return if en { "Not configured yet" } else { "غير مضبوطة بعد" }.to_string();
        }
        let base = match self.protocol.as_str() {
            "Lpr" => format!("LPR {}:{}/{}", ip, self.lpr_port, self.lpr_queue),
            "Ipp" => format!("IPP {}:{}{}", ip, self.ipp_port, self.ipp_path),
            _ => format!("RAW {}:{}", ip, self.printer_port),
        };
        if self.fallback_enabled {
            if en { format!("{} (+fallback)", base) } else { format!("{} (+احتياطي)", base) }
        } else {
            base
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct HiddenPrinterBackup {
    pub name: String,
    pub driver_name: String,
    pub port_name: String,
    pub device_uri: String,
}

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct MonthlyStat {
    pub month: String,     // YYYY-MM
    pub gate_id: String,
    pub gate_name: String,
    pub printed: u64,
    pub blocked: u64,
}

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct DailyStat {
    pub date: String,      // YYYY-MM-DD
    pub gate_id: String,
    pub gate_name: String,
    pub printed: u64,
    pub blocked: u64,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub routes: Vec<PrinterRoute>,
    // Legacy single-route fields kept for automatic v6/v7 settings.json migration
    pub listen_port: u16,
    pub printer_ip: String,
    pub printer_port: u16,
    pub cooldown_minutes: u32,
    pub spooler_guard: bool,
    pub spooler_max_age_minutes: u32,
    pub toasts: bool,
    pub auto_start: bool,
    pub dump_jobs: bool,
    pub snmp_community: String,
    pub snmp_interval_sec: u32,
    pub gate_queue_name: String,
    pub driver_source_printer: String,
    pub target_mode: String,
    pub windows_printer_name: String,
    pub dedup_enabled: bool,
    pub protocol: String,
    pub lpr_port: u16,
    pub lpr_queue: String,
    pub ipp_port: u16,
    pub ipp_path: String,
    pub fallback_enabled: bool,
    pub pwd_salt: String,
    pub pwd_hash: String,
    pub pwd_iter: u32,
    pub lang: String,
    pub total_printed: u64,
    pub total_blocked: u64,
    pub cost_per_sheet: f64,
    pub cost_per_sheet_color: f64,
    pub currency: String,
    pub last_export_name: String,
    pub hidden_printers: Vec<HiddenPrinterBackup>,
    pub monthly_stats: Vec<MonthlyStat>,
    pub daily_stats: Vec<DailyStat>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            routes: vec![PrinterRoute::default()],
            listen_port: 9100,
            printer_ip: String::new(),
            printer_port: 9100,
            cooldown_minutes: 60,
            spooler_guard: true,
            spooler_max_age_minutes: 5,
            toasts: true,
            auto_start: true,
            dump_jobs: false,
            snmp_community: "public".to_string(),
            snmp_interval_sec: 15,
            gate_queue_name: "DedupPrint".to_string(),
            driver_source_printer: String::new(),
            target_mode: "Ip".to_string(),
            windows_printer_name: String::new(),
            dedup_enabled: true,
            protocol: "Raw".to_string(),
            lpr_port: 515,
            lpr_queue: "lp".to_string(),
            ipp_port: 631,
            ipp_path: "/ipp/print".to_string(),
            fallback_enabled: false,
            pwd_salt: String::new(),
            pwd_hash: String::new(),
            pwd_iter: 200_000,
            lang: "ar".to_string(),
            total_printed: 0,
            total_blocked: 0,
            cost_per_sheet: 1.0,
            cost_per_sheet_color: 5.0,
            currency: "ج.م".to_string(),
            last_export_name: "DedupPrint_Analytics".to_string(),
            hidden_printers: Vec::new(),
            monthly_stats: Vec::new(),
            daily_stats: Vec::new(),
        }
    }
}

impl AppSettings {
    pub fn ensure_routes(&mut self) {
        if self.routes.is_empty() {
            self.routes.push(PrinterRoute {
                id: "route_1".to_string(),
                enabled: true,
                gate_queue_name: if self.gate_queue_name.trim().is_empty() {
                    "DedupPrint".to_string()
                } else {
                    self.gate_queue_name.clone()
                },
                listen_port: if self.listen_port == 0 { 9100 } else { self.listen_port },
                driver_source_printer: self.driver_source_printer.clone(),
                target_mode: self.target_mode.clone(),
                printer_ip: self.printer_ip.clone(),
                printer_port: if self.printer_port == 0 { 9100 } else { self.printer_port },
                protocol: self.protocol.clone(),
                lpr_port: if self.lpr_port == 0 { 515 } else { self.lpr_port },
                lpr_queue: self.lpr_queue.clone(),
                ipp_port: if self.ipp_port == 0 { 631 } else { self.ipp_port },
                ipp_path: self.ipp_path.clone(),
                fallback_enabled: self.fallback_enabled,
                windows_printer_name: self.windows_printer_name.clone(),
                snmp_community: if self.snmp_community.trim().is_empty() {
                    "public".to_string()
                } else {
                    self.snmp_community.clone()
                },
                cooldown_minutes: 0,
                is_color: false,
            });
        }
        // Ensure unique non-empty IDs
        for (idx, r) in self.routes.iter_mut().enumerate() {
            if r.id.trim().is_empty() {
                r.id = format!("route_{}", idx + 1);
            }
        }
        // Sync legacy fields from route 0 for backward compatibility
        if let Some(first) = self.routes.first().cloned() {
            self.listen_port = first.listen_port;
            self.printer_ip = first.printer_ip;
            self.printer_port = first.printer_port;
            self.snmp_community = first.snmp_community;
            self.gate_queue_name = first.gate_queue_name;
            self.driver_source_printer = first.driver_source_printer;
            self.target_mode = first.target_mode;
            self.windows_printer_name = first.windows_printer_name;
            self.protocol = first.protocol;
            self.lpr_port = first.lpr_port;
            self.lpr_queue = first.lpr_queue;
            self.ipp_port = first.ipp_port;
            self.ipp_path = first.ipp_path;
            self.fallback_enabled = first.fallback_enabled;
        }
    }

    pub fn effective_routes(&self) -> Vec<PrinterRoute> {
        if !self.routes.is_empty() {
            return self.routes.clone();
        }
        let mut copy = self.clone();
        copy.ensure_routes();
        copy.routes
    }

    pub fn all_gate_names_lower(&self) -> Vec<String> {
        self.effective_routes()
            .into_iter()
            .map(|r| r.gate_queue_name.trim().to_lowercase())
            .filter(|n| !n.is_empty())
            .collect()
    }

    pub fn route_by_port(&self, port: u16) -> Option<PrinterRoute> {
        self.effective_routes().into_iter().find(|r| r.listen_port == port)
    }

    pub fn route_by_id(&self, id: &str) -> Option<PrinterRoute> {
        self.effective_routes().into_iter().find(|r| r.id == id)
    }
}

static CFG: OnceLock<RwLock<AppSettings>> = OnceLock::new();

fn cfg_lock() -> &'static RwLock<AppSettings> {
    CFG.get_or_init(|| RwLock::new(AppSettings::default()))
}

pub fn data_dir() -> PathBuf {
    #[cfg(windows)]
    {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        return base.join("DedupPrint");
    }
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| std::env::temp_dir());
        return home.join("Library").join("Application Support").join("DedupPrint");
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
            return PathBuf::from(xdg).join("DedupPrint");
        }
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| std::env::temp_dir());
        home.join(".config").join("DedupPrint")
    }
}

fn settings_file() -> PathBuf {
    data_dir().join("settings.json")
}

pub fn get() -> AppSettings {
    cfg_lock().read().unwrap().clone()
}

static TAMPER_DETECTED: AtomicBool = AtomicBool::new(false);

pub fn tamper_detected() -> bool {
    TAMPER_DETECTED.load(Ordering::Relaxed)
}

pub fn clear_tamper_flag() {
    TAMPER_DETECTED.store(false, Ordering::Relaxed);
}

pub fn record_monthly_stat(gate_id: &str, gate_name: &str, printed: bool) {
    let month = crate::log::current_month();
    let today = crate::log::current_date();
    let mut s = get();
    let (pd, bd) = if printed { (1u64, 0u64) } else { (0u64, 1u64) };
    s.total_printed = s.total_printed.saturating_add(pd);
    s.total_blocked = s.total_blocked.saturating_add(bd);
    if let Some(m) = s.monthly_stats.iter_mut().find(|x| x.month == month && x.gate_id == gate_id) {
        m.gate_name = gate_name.to_string();
        m.printed = m.printed.saturating_add(pd);
        m.blocked = m.blocked.saturating_add(bd);
    } else {
        s.monthly_stats.push(MonthlyStat {
            month,
            gate_id: gate_id.to_string(),
            gate_name: gate_name.to_string(),
            printed: pd,
            blocked: bd,
        });
        if s.monthly_stats.len() > 240 {
            let drain_n = s.monthly_stats.len() - 240;
            s.monthly_stats.drain(0..drain_n);
        }
    }
    if let Some(d) = s.daily_stats.iter_mut().find(|x| x.date == today && x.gate_id == gate_id) {
        d.gate_name = gate_name.to_string();
        d.printed = d.printed.saturating_add(pd);
        d.blocked = d.blocked.saturating_add(bd);
    } else {
        s.daily_stats.push(DailyStat {
            date: today,
            gate_id: gate_id.to_string(),
            gate_name: gate_name.to_string(),
            printed: pd,
            blocked: bd,
        });
        if s.daily_stats.len() > 730 {
            let drain_n = s.daily_stats.len() - 730;
            s.daily_stats.drain(0..drain_n);
        }
    }
    set_and_save(s);
}

pub fn set_and_save(mut next: AppSettings) {
    next.ensure_routes();
    if next.lang != "en" {
        next.lang = "ar".to_string();
    }
    {
        let mut w = cfg_lock().write().unwrap();
        *w = next.clone();
    }
    let dir = data_dir();
    let _ = fs::create_dir_all(&dir);
    let tmp = settings_file().with_extension("json.tmp");
    if let Ok(payload) = serde_json::to_string(&next) {
        if let Ok(sealed) = crate::integrity::seal_json("settings", &payload) {
            if fs::write(&tmp, sealed).is_ok() {
                let _ = fs::rename(&tmp, settings_file());
            }
        }
    }
}

pub fn factory_reset_disk() {
    let dir = data_dir();
    let _ = fs::remove_file(dir.join("settings.json"));
    let _ = fs::remove_file(dir.join("locks.json"));
    let mut w = cfg_lock().write().unwrap();
    *w = AppSettings::default();
}

pub fn load() {
    let _ = fs::create_dir_all(data_dir());
    let path = settings_file();
    if !path.exists() {
        return;
    }
    let Ok(txt) = fs::read_to_string(&path) else { return };
    match crate::integrity::unseal_json("settings", &txt) {
        crate::integrity::UnsealResult::Ok(payload) => {
            if let Ok(mut s) = serde_json::from_str::<AppSettings>(&payload) {
                s.ensure_routes();
                let mut w = cfg_lock().write().unwrap();
                *w = s;
                return;
            }
            // Valid HMAC signature, only schema parse failed -> backup without wiping or false tamper alert
            let _ = fs::copy(&path, path.with_extension("json.bak"));
            crate::log::add_bi(
                "GATE",
                "تعذر قراءة بعض حقول ملف الإعدادات وتم حفظ نسخة احتياطية settings.json.bak.",
                "Could not parse settings.json schema; saved backup settings.json.bak.",
            );
            return;
        }
        crate::integrity::UnsealResult::Tampered => {}
    }
    // Tampering or unsealed manual modification detected -> wipe ALL settings & locks (no partial password bypass!)
    TAMPER_DETECTED.store(true, Ordering::Relaxed);
    factory_reset_disk();
    crate::log::add_bi(
        "GATE",
        "تنبيه أمني: تم اكتشاف تعديل يدوي غير مصرح به في ملف الإعدادات — تم مسح جميع الإعدادات وإعادة الضبط للمصنع.",
        "Security alert: manual tampering detected in settings.json — all settings wiped (Factory Reset).",
    );
}

pub fn is_en() -> bool {
    get().lang == "en"
}

pub fn normalize_digits(s: &str) -> String {
    s.chars().map(|c| match c {
        '\u{0660}'..='\u{0669}' => char::from(b'0' + (c as u32 - 0x0660) as u8),
        '\u{06F0}'..='\u{06F9}' => char::from(b'0' + (c as u32 - 0x06F0) as u8),
        _ => c,
    }).collect()
}

pub fn has_password() -> bool {
    !get().pwd_hash.is_empty()
}

pub fn set_password(pwd: &str) {
    let mut s = get();
    let mut salt = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut salt);
    let mut out = [0u8; 32];
    let iters = s.pwd_iter.max(200_000);
    pbkdf2_hmac::<Sha256>(pwd.as_bytes(), &salt, iters, &mut out);
    s.pwd_iter = iters;
    s.pwd_salt = B64.encode(salt);
    s.pwd_hash = B64.encode(out);
    set_and_save(s);
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() { return false; }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub fn check_password(pwd: &str) -> bool {
    let s = get();
    if s.pwd_hash.is_empty() { return false; }
    let Ok(salt) = B64.decode(&s.pwd_salt) else { return false };
    let Ok(expected) = B64.decode(&s.pwd_hash) else { return false };
    let mut out = [0u8; 32];
    pbkdf2_hmac::<Sha256>(pwd.as_bytes(), &salt, s.pwd_iter.max(10_000), &mut out);
    constant_time_eq(&out, &expected)
}

// =========================================================================
// LoginThrottle: exponential lockout (1, 2, 4, 8, 16, up to 30 min after 5 fails)
// =========================================================================
struct ThrottleState {
    fails: u32,
    locked_until: Option<Instant>,
}

static THROTTLE: OnceLock<Mutex<ThrottleState>> = OnceLock::new();

fn throttle() -> &'static Mutex<ThrottleState> {
    THROTTLE.get_or_init(|| Mutex::new(ThrottleState { fails: 0, locked_until: None }))
}

pub fn remaining_lock_secs() -> Option<u64> {
    let st = throttle().lock().unwrap();
    let until = st.locked_until?;
    let now = Instant::now();
    if until > now { Some((until - now).as_secs().max(1)) } else { None }
}

pub fn record_login_failure() -> Option<u64> {
    let (count, mins) = {
        let mut st = throttle().lock().unwrap();
        st.fails = st.fails.saturating_add(1);
        let m = if st.fails >= 5 {
            let shift = (st.fails - 5).min(5);
            let mins = (1u64 << shift).min(30);
            st.locked_until = Some(Instant::now() + Duration::from_secs(mins * 60));
            Some(mins)
        } else {
            None
        };
        (st.fails, m)
    };
    if let Some(m) = mins {
        crate::log::add_bi("GATE", &format!("قفل أمني لتسجيل الدخول لمدة {} دقيقة بعد {} محاولات فاشلة.", m, count), &format!("Login locked for {} min after {} failed attempts.", m, count));
    } else {
        crate::log::add_bi("GATE", &format!("محاولة دخول فاشلة ({}/5).", count), &format!("Failed login attempt ({}/5).", count));
    }
    mins
}

pub fn record_login_success() {
    let mut st = throttle().lock().unwrap();
    st.fails = 0;
    st.locked_until = None;
}

pub fn valid_gate_queue_name(name: &str) -> bool {
    static RX: OnceLock<Regex> = OnceLock::new();
    let rx = RX.get_or_init(|| Regex::new(r"^[A-Za-z0-9 _.\-]{1,64}$").unwrap());
    let t = name.trim();
    !t.is_empty() && rx.is_match(t)
}

// =========================================================================
// IP / Port Validation
// =========================================================================
fn dotted_rx() -> &'static Regex {
    static RX: OnceLock<Regex> = OnceLock::new();
    RX.get_or_init(|| Regex::new(r"^[0-9]{1,3}(\.[0-9]{1,3}){3}$").unwrap())
}

fn octets(ip: &str) -> Option<[u8; 4]> {
    let norm = normalize_digits(ip);
    let t = norm.trim();
    if !dotted_rx().is_match(t) { return None; }
    let parts: Vec<&str> = t.split('.').collect();
    if parts.len() != 4 { return None; }
    let mut o = [0u8; 4];
    for (i, p) in parts.iter().enumerate() {
        let v: u16 = p.parse().ok()?;
        if v > 255 { return None; }
        o[i] = v as u8;
    }
    Some(o)
}

pub fn canonical_ip(ip: &str) -> String {
    match octets(ip) {
        Some(o) => format!("{}.{}.{}.{}", o[0], o[1], o[2], o[3]),
        None => String::new(),
    }
}

pub fn wsd_warning(port: u16) -> Option<String> {
    if matches!(port, 53000 | 5357 | 3702) {
        if is_en() {
            Some(format!("Port {} is a WSD port and does not accept RAW printing. Standard RAW port is 9100.", port))
        } else {
            Some(format!("المنفذ {} هو منفذ WSD ولا يقبل الطباعة الخام. منفذ الطباعة الخام (RAW) هو 9100.", port))
        }
    } else {
        None
    }
}

pub fn validate_ip_port(ip: &str, port: u16) -> Result<String, String> {
    let en = is_en();
    let Some(o) = octets(ip) else {
        return Err(if en {
            "Invalid IP address (expected format: x.x.x.x, each 0-255).".to_string()
        } else {
            "عنوان IP غير صالح (الصيغة المطلوبة x.x.x.x وكل رقم بين 0 و 255).".to_string()
        });
    };
    if o[0] == 127 {
        return Err(if en {
            "Cannot route printing to loopback 127.x.x.x (print loop).".to_string()
        } else {
            "لا يمكن توجيه الطباعة إلى العنوان المحلي (حلقة مغلقة).".to_string()
        });
    }
    if o[0] == 0 || o[0] >= 224 {
        return Err(if en {
            "Invalid IP address for a target printer.".to_string()
        } else {
            "عنوان IP غير صالح كوجهة طابعة.".to_string()
        });
    }
    if port == 0 {
        return Err(if en {
            "Invalid port number.".to_string()
        } else {
            "رقم المنفذ غير صالح.".to_string()
        });
    }
    Ok(format!("{}.{}.{}.{}", o[0], o[1], o[2], o[3]))
}

// =========================================================================
// Windows HKCU\Run AutoStart (pure Win32 advapi32 FFI, no external crate)
// =========================================================================
#[cfg(windows)]
mod win_reg {
    use super::*;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;

    const HKEY_CURRENT_USER: isize = 0x80000001u32 as isize;
    const KEY_READ: u32 = 0x20019;
    const KEY_WRITE: u32 = 0x20006;
    const REG_SZ: u32 = 1;

    #[link(name = "advapi32")]
    extern "system" {
        fn RegOpenKeyExW(hkey: isize, sub: *const u16, opt: u32, sam: u32, res: *mut isize) -> i32;
        fn RegSetValueExW(hkey: isize, name: *const u16, res: u32, typ: u32, data: *const u8, len: u32) -> i32;
        fn RegDeleteValueW(hkey: isize, name: *const u16) -> i32;
        fn RegQueryValueExW(hkey: isize, name: *const u16, res: *mut u32, typ: *mut u32, data: *mut u8, len: *mut u32) -> i32;
        fn RegCloseKey(hkey: isize) -> i32;
    }

    fn wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    pub fn apply(on: bool) {
        let sub = wide(r"Software\Microsoft\Windows\CurrentVersion\Run");
        let val = wide("DedupPrint");
        let mut hk: isize = 0;
        unsafe {
            if RegOpenKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, KEY_WRITE, &mut hk) != 0 {
                return;
            }
            if on {
                if let Ok(exe) = std::env::current_exe() {
                    let cmd = wide(&format!("\"{}\" --tray", exe.display()));
                    RegSetValueExW(hk, val.as_ptr(), 0, REG_SZ, cmd.as_ptr() as *const u8, (cmd.len() * 2) as u32);
                }
            } else {
                RegDeleteValueW(hk, val.as_ptr());
            }
            RegCloseKey(hk);
        }
    }

    pub fn sync_if_missing() {
        if !get().auto_start { return; }
        let sub = wide(r"Software\Microsoft\Windows\CurrentVersion\Run");
        let val = wide("DedupPrint");
        let mut hk: isize = 0;
        unsafe {
            if RegOpenKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, KEY_READ | KEY_WRITE, &mut hk) != 0 {
                return;
            }
            let mut buf = [0u16; 512];
            let mut len = (buf.len() * 2) as u32;
            let mut typ = 0u32;
            let rc = RegQueryValueExW(hk, val.as_ptr(), ptr::null_mut(), &mut typ, buf.as_mut_ptr() as *mut u8, &mut len);
            let need_update = if rc != 0 {
                true
            } else {
                let n = (len as usize / 2).saturating_sub(1);
                let cur = String::from_utf16_lossy(&buf[..n]);
                let old_path = if let Some(rest) = cur.trim().strip_prefix('"') {
                    rest.split('"').next().unwrap_or("")
                } else {
                    cur.trim().split(' ').next().unwrap_or("")
                };
                !std::path::Path::new(old_path).exists()
            };
            if need_update {
                if let Ok(exe) = std::env::current_exe() {
                    let cmd = wide(&format!("\"{}\" --tray", exe.display()));
                    RegSetValueExW(hk, val.as_ptr(), 0, REG_SZ, cmd.as_ptr() as *const u8, (cmd.len() * 2) as u32);
                    crate::log::add_bi("GATE", "تم تحديث مسار التشغيل التلقائي إلى المسار الحالي.", "Updated auto-start registry path to current executable.");
                }
            }
            RegCloseKey(hk);
        }
    }
}

pub fn apply_auto_start(on: bool) {
    #[cfg(windows)]
    win_reg::apply(on);
    #[cfg(not(windows))]
    let _ = on;
}

pub fn sync_auto_start_if_missing() {
    #[cfg(windows)]
    win_reg::sync_if_missing();
}
