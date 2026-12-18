use crate::settings::PrinterRoute;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const MAX_JOB_BYTES: usize = 64 * 1024 * 1024;
const MAX_RECENT_BYTES: usize = 8 * 1024 * 1024;
const MAX_RECENT_COUNT: usize = 5;
const MAX_DUMP_COUNT: u32 = 5;
const MAX_CONCURRENT_CONNS: usize = 8;

#[derive(Clone)]
pub struct RecentJob {
    pub time_str: String,
    pub epoch_secs: u64,
    pub route_id: String,
    pub route_name: String,
    pub listen_port: u16,
    pub label: String,
    pub size_bytes: usize,
    pub data: Vec<u8>,
    pub sha_key: String,
}

#[derive(Serialize)]
pub struct RecentJobInfo {
    pub time: String,
    pub label: String,
    pub size_kb: String,
    pub sha_key: String,
    pub is_locked: bool,
}

struct GateState {
    locks: HashMap<String, u64>, // route|SHA:<sha> -> unix expiry secs
    pending: HashSet<String>,
    recent: Vec<RecentJob>,
    dump_count: u32,
    dump_started: Option<Instant>,
}

struct ConnSem {
    active: Mutex<usize>,
    cv: Condvar,
}

impl ConnSem {
    fn new() -> Self {
        Self { active: Mutex::new(0), cv: Condvar::new() }
    }
    fn acquire(&self) {
        let mut g = self.active.lock().unwrap();
        while *g >= MAX_CONCURRENT_CONNS {
            g = self.cv.wait(g).unwrap();
        }
        *g += 1;
    }
    fn release(&self) {
        let mut g = self.active.lock().unwrap();
        *g = g.saturating_sub(1);
        self.cv.notify_one();
    }
}

pub struct GateServer {
    state: Mutex<GateState>,
    disk_lock: Mutex<()>,
    sem: ConnSem,
    stop: AtomicBool,
    active_ports: Mutex<HashSet<u16>>,
    route_stops: Mutex<HashMap<u16, Arc<AtomicBool>>>,
}

fn now_epoch() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

impl GateServer {
    pub fn new() -> Arc<Self> {
        let srv = Arc::new(Self {
            state: Mutex::new(GateState {
                locks: HashMap::new(),
                pending: HashSet::new(),
                recent: Vec::new(),
                dump_count: 0,
                dump_started: None,
            }),
            disk_lock: Mutex::new(()),
            sem: ConnSem::new(),
            stop: AtomicBool::new(false),
            active_ports: Mutex::new(HashSet::new()),
            route_stops: Mutex::new(HashMap::new()),
        });
        srv.load_locks();
        srv
    }

    pub fn is_running(&self) -> bool {
        !self.active_ports.lock().unwrap().is_empty()
    }

    pub fn running_ports(&self) -> Vec<u16> {
        let mut v: Vec<u16> = self.active_ports.lock().unwrap().iter().copied().collect();
        v.sort();
        v
    }

    pub fn active_locks(&self) -> usize {
        let now = now_epoch();
        let mut st = self.state.lock().unwrap();
        st.locks.retain(|_, &mut exp| exp > now);
        st.locks.len()
    }

    pub fn recent_jobs_info(&self) -> Vec<RecentJobInfo> {
        let now = now_epoch();
        let cool = (crate::settings::get().cooldown_minutes.max(1) as u64) * 60;
        let cutoff = now.saturating_sub(cool);
        let mut st = self.state.lock().unwrap();
        st.locks.retain(|_, &mut exp| exp > now);
        st.recent.retain(|r| r.epoch_secs >= cutoff);
        st.recent.iter().map(|r| RecentJobInfo {
            time: r.time_str.clone(),
            label: format!("[{}] {}", r.route_name, r.label),
            size_kb: format!("{:.1}KB", r.size_bytes as f64 / 1024.0),
            is_locked: st.locks.get(&r.sha_key).map(|&exp| exp > now).unwrap_or(false),
            sha_key: r.sha_key.clone(),
        }).collect()
    }

