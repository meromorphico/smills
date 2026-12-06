
#[cfg(windows)]
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use std::fs;
use std::path::Path;

#[cfg(windows)]
const DPAPI_PREFIX: &str = "dpapi:v1:";

pub fn secure_random_bytes(len: usize) -> Result<Vec<u8>, String> {
    let mut buf = vec![0u8; len];
    getrandom::fill(&mut buf).map_err(|e| format!("CSPRNG failure: {e}"))?;
    Ok(buf)
}

#[cfg(windows)]
fn protect_bytes(plain: &[u8]) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::Foundation::{LocalFree, HLOCAL};
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let mut in_buf = plain.to_vec();
    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: in_buf.len() as u32,
        pbData: in_buf.as_mut_ptr(),
    };
    let mut out_blob = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };

    let ok = unsafe {
        CryptProtectData(
            &in_blob,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
    };
    if ok == 0 || out_blob.pbData.is_null() {
        return Err("Windows DPAPI CryptProtectData failed".to_string());
    }
    let slice = unsafe { std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize) };
    let out = slice.to_vec();
    unsafe {
        LocalFree(out_blob.pbData as HLOCAL);
    }
    Ok(out)
}

#[cfg(windows)]
fn unprotect_bytes(cipher: &[u8]) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::Foundation::{LocalFree, HLOCAL};
    use windows_sys::Win32::Security::Cryptography::{
        CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let mut in_buf = cipher.to_vec();
    let in_blob = CRYPT_INTEGER_BLOB {
        cbData: in_buf.len() as u32,
        pbData: in_buf.as_mut_ptr(),
    };
    let mut out_blob = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };

    let ok = unsafe {
        CryptUnprotectData(
            &in_blob,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        )
    };
    if ok == 0 || out_blob.pbData.is_null() {
        return Err("Windows DPAPI CryptUnprotectData failed".to_string());
    }
    let slice = unsafe { std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize) };
    let out = slice.to_vec();
    unsafe {
        LocalFree(out_blob.pbData as HLOCAL);
    }
    Ok(out)
}

pub fn encode_secret(plain: &str) -> Result<String, String> {
    let trimmed = plain.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    #[cfg(windows)]
    {
        let enc = protect_bytes(trimmed.as_bytes())?;
        Ok(format!("{DPAPI_PREFIX}{}", B64.encode(enc)))
    }
    #[cfg(not(windows))]
    {
        Ok(trimmed.to_string())
    }
}

pub fn decode_secret(stored: &str) -> Result<(String, bool), String> {
    let trimmed = stored.trim();
    if trimmed.is_empty() {
        return Ok((String::new(), false));
    }
    #[cfg(windows)]
    {
        if let Some(b64) = trimmed.strip_prefix(DPAPI_PREFIX) {
            let cipher = B64
                .decode(b64)
                .map_err(|e| format!("Corrupted encrypted secret: {e}"))?;
            let plain_bytes = unprotect_bytes(&cipher)?;
            let plain = String::from_utf8(plain_bytes)
                .map_err(|e| format!("Invalid UTF-8 in secret: {e}"))?;
            return Ok((plain.trim().to_string(), false));
        }
        return Ok((trimmed.to_string(), true));
    }
    #[cfg(not(windows))]
    {
        Ok((trimmed.to_string(), false))
    }
}

pub fn write_secret_file(path: &Path, secret: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create secret dir: {e}"))?;
    }
    let encoded = encode_secret(secret)?;
    fs::write(path, encoded.as_bytes()).map_err(|e| format!("Failed to write secret: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

pub fn read_secret_file(path: &Path) -> Result<Option<String>, String> {
    let raw = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("Failed to read secret: {e}")),
    };
    let (plain, needs_migration) = decode_secret(&raw)?;
    if plain.is_empty() {
        return Ok(None);
    }
    if needs_migration {
        let _ = write_secret_file(path, &plain);
    }
    Ok(Some(plain))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_encode_decode() {
        let secret = "sk-test-secret-12345";
        let enc = encode_secret(secret).expect("encode");
        #[cfg(windows)]
        assert!(enc.starts_with(DPAPI_PREFIX));
        let (dec, migrated) = decode_secret(&enc).expect("decode");
        assert_eq!(dec, secret);
        assert!(!migrated);

        let (plain_dec, was_legacy) = decode_secret(secret).expect("legacy decode");
        assert_eq!(plain_dec, secret);
        #[cfg(windows)]
        assert!(was_legacy);
        #[cfg(not(windows))]
        assert!(!was_legacy);
    }

    #[test]
    fn random_bytes_length() {
        let b = secure_random_bytes(32).expect("csprng");
        assert_eq!(b.len(), 32);
    }
}
