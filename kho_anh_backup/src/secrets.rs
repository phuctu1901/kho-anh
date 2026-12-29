//! Where secrets live: the macOS Keychain or Windows Credential Manager in the app, memory in tests.

use std::{collections::HashMap, sync::Mutex};

use crate::error::{BackupError, Result};

/// Keychain service of the Kho Anh app.
pub const DEFAULT_KEYCHAIN_SERVICE: &str = "vn.khoanh.app";
/// Account holding the age identity (the recovery code).
pub const ACCOUNT_BACKUP_KEY: &str = "backup-identity";
/// Account holding the Google OAuth refresh token.
pub const ACCOUNT_REFRESH_TOKEN: &str = "google-refresh-token";
/// Account for the OAuth client secret; the app stores it, this crate only reserves the name.
pub const ACCOUNT_CLIENT_SECRET: &str = "google-client-secret";

/// Named secrets. Implementations must never log values.
pub trait SecretStore: Send + Sync {
    fn get(&self, account: &str) -> Result<Option<String>>;
    fn set(&self, account: &str, secret: &str) -> Result<()>;
    /// Deleting a missing secret is not an error.
    fn delete(&self, account: &str) -> Result<()>;
}

/// Volatile store for tests and examples.
#[derive(Default)]
pub struct MemorySecretStore {
    secrets: Mutex<HashMap<String, String>>,
}

impl MemorySecretStore {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, String>> {
        self.secrets.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl SecretStore for MemorySecretStore {
    fn get(&self, account: &str) -> Result<Option<String>> {
        Ok(self.lock().get(account).cloned())
    }

    fn set(&self, account: &str, secret: &str) -> Result<()> {
        self.lock().insert(account.to_owned(), secret.to_owned());
        Ok(())
    }

    fn delete(&self, account: &str) -> Result<()> {
        self.lock().remove(account);
        Ok(())
    }
}

/// Generic passwords in the login Keychain under one service name.
#[cfg(target_os = "macos")]
pub struct KeychainStore {
    service: String,
}

#[cfg(target_os = "macos")]
impl KeychainStore {
    /// Tests must pass their own service so the app's real items are never touched.
    pub fn new(service: impl Into<String>) -> Self {
        Self {
            service: service.into(),
        }
    }
}

#[cfg(target_os = "macos")]
impl Default for KeychainStore {
    fn default() -> Self {
        Self::new(DEFAULT_KEYCHAIN_SERVICE)
    }
}

#[cfg(target_os = "macos")]
const ERR_SEC_ITEM_NOT_FOUND: i32 = -25300;

#[cfg(target_os = "macos")]
fn keychain_error(action: &str, account: &str, error: security_framework::base::Error) -> BackupError {
    BackupError::SecretStore(format!("{action} Keychain item {account:?}: {error}"))
}

#[cfg(target_os = "macos")]
impl SecretStore for KeychainStore {
    fn get(&self, account: &str) -> Result<Option<String>> {
        match security_framework::passwords::get_generic_password(&self.service, account) {
            Ok(bytes) => String::from_utf8(bytes)
                .map(Some)
                .map_err(|_| BackupError::SecretStore(format!("Keychain item {account:?} is not UTF-8"))),
            Err(error) if error.code() == ERR_SEC_ITEM_NOT_FOUND => Ok(None),
            Err(error) => Err(keychain_error("read", account, error)),
        }
    }

    fn set(&self, account: &str, secret: &str) -> Result<()> {
        security_framework::passwords::set_generic_password(&self.service, account, secret.as_bytes())
            .map_err(|error| keychain_error("write", account, error))
    }

    fn delete(&self, account: &str) -> Result<()> {
        match security_framework::passwords::delete_generic_password(&self.service, account) {
            Ok(()) => Ok(()),
            Err(error) if error.code() == ERR_SEC_ITEM_NOT_FOUND => Ok(()),
            Err(error) => Err(keychain_error("delete", account, error)),
        }
    }
}

/// Generic credentials in Windows Credential Manager under `<service>:<account>`.
#[cfg(target_os = "windows")]
pub struct CredentialManagerStore {
    service: String,
}

#[cfg(target_os = "windows")]
impl CredentialManagerStore {
    /// Tests must pass their own service so the app's real items are never touched.
    pub fn new(service: impl Into<String>) -> Self {
        Self {
            service: service.into(),
        }
    }

