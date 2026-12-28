use super::AppCache;
use anyhow::Result;
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

#[cfg(target_os = "macos")]
const KEYCHAIN_SERVICE: &str = "com.gpin.auth";
#[cfg(target_os = "macos")]
const KEYCHAIN_ACCOUNT: &str = "session";
#[cfg(target_os = "windows")]
const WINDOWS_CRED_TARGET: &str = "gpin:session";

impl AppCache {
    pub fn should_use_os_keychain_for(
        is_supported_os: bool,
        is_debug_build: bool,
        env_override: Option<&str>,
    ) -> bool {
        if !is_supported_os {
            return false;
        }
        if let Some(raw) = env_override.map(str::trim).filter(|s| !s.is_empty()) {
            match raw.to_ascii_lowercase().as_str() {
                "1" | "true" | "yes" | "on" => return true,
                "0" | "false" | "no" | "off" => return false,
                _ => {}
            }
        }
        !is_debug_build
    }

    pub fn save_session(&self, username: &str, cookie_header: &str) -> Result<()> {
        let payload = serde_json::json!({
            "username": username,
            "cookie": cookie_header,
        });
        let json = serde_json::to_string_pretty(&payload)?;

        if self.use_os_keychain && save_session_to_os_keychain(json.as_bytes()).is_ok() {
            if let Some(cfg_path) = &self.config_session_file {
                remove_file_if_exists(cfg_path)?;
            }
            remove_file_if_exists(&self.session_file())?;
            return Ok(());
        }

        if let Some(cfg_path) = &self.config_session_file {
            write_secure_session_file(cfg_path, &json)?;
            if cfg_path != &self.session_file() {
                remove_file_if_exists(&self.session_file())?;
            }
            return Ok(());
        }

        write_secure_session_file(&self.session_file(), &json)?;
        Ok(())
    }

    pub fn load_session(&self) -> Option<(String, String)> {
        if self.use_os_keychain {
            if let Some(raw) = load_session_from_os_keychain() {
                if let Some(parsed) = parse_session_json(&raw) {
                    return Some(parsed);
                }
            }
        }

        if let Some(cfg_path) = &self.config_session_file {
            if let Ok(raw) = fs::read_to_string(cfg_path) {
                if let Some(parsed) = parse_session_json(&raw) {
                    return Some(parsed);
                }
            }
        }

        let legacy_path = self.session_file();
        let raw = fs::read_to_string(&legacy_path).ok()?;
        let (user, cookie) = parse_session_json(&raw)?;
        if self.use_os_keychain || self.config_session_file.is_some() {
            let _ = self.save_session(&user, &cookie);
        }
        Some((user, cookie))
    }

    pub fn clear_session(&self) -> Result<()> {
        if self.use_os_keychain {
            delete_session_from_os_keychain();
        }
        if let Some(cfg_path) = &self.config_session_file {
            remove_file_if_exists(cfg_path)?;
        }
        remove_file_if_exists(&self.session_file())?;
        Ok(())
    }
}

pub(super) fn parse_session_json(raw: &str) -> Option<(String, String)> {
    let val: serde_json::Value = serde_json::from_str(raw).ok()?;
    let user = val.get("username")?.as_str()?.trim().to_string();
    let cookie = val.get("cookie")?.as_str()?.trim().to_string();
    if user.is_empty() || cookie.is_empty() {
        return None;
    }
    Some((user, cookie))
}

fn remove_file_if_exists(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err.into()),
    }
}

fn write_secure_session_file(path: &Path, json: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
        #[cfg(unix)]
        {
            let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
        }
    }

    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json)?;
    #[cfg(unix)]
    {
        fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600))?;
    }
    fs::rename(&tmp, path)?;
    #[cfg(unix)]
    {
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn save_session_to_os_keychain(payload: &[u8]) -> Result<()> {
    security_framework::passwords::set_generic_password(
        KEYCHAIN_SERVICE,
        KEYCHAIN_ACCOUNT,
        payload,
    )?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn load_session_from_os_keychain() -> Option<String> {
    let bytes =
        security_framework::passwords::get_generic_password(KEYCHAIN_SERVICE, KEYCHAIN_ACCOUNT)
            .ok()?;
    String::from_utf8(bytes).ok()
}

#[cfg(target_os = "macos")]
fn delete_session_from_os_keychain() {
    let _ = security_framework::passwords::delete_generic_password(
        KEYCHAIN_SERVICE,
        KEYCHAIN_ACCOUNT,
    );
}

#[cfg(target_os = "windows")]
fn encode_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(target_os = "windows")]
fn save_session_to_os_keychain(payload: &[u8]) -> Result<()> {
    use windows::core::PWSTR;
    use windows::Win32::Security::Credentials::{
        CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
    };

    let mut target = encode_wide_null(WINDOWS_CRED_TARGET);
    let mut blob = payload.to_vec();
    let cred = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(target.as_mut_ptr()),
        CredentialBlobSize: u32::try_from(blob.len())?,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    unsafe { CredWriteW(&cred, 0) }?;
    Ok(())
}

#[cfg(target_os = "windows")]
fn load_session_from_os_keychain() -> Option<String> {
    use std::ffi::c_void;
    use windows::core::PCWSTR;
    use windows::Win32::Security::Credentials::{
        CredFree, CredReadW, CREDENTIALW, CRED_TYPE_GENERIC,
    };

    let target = encode_wide_null(WINDOWS_CRED_TARGET);
    let mut cred_ptr: *mut CREDENTIALW = std::ptr::null_mut();
    unsafe {
        CredReadW(
            PCWSTR(target.as_ptr()),
            CRED_TYPE_GENERIC,
            None,
            &mut cred_ptr,
        )
        .ok()?;
    }
    if cred_ptr.is_null() {
        return None;
    }

    let result = unsafe {
        let cred = &*cred_ptr;
        if cred.CredentialBlob.is_null() || cred.CredentialBlobSize == 0 {
            None
        } else {
            let slice =
                std::slice::from_raw_parts(cred.CredentialBlob, cred.CredentialBlobSize as usize);
            std::str::from_utf8(slice).ok().map(str::to_string)
        }
    };
    unsafe { CredFree(cred_ptr as *const c_void) };
    result
}

#[cfg(target_os = "windows")]
fn delete_session_from_os_keychain() {
    use windows::core::PCWSTR;
    use windows::Win32::Security::Credentials::{CredDeleteW, CRED_TYPE_GENERIC};

    let target = encode_wide_null(WINDOWS_CRED_TARGET);
    unsafe {
        let _ = CredDeleteW(PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, None);
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn save_session_to_os_keychain(_payload: &[u8]) -> Result<()> {
    Err(anyhow::anyhow!("OS Keychain is not configured on this platform"))
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn load_session_from_os_keychain() -> Option<String> {
    None
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn delete_session_from_os_keychain() {}
