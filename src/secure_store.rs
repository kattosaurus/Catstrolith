use std::path::Path;

use ring::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use ring::rand::{SecureRandom, SystemRandom};
use zeroize::Zeroize;

const MAGIC: &[u8; 8] = b"CATSSEC1";
const AAD: &[u8] = b"Catstrolith secure account store v1";
const NONCE_LEN: usize = 12;
const TAG_LEN: usize = 16;

fn random_bytes<const N: usize>() -> Result<[u8; N], String> {
    let mut bytes = [0u8; N];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| "Could not generate random bytes".to_string())?;
    Ok(bytes)
}

fn seal(key: &[u8; 32], plaintext: &[u8]) -> Result<Vec<u8>, String> {
    let nonce = random_bytes::<NONCE_LEN>()?;
    let unbound = UnboundKey::new(&AES_256_GCM, key)
        .map_err(|_| "Could not initialize AES-256-GCM".to_string())?;
    let aes = LessSafeKey::new(unbound);
    let nonce_key = Nonce::try_assume_unique_for_key(&nonce)
        .map_err(|_| "Could not create a unique nonce".to_string())?;
    let mut data = plaintext.to_vec();
    aes.seal_in_place_append_tag(nonce_key, Aad::from(AAD), &mut data)
        .map_err(|_| "Could not encrypt data".to_string())?;
    let mut out = Vec::with_capacity(NONCE_LEN + data.len());
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&data);
    Ok(out)
}

fn open(key: &[u8; 32], data: &[u8]) -> Result<Vec<u8>, String> {
    if data.len() < NONCE_LEN + TAG_LEN {
        return Err("Encrypted data is truncated".into());
    }
    let (nonce, ciphertext) = data.split_at(NONCE_LEN);
    let mut nonce_array = [0u8; NONCE_LEN];
    nonce_array.copy_from_slice(nonce);
    let unbound = UnboundKey::new(&AES_256_GCM, key)
        .map_err(|_| "Could not initialize AES-256-GCM".to_string())?;
    let aes = LessSafeKey::new(unbound);
    let nonce = Nonce::try_assume_unique_for_key(&nonce_array)
        .map_err(|_| "Could not read the nonce".to_string())?;
    let mut plaintext = ciphertext.to_vec();
    aes.open_in_place(nonce, Aad::from(AAD), &mut plaintext)
        .map_err(|_| "Could not decrypt data (wrong key or corrupted file)".to_string())?;
    plaintext.truncate(plaintext.len() - TAG_LEN);
    Ok(plaintext)
}

#[cfg(windows)]
fn dpapi_entropy(storage_dir: &Path) -> Vec<u8> {
    use ring::digest::{SHA256, digest};

    let mut input = b"Catstrolith DPAPI entropy v1".to_vec();
    input.extend_from_slice(storage_dir.to_string_lossy().as_bytes());
    digest(&SHA256, &input).as_ref().to_vec()
}

