
pub fn is_virtual_junk_driver(name: &str) -> bool {
    let low = name.trim().to_lowercase();
    low.contains("print to pdf")
        || low.contains("xps document")
        || low.contains("onenote")
        || low == "fax"
        || low.contains("microsoft shared fax")
        || low.contains("virtual print class")
        || low.contains("point and print compatibility")
        || low.contains("software printer")
}

use serde::{Deserialize, Serialize};
use std::fs;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

static OS_DRV_CACHE: OnceLock<Mutex<Option<(Instant, Vec<String>)>>> = OnceLock::new();
static DIRECT_PRN_CACHE: OnceLock<Mutex<Option<(Instant, Vec<DirectPrinterInfo>)>>> = OnceLock::new();
const DRV_CACHE_TTL: Duration = Duration::from_secs(60);

pub fn invalidate_cache() {
    if let Some(m) = OS_DRV_CACHE.get() { if let Ok(mut g) = m.lock() { *g = None; } }
    if let Some(m) = DIRECT_PRN_CACHE.get() { if let Ok(mut g) = m.lock() { *g = None; } }
}

pub fn warm_caches() {
    let _ = list_installed_os_drivers_fresh(true);
    let _ = list_direct_printers_fresh(true);
}

use std::path::PathBuf;

#[derive(Clone, Serialize, Deserialize)]
pub struct VaultDriver {
    pub filename: String,
    pub kind: String, // "inf" | "zip" | "ppd"
    pub size_kb: u64,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct DirectPrinterInfo {
    pub name: String,
    pub driver_name: String,
    pub port_name: String,
    pub hidden: bool,
}

pub fn drivers_dir() -> PathBuf {
    crate::settings::data_dir().join("drivers")
}

pub fn sanitize_driver_filename(name: &str) -> Option<String> {
    let base = std::path::Path::new(name)
        .file_name()
        .and_then(|s| s.to_str())?
        .trim();
    if base.is_empty() || base.len() > 120 {
        return None;
    }
    let clean: String = base
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        .collect();
    if clean.is_empty() || clean.starts_with('.') || clean.contains("..") {
        return None;
    }
    let lower = clean.to_ascii_lowercase();
    if !(lower.ends_with(".inf") || lower.ends_with(".zip") || lower.ends_with(".ppd")) {
        return None;
    }
    Some(clean)
}

pub fn list_vault_drivers() -> Vec<VaultDriver> {
    let mut out = Vec::new();
    let dir = drivers_dir();
    if let Ok(rd) = fs::read_dir(&dir) {
        for ent in rd.flatten() {
            let p = ent.path();
            if !p.is_file() { continue; }
            if let Some(fname) = p.file_name().and_then(|s| s.to_str()) {
                let lower = fname.to_ascii_lowercase();
                let kind = if lower.ends_with(".inf") { "inf" }
                    else if lower.ends_with(".zip") { "zip" }
                    else if lower.ends_with(".ppd") { "ppd" }
                    else { continue; };
                let sz = ent.metadata().map(|m| (m.len() + 1023) / 1024).unwrap_or(0);
                out.push(VaultDriver { filename: fname.to_string(), kind: kind.to_string(), size_kb: sz });
            }
        }
    }
    out.sort_by(|a, b| a.filename.to_lowercase().cmp(&b.filename.to_lowercase()));
    out
}

pub fn save_vault_driver(raw_name: &str, bytes: &[u8]) -> Result<VaultDriver, String> {
    let en = crate::settings::is_en();
    if bytes.is_empty() || bytes.len() > 25 * 1024 * 1024 {
        return Err(if en { "Driver file must be between 1 byte and 25 MB." } else { "حجم ملف التعريف يجب أن يكون بين 1 بايت و 25 ميجابايت." }.into());
    }
    let clean = sanitize_driver_filename(raw_name).ok_or_else(|| {
        if en { "Allowed driver formats: .inf, .zip, or .ppd (ASCII filename)." }
        else { "الصيغ المسموحة للتعريف: .inf أو .zip أو .ppd (اسم ملف إنجليزي)." }.to_string()
    })?;
    let dir = drivers_dir();
    let _ = fs::create_dir_all(&dir);
    fs::write(dir.join(&clean), bytes).map_err(|e| e.to_string())?;
    let lower = clean.to_ascii_lowercase();
    let kind = if lower.ends_with(".inf") { "inf" } else if lower.ends_with(".zip") { "zip" } else { "ppd" };
    let sz = (bytes.len() as u64 + 1023) / 1024;
    crate::log::add_bi(
        "GATE",
        &format!("تم حفظ التعريف ({}) في مخزن التعريفات ({} KB).", clean, sz),
        &format!("Saved driver ({}) to Driver Vault ({} KB).", clean, sz),
    );
    Ok(VaultDriver { filename: clean, kind: kind.to_string(), size_kb: sz })
}

pub fn delete_vault_driver(raw_name: &str) -> Result<(), String> {
    let en = crate::settings::is_en();
    let clean = sanitize_driver_filename(raw_name).ok_or_else(|| {
        if en { "Invalid driver filename." } else { "اسم ملف التعريف غير صالح." }.to_string()
    })?;
    let target = drivers_dir().join(&clean);
    if target.exists() {
        fs::remove_file(&target).map_err(|e| e.to_string())?;
        crate::log::add_bi(
            "GATE",
            &format!("تم حذف التعريف ({}) من مخزن التعريفات.", clean),
            &format!("Removed driver ({}) from Driver Vault.", clean),
        );
    }
    Ok(())
}

pub fn list_installed_os_drivers_fresh(force: bool) -> Vec<String> {
    let cell = OS_DRV_CACHE.get_or_init(|| Mutex::new(None));
    if !force {
        if let Ok(g) = cell.lock() {
            if let Some((ts, ref list)) = *g {
                if ts.elapsed() < DRV_CACHE_TTL {
                    return list.clone();
                }
            }
        }
    }
    let out = list_installed_os_drivers_uncached();
    if let Ok(mut g) = cell.lock() {
        *g = Some((Instant::now(), out.clone()));
    }
    out
}

fn list_installed_os_drivers_uncached() -> Vec<String> {
    #[cfg(windows)]
    {
        let ps = "try { Get-PrinterDriver | Select-Object -ExpandProperty Name | Sort-Object -Unique } catch { '' }";
        let mut list: Vec<String> = crate::spooler::run_ps_hidden_pub(ps)
            .unwrap_or_default()
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty() && !is_virtual_junk_driver(l))
            .collect();
        list.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()));
        list.dedup();
        list
    }
    #[cfg(not(windows))]
    {
        let mut list = vec!["IPP Everywhere (Driverless)".to_string()];
        if let Ok(out) = std::process::Command::new("lpinfo").arg("-m").output() {
            for line in String::from_utf8_lossy(&out.stdout).lines().take(60) {
                let t = line.trim();
                if !t.is_empty() { list.push(t.to_string()); }
            }
        }
        list
    }
}

