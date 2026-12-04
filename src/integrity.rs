use base64::{engine::general_purpose::STANDARD as B64, Engine};
use hmac::{Hmac, Mac};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::fs;
use std::path::PathBuf;
use std::sync::OnceLock;

type HmacSha256 = Hmac<Sha256>;

#[derive(Serialize, Deserialize)]
struct SealedEnvelope {
    v: u8,
    payload: String,
    sig: String,
}

#[cfg(windows)]
mod dpapi {
    use std::ptr;

    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    #[link(name = "crypt32")]
    extern "system" {
        fn CryptProtectData(
            p_data_in: *const DataBlob,
            sz_data_descr: *const u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut u8,
            p_prompt_struct: *mut u8,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;

        fn CryptUnprotectData(
            p_data_in: *const DataBlob,
            ppsz_data_descr: *mut *mut u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut u8,
            p_prompt_struct: *mut u8,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn LocalFree(hmem: *mut u8) -> *mut u8;
    }

    const ENTROPY: &[u8] = b"DedupPrint_v1_SealEntropy";

    pub fn protect(plain: &[u8]) -> Option<Vec<u8>> {
        let mut in_buf = plain.to_vec();
        let mut ent_buf = ENTROPY.to_vec();
        let in_blob = DataBlob { cb_data: in_buf.len() as u32, pb_data: in_buf.as_mut_ptr() };
        let ent_blob = DataBlob { cb_data: ent_buf.len() as u32, pb_data: ent_buf.as_mut_ptr() };
        let mut out_blob = DataBlob { cb_data: 0, pb_data: ptr::null_mut() };
        unsafe {
            let ok = CryptProtectData(
                &in_blob,
                ptr::null(),
                &ent_blob,
                ptr::null_mut(),
                ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            );
            if ok == 0 || out_blob.pb_data.is_null() {
                return None;
            }
            let slice = std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize);
            let res = slice.to_vec();
            LocalFree(out_blob.pb_data);
            Some(res)
        }
    }

    pub fn unprotect(cipher: &[u8]) -> Option<Vec<u8>> {
        let mut in_buf = cipher.to_vec();
        let mut ent_buf = ENTROPY.to_vec();
        let in_blob = DataBlob { cb_data: in_buf.len() as u32, pb_data: in_buf.as_mut_ptr() };
        let ent_blob = DataBlob { cb_data: ent_buf.len() as u32, pb_data: ent_buf.as_mut_ptr() };
        let mut out_blob = DataBlob { cb_data: 0, pb_data: ptr::null_mut() };
        unsafe {
            let ok = CryptUnprotectData(
                &in_blob,
                ptr::null_mut(),
                &ent_blob,
                ptr::null_mut(),
                ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            );
            if ok == 0 || out_blob.pb_data.is_null() {
                return None;
            }
            let slice = std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize);
            let res = slice.to_vec();
            LocalFree(out_blob.pb_data);
            Some(res)
        }
    }
}

#[cfg(not(windows))]
mod dpapi {
    pub fn protect(plain: &[u8]) -> Option<Vec<u8>> { Some(plain.to_vec()) }
    pub fn unprotect(cipher: &[u8]) -> Option<Vec<u8>> { Some(cipher.to_vec()) }
}

static SEAL_KEY: OnceLock<[u8; 32]> = OnceLock::new();

fn key_path() -> PathBuf {
    crate::settings::data_dir().join("seal.key")
}

fn load_or_create_key() -> [u8; 32] {
    let dir = crate::settings::data_dir();
    let _ = fs::create_dir_all(&dir);
    let kp = key_path();
    if let Ok(blob) = fs::read(&kp) {
        if let Some(plain) = dpapi::unprotect(&blob) {
            if plain.len() == 32 {
                let mut k = [0u8; 32];
                k.copy_from_slice(&plain);
                return k;
            }
        }
    }
    let mut k = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut k);
    if let Some(blob) = dpapi::protect(&k) {
        let tmp = kp.with_extension("key.tmp");
        if fs::write(&tmp, &blob).is_ok() {
            let _ = fs::rename(&tmp, &kp);
        }
    }
    k
}

fn seal_key() -> &'static [u8; 32] {
    SEAL_KEY.get_or_init(load_or_create_key)
}

fn compute_hmac(domain: &str, payload: &str) -> Vec<u8> {
    let mut mac = HmacSha256::new_from_slice(seal_key()).expect("valid 32-byte key");
    mac.update(domain.as_bytes());
    mac.update(&[0u8]);
    mac.update(payload.as_bytes());
    mac.finalize().into_bytes().to_vec()
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() { return false; }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub fn seal_json(domain: &str, payload: &str) -> Result<String, String> {
    let sig = B64.encode(compute_hmac(domain, payload));
    let env = SealedEnvelope {
        v: 8,
        payload: payload.to_string(),
        sig,
    };
    serde_json::to_string_pretty(&env).map_err(|e| e.to_string())
}

pub enum UnsealResult {
    Ok(String),
    Tampered,
}

pub fn unseal_json(domain: &str, raw: &str) -> UnsealResult {
    let Ok(env) = serde_json::from_str::<SealedEnvelope>(raw) else {
        return UnsealResult::Tampered;
    };
    if env.v != 8 || env.sig.is_empty() {
        return UnsealResult::Tampered;
    }
    let Ok(got) = B64.decode(&env.sig) else {
        return UnsealResult::Tampered;
    };
    let expected = compute_hmac(domain, &env.payload);
    if ct_eq(&got, &expected) {
        UnsealResult::Ok(env.payload)
    } else {
        UnsealResult::Tampered
    }
}