#[cfg(windows)]
fn dpapi_protect(plaintext: &[u8], storage_dir: &Path) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData,
    };

    let entropy = dpapi_entropy(storage_dir);
    let input = CRYPT_INTEGER_BLOB {
        cbData: plaintext.len() as u32,
        pbData: plaintext.as_ptr() as *mut u8,
    };
    let ent = CRYPT_INTEGER_BLOB {
        cbData: entropy.len() as u32,
        pbData: entropy.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    let ok = unsafe {
        CryptProtectData(
            &input,
            std::ptr::null(),
            &ent,
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if ok == 0 {
        return Err(format!(
            "Windows DPAPI encryption failed: {}",
            std::io::Error::last_os_error()
        ));
    }
    let bytes =
        unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec() };
    unsafe {
        LocalFree(output.pbData.cast());
    }
    Ok(bytes)
}

#[cfg(windows)]
fn dpapi_unprotect(blob: &[u8], storage_dir: &Path) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptUnprotectData,
    };

    let entropy = dpapi_entropy(storage_dir);
    let input = CRYPT_INTEGER_BLOB {
        cbData: blob.len() as u32,
        pbData: blob.as_ptr() as *mut u8,
    };
    let ent = CRYPT_INTEGER_BLOB {
        cbData: entropy.len() as u32,
        pbData: entropy.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    let ok = unsafe {
        CryptUnprotectData(
            &input,
            std::ptr::null_mut(),
            &ent,
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if ok == 0 {
        return Err(format!(
            "Windows DPAPI could not unwrap the encryption key (different Windows user or machine?): {}",
            std::io::Error::last_os_error()
        ));
    }
    let bytes =
        unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec() };
    unsafe {
        LocalFree(output.pbData.cast());
    }
    Ok(bytes)
}

#[cfg(windows)]
pub fn restrict_file_acl(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_ALL, HANDLE, LocalFree};
    use windows_sys::Win32::Security::Authorization::{
        EXPLICIT_ACCESS_W, GRANT_ACCESS, SetEntriesInAclW, TRUSTEE_IS_GROUP, TRUSTEE_IS_SID,
        TRUSTEE_IS_USER, TRUSTEE_W,
    };
    use windows_sys::Win32::Security::{
        ACL, AllocateAndInitializeSid, DACL_SECURITY_INFORMATION, FreeSid, GetTokenInformation,
        InitializeSecurityDescriptor, NO_INHERITANCE, OWNER_SECURITY_INFORMATION,
        PROTECTED_DACL_SECURITY_INFORMATION, PSID, SECURITY_DESCRIPTOR, SECURITY_NT_AUTHORITY,
        SetFileSecurityW, SetSecurityDescriptorDacl, SetSecurityDescriptorOwner, TOKEN_QUERY,
        TOKEN_USER, TokenUser,
    };
    use windows_sys::Win32::System::SystemServices::{
        SECURITY_DESCRIPTOR_REVISION, SECURITY_LOCAL_SYSTEM_RID,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return Err("Could not open the current process token".into());
        }
        let mut len = 0u32;
        let _ = GetTokenInformation(token, TokenUser, std::ptr::null_mut(), 0, &mut len);
        let mut buffer = vec![0u64; (len as usize).div_ceil(8)];
        let ok = GetTokenInformation(
            token,
            TokenUser,
            buffer.as_mut_ptr().cast(),
            (buffer.len() * 8) as u32,
            &mut len,
        );
        CloseHandle(token);
        if ok == 0 || (len as usize) > buffer.len() * 8 {
            return Err("Could not read the current user SID".into());
        }
        let user_sid: PSID = (*(buffer.as_ptr().cast::<TOKEN_USER>())).User.Sid;

        let mut system_sid: PSID = std::ptr::null_mut();
        if AllocateAndInitializeSid(
            &SECURITY_NT_AUTHORITY,
            1,
            SECURITY_LOCAL_SYSTEM_RID as u32,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            &mut system_sid,
        ) == 0
        {
            return Err("Could not create the SYSTEM SID".into());
        }

        let entries = [
            EXPLICIT_ACCESS_W {
                grfAccessPermissions: GENERIC_ALL,
                grfAccessMode: GRANT_ACCESS,
                grfInheritance: NO_INHERITANCE,
                Trustee: TRUSTEE_W {
                    TrusteeForm: TRUSTEE_IS_SID,
                    TrusteeType: TRUSTEE_IS_USER,
                    ptstrName: user_sid.cast::<u16>(),
                    ..Default::default()
                },
            },
            EXPLICIT_ACCESS_W {
                grfAccessPermissions: GENERIC_ALL,
                grfAccessMode: GRANT_ACCESS,
                grfInheritance: NO_INHERITANCE,
                Trustee: TRUSTEE_W {
                    TrusteeForm: TRUSTEE_IS_SID,
                    TrusteeType: TRUSTEE_IS_GROUP,
                    ptstrName: system_sid.cast::<u16>(),
                    ..Default::default()
                },
            },
        ];
        let mut acl: *mut ACL = std::ptr::null_mut();
        let status = SetEntriesInAclW(
            entries.len() as u32,
            entries.as_ptr(),
            std::ptr::null(),
            &mut acl,
        );
        FreeSid(system_sid);
        if status != 0 || acl.is_null() {
            return Err(format!(
                "Could not build a private file ACL (error {status})"
            ));
        }

        let mut sd = SECURITY_DESCRIPTOR::default();
        let sd_ptr: *mut SECURITY_DESCRIPTOR = &mut sd;
        let ok = InitializeSecurityDescriptor(sd_ptr.cast(), SECURITY_DESCRIPTOR_REVISION) != 0
            && SetSecurityDescriptorOwner(sd_ptr.cast(), user_sid, 0) != 0
            && SetSecurityDescriptorDacl(sd_ptr.cast(), 1, acl, 0) != 0;
        let ok = ok && {
            let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
            SetFileSecurityW(
                wide.as_ptr(),
                DACL_SECURITY_INFORMATION
                    | OWNER_SECURITY_INFORMATION
                    | PROTECTED_DACL_SECURITY_INFORMATION,
                sd_ptr.cast(),
            ) != 0
        };
        LocalFree(acl.cast());
        if !ok {
            return Err(format!(
                "Could not restrict permissions on {}: {}",
                path.display(),
                std::io::Error::last_os_error()
            ));
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn restrict_file_acl(path: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
            .map_err(|e| e.to_string())?;
    }
    let _ = path;
    Ok(())
}

fn unwrap_key(wrapped_key: &[u8], storage_dir: &Path) -> Result<[u8; 32], String> {
    #[cfg(windows)]
    let mut raw = dpapi_unprotect(wrapped_key, storage_dir)?;
    #[cfg(not(windows))]
    let mut raw = {
        let key_path = storage_dir.join("accounts.key");
        std::fs::read(&key_path).map_err(|e| format!("Could not read the encryption key: {e}"))?
    };
    let result = if raw.len() != 32 {
        Err("The stored encryption key has an unexpected size".into())
    } else {
        let mut key = [0u8; 32];
        key.copy_from_slice(&raw);
        Ok(key)
    };
    raw.zeroize();
    result
}

fn wrap_key(key: &[u8; 32], storage_dir: &Path) -> Result<Vec<u8>, String> {
    #[cfg(windows)]
    {
        dpapi_protect(key, storage_dir)
    }
    #[cfg(not(windows))]
    {
        let key_path = storage_dir.join("accounts.key");
        let tmp = storage_dir.join("accounts.key.tmp");
        std::fs::write(&tmp, key).map_err(|e| e.to_string())?;
        restrict_file_acl(&tmp)?;
        let _ = std::fs::remove_file(&key_path);
        std::fs::rename(&tmp, &key_path).map_err(|e| e.to_string())?;
        Ok(Vec::new())
    }
}

fn parse_envelope(bytes: &[u8]) -> Result<(&[u8], &[u8]), String> {
    if bytes.len() < MAGIC.len() + 4 {
        return Err("Encrypted file is truncated".into());
    }
    if &bytes[..MAGIC.len()] != MAGIC {
        return Err("Encrypted file has an unrecognized format".into());
    }
    let key_len =
        u32::from_le_bytes(bytes[MAGIC.len()..MAGIC.len() + 4].try_into().unwrap()) as usize;
    let start = MAGIC.len() + 4;
    let payload_start = start
        .checked_add(key_len)
        .ok_or("Encrypted file is corrupted")?;
    if bytes.len() < payload_start + NONCE_LEN + TAG_LEN {
        return Err("Encrypted file is truncated".into());
    }
    Ok((&bytes[start..payload_start], &bytes[payload_start..]))
}

pub fn write_secret(path: &Path, plaintext: &[u8]) -> Result<(), String> {
    let storage_dir = path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(storage_dir).map_err(|e| e.to_string())?;

    let existing = std::fs::read(path).ok();
    let (mut key, wrapped_key) = match existing
        .as_deref()
        .and_then(|bytes| parse_envelope(bytes).ok())
    {
        Some((wrapped, _payload)) => (unwrap_key(wrapped, storage_dir)?, wrapped.to_vec()),
        None => {
            let fresh = random_bytes::<32>()?;
            let wrapped = wrap_key(&fresh, storage_dir)?;
            (fresh, wrapped)
        }
    };
    let encrypted = seal(&key, plaintext);
    key.zeroize();
    let encrypted = encrypted?;

    let mut file = Vec::with_capacity(MAGIC.len() + 4 + wrapped_key.len() + encrypted.len());
    file.extend_from_slice(MAGIC);
    file.extend_from_slice(&(wrapped_key.len() as u32).to_le_bytes());
    file.extend_from_slice(&wrapped_key);
    file.extend_from_slice(&encrypted);

    let tmp = path.with_extension("enc.tmp");
    std::fs::write(&tmp, &file).map_err(|e| format!("Could not write encrypted store: {e}"))?;
    restrict_file_acl(&tmp)?;
    let _ = std::fs::remove_file(path);
    std::fs::rename(&tmp, path).map_err(|e| format!("Could not replace encrypted store: {e}"))?;
    if let Ok(meta) = std::fs::metadata(path) {
        let mut perms = meta.permissions();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            perms.set_mode(0o600);
            let _ = std::fs::set_permissions(path, perms);
        }
        #[cfg(not(unix))]
        let _ = &mut perms;
    }
    Ok(())
}

