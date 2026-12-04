use crate::settings::PrinterRoute;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::net::{TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone)]
pub struct Vb {
    pub oid: String,
    pub tag: u8,
    pub val: Vec<u8>,
}

impl Vb {
    pub fn as_i64(&self) -> i64 {
        let mut v = 0i64;
        for &b in &self.val {
            v = (v << 8) | (b as i64);
        }
        v
    }
    pub fn as_text(&self) -> String {
        String::from_utf8_lossy(&self.val).trim_matches(|c| c == '\0' || c == ' ').to_string()
    }
}

#[derive(Clone, Serialize)]
pub struct RouteSnmpInfo {
    pub status: String,
    pub status_ar: String,
    pub status_en: String,
    pub warn: bool,
}

static REQ_ID: AtomicI32 = AtomicI32::new(1000);

fn ber_len(n: usize) -> Result<Vec<u8>, String> {
    if n >= 65536 { return Err("SNMP len overflow".into()); }
    if n < 128 { Ok(vec![n as u8]) }
    else if n < 256 { Ok(vec![0x81, n as u8]) }
    else { Ok(vec![0x82, (n >> 8) as u8, (n & 0xFF) as u8]) }
}

fn tlv(tag: u8, val: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = vec![tag];
    out.extend_from_slice(&ber_len(val.len())?);
    out.extend_from_slice(val);
    Ok(out)
}

fn ber_int(v: i32) -> Vec<u8> {
    let mut out = Vec::new();
    let mut x = v;
    loop {
        out.insert(0, (x & 0xFF) as u8);
        x >>= 8;
        if (x == 0 && (out[0] & 0x80) == 0) || (x == -1 && (out[0] & 0x80) != 0) {
            break;
        }
    }
    out
}

fn encode_oid(s: &str) -> Result<Vec<u8>, String> {
    let p: Vec<u32> = s.split('.').map(|x| x.parse::<u32>().map_err(|_| "bad oid".to_string())).collect::<Result<_, _>>()?;
    if p.len() < 2 { return Err("short oid".into()); }
    let mut l = vec![(p[0] * 40 + p[1]) as u8];
    for &x in &p[2..] {
        let mut st = Vec::new();
        let mut v = x;
        st.push((v & 0x7F) as u8);
        v >>= 7;
        while v > 0 {
            st.push(0x80 | (v & 0x7F) as u8);
            v >>= 7;
        }
        st.reverse();
        l.extend_from_slice(&st);
    }
    Ok(l)
}

fn rd(b: &[u8], pos: usize) -> Result<(u8, usize, usize), String> {
    if pos + 2 > b.len() { return Err("truncated".into()); }
    let t = b[pos];
    let mut l = b[pos + 1] as usize;
    let mut p = pos + 2;
    if l >= 0x80 {
        let n = l & 0x7F;
        if n == 0 || n > 3 || p + n > b.len() { return Err("bad_len".into()); }
        l = 0;
        for _ in 0..n {
            l = (l << 8) | (b[p] as usize);
            p += 1;
        }
    }
    if p + l > b.len() { return Err("overflow".into()); }
    Ok((t, p, l))
}

fn read_signed_int(b: &[u8], start: usize, len: usize) -> Result<i32, String> {
    if len == 0 || len > 5 { return Err("bad_int_len".into()); }
    let mut v: i64 = if (b[start] & 0x80) != 0 { -1 } else { 0 };
    for i in 0..len {
        v = (v << 8) | (b[start + i] as i64);
    }
    Ok(v as i32)
}

fn decode_oid(b: &[u8], s: usize, l: usize) -> Result<String, String> {
    if l == 0 { return Err("empty_oid".into()); }
    let mut out = format!("{}.{}", b[s] / 40, b[s] % 40);
    let mut v: u64 = 0;
    for &byte in &b[s + 1..s + l] {
        v = (v << 7) | ((byte & 0x7F) as u64);
        if (byte & 0x80) == 0 {
            out.push('.');
            out.push_str(&v.to_string());
            v = 0;
        }
    }
    Ok(out)
}

