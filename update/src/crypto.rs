//! SHA-256 and ECDSA with the curve P-256, both done by Windows.

use std::{ffi::c_void, ptr::null};

type P = *mut c_void;

#[link(name = "bcrypt", kind = "raw-dylib")]
unsafe extern "system" {
    fn BCryptOpenAlgorithmProvider(out: *mut P, name: *const u16, provider: *const u16, flags: u32) -> i32;
    fn BCryptCloseAlgorithmProvider(a: P, flags: u32) -> i32;
    fn BCryptHash(a: P, secret: *const u8, secret_len: u32, data: *const u8, len: u32, out: *mut u8, out_len: u32) -> i32;
    fn BCryptGenerateKeyPair(a: P, out: *mut P, bits: u32, flags: u32) -> i32;
    fn BCryptFinalizeKeyPair(key: P, flags: u32) -> i32;
    fn BCryptExportKey(key: P, wrap: P, kind: *const u16, out: *mut u8, cap: u32, len: *mut u32, flags: u32) -> i32;
    fn BCryptImportKeyPair(a: P, wrap: P, kind: *const u16, out: *mut P, data: *const u8, len: u32, flags: u32) -> i32;
    fn BCryptDestroyKey(key: P) -> i32;
    fn BCryptSignHash(key: P, padding: *const c_void, hash: *const u8, hash_len: u32, out: *mut u8, cap: u32, len: *mut u32, flags: u32) -> i32;
    fn BCryptVerifySignature(key: P, padding: *const c_void, hash: *const u8, hash_len: u32, signature: *const u8, len: u32, flags: u32) -> i32;
}

const PUBLIC: (&str, u32) = ("ECCPUBLICBLOB", 0x3153_4345);
const PRIVATE: (&str, u32) = ("ECCPRIVATEBLOB", 0x3253_4345);

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn ok(status: i32) -> Result<(), String> {
    if status >= 0 { Ok(()) } else { Err(format!("Windows' cryptography failed ({status:#x})")) }
}

struct Algorithm(P);

impl Algorithm {
    fn open(name: &str) -> Result<Self, String> {
        let mut a: P = std::ptr::null_mut();
        // SAFETY: the name ends with 0 and lives through the call.
        ok(unsafe { BCryptOpenAlgorithmProvider(&mut a, wide(name).as_ptr(), null(), 0) })?;
        Ok(Self(a))
    }
}

impl Drop for Algorithm {
    fn drop(&mut self) {
        // SAFETY: opened by us and closed only here.
        unsafe { BCryptCloseAlgorithmProvider(self.0, 0) };
    }
}

/// A key, and the algorithm that has to outlive it: fields drop in this order.
struct Key(Handle, #[allow(dead_code)] Algorithm);
struct Handle(P);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: made by us and destroyed only here.
        unsafe { BCryptDestroyKey(self.0) };
    }
}

impl Key {
    /// 64 bytes are a public key, 96 one that can sign.
    fn read(bytes: &[u8]) -> Result<Self, String> {
        let (kind, magic) = match bytes.len() {
            64 => PUBLIC,
            96 => PRIVATE,
            _ => return Err("This is not a key".into()),
        };
        let a = Algorithm::open("ECDSA_P256")?;
        let blob = [&magic.to_le_bytes()[..], &32u32.to_le_bytes(), bytes].concat();
        let mut key: P = std::ptr::null_mut();
        // SAFETY: `blob` is a header and as many bytes as that promises.
        ok(unsafe { BCryptImportKeyPair(a.0, std::ptr::null_mut(), wide(kind).as_ptr(), &mut key, blob.as_ptr(), blob.len() as u32, 0) })?;
        Ok(Self(Handle(key), a))
    }
}

pub fn sha256(data: &[u8]) -> Result<[u8; 32], String> {
    let len = u32::try_from(data.len()).map_err(|_| "Too large")?;
    let a = Algorithm::open("SHA256")?;
    let mut out = [0; 32];
    // SAFETY: both lengths are those of the slices.
    ok(unsafe { BCryptHash(a.0, null(), 0, data.as_ptr(), len, out.as_mut_ptr(), 32) })?;
    Ok(out)
}

/// A new key that can sign. Its first 64 bytes are the public one.
pub fn new_key() -> Result<Vec<u8>, String> {
    let a = Algorithm::open("ECDSA_P256")?;
    let mut key: P = std::ptr::null_mut();
    // SAFETY: `key` gets a handle, which `Handle` destroys.
    ok(unsafe { BCryptGenerateKeyPair(a.0, &mut key, 256, 0) })?;
    let key = Key(Handle(key), a);
    let (mut out, mut len) = ([0u8; 8 + 96], 0);
    // SAFETY: `out` is as large as is said.
    unsafe {
        ok(BCryptFinalizeKeyPair(key.0.0, 0))?;
        ok(BCryptExportKey(key.0.0, std::ptr::null_mut(), wide(PRIVATE.0).as_ptr(), out.as_mut_ptr(), out.len() as u32, &mut len, 0))?;
    }
    if len as usize == out.len() { Ok(out[8..].to_vec()) } else { Err("Windows made a key of an unknown kind".into()) }
}

pub fn sign(key: &[u8], data: &[u8]) -> Result<Vec<u8>, String> {
    let (key, hash) = (Key::read(key)?, sha256(data)?);
    let (mut out, mut len) = ([0u8; 64], 0);
    // SAFETY: both lengths are those of the arrays.
    ok(unsafe { BCryptSignHash(key.0.0, null(), hash.as_ptr(), 32, out.as_mut_ptr(), 64, &mut len, 0) })?;
    Ok(out[..len as usize].to_vec())
}

pub fn verify(key: &[u8], data: &[u8], signature: &[u8]) -> bool {
    let (Ok(key), Ok(hash)) = (Key::read(key), sha256(data)) else { return false };
    // Windows returns 0 for a good signature and an error otherwise.
    // SAFETY: both lengths are those of the slices.
    signature.len() == 64 && unsafe { BCryptVerifySignature(key.0.0, null(), hash.as_ptr(), 32, signature.as_ptr(), 64, 0) } == 0
}
