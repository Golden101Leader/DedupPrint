use crate::settings::{validate_ip_port, PrinterRoute};
use regex::Regex;
use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::OnceLock;
use std::time::Duration;

pub struct SendResult {
    pub ok: bool,
    pub message: String,
    pub may_have_printed: bool,
}

static LPR_SEQ: AtomicU32 = AtomicU32::new(1);

pub fn valid_queue(q: &str) -> bool {
    static RX: OnceLock<Regex> = OnceLock::new();
    RX.get_or_init(|| Regex::new(r"^[A-Za-z0-9_.\-]{1,31}$").unwrap()).is_match(q)
}

pub fn valid_ipp_path(p: &str) -> bool {
    static RX: OnceLock<Regex> = OnceLock::new();
    RX.get_or_init(|| Regex::new(r"^/[A-Za-z0-9_./~%\-]{0,200}$").unwrap()).is_match(p)
}

pub fn send_ip_route(data: &[u8], s: &PrinterRoute) -> (bool, String) {
    let first = match s.protocol.as_str() {
        "Lpr" => "Lpr",
        "Ipp" => "Ipp",
        _ => "Raw",
    };
    let mut order = vec![first];
    if s.fallback_enabled {
        for p in ["Raw", "Lpr", "Ipp"] {
            if p != first { order.push(p); }
        }
    }
    let mut errors = Vec::new();
    for (idx, proto) in order.iter().enumerate() {
        let r = send_one(proto, data, s);
        if r.ok {
            let msg = if errors.is_empty() {
                proto.to_string()
            } else {
                if crate::settings::is_en() { format!("{} (after failure: {})", proto, errors.join(", ")) } else { format!("{} (بعد فشل: {})", proto, errors.join("، ")) }
            };
            return (true, msg);
        }
        errors.push(format!("{}: {}", proto, r.message));
        if r.may_have_printed {
            return (false, if crate::settings::is_en() { format!("{} — fallback skipped to prevent duplicate printing", errors.join(" | ")) } else { format!("{} — لم تُجرَّب طريقة أخرى لتفادي طباعة مكررة", errors.join(" | ")) });
        }
        if idx + 1 < order.len() {
            crate::log::add_bi("GATE", &format!("فشل {} ({}) ← تجربة الطريقة التالية", proto, r.message), &format!("{} failed ({}) -> trying next protocol", proto, r.message));
        }
    }
    (false, errors.join(" | "))
}

fn send_one(proto: &str, data: &[u8], s: &PrinterRoute) -> SendResult {
    let port = match proto {
        "Lpr" => s.lpr_port,
        "Ipp" => s.ipp_port,
        _ => s.printer_port,
    };
    let ip = match validate_ip_port(&s.printer_ip, port) {
        Ok(ip) => ip,
        Err(e) => return SendResult { ok: false, message: e, may_have_printed: false },
    };
    match proto {
        "Lpr" => {
            if !valid_queue(&s.lpr_queue) {
                return SendResult { ok: false, message: if crate::settings::is_en() { "Invalid LPR queue name" } else { "اسم طابور LPR غير صالح" }.into(), may_have_printed: false };
            }
            send_lpr(&ip, port, &s.lpr_queue, data)
        }
        "Ipp" => {
            if !valid_ipp_path(&s.ipp_path) {
                return SendResult { ok: false, message: if crate::settings::is_en() { "Invalid IPP path" } else { "مسار IPP غير صالح" }.into(), may_have_printed: false };
            }
            send_ipp(&ip, port, &s.ipp_path, data)
        }
        _ => send_raw(&ip, port, data),
    }
}

fn connect_tcp(ip: &str, port: u16, timeout_secs: u64) -> Result<TcpStream, String> {
    let sa: SocketAddr = format!("{}:{}", ip, port).parse().map_err(|_| if crate::settings::is_en() { "Invalid address" } else { "عنوان غير صالح" }.to_string())?;
    let s = TcpStream::connect_timeout(&sa, Duration::from_secs(timeout_secs)).map_err(|e| e.to_string())?;
    let _ = s.set_nodelay(true);
    let _ = s.set_write_timeout(Some(Duration::from_secs(30)));
    let _ = s.set_read_timeout(Some(Duration::from_secs(15)));
    Ok(s)
}

pub fn send_raw(ip: &str, port: u16, data: &[u8]) -> SendResult {
    let mut s = match connect_tcp(ip, port, 8) {
        Ok(s) => s,
        Err(e) => return SendResult { ok: false, message: e, may_have_printed: false },
    };
    if let Err(e) = s.write_all(data).and_then(|_| s.flush()) {
        return SendResult { ok: false, message: e.to_string(), may_have_printed: true };
    }
    let _ = s.shutdown(Shutdown::Write);
    std::thread::sleep(Duration::from_millis(300));
    SendResult { ok: true, message: "OK".into(), may_have_printed: true }
}