pub fn parse_response(b: &[u8]) -> Result<(i32, Vec<Vb>), String> {
    let (t0, mut p, _) = rd(b, 0)?;
    if t0 != 0x30 { return Err("not_seq".into()); }
    let (_, s2, l2) = rd(b, p)?; p = s2 + l2;
    let (_, s3, l3) = rd(b, p)?; p = s3 + l3;
    let (pt, pp, _) = rd(b, p)?;
    if pt != 0xA2 { return Err("not_resp".into()); }
    let mut q = pp;
    let (_, a, al) = rd(b, q)?; q = a + al;
    let req_id = read_signed_int(b, a, al)?;
    let (_, es, esl) = rd(b, q)?; q = es + esl;
    let err = read_signed_int(b, es, esl)?;
    let (_, ei, eil) = rd(b, q)?; q = ei + eil;
    if err != 0 { return Ok((req_id, Vec::new())); }
    let (_, ls, ll) = rd(b, q)?;
    let (mut vq, end) = (ls, ls + ll);
    let mut res = Vec::new();
    while vq < end {
        let (_, vs, vl) = rd(b, vq)?; vq = vs + vl;
        let (_, os, ol) = rd(b, vs)?;
        let oid = decode_oid(b, os, ol)?;
        let (vt, vvs, vvl) = rd(b, os + ol)?;
        res.push(Vb { oid, tag: vt, val: b[vvs..vvs + vvl].to_vec() });
    }
    Ok((req_id, res))
}

pub fn request(ip: &str, community: &str, pdu_tag: u8, oids: &[&str], timeout_ms: u64) -> Result<Vec<Vb>, String> {
    let id = (REQ_ID.fetch_add(1, Ordering::Relaxed) & 0x7FFF_FFFF).max(1);
    let mut vbs = Vec::new();
    for &o in oids {
        let mut item = tlv(0x06, &encode_oid(o)?)?;
        item.extend_from_slice(&[0x05, 0x00]);
        vbs.extend_from_slice(&tlv(0x30, &item)?);
    }
    let mut pdu_body = Vec::new();
    pdu_body.extend_from_slice(&tlv(2, &ber_int(id))?);
    pdu_body.extend_from_slice(&tlv(2, &ber_int(0))?);
    pdu_body.extend_from_slice(&tlv(2, &ber_int(0))?);
    pdu_body.extend_from_slice(&tlv(0x30, &vbs)?);
    let pdu = tlv(pdu_tag, &pdu_body)?;

    let mut msg_body = Vec::new();
    msg_body.extend_from_slice(&tlv(2, &ber_int(1))?); // SNMP v2c
    msg_body.extend_from_slice(&tlv(4, community.as_bytes())?);
    msg_body.extend_from_slice(&pdu);
    let msg = tlv(0x30, &msg_body)?;

    let sock = UdpSocket::bind("0.0.0.0:0").map_err(|e| e.to_string())?;
    sock.set_read_timeout(Some(Duration::from_millis(timeout_ms))).map_err(|e| e.to_string())?;
    sock.connect((ip, 161)).map_err(|e| e.to_string())?;
    sock.send(&msg).map_err(|e| e.to_string())?;

    let mut buf = [0u8; 4096];
    let deadline = std::time::Instant::now() + Duration::from_millis(timeout_ms);
    loop {
        let rem = deadline.saturating_duration_since(std::time::Instant::now());
        if rem.is_zero() { return Err(if crate::settings::is_en() { "SNMP timeout" } else { "مهلة SNMP" }.into()); }
        let _ = sock.set_read_timeout(Some(rem));
        let n = sock.recv(&mut buf).map_err(|e| e.to_string())?;
        if let Ok((rid, res)) = parse_response(&buf[..n]) {
            if rid == id { return Ok(res); }
        }
    }
}

pub fn walk(ip: &str, community: &str, prefix: &str, max: usize) -> Vec<Vb> {
    let mut res = Vec::new();
    let mut cur = prefix.to_string();
    let pref_dot = format!("{}.", prefix);
    for _ in 0..max {
        let Ok(r) = request(ip, community, 0xA1, &[&cur], 2500) else { break };
        let Some(v) = r.into_iter().next() else { break };
        if (0x80..=0x82).contains(&v.tag) || v.oid == cur || !v.oid.starts_with(&pref_dot) {
            break;
        }
        cur = v.oid.clone();
        res.push(v);
    }
    res
}