    fn load_locks(&self) {
        let _dg = self.disk_lock.lock().unwrap();
        let path = crate::settings::data_dir().join("locks.json");
        let Ok(txt) = fs::read_to_string(&path) else { return };
        let payload = match crate::integrity::unseal_json("locks", &txt) {
            crate::integrity::UnsealResult::Ok(p) => p,
            crate::integrity::UnsealResult::Tampered => {
                let _ = fs::remove_file(&path);
                crate::log::add_bi("GATE", "تنبيه أمني: تم اكتشاف تلاعب في locks.json — تم تجاهله ومسحه.", "Security alert: tampering detected in locks.json — file removed.");
                return;
            }
        };
        let Ok(map) = serde_json::from_str::<HashMap<String, u64>>(&payload) else {
            crate::log::add_bi("GATE", "تعذر قراءة locks.json — تم تجاهله.", "Failed to parse locks.json — ignored.");
            return;
        };
        let now = now_epoch();
        let count = {
            let mut st = self.state.lock().unwrap();
            for (k, v) in map {
                if v > now { st.locks.insert(k, v); }
            }
            st.locks.len()
        };
        crate::log::add_bi("GATE", &format!("تم تحميل {} قفل محفوظ من الجلسة السابقة.", count), &format!("Loaded {} persisted lock(s) from previous session.", count));
    }

    fn persist_locks_outside_lock(&self) {
        let live: HashMap<String, u64> = {
            let now = now_epoch();
            self.state.lock().unwrap().locks.iter()
                .filter(|&(_, &v)| v > now)
                .map(|(k, &v)| (k.clone(), v))
                .collect()
        };
        let _dg = self.disk_lock.lock().unwrap();
        let dir = crate::settings::data_dir();
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("locks.json");
        let tmp = dir.join("locks.json.tmp");
        if let Ok(payload) = serde_json::to_string(&live) {
            if let Ok(sealed) = crate::integrity::seal_json("locks", &payload) {
                if fs::write(&tmp, sealed).is_ok() {
                    let _ = fs::rename(&tmp, &path);
                }
            }
        }
    }

    pub fn start(self: &Arc<Self>) {
        let me = Arc::clone(self);
        std::thread::spawn(move || {
            while !me.stop.load(Ordering::Relaxed) {
                let routes = crate::settings::get().effective_routes();
                let desired: HashSet<u16> = routes
                    .iter()
                    .filter(|r| r.enabled && r.listen_port > 0)
                    .map(|r| r.listen_port)
                    .collect();

                // Stop listeners for removed or disabled ports
                {
                    let mut map = me.route_stops.lock().unwrap();
                    let to_remove: Vec<u16> = map.keys().copied().filter(|p| !desired.contains(p)).collect();
                    for p in to_remove {
                        if let Some(flag) = map.remove(&p) {
                            flag.store(true, Ordering::Relaxed);
                        }
                    }
                    // Spawn listeners for newly added or enabled ports
                    for port in desired {
                        if !map.contains_key(&port) {
                            let rstop = Arc::new(AtomicBool::new(false));
                            map.insert(port, Arc::clone(&rstop));
                            let srv = Arc::clone(&me);
                            std::thread::spawn(move || srv.run_port_listener(port, rstop));
                        }
                    }
                }

                for _ in 0..4 {
                    if me.stop.load(Ordering::Relaxed) { break; }
                    std::thread::sleep(Duration::from_millis(250));
                }
            }
        });
    }

