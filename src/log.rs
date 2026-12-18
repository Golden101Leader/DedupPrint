use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

#[derive(Clone, serde::Serialize)]
pub struct LogEntry {
    pub time: String,
    pub source: String,
    pub message: String,
}

#[derive(Clone)]
struct StoredLog {
    time: String,
    source: String,
    msg_ar: String,
    msg_en: String,
}

struct LogState {
    items: Vec<StoredLog>,
    last_prune_day: String,
}

static STATE: OnceLock<Mutex<LogState>> = OnceLock::new();
static FILE_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

fn state() -> &'static Mutex<LogState> {
    STATE.get_or_init(|| {
        Mutex::new(LogState {
            items: Vec::with_capacity(512),
            last_prune_day: String::new(),
        })
    })
}

fn file_lock() -> &'static Mutex<()> {
    FILE_LOCK.get_or_init(|| Mutex::new(()))
}

#[cfg(windows)]
mod win_time {
    #[repr(C)]
    pub struct SystemTimeW {
        pub year: u16,
        pub month: u16,
        pub day_of_week: u16,
        pub day: u16,
        pub hour: u16,
        pub minute: u16,
        pub second: u16,
        pub millis: u16,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetLocalTime(st: *mut SystemTimeW);
    }

    pub fn local_parts() -> (u16, u16, u16, u16, u16, u16, u16) {
        unsafe {
            let mut st = std::mem::zeroed::<SystemTimeW>();
            GetLocalTime(&mut st);
            (st.year, st.month, st.day, st.hour, st.minute, st.second, st.millis)
        }
    }
}

#[cfg(not(windows))]
mod win_time {
    pub fn local_parts() -> (u16, u16, u16, u16, u16, u16, u16) {
        let dur = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        let secs = dur.as_secs();
        let ms = dur.subsec_millis() as u16;
        let z = (secs / 86400) as i64 + 719468;
        let era = if z >= 0 { z } else { z - 146096 } / 146097;
        let doe = (z - era * 146097) as u64;
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
        let y = (yoe as i64) + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let mo = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = if mo <= 2 { y + 1 } else { y };
        let h = ((secs / 3600) % 24) as u16;
        let mi = ((secs / 60) % 60) as u16;
        let s = (secs % 60) as u16;
        (year as u16, mo as u16, d as u16, h, mi, s, ms)
    }
}

pub fn now_hms() -> String {
    let (_, _, _, h, mi, s, _) = win_time::local_parts();
    format!("{:02}:{:02}:{:02}", h, mi, s)
}

pub fn current_date() -> String {
    let (y, mo, d, _, _, _, _) = win_time::local_parts();
    format!("{:04}-{:02}-{:02}", y, mo, d)
}

pub fn current_month() -> String {
    let (y, mo, _, _, _, _, _) = win_time::local_parts();
    format!("{:04}-{:02}", y, mo)
}

pub fn now_stamp() -> String {
    let (y, mo, d, h, mi, s, ms) = win_time::local_parts();
    format!("{:04}{:02}{:02}_{:02}{:02}{:02}_{:03}", y, mo, d, h, mi, s, ms)
}


pub fn add_bi(src: &str, ar: &str, en: &str) {
    let (y, mo, d, h, mi, s, _) = win_time::local_parts();
    let day = format!("{:04}-{:02}-{:02}", y, mo, d);
    let hms = format!("{:02}:{:02}:{:02}", h, mi, s);
    let full = format!("{} {}", day, hms);

    let entry = StoredLog {
        time: full,
        source: src.to_string(),
        msg_ar: ar.to_string(),
        msg_en: en.to_string(),
    };

    let need_prune = {
        let mut st = state().lock().unwrap();
        st.items.push(entry);
        if st.items.len() > 6000 {
            st.items.drain(0..1000);
        }
        if st.last_prune_day != day {
            st.last_prune_day = day.clone();
            true
        } else {
            false
        }
    };

    let disk_msg = if crate::settings::is_en() { en } else { ar };
    let _fg = file_lock().lock().unwrap();
    let log_dir = crate::settings::data_dir().join("logs");
    let _ = fs::create_dir_all(&log_dir);
    let log_file = log_dir.join(format!("{}.log", day));
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&log_file) {
        let _ = writeln!(f, "{}\t[{}]\t{}", hms, src, disk_msg);
    }
    if need_prune {
        prune_old_files(&log_dir, 30 * 24 * 3600, Some("log"));
        prune_dumps_now();
    }
}

pub fn prune_dumps_now() {
    let dump_dir = crate::settings::data_dir().join("dumps");
    prune_old_files(&dump_dir, 24 * 3600, None);
}

fn prune_old_files(dir: &PathBuf, max_age_secs: u64, ext_filter: Option<&str>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let Ok(now) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) else { return };
    for ent in rd.flatten() {
        let p = ent.path();
        if !p.is_file() { continue; }
        if let Some(ext) = ext_filter {
            if p.extension().and_then(|e| e.to_str()) != Some(ext) { continue; }
        }
        if let Ok(meta) = ent.metadata() {
            if let Ok(modified) = meta.modified() {
                if let Ok(m_ts) = modified.duration_since(std::time::UNIX_EPOCH) {
                    if now.as_secs().saturating_sub(m_ts.as_secs()) > max_age_secs {
                        let _ = fs::remove_file(&p);
                    }
                }
            }
        }
    }
}