fn host_name() -> String {
    let raw = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "host".into());
    let clean: String = raw.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(31).collect();
    if clean.is_empty() { "host".into() } else { clean }
}

pub fn send_lpr(ip: &str, port: u16, queue: &str, data: &[u8]) -> SendResult {
    let mut s = match connect_tcp(ip, port, 8) {
        Ok(s) => s,
        Err(e) => return SendResult { ok: false, message: e, may_have_printed: false },
    };
    let ack = |stream: &mut TcpStream, step: &str| -> Result<(), String> {
        let mut b = [0u8; 1];
        let n = stream.read(&mut b).map_err(|e| format!("{}: {}", step, e))?;
        if n != 1 { return Err(if crate::settings::is_en() { format!("{}: printer closed connection without ACK", step) } else { format!("{}: أغلقت الطابعة الاتصال دون تأكيد", step) }); }
        if b[0] != 0 { return Err(if crate::settings::is_en() { format!("{}: rejected by printer (code {})", step, b[0]) } else { format!("{}: رفض من الطابعة (كود {})", step, b[0]) }); }
        Ok(())
    };

    let num = LPR_SEQ.fetch_add(1, Ordering::Relaxed) % 1000;
    let host = host_name();
    let df = format!("dfA{:03}{}", num, host);
    let cf = format!("cfA{:03}{}", num, host);
    let ctrl = format!("H{}\nPdedupprint\nJDedupPrint\nNDedupPrint\nl{}\nU{}\n", host, df, df);

    if let Err(e) = s.write_all(format!("\x02{}\n", queue).as_bytes()).and_then(|_| s.flush()) {
        return SendResult { ok: false, message: e.to_string(), may_have_printed: false };
    }
    if let Err(e) = ack(&mut s, if crate::settings::is_en() { "Open queue" } else { "فتح الطابور" }) { return SendResult { ok: false, message: e, may_have_printed: false }; }

    if let Err(e) = s.write_all(format!("\x02{} {}\n", ctrl.len(), cf).as_bytes()).and_then(|_| s.flush()) {
        return SendResult { ok: false, message: e.to_string(), may_have_printed: false };
    }
    if let Err(e) = ack(&mut s, if crate::settings::is_en() { "Control file" } else { "ملف التحكم" }) { return SendResult { ok: false, message: e, may_have_printed: false }; }

    if let Err(e) = s.write_all(ctrl.as_bytes()).and_then(|_| s.write_all(&[0u8])).and_then(|_| s.flush()) {
        return SendResult { ok: false, message: e.to_string(), may_have_printed: false };
    }
    if let Err(e) = ack(&mut s, if crate::settings::is_en() { "Control payload" } else { "محتوى التحكم" }) { return SendResult { ok: false, message: e, may_have_printed: false }; }

    if let Err(e) = s.write_all(format!("\x03{} {}\n", data.len(), df).as_bytes()).and_then(|_| s.flush()) {
        return SendResult { ok: false, message: e.to_string(), may_have_printed: false };
    }
    if let Err(e) = ack(&mut s, if crate::settings::is_en() { "Data file" } else { "ملف البيانات" }) { return SendResult { ok: false, message: e, may_have_printed: false }; }

    if let Err(e) = s.write_all(data).and_then(|_| s.write_all(&[0u8])).and_then(|_| s.flush()) {
        return SendResult { ok: false, message: e.to_string(), may_have_printed: true };
    }
    if let Err(e) = ack(&mut s, if crate::settings::is_en() { "Data ACK" } else { "استلام البيانات" }) {
        return SendResult { ok: false, message: e, may_have_printed: true };
    }
    SendResult { ok: true, message: "OK".into(), may_have_printed: true }
}

pub fn build_ipp_print_job(uri: &str, user: &str, job_name: &str, req_id: u32, doc: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(doc.len() + 256);
    out.extend_from_slice(&[0x01, 0x01, 0x00, 0x02]); // IPP/1.1 Print-Job
    out.extend_from_slice(&req_id.to_be_bytes());
    out.push(0x01); // operation-attributes-tag
    let mut attr = |tag: u8, name: &str, val: &str| {
        out.push(tag);
        out.extend_from_slice(&(name.len() as u16).to_be_bytes());
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&(val.len() as u16).to_be_bytes());
        out.extend_from_slice(val.as_bytes());
    };
    attr(0x47, "attributes-charset", "utf-8");
    attr(0x48, "attributes-natural-language", "en");
    attr(0x45, "printer-uri", uri);
    attr(0x42, "requesting-user-name", user);
    attr(0x42, "job-name", job_name);
    attr(0x49, "document-format", "application/octet-stream");
    out.push(0x03); // end-of-attributes-tag
    out.extend_from_slice(doc);
    out
}