fn find_vb<'a>(r: &'a [Vb], oid: &str) -> Option<&'a Vb> {
    r.iter().find(|v| v.oid == oid && v.tag < 0x80)
}

fn status_name(s: i64, en: bool) -> &'static str {
    if en {
        match s {
            1 => "Other",
            2 => "Unknown",
            3 => "Ready (Idle)",
            4 => "Printing",
            5 => "Warmup",
            _ => "?",
        }
    } else {
        match s {
            1 => "أخرى",
            2 => "غير معروفة",
            3 => "جاهزة (خاملة)",
            4 => "تطبع",
            5 => "تسخين",
            _ => "؟",
        }
    }
}

fn decode_flags(v: &[u8], en: bool) -> Vec<&'static str> {
    let mut r = Vec::new();
    if let Some(&a) = v.first() {
        if a & 0x80 != 0 { r.push(if en { "Low Paper" } else { "ورق منخفض" }); }
        if a & 0x40 != 0 { r.push(if en { "No Paper" } else { "لا يوجد ورق" }); }
        if a & 0x20 != 0 { r.push(if en { "Low Toner" } else { "حبر منخفض" }); }
        if a & 0x10 != 0 { r.push(if en { "No Toner" } else { "لا يوجد حبر" }); }
        if a & 0x08 != 0 { r.push(if en { "Door Open" } else { "باب مفتوح" }); }
        if a & 0x04 != 0 { r.push(if en { "Paper Jam" } else { "ورقة محشورة (Paper Jam)" }); }
        if a & 0x02 != 0 { r.push(if en { "Offline" } else { "غير متصلة (Offline)" }); }
        if a & 0x01 != 0 { r.push(if en { "Service Requested" } else { "تحتاج صيانة" }); }
    }
    if let Some(&b) = v.get(1) {
        if b & 0x80 != 0 { r.push(if en { "Input Tray Missing" } else { "درج الإدخال مفقود" }); }
        if b & 0x40 != 0 { r.push(if en { "Output Tray Missing" } else { "درج الإخراج مفقود" }); }
        if b & 0x20 != 0 { r.push(if en { "Marker Supply Missing" } else { "مادة الطباعة مفقودة" }); }
        if b & 0x10 != 0 { r.push(if en { "Output Near Full" } else { "درج الإخراج شبه ممتلئ" }); }
        if b & 0x08 != 0 { r.push(if en { "Output Full" } else { "درج الإخراج ممتلئ" }); }
        if b & 0x04 != 0 { r.push(if en { "Input Tray Empty" } else { "درج الإدخال فارغ" }); }
    }
    r
}

#[derive(Default)]
struct RoutePollState {
    online: Option<bool>,
    last_key: String,
    last_count: i64,
    alerts: HashSet<String>,
}

pub struct SnmpMonitor {
    summary: Mutex<String>,
    route_map: Mutex<HashMap<String, RouteSnmpInfo>>,
    has_warn: AtomicBool,
    stop: AtomicBool,
}