    fn run_port_listener(self: Arc<Self>, port: u16, rstop: Arc<AtomicBool>) {
        let bind_addr = format!("127.0.0.1:{}", port);
        while !self.stop.load(Ordering::Relaxed) && !rstop.load(Ordering::Relaxed) {
            match TcpListener::bind(&bind_addr) {
                Ok(listener) => {
                    let _ = listener.set_nonblocking(true);
                    self.active_ports.lock().unwrap().insert(port);
                    let s = crate::settings::get();
                    let rlabel_ar = s.route_by_port(port)
                        .map(|r| format!("[{}] ← {}", r.gate_queue_name, r.target_label_lang(false)))
                        .unwrap_or_else(|| format!("منفذ {}", port));
                    let rlabel_en = s.route_by_port(port)
                        .map(|r| format!("[{}] -> {}", r.gate_queue_name, r.target_label_lang(true)))
                        .unwrap_or_else(|| format!("port {}", port));
                    let dn_ar = if s.dedup_enabled { "" } else { " (منع التكرار متوقف)" };
                    let dn_en = if s.dedup_enabled { "" } else { " (Dedup OFF)" };
                    crate::log::add_bi("GATE", &format!("البوابة تعمل على {} {}{}", bind_addr, rlabel_ar, dn_ar), &format!("Gate listening on {} {}{}", bind_addr, rlabel_en, dn_en));

                    while !self.stop.load(Ordering::Relaxed) && !rstop.load(Ordering::Relaxed) {
                        match listener.accept() {
                            Ok((stream, _)) => {
                                let srv = Arc::clone(&self);
                                std::thread::spawn(move || srv.handle_with_limit(port, stream));
                            }
                            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                                std::thread::sleep(Duration::from_millis(50));
                            }
                            Err(e) => {
                                crate::log::add_bi("GATE", &format!("خطأ استقبال على {}: {}", bind_addr, e), &format!("Accept error on {}: {}", bind_addr, e));
                                std::thread::sleep(Duration::from_millis(300));
                            }
                        }
                    }
                    self.active_ports.lock().unwrap().remove(&port);
                }
                Err(e) => {
                    self.active_ports.lock().unwrap().remove(&port);
                    crate::log::add_bi("GATE", &format!("تعذر ربط {} ({}) — إعادة المحاولة بعد 10 ثوانٍ", bind_addr, e), &format!("Failed to bind {} ({}) — retrying in 10s", bind_addr, e));
                    for _ in 0..20 {
                        if self.stop.load(Ordering::Relaxed) || rstop.load(Ordering::Relaxed) { break; }
                        std::thread::sleep(Duration::from_millis(500));
                    }
                }
            }
        }
        self.active_ports.lock().unwrap().remove(&port);
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
        let map = self.route_stops.lock().unwrap();
        for flag in map.values() {
            flag.store(true, Ordering::Relaxed);
        }
        self.active_ports.lock().unwrap().clear();
    }

    fn handle_with_limit(&self, listen_port: u16, stream: TcpStream) {
        self.sem.acquire();
        self.handle(listen_port, stream);
        self.sem.release();
    }

    fn handle(&self, listen_port: u16, mut stream: TcpStream) {
        let _ = stream.set_nonblocking(false);
        let mut data = Vec::with_capacity(65536);
        let mut buf = [0u8; 65536];
        let mut timed_out = false;
        let mut too_large = false;

        loop {
            let secs = if data.is_empty() { 15 } else { 8 };
            let _ = stream.set_read_timeout(Some(Duration::from_secs(secs)));
            match stream.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if data.len() + n > MAX_JOB_BYTES {
                        too_large = true;
                        break;
                    }
                    data.extend_from_slice(&buf[..n]);
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock || e.kind() == std::io::ErrorKind::TimedOut => {
                    timed_out = true;
                    break;
                }
                Err(_) => break,
            }
        }

        if too_large {
            crate::log::add_bi("GATE", &format!("تم رفض مهمة ضخمة تتجاوز الحد الآمن (64MB) على المنفذ {}.", listen_port), &format!("Rejected oversized print job (>64MB) on port {}.", listen_port));
            return;
        }
        if data.is_empty() {
            if timed_out { crate::log::add_bi("GATE", &format!("انتهت مهلة الاستقبال دون أي بيانات على المنفذ {}.", listen_port), &format!("Receive timeout with 0 bytes on port {}.", listen_port)); }
            return;
        }
        if timed_out {
            crate::log::add_bi("GATE", &format!("انتهت مهلة الخمول على {} — معالجة {:.1}KB المستلمة", listen_port, data.len() as f64 / 1024.0), &format!("Idle timeout on {} — processing {:.1}KB received", listen_port, data.len() as f64 / 1024.0));
        }
        self.process(listen_port, data);
    }

    fn remember_job(&self, route: &PrinterRoute, data: Vec<u8>, label: String, sha_key: String) {
        if data.len() > MAX_RECENT_BYTES { return; }
        let cool = (crate::settings::get().cooldown_minutes.max(1) as u64) * 60;
        let now = now_epoch();
        let cutoff = now.saturating_sub(cool);
        let mut st = self.state.lock().unwrap();
        st.recent.retain(|r| r.epoch_secs >= cutoff && r.sha_key != sha_key);
        st.recent.insert(0, RecentJob {
            time_str: crate::log::now_hms(),
            epoch_secs: now,
            route_id: route.id.clone(),
            route_name: route.gate_queue_name.clone(),
            listen_port: route.listen_port,
            label,
            size_bytes: data.len(),
            data,
            sha_key,
        });
        st.recent.truncate(MAX_RECENT_COUNT);
    }

    fn process(&self, listen_port: u16, data: Vec<u8>) {
        let snap = crate::settings::get();
        let Some(route) = snap.route_by_port(listen_port) else {
            crate::log::add_bi("GATE", &format!("لا توجد بوابة مضبوطة للمنفذ {}.", listen_port), &format!("No gate route configured for port {}.", listen_port));
            return;
        };

        let mut do_dump = snap.dump_jobs;
        if do_dump {
            let mut st = self.state.lock().unwrap();
            let started = *st.dump_started.get_or_insert_with(Instant::now);
            if st.dump_count >= MAX_DUMP_COUNT || started.elapsed() > Duration::from_secs(600) {
                do_dump = false;
                st.dump_count = 0;
                st.dump_started = None;
                drop(st);
                let mut next = crate::settings::get();
                next.dump_jobs = false;
                crate::settings::set_and_save(next);
                crate::log::add_bi("GATE", "تم إيقاف «حفظ النسخ التشخيصية» تلقائياً بعد الحد الآمن لحماية خصوصية المرضى.", "Diagnostic job dumps auto-disabled after safety limit.");
            }
        }

        let fp = crate::fingerprint::compute(&data, do_dump);
        let sha_key = format!("{}|SHA:{}", route.gate_queue_name.trim().to_lowercase(), fp.sha);
        let id_txt = fp.id.as_deref().map(|x| format!("ID={}", x)).unwrap_or_else(|| "ID=?".into());
        let dt_txt = fp.date.as_deref().map(|x| format!(" ({})", x)).unwrap_or_default();
        let label = format!("{}{} hash={}", id_txt, dt_txt, &fp.sha[..8]);
        let size = format!("{:.1}KB", data.len() as f64 / 1024.0);
        let rtag = format!("[{}]", route.gate_queue_name);

        if do_dump {
            let dir = crate::settings::data_dir().join("dumps");
            let _ = fs::create_dir_all(&dir);
            let stamp = crate::log::now_stamp();
            let _ = fs::write(dir.join(format!("{}_{}_{}_raw.bin", stamp, listen_port, &fp.sha[..8])), &data);
            let _ = fs::write(dir.join(format!("{}_{}_{}_stripped.bin", stamp, listen_port, &fp.sha[..8])), &fp.body);
            self.state.lock().unwrap().dump_count += 1;
        }

        if !snap.dedup_enabled {
            let (ok, msg) = send_to_route(&data, &route);
            if ok {
                crate::settings::record_monthly_stat(&route.id, &route.gate_queue_name, true);
                self.remember_job(&route, data, label.clone(), sha_key);
                crate::log::add_bi("GATE", &format!("{} تم الإرسال إلى {} | {} | {} | منع التكرار متوقف", rtag, route.target_label_lang(false), label, size), &format!("{} Forwarded to {} | {} | {} | Dedup OFF", rtag, route.target_label_lang(true), label, size));
            } else {
                crate::log::add_bi("GATE", &format!("{} فشل اتصال | {} | {} | {}", rtag, label, size, msg), &format!("{} Send failed | {} | {} | {}", rtag, label, size, msg));
                if crate::settings::is_en() { crate::tray::notify("Print Failed", &format!("{} Send failed: {}", rtag, msg)); } else { crate::tray::notify("فشل إرسال الطباعة", &format!("{} تعذر الإرسال: {}", rtag, msg)); }
            }
            return;
        }

        let cool_secs = (route.effective_cooldown(snap.cooldown_minutes).max(1) as u64) * 60;
        let remain: Option<u64> = {
            let now = now_epoch();
            let mut st = self.state.lock().unwrap();
            st.locks.retain(|_, &mut exp| exp > now);
            if let Some(&exp) = st.locks.get(&sha_key) {
                Some(exp.saturating_sub(now))
            } else if st.pending.contains(&sha_key) {
                Some(cool_secs)
            } else {
                st.pending.insert(sha_key.clone());
                None
            }
        };

        if let Some(r) = remain {
            crate::settings::record_monthly_stat(&route.id, &route.gate_queue_name, false);
            crate::log::add_bi("GATE", &format!("مرفوض - تكرار | {} | {} | {} | متبقي لفك الحظر {:02}:{:02}", rtag, label, size, r / 60, r % 60), &format!("Blocked - Duplicate | {} | {} | {} | remaining {:02}:{:02}", rtag, label, size, r / 60, r % 60));
            if crate::settings::is_en() { crate::tray::notify("Duplicate Print Blocked", &format!("{} {} — remaining {:02}:{:02}", rtag, label, r / 60, r % 60)); } else { crate::tray::notify("تم منع طباعة مكررة", &format!("{} {} — متبقي {:02}:{:02}", rtag, label, r / 60, r % 60)); }
            return;
        }

        let (ok, msg) = send_to_route(&data, &route);
        {
            let mut st = self.state.lock().unwrap();
            st.pending.remove(&sha_key);
            if ok {
                st.locks.insert(sha_key.clone(), now_epoch() + cool_secs);
            }
        }
        if ok {
            crate::settings::record_monthly_stat(&route.id, &route.gate_queue_name, true);
            self.remember_job(&route, data, label.clone(), sha_key);
            self.persist_locks_outside_lock();
            crate::log::add_bi("GATE", &format!("{} تم الإرسال إلى {} | {} | {}", rtag, route.target_label_lang(false), label, size), &format!("{} Forwarded to {} | {} | {}", rtag, route.target_label_lang(true), label, size));
        } else {
            crate::log::add_bi("GATE", &format!("{} فشل اتصال | {} | {} | {}", rtag, label, size, msg), &format!("{} Send failed | {} | {} | {}", rtag, label, size, msg));
            if crate::settings::is_en() { crate::tray::notify("Print Failed", &format!("{} Send failed: {}", rtag, msg)); } else { crate::tray::notify("فشل إرسال الطباعة", &format!("{} تعذر الإرسال: {}", rtag, msg)); }
        }
    }

    pub fn clear_locks(&self) {
        let n = {
            let mut st = self.state.lock().unwrap();
            let n = st.locks.len();
            st.locks.clear();
            st.pending.clear();
            n
        };
        self.persist_locks_outside_lock();
        crate::log::add_bi("GATE", &format!("فك الحظر الاستثنائي: تم مسح {} قفل", n), &format!("Cleared {} active lock(s).", n));
    }

    pub fn unlock_job(&self, sha_key: &str) -> String {
        let key = sha_key.trim();
        let removed = {
            let mut st = self.state.lock().unwrap();
            st.pending.remove(key);
            st.locks.remove(key).is_some()
        };
        if removed {
            self.persist_locks_outside_lock();
            let short_k = &key[..key.len().min(8)];
            crate::log::add_bi(
                "GATE",
                &format!("تم فك الحظر عن المستند ({}) بنجاح.", short_k),
                &format!("Unlocked single document ({}).", short_k),
            );
            if crate::settings::is_en() {
                "Document unlocked — it can now be printed again.".into()
            } else {
                "تم فك الحظر عن هذا المستند — يمكنك طباعته الآن.".into()
            }
        } else if crate::settings::is_en() {
            "This document is not currently locked.".into()
        } else {
            "هذا المستند غير محظور حالياً.".into()
        }
    }

    pub fn reprint_job(&self, sha_key: &str) -> String {
        let job = {
            self.state.lock().unwrap().recent.iter().find(|r| r.sha_key == sha_key).cloned()
        };
        let Some(job) = job else {
            return if crate::settings::is_en() { "This job is no longer in the recent memory buffer." } else { "هذه الورقة لم تعد محفوظة في الذاكرة المؤقتة." }.into();
        };
        let snap = crate::settings::get();
        let route = snap.route_by_id(&job.route_id)
            .or_else(|| snap.route_by_port(job.listen_port))
            .or_else(|| snap.effective_routes().into_iter().next());
        let Some(route) = route else {
            return if crate::settings::is_en() { "No configured printer gate found for reprint." } else { "لا توجد بوابة طابعة مضبوطة لإعادة الإرسال." }.into();
        };
        let (ok, msg) = send_to_route(&job.data, &route);
        if ok {
            let cool = (snap.cooldown_minutes.max(1) as u64) * 60;
            self.state.lock().unwrap().locks.insert(job.sha_key.clone(), now_epoch() + cool);
            self.persist_locks_outside_lock();
            crate::log::add_bi("GATE", &format!("[{}] إعادة طباعة يدوية | {} | {:.1}KB | تم الإرسال", route.gate_queue_name, job.label, job.size_bytes as f64 / 1024.0), &format!("[{}] Manual reprint | {} | {:.1}KB | Sent", route.gate_queue_name, job.label, job.size_bytes as f64 / 1024.0));
            if crate::settings::is_en() { format!("Reprinted ({}) via [{}] once.", job.label, route.gate_queue_name) } else { format!("تم إرسال الورقة ({}) عبر [{}] مرة واحدة.", job.label, route.gate_queue_name) }
        } else {
            crate::log::add_bi("GATE", &format!("[{}] إعادة طباعة يدوية فشلت: {}", route.gate_queue_name, msg), &format!("[{}] Manual reprint failed: {}", route.gate_queue_name, msg));
            if crate::settings::is_en() { format!("Send failed: {}", msg) } else { format!("فشل الإرسال: {}", msg) }
        }
    }
}

fn send_to_route(data: &[u8], route: &PrinterRoute) -> (bool, String) {
    if route.use_windows_printer() {
        if let Err(e) = crate::raw_printer::check_target(&route.windows_printer_name) {
            return (false, e);
        }
        return crate::raw_printer::send(&route.windows_printer_name, data);
    }
    if route.printer_ip.trim().is_empty() {
        return (false, if crate::settings::is_en() { format!("Printer IP for [{}] is not configured yet.", route.gate_queue_name) } else { format!("لم يتم ضبط عنوان IP للطابعة [{}] بعد.", route.gate_queue_name) });
    }
    crate::transport::send_ip_route(data, route)
}