/// Pure HTTP/1.1 IPP POST with ZERO auto-redirect support (rejects any 3xx security-first).
pub fn send_ipp(ip: &str, port: u16, path: &str, data: &[u8]) -> SendResult {
    let mut s = match connect_tcp(ip, port, 8) {
        Ok(s) => s,
        Err(e) => return SendResult { ok: false, message: e, may_have_printed: false },
    };
    let req_id = LPR_SEQ.fetch_add(1, Ordering::Relaxed).max(1);
    let uri = format!("ipp://{}:{}{}", ip, port, path);
    let body = build_ipp_print_job(&uri, "dedupprint", "DedupPrint", req_id, data);
    let hdr = format!(
        "POST {} HTTP/1.1\r\nHost: {}:{}\r\nContent-Type: application/ipp\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        path, ip, port, body.len()
    );
    if let Err(e) = s.write_all(hdr.as_bytes()).and_then(|_| s.write_all(&body)).and_then(|_| s.flush()) {
        return SendResult { ok: false, message: e.to_string(), may_have_printed: true };
    }
    let mut resp = Vec::new();
    let _ = s.set_read_timeout(Some(Duration::from_secs(30)));
    let _ = s.read_to_end(&mut resp);
    let Some(split) = resp.windows(4).position(|w| w == b"\r\n\r\n") else {
        return SendResult { ok: false, message: if crate::settings::is_en() { "Incomplete HTTP response" } else { "رد HTTP غير مكتمل" }.into(), may_have_printed: true };
    };
    let head = String::from_utf8_lossy(&resp[..split]);
    let code: u16 = head.lines().next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|c| c.parse().ok())
        .unwrap_or(0);
    if (300..400).contains(&code) {
        return SendResult { ok: false, message: if crate::settings::is_en() { format!("HTTP {} — redirect rejected for security", code) } else { format!("HTTP {} — إعادة التوجيه مرفوضة أمنياً", code) }, may_have_printed: false };
    }
    if !(200..300).contains(&code) {
        return SendResult { ok: false, message: format!("HTTP {}", code), may_have_printed: false };
    }
    let rb = &resp[split + 4..];
    if rb.len() < 8 {
        return SendResult { ok: false, message: if crate::settings::is_en() { "Incomplete IPP response" } else { "رد IPP غير مكتمل" }.into(), may_have_printed: true };
    }
    let status = u16::from_be_bytes([rb[2], rb[3]]);
    if status >= 0x0100 {
        return SendResult { ok: false, message: format!("IPP status 0x{:04X}", status), may_have_printed: false };
    }
    SendResult { ok: true, message: "OK".into(), may_have_printed: true }
}

pub fn test_all_ports(ip_raw: &str, community: &str) -> String {
    let en = crate::settings::is_en();
    let ip = match validate_ip_port(ip_raw, 9100) {
        Ok(ip) => ip,
        Err(e) => return e,
    };
    let mut out = vec![if en { format!("Port scan for {}:", ip) } else { format!("نتيجة فحص {}:", ip) }];
    let mut open = Vec::new();
    for (name, port) in [("RAW", 9100u16), ("LPR", 515u16), ("IPP", 631u16)] {
        let sa: Result<SocketAddr, _> = format!("{}:{}", ip, port).parse();
        let ok = sa.ok().and_then(|a| TcpStream::connect_timeout(&a, Duration::from_millis(2500)).ok()).is_some();
        let st = if en { if ok { "Open & ready" } else { "Closed / No reply" } } else { if ok { "مفتوح وجاهز" } else { "مغلق/لا رد" } };
        out.push(format!("{} {} (TCP {}): {}", if ok { "✔" } else { "✘" }, name, port, st));
        if ok { open.push(format!("{} {}", name, port)); }
    }
    let comm = if community.trim().is_empty() { "public".to_string() } else { community.trim().to_string() };
    let oid = "1.3.6.1.2.1.25.3.5.1.1.1".to_string();
    let snmp_ok = crate::snmp::request(&ip, &comm, 0xA0, &[&oid], 2500).map(|v| !v.is_empty()).unwrap_or(false);
    let sst = if en { if snmp_ok { "Responding" } else { "No reply" } } else { if snmp_ok { "يرد" } else { "لا رد" } };
    out.push(format!("{} SNMP (UDP 161): {}", if snmp_ok { "✔" } else { "✘" }, sst));
    out.push(if open.is_empty() {
        if en { "No open print ports found on this IP.".into() } else { "لا توجد طريقة إرسال مفتوحة على هذا العنوان.".into() }
    } else if en {
        format!("Ready protocols: {}", open.join(", "))
    } else {
        format!("الطرق الجاهزة للإرسال: {}", open.join("، "))
    });
    let res = out.join("\n");
    crate::log::add_bi("PRINTER-SNMP", &format!("فحص كل المنافذ: {}", res.replace('\n', " ; ")), &format!("Port scan: {}", res.replace('\n', " ; ")));
    res
}