pub fn list_direct_printers() -> Vec<DirectPrinterInfo> {
    list_direct_printers_fresh(false)
}

pub fn list_direct_printers_fresh(force: bool) -> Vec<DirectPrinterInfo> {
    let cell = DIRECT_PRN_CACHE.get_or_init(|| Mutex::new(None));
    if !force {
        if let Ok(g) = cell.lock() {
            if let Some((ts, ref list)) = *g {
                if ts.elapsed() < DRV_CACHE_TTL {
                    return list.clone();
                }
            }
        }
    }
    let out = list_direct_printers_uncached();
    if let Ok(mut g) = cell.lock() {
        *g = Some((Instant::now(), out.clone()));
    }
    out
}

fn list_direct_printers_uncached() -> Vec<DirectPrinterInfo> {
    let s = crate::settings::get();
    let gate_names: Vec<String> = s.routes.iter().map(|r| r.gate_queue_name.trim().to_lowercase()).collect();
    let mut out: Vec<DirectPrinterInfo> = Vec::new();
    let mut seen: Vec<String> = Vec::new();

    #[cfg(windows)]
    {
        let ps = "try { Get-Printer | ForEach-Object { $_.Name + '|' + $_.DriverName + '|' + $_.PortName } } catch { '' }";
        if let Some(txt) = crate::spooler::run_ps_hidden_pub(ps) {
            for line in txt.lines() {
                let parts: Vec<&str> = line.splitn(3, '|').collect();
                if parts.len() < 3 { continue; }
                let (name, drv, port) = (parts[0].trim(), parts[1].trim(), parts[2].trim());
                if name.is_empty() { continue; }
                let low = name.to_lowercase();
                if gate_names.contains(&low) || port.starts_with("IP_127.0.0.1_") { continue; }
                if matches!(low.as_str(), "microsoft print to pdf" | "microsoft xps document writer" | "fax" | "onenote (desktop)" | "onenote for windows 10") {
                    continue;
                }
                seen.push(low);
                out.push(DirectPrinterInfo { name: name.to_string(), driver_name: drv.to_string(), port_name: port.to_string(), hidden: false });
            }
        }
    }

    #[cfg(not(windows))]
    {
        if let Ok(res) = std::process::Command::new("lpstat").arg("-v").output() {
            for line in String::from_utf8_lossy(&res.stdout).lines() {
                if let Some(rest) = line.strip_prefix("device for ") {
                    if let Some((pname, uri)) = rest.split_once(':') {
                        let (name, uri) = (pname.trim(), uri.trim());
                        let low = name.to_lowercase();
                        if gate_names.contains(&low) || uri.contains("127.0.0.1") { continue; }
                        seen.push(low);
                        out.push(DirectPrinterInfo { name: name.to_string(), driver_name: "CUPS".to_string(), port_name: uri.to_string(), hidden: false });
                    }
                }
            }
        }
    }

    for h in &s.hidden_printers {
        let low = h.name.to_lowercase();
        if !seen.contains(&low) {
            out.push(DirectPrinterInfo {
                name: h.name.clone(),
                driver_name: h.driver_name.clone(),
                port_name: if !h.port_name.is_empty() { h.port_name.clone() } else { h.device_uri.clone() },
                hidden: true,
            });
        }
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

pub fn hide_direct_printer(name: &str) -> String {
    invalidate_cache();
    let en = crate::settings::is_en();
    let target = name.trim();
    if target.is_empty() {
        return if en { "Invalid printer name." } else { "اسم الطابعة غير صالح." }.into();
    }
    let found = match list_direct_printers().into_iter().find(|p| p.name.eq_ignore_ascii_case(target) && !p.hidden) {
        Some(p) => p,
        None => return if en { "Printer not found or already hidden." } else { "الطابعة غير موجودة أو مخفية بالفعل." }.into(),
    };
    let res = crate::spooler::remove_os_printer_queue(&found.name);
    if res.starts_with("OK") {
        let mut s = crate::settings::get();
        s.hidden_printers.retain(|x| !x.name.eq_ignore_ascii_case(&found.name));
        s.hidden_printers.push(crate::settings::HiddenPrinterBackup {
            name: found.name.clone(),
            driver_name: found.driver_name.clone(),
            port_name: found.port_name.clone(),
            device_uri: found.port_name.clone(),
        });
        crate::settings::set_and_save(s);
    }
    res
}

pub fn restore_direct_printer(name: &str) -> String {
    invalidate_cache();
    let en = crate::settings::is_en();
    let target = name.trim();
    let s = crate::settings::get();
    let bkp = match s.hidden_printers.iter().find(|x| x.name.eq_ignore_ascii_case(target)).cloned() {
        Some(b) => b,
        None => return if en { "Hidden printer backup not found." } else { "لم يتم العثور على نسخة احتياطية لهذه الطابعة." }.into(),
    };
    let res = crate::spooler::restore_os_printer_queue(&bkp.name, &bkp.driver_name, &bkp.port_name);
    if res.starts_with("OK") {
        let mut s2 = crate::settings::get();
        s2.hidden_printers.retain(|x| !x.name.eq_ignore_ascii_case(&bkp.name));
        crate::settings::set_and_save(s2);
    }
    res
}