    fn target_wide(&self, account: &str) -> Vec<u16> {
        format!("{}:{account}\0", self.service).encode_utf16().collect()
    }
}

#[cfg(target_os = "windows")]
impl Default for CredentialManagerStore {
    fn default() -> Self {
        Self::new(DEFAULT_KEYCHAIN_SERVICE)
    }
}

#[cfg(target_os = "windows")]
fn is_cred_not_found(error: &windows::core::Error) -> bool {
    use windows::{Win32::Foundation::ERROR_NOT_FOUND, core::HRESULT};
    error.code() == HRESULT::from_win32(ERROR_NOT_FOUND.0)
}

#[cfg(target_os = "windows")]
fn cred_error(action: &str, account: &str, error: &windows::core::Error) -> BackupError {
    BackupError::SecretStore(format!("{action} Windows credential {account:?}: {error}"))
}

#[cfg(target_os = "windows")]
impl SecretStore for CredentialManagerStore {
    fn get(&self, account: &str) -> Result<Option<String>> {
        use windows::{
            Win32::Security::Credentials::{CRED_TYPE_GENERIC, CREDENTIALW, CredFree, CredReadW},
            core::PCWSTR,
        };

        struct Guard(*mut CREDENTIALW);
        impl Drop for Guard {
            fn drop(&mut self) {
                // SAFETY: `self.0` was allocated by `CredReadW` and has not been freed yet.
                unsafe { CredFree(self.0.cast()) };
            }
        }

        let target = self.target_wide(account);
        let mut cred_ptr: *mut CREDENTIALW = std::ptr::null_mut();
        // SAFETY: `target` is NUL-terminated UTF-16 and `cred_ptr` receives the allocated credential pointer.
        let read = unsafe { CredReadW(PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, None, &raw mut cred_ptr) };
        if let Err(error) = read {
            return if is_cred_not_found(&error) {
                Ok(None)
            } else {
                Err(cred_error("read", account, &error))
            };
        }
        let _guard = Guard(cred_ptr);
        // SAFETY: `CredReadW` succeeded, so `cred_ptr` and its blob of `CredentialBlobSize` bytes are valid.
        let bytes = unsafe {
            let cred = &*cred_ptr;
            if cred.CredentialBlob.is_null() || cred.CredentialBlobSize == 0 {
                &[][..]
            } else {
                std::slice::from_raw_parts(cred.CredentialBlob, cred.CredentialBlobSize as usize)
            }
        };
        String::from_utf8(bytes.to_vec())
            .map(Some)
            .map_err(|_| BackupError::SecretStore(format!("Windows credential {account:?} is not UTF-8")))
    }

    fn set(&self, account: &str, secret: &str) -> Result<()> {
        use windows::{
            Win32::Security::Credentials::{CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredWriteW},
            core::PWSTR,
        };

        let mut target = self.target_wide(account);
        let bytes = secret.as_bytes();
        let blob_size = u32::try_from(bytes.len())
            .map_err(|_| BackupError::SecretStore(format!("Windows credential {account:?} is too large")))?;
        let cred = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: PWSTR(target.as_mut_ptr()),
            CredentialBlobSize: blob_size,
            CredentialBlob: bytes.as_ptr().cast_mut(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            ..Default::default()
        };
        // SAFETY: `target` (NUL-terminated UTF-16) and `bytes` outlive the synchronous `CredWriteW` call.
        unsafe { CredWriteW(&raw const cred, 0) }.map_err(|error| cred_error("write", account, &error))
    }

    fn delete(&self, account: &str) -> Result<()> {
        use windows::{
            Win32::Security::Credentials::{CRED_TYPE_GENERIC, CredDeleteW},
            core::PCWSTR,
        };

        let target = self.target_wide(account);
        // SAFETY: `target` is NUL-terminated UTF-16 that outlives the call.
        match unsafe { CredDeleteW(PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, None) } {
            Ok(()) => Ok(()),
            Err(error) if is_cred_not_found(&error) => Ok(()),
            Err(error) => Err(cred_error("delete", account, &error)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_store_round_trip() {
        let store = MemorySecretStore::new();
        assert_eq!(store.get("a").unwrap(), None);
        store.set("a", "one").unwrap();
        store.set("a", "two").unwrap();
        assert_eq!(store.get("a").unwrap().as_deref(), Some("two"));
        store.delete("a").unwrap();
        store.delete("a").unwrap();
        assert_eq!(store.get("a").unwrap(), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "writes a throwaway item to the login Keychain; run by hand"]
    fn keychain_store_round_trip_with_test_service() {
        let store = KeychainStore::new(format!("vn.khoanh.app.test-{}", std::process::id()));
        assert_eq!(store.get("probe").unwrap(), None);
        store.set("probe", "one").unwrap();
        store.set("probe", "two").unwrap();
        assert_eq!(store.get("probe").unwrap().as_deref(), Some("two"));
        store.delete("probe").unwrap();
        assert_eq!(store.get("probe").unwrap(), None);
        store.delete("probe").unwrap();
    }

    #[cfg(target_os = "windows")]
    #[test]
    #[ignore = "writes a throwaway item to Windows Credential Manager in an interactive logon session; run by hand"]
    fn credential_store_round_trip_with_test_service() {
        let store = CredentialManagerStore::new(format!("vn.khoanh.app.test-{}", std::process::id()));
        assert_eq!(store.get("probe").unwrap(), None);
        store.set("probe", "one").unwrap();
        store.set("probe", "two").unwrap();
        assert_eq!(store.get("probe").unwrap().as_deref(), Some("two"));
        store.delete("probe").unwrap();
        assert_eq!(store.get("probe").unwrap(), None);
        store.delete("probe").unwrap();
    }
}