pub fn snapshot(source_filter: Option<&str>, query: Option<&str>) -> Vec<LogEntry> {
    let en = crate::settings::is_en();
    let st = state().lock().unwrap();
    let q = query.unwrap_or("").trim().to_lowercase();
    st.items
        .iter()
        .rev()
        .take(2000)
        .filter_map(|e| {
            if let Some(sf) = source_filter {
                if !sf.is_empty() {
                    let sfu = sf.to_ascii_uppercase();
                    let esu = e.source.to_ascii_uppercase();
                    let matched = match sfu.as_str() {
                        "SNMP" => esu.contains("SNMP"),
                        "SPOOLER" => esu.contains("SPOOLER"),
                        _ => esu == sfu,
                    };
                    if !matched { return None; }
                }
            }
            let msg = if en { &e.msg_en } else { &e.msg_ar };
            if !q.is_empty() && !msg.to_lowercase().contains(&q) { return None; }
            Some(LogEntry {
                time: e.time.clone(),
                source: e.source.clone(),
                message: msg.clone(),
            })
        })
        .collect()
}

pub fn classify_status_detail(msg: &str, en: bool) -> (&'static str, u8) {
    if msg.starts_with("مرفوض") || msg.starts_with("Blocked") {
        (if en { "Blocked" } else { "محظور" }, 3)
    } else if msg.contains("فشل") || msg.contains("انقطاع") || msg.contains("تلاعب") || msg.contains("تنبيه أمني") || msg.contains("Paper Jam") || msg.contains("Offline") || msg.contains("failed") {
        (if en { "Alert" } else { "تنبيه" }, 4)
    } else if msg.contains("تم الإرسال") || msg.contains("تمت الطباعة") || msg.contains("Forwarded") || msg.contains("was printed") || msg.contains("Printed") {
        (if en { "Printed" } else { "مطبوع" }, 1)
    } else if msg.contains("بنجاح") || msg.contains("successfully") {
        (if en { "Success" } else { "ناجح" }, 2)
    } else if en {
        ("Info", 0)
    } else {
        ("معلومة", 0)
    }
}

fn classify_status(msg: &str, en: bool) -> &'static str {
    classify_status_detail(msg, en).0
}

pub fn export_xlsx(source_filter: Option<&str>, query: Option<&str>) -> Vec<u8> {
    let mut list = snapshot(source_filter, query);
    list.reverse();
    let en = crate::settings::is_en();
    let rows: Vec<crate::xlsx::LogXlsxRow> = list
        .into_iter()
        .map(|e| {
            let clean = e.message
                .replace("OK: ", "")
                .replace("\r\n", " | ")
                .replace('\n', " | ")
                .replace('\r', " ");
            let (st_lbl, kind) = classify_status_detail(&clean, en);
            crate::xlsx::LogXlsxRow {
                time: e.time,
                source: e.source,
                status: st_lbl.to_string(),
                status_kind: kind,
                message: clean,
            }
        })
        .collect();
    crate::xlsx::build_logs_xlsx(en, &rows)
}

pub fn export_text(csv: bool, source_filter: Option<&str>, query: Option<&str>) -> String {
    let mut list = snapshot(source_filter, query);
    list.reverse();
    let en = crate::settings::is_en();
    let mut out = String::from("\u{FEFF}");
    if csv {
        out.push_str("sep=,\r\n");
        if en {
            out.push_str("Time,Source,Status,Message\r\n");
        } else {
            out.push_str("الوقت,المصدر,الحالة,الرسالة\r\n");
        }
        for e in list {
            let st = classify_status(&e.message, en);
            let flat = e.message
                .replace("OK: ", "")
                .replace("\r\n", " | ")
                .replace('\n', " | ")
                .replace('\r', " ");
            let esc = flat.replace('"', "\"\"");
            out.push_str(&format!("{},{},\"{}\",\"{}\"\r\n", e.time, e.source, st, esc));
        }
    } else {
        if en {
            out.push_str("==================== DedupPrint Event Logs ====================\r\n");
            out.push_str(&format!("Total Entries: {}\r\n", list.len()));
            out.push_str("===============================================================\r\n\r\n");
        } else {
            out.push_str("==================== سجل أحداث DedupPrint ====================\r\n");
            out.push_str(&format!("إجمالي السجلات: {}\r\n", list.len()));
            out.push_str("==============================================================\r\n\r\n");
        }
        for e in list {
            let st = classify_status(&e.message, en);
            let clean = e.message.replace("OK: ", "").replace("\r\n", " | ").replace('\n', " | ");
            out.push_str(&format!("{} | {:<12} | [{}] {}\r\n", e.time, e.source, st, clean));
        }
    }
    out
}
