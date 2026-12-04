use regex::Regex;
use sha2::{Digest, Sha256};
use std::sync::OnceLock;

pub struct FingerprintResult {
    pub body: Vec<u8>,
    pub sha: String,
    pub id: Option<String>,
    pub date: Option<String>,
}

fn vol_rx() -> &'static Regex {
    static RX: OnceLock<Regex> = OnceLock::new();
    RX.get_or_init(|| {
        Regex::new(r"(?i)(job\s*[-_]?\s*(id|name)|user\s*name|user=|host|computer|doc(ument)?\s*name|creation\s*date|print(ed)?\s*(time|date)|time\s*stamp|%%(Title|CreationDate|For|Creator|Routing))").unwrap()
    })
}

fn id_rx() -> &'static Regex {
    static RX: OnceLock<Regex> = OnceLock::new();
    RX.get_or_init(|| Regex::new(r"(?:^|[^0-9])(01[0125][0-9]{8})(?:$|[^0-9])").unwrap())
}

fn dt_rx() -> &'static Regex {
    static RX: OnceLock<Regex> = OnceLock::new();
    RX.get_or_init(|| Regex::new(r"\d{2}\.\d{2}\.\d{4}\.?\s+\d{2}:\d{2}").unwrap())
}

fn pjl_rx() -> &'static Regex {
    static RX: OnceLock<Regex> = OnceLock::new();
    RX.get_or_init(|| Regex::new(r"(?:\x1B%-12345X)?@PJL[^\r\n]{0,512}(?:\r\n|\n|\r)?|\x1B%-12345X").unwrap())
}

const UEL: &[u8] = b"\x1B%-12345X";

fn is_volatile(line: &[u8]) -> bool {
    if line.is_empty() { return false; }
    let mut p = 0usize;
    let uel = line.len() >= UEL.len() && &line[..UEL.len()] == UEL;
    if uel { p += UEL.len(); }
    if uel && line.len() - p <= 2 { return true; }
    if line.len() - p >= 4 && &line[p..p + 4] == b"@PJL" { return true; }
    if line.len() > 400 { return false; }
    if line.iter().any(|&b| (b < 0x20 && b != b'\r' && b != b'\n' && b != b'\t') || b > 0x7E) {
        return false;
    }
    if let Ok(s) = std::str::from_utf8(line) {
        return vol_rx().is_match(s);
    }
    false
}

pub fn compute(data: &[u8], keep_body: bool) -> FingerprintResult {
    // Lossless Latin-1 byte <-> char conversion for PJL stripping & text scanning
    let latin: String = data.iter().map(|&b| b as char).collect();
    let stripped_str = pjl_rx().replace_all(&latin, "");
    let clean: Vec<u8> = stripped_str.chars().map(|c| c as u8).collect();

    let mut hasher = Sha256::new();
    let mut body = if keep_body { Vec::with_capacity(clean.len()) } else { Vec::new() };

    let mut i = 0usize;
    while i < clean.len() {
        let end = match clean[i..].iter().position(|&b| b == b'\n') {
            Some(rel) => i + rel + 1,
            None => clean.len(),
        };
        let slice = &clean[i..end];
        if !is_volatile(slice) {
            hasher.update(slice);
            if keep_body {
                body.extend_from_slice(slice);
            }
        }
        i = end;
    }

    let digest = hasher.finalize();
    let mut sha = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut sha, "{:02X}", b);
    }

    let id = id_rx().captures(&latin).and_then(|c| c.get(1)).map(|m| m.as_str().to_string());
    let date = dt_rx().find(&latin).map(|m| m.as_str().trim().to_string());

    FingerprintResult { body, sha, id, date }
}
