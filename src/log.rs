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
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let h = ((secs / 3600) % 24) as u16;
        let m = ((secs / 60) % 60) as u16;
        let s = (secs % 60) as u16;
        (1970, 1, 1, h, m, s, 0)
    }
}

pub fn now_hms() -> String {
    let (_, _, _, h, mi, s, _) = win_time::local_parts();
    format!("{:02}:{:02}:{:02}", h, mi, s)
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
                if !sf.is_empty() && e.source != sf { return None; }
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

pub fn export_text(csv: bool, source_filter: Option<&str>, query: Option<&str>) -> String {
    let mut list = snapshot(source_filter, query);
    list.reverse();
    let mut out = String::from("\u{FEFF}");
    if csv {
        out.push_str("Time,Source,Message\r\n");
        for e in list {
            let esc = e.message.replace('"', "\"\"");
            out.push_str(&format!("{},{},\"{}\"\r\n", e.time, e.source, esc));
        }
    } else {
        for e in list {
            out.push_str(&format!("{}\t[{}]\t{}\r\n", e.time, e.source, e.message));
        }
    }
    out
}