pub fn read_secret(path: &Path) -> Result<Vec<u8>, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("Could not read encrypted store: {e}"))?;
    let (wrapped_key, payload) = parse_envelope(&bytes)?;
    let storage_dir = path.parent().unwrap_or_else(|| Path::new("."));
    let mut key = unwrap_key(wrapped_key, storage_dir)?;
    let result = open(&key, payload);
    key.zeroize();
    result
}

pub fn secure_delete(path: &Path) {
    if let Ok(metadata) = std::fs::metadata(path) {
        let size = metadata.len().min(1 << 20) as usize;
        if let Ok(mut data) = random_bytes::<4096>() {
            if let Ok(file) = std::fs::OpenOptions::new().write(true).open(path) {
                use std::io::Write;
                let mut writer = file;
                let mut remaining = size;
                while remaining > 0 {
                    let chunk = remaining.min(data.len());
                    if writer.write_all(&data[..chunk]).is_err() {
                        break;
                    }
                    remaining -= chunk;
                }
                let _ = writer.flush();
                let _ = writer.sync_all();
            }
            data.zeroize();
        }
    }
    let _ = std::fs::remove_file(path);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encrypts_roundtrips_and_hides_plaintext() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("accounts.enc");
        let secret = b"{\"token\":\"eyJhbGciOiJSuperSecretToken\"}";

        write_secret(&path, secret).unwrap();
        assert_eq!(read_secret(&path).unwrap(), secret);

        let raw = std::fs::read(&path).unwrap();
        assert!(!raw.windows(10).any(|w| w == b"SuperSecret"));
        assert_eq!(&raw[..MAGIC.len()], MAGIC);

        write_secret(&path, b"updated secret").unwrap();
        assert_eq!(read_secret(&path).unwrap(), b"updated secret");
    }

    #[test]
    fn detects_tampering() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("accounts.enc");
        write_secret(&path, b"token data").unwrap();
        let mut raw = std::fs::read(&path).unwrap();
        let last = raw.len() - 1;
        raw[last] ^= 0x01;
        std::fs::write(&path, raw).unwrap();
        assert!(read_secret(&path).is_err());
    }

    #[test]
    fn secure_delete_removes_legacy_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("accounts.json");
        std::fs::write(&path, b"plaintext refresh_token").unwrap();
        secure_delete(&path);
        assert!(!path.exists());
    }
}