impl SnmpMonitor {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            summary: Mutex::new("—".to_string()),
            route_map: Mutex::new(HashMap::new()),
            has_warn: AtomicBool::new(false),
            stop: AtomicBool::new(false),
        })
    }

    pub fn status_text(&self) -> String {
        let en = crate::settings::is_en();
        let map = self.route_map.lock().unwrap();
        let routes = crate::settings::get().effective_routes();
        let mut parts = Vec::new();
        for r in routes {
            if let Some(info) = map.get(&r.id) {
                let st = if en { &info.status_en } else { &info.status_ar };
                parts.push(format!("{}: {}", r.gate_queue_name, st));
            }
        }
        if parts.is_empty() { "—".into() } else { parts.join("  |  ") }
    }

    pub fn route_statuses(&self) -> HashMap<String, RouteSnmpInfo> {
        let en = crate::settings::is_en();
        let mut out = self.route_map.lock().unwrap().clone();
        for v in out.values_mut() {
            v.status = if en { v.status_en.clone() } else { v.status_ar.clone() };
        }
        out
    }

    pub fn has_warning(&self) -> bool {
        self.has_warn.load(Ordering::Relaxed)
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn start(self: &Arc<Self>) {
        let me = Arc::clone(self);
        std::thread::spawn(move || {
            let mut states: HashMap<String, RoutePollState> = HashMap::new();
            let mut poll: u64 = 0;

            while !me.stop.load(Ordering::Relaxed) {
                poll += 1;
                let en = crate::settings::is_en();
                let routes = crate::settings::get().effective_routes();
                let mut next_map: HashMap<String, RouteSnmpInfo> = HashMap::new();
                let mut any_warn = false;
                let mut parts = Vec::new();

                for route in &routes {
                    if !route.enabled {
                        next_map.insert(route.id.clone(), RouteSnmpInfo { status: if en { "Disabled" } else { "متوقفة" }.into(), status_ar: "متوقفة".into(), status_en: "Disabled".into(), warn: false });
                        continue;
                    }
                    let ps = states.entry(route.id.clone()).or_insert_with(|| RoutePollState {
                        online: None,
                        last_key: String::new(),
                        last_count: -1,
                        alerts: HashSet::new(),
                    });
                    let rtag = format!("[{}]", route.gate_queue_name);

                    if route.use_windows_printer() {
                        let st_txt = if en { "SNMP N/A (Windows printer)" } else { "SNMP غير متاح (طابعة ويندوز)" }.to_string();
                        next_map.insert(route.id.clone(), RouteSnmpInfo { status: st_txt.clone(), status_ar: "SNMP غير متاح (طابعة ويندوز)".into(), status_en: "SNMP N/A (Windows printer)".into(), warn: false });
                        parts.push(format!("{}: {}", route.gate_queue_name, st_txt));
                    } else if route.printer_ip.trim().is_empty() {
                        let st_txt = if en { "Printer IP not configured yet" } else { "لم يتم ضبط IP الطابعة بعد" }.to_string();
                        any_warn = true;
                        next_map.insert(route.id.clone(), RouteSnmpInfo { status: st_txt.clone(), status_ar: "لم يتم ضبط IP الطابعة بعد".into(), status_en: "Printer IP not configured yet".into(), warn: true });
                        parts.push(format!("{}: {}", route.gate_queue_name, st_txt));
                    } else if let Ok(pip) = crate::settings::validate_ip_port(&route.printer_ip, route.active_ip_port()) {
                        let o_st = "1.3.6.1.2.1.25.3.5.1.1.1";
                        let o_er = "1.3.6.1.2.1.25.3.5.1.2.1";
                        let o_cn = "1.3.6.1.2.1.43.10.2.1.4.1.1";
                        let oids = [o_st, o_er, o_cn];
                        let comm = if route.snmp_community.trim().is_empty() { "public" } else { route.snmp_community.trim() };

                        match request(&pip, comm, 0xA0, &oids, 2500) {
                            Ok(r) if !r.is_empty() => {
                                if ps.online != Some(true) {
                                    ps.online = Some(true);
                                    crate::log::add_bi("PRINTER-SNMP", &format!("{} الاتصال قائم مع {}", rtag, pip), &format!("{} Connected to {}", rtag, pip));
                                }
                                let st = find_vb(&r, o_st).map(|v| v.as_i64()).unwrap_or(0);
                                let flags_ar = find_vb(&r, o_er).map(|v| decode_flags(&v.val, false)).unwrap_or_default();
                                let flags_en = find_vb(&r, o_er).map(|v| decode_flags(&v.val, true)).unwrap_or_default();
                                let count = find_vb(&r, o_cn).map(|v| v.as_i64()).unwrap_or(-1);
                                let key = format!("{}|{}", st, flags_en.join(","));
                                let changed = key != ps.last_key;
                                if changed {
                                    let fl_ar = if flags_ar.is_empty() { "لا أخطاء".to_string() } else { flags_ar.join("، ") };
                                    let fl_en = if flags_en.is_empty() { "No errors".to_string() } else { flags_en.join(", ") };
                                    crate::log::add_bi("PRINTER-SNMP", &format!("{} الحالة: {} | {}", rtag, status_name(st, false), fl_ar), &format!("{} Status: {} | {}", rtag, status_name(st, true), fl_en));
                                    if !flags_ar.is_empty() {
                                        if en { crate::tray::notify("Printer Alert", &format!("{} {}", rtag, fl_en)); }
                                        else { crate::tray::notify("تنبيه من الطابعة", &format!("{} {}", rtag, fl_ar)); }
                                    }
                                    ps.last_key = key;
                                }
                                if count >= 0 && count != ps.last_count {
                                    if ps.last_count >= 0 {
                                        crate::log::add_bi("PRINTER-SNMP", &format!("{} عداد الصفحات: {}", rtag, count), &format!("{} Page counter: {}", rtag, count));
                                    }
                                    ps.last_count = count;
                                }
                                let mut disp_ar = status_name(st, false).to_string();
                                let mut disp_en = status_name(st, true).to_string();
                                if !flags_ar.is_empty() { disp_ar.push_str(" — "); disp_ar.push_str(&flags_ar.join("، ")); }
                                if !flags_en.is_empty() { disp_en.push_str(" — "); disp_en.push_str(&flags_en.join(", ")); }
                                if count >= 0 {
                                    disp_ar.push_str(&format!(" — الصفحات: {}", count));
                                    disp_en.push_str(&format!(" — Pages: {}", count));
                                }
                                let disp = if en { disp_en.clone() } else { disp_ar.clone() };
                                let w = !flags_ar.is_empty();
                                if w { any_warn = true; }
                                let flags = flags_ar;
                                next_map.insert(route.id.clone(), RouteSnmpInfo { status: disp.clone(), status_ar: disp_ar, status_en: disp_en, warn: w });
                                parts.push(format!("{}: {}", route.gate_queue_name, disp));

                                if changed || (!flags.is_empty() && poll % 4 == 0) || poll % 20 == 0 {
                                    let o_ac = "1.3.6.1.2.1.43.18.1.1.7";
                                    let o_ad = "1.3.6.1.2.1.43.18.1.1.8";
                                    let codes = walk(&pip, comm, o_ac, 40);
                                    let descs = walk(&pip, comm, o_ad, 40);
                                    let mut map: HashMap<String, String> = HashMap::new();
                                    for d in descs {
                                        if d.oid.len() > o_ad.len() + 1 {
                                            map.insert(d.oid[o_ad.len() + 1..].to_string(), d.as_text());
                                        }
                                    }
                                    for c in codes {
                                        if c.oid.len() > o_ac.len() + 1 {
                                            let idx = c.oid[o_ac.len() + 1..].to_string();
                                            let t = map.get(&idx).cloned().unwrap_or_default();
                                            map.insert(idx, if crate::settings::is_en() { format!("{} (code {})", t, c.as_i64()) } else { format!("{} (كود {})", t, c.as_i64()) }.trim().to_string());
                                        }
                                    }
                                    let now_set: HashSet<String> = map.into_values().filter(|v| !v.is_empty()).collect();
                                    for a in now_set.difference(&ps.alerts) { crate::log::add_bi("PRINTER-SNMP", &format!("{} تنبيه: {}", rtag, a), &format!("{} Alert: {}", rtag, a)); }
                                    for a in ps.alerts.difference(&now_set) { crate::log::add_bi("PRINTER-SNMP", &format!("{} زال التنبيه: {}", rtag, a), &format!("{} Alert cleared: {}", rtag, a)); }
                                    ps.alerts = now_set;
                                }
                            }
                            _ => {
                                if ps.online != Some(false) {
                                    ps.online = Some(false);
                                    crate::log::add_bi("PRINTER-SNMP", &format!("{} انقطاع: لا يوجد رد SNMP من {}", rtag, pip), &format!("{} Offline: no SNMP reply from {}", rtag, pip));
                                    if en { crate::tray::notify("Printer Offline", &format!("{} No response from {}", rtag, pip)); } else { crate::tray::notify("انقطاع الاتصال بالطابعة", &format!("{} لا يوجد رد من {}", rtag, pip)); }
                                }
                                any_warn = true;
                                next_map.insert(route.id.clone(), RouteSnmpInfo { status: if en { "Offline / No reply" } else { "غير متصلة / لا رد" }.into(), status_ar: "غير متصلة / لا رد".into(), status_en: "Offline / No reply".into(), warn: true });
                                parts.push(if en { format!("{}: Offline", route.gate_queue_name) } else { format!("{}: غير متصلة", route.gate_queue_name) });
                            }
                        }
                    } else {
                        any_warn = true;
                        next_map.insert(route.id.clone(), RouteSnmpInfo { status: if en { "Invalid settings" } else { "إعدادات غير صالحة" }.into(), status_ar: "إعدادات غير صالحة".into(), status_en: "Invalid settings".into(), warn: true });
                        parts.push(if en { format!("{}: Invalid settings", route.gate_queue_name) } else { format!("{}: إعدادات غير صالحة", route.gate_queue_name) });
                    }
                }

                *me.route_map.lock().unwrap() = next_map;
                *me.summary.lock().unwrap() = if parts.is_empty() { "—".into() } else { parts.join("  |  ") };
                me.has_warn.store(any_warn, Ordering::Relaxed);

                let wait_sec = crate::settings::get().snmp_interval_sec.max(5);
                for _ in 0..(wait_sec * 2) {
                    if me.stop.load(Ordering::Relaxed) { break; }
                    std::thread::sleep(Duration::from_millis(500));
                }
            }
        });
    }
}

pub fn test_route(r: &PrinterRoute) -> String {
    let en = crate::settings::is_en();
    if r.use_windows_printer() {
        let msg = match crate::raw_printer::check_target(&r.windows_printer_name) {
            Err(e) => e,
            Ok(()) => crate::raw_printer::advice(&r.windows_printer_name),
        };
        crate::log::add_bi("PRINTER-SNMP", &format!("[{}] فحص يدوي (طابعة ويندوز): {}", r.gate_queue_name, msg), &format!("[{}] Manual test (Windows printer): {}", r.gate_queue_name, msg));
        return msg;
    }
    let port = r.active_ip_port();
    let pip = match crate::settings::validate_ip_port(&r.printer_ip, port) {
        Ok(ip) => ip,
        Err(e) => return e,
    };
    let mut lines = Vec::new();
    if r.protocol == "Raw" {
        if let Some(w) = crate::settings::wsd_warning(port) {
            lines.push(format!("⚠ {}", w));
        }
    }
    let addr = format!("{}:{}", pip, port);
    match addr.parse().ok().and_then(|sa| TcpStream::connect_timeout(&sa, Duration::from_secs(3)).ok()) {
        Some(_) => lines.push(format!("{} TCP {} ✔ {}", r.protocol.to_uppercase(), addr, if en { "Connected" } else { "متصل" })),
        None => lines.push(format!("{} TCP {} ✘ {}", r.protocol.to_uppercase(), addr, if en { "Connection failed" } else { "تعذر الاتصال" })),
    }
    let o_st = "1.3.6.1.2.1.25.3.5.1.1.1";
    let o_er = "1.3.6.1.2.1.25.3.5.1.2.1";
    let o_cn = "1.3.6.1.2.1.43.10.2.1.4.1.1";
    let comm = if r.snmp_community.trim().is_empty() { "public" } else { r.snmp_community.trim() };
    match request(&pip, comm, 0xA0, &[o_st, o_er, o_cn], 3000) {
        Ok(res) if !res.is_empty() => {
            let st = find_vb(&res, o_st).map(|v| v.as_i64()).unwrap_or(0);
            let fl = find_vb(&res, o_er).map(|v| decode_flags(&v.val, en)).unwrap_or_default();
            let ftxt = if fl.is_empty() { if en { "No errors".to_string() } else { "لا أخطاء".to_string() } } else { fl.join(if en { ", " } else { "، " }) };
            lines.push(if en { format!("SNMP ✔ Status: {} | {}", status_name(st, en), ftxt) } else { format!("SNMP ✔ الحالة: {} | {}", status_name(st, en), ftxt) });
        }
        Ok(_) => lines.push(if en { "SNMP ✘ Empty/error response (check Community)" } else { "SNMP ✘ رد فارغ/خطأ (تحقق من Community)" }.into()),
        Err(e) => lines.push(format!("SNMP ✘ {}", e)),
    }
    let out = lines.join("\n");
    crate::log::add_bi("PRINTER-SNMP", &format!("[{}] فحص يدوي: {}", r.gate_queue_name, out.replace('\n', " ; ")), &format!("[{}] Manual test: {}", r.gate_queue_name, out.replace('\n', " ; ")));
    out
}
