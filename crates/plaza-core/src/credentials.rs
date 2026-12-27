//! Secure storage for the Nightwave Plaza session bearer token.
//!
//! On Windows, the token is stored in Windows Credential Manager under the
//! generic target [`SERVICE_NAME`], encrypted under the current user's logon
//! credentials rather than written to plaintext configuration files.

use std::io;

use thiserror::Error;

pub const SERVICE_NAME: &str = "one.plaza.desktop";

#[derive(Debug, Error)]
pub enum CredentialError {
    #[error("session token exceeds Windows Credential Manager size limit")]
    TooLarge,
    #[error("stored session token is not valid UTF-8")]
    InvalidUtf8,
    #[error("secure credential storage is unavailable on this platform")]
    Unsupported,
    #[error("credential store error: {0}")]
    Os(#[from] io::Error),
    #[error(transparent)]
    Worker(#[from] tokio::task::JoinError),
}

pub(crate) trait TokenStore {
    fn load(&self) -> Result<Option<String>, CredentialError>;
    fn save(&self, token: &str) -> Result<(), CredentialError>;
    fn delete(&self) -> Result<(), CredentialError>;
}

#[cfg(windows)]
mod platform {
    use std::io;

    use windows_sys::Win32::{
        Foundation::{ERROR_NOT_FOUND, GetLastError},
        Security::Credentials::{
            CRED_MAX_CREDENTIAL_BLOB_SIZE, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
            CREDENTIALW, CredDeleteW, CredFree, CredReadW, CredWriteW,
        },
    };

    use super::{CredentialError, SERVICE_NAME, TokenStore};

    const USERNAME: &str = "session";

    struct CredGuard(*mut CREDENTIALW);

    impl Drop for CredGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: `self.0` was allocated by `CredReadW` and has not been freed yet.
                unsafe { CredFree(self.0.cast()) };
            }
        }
    }

    fn to_wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn os_error(code: u32) -> CredentialError {
        CredentialError::Os(io::Error::from_raw_os_error(code as i32))
    }

    #[derive(Debug, Clone)]
    pub(crate) struct SystemTokenStore {
        target: String,
    }

    impl Default for SystemTokenStore {
        fn default() -> Self {
            Self {
                target: SERVICE_NAME.to_owned(),
            }
        }
    }

    impl SystemTokenStore {
        #[cfg(test)]
        pub(crate) fn with_target(target: impl Into<String>) -> Self {
            Self {
                target: target.into(),
            }
        }
    }

    impl TokenStore for SystemTokenStore {
        fn load(&self) -> Result<Option<String>, CredentialError> {
            let target = to_wide(&self.target);
            let mut ptr: *mut CREDENTIALW = std::ptr::null_mut();
            // SAFETY: `target` is NUL-terminated UTF-16 and `ptr` is a valid out-pointer.
            let ok = unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut ptr) };
            if ok == 0 {
                // SAFETY: Immediately retrieves the Win32 error code for the failed `CredReadW` call.
                let code = unsafe { GetLastError() };
                if code == ERROR_NOT_FOUND {
                    return Ok(None);
                }
                return Err(os_error(code));
            }
            let _guard = CredGuard(ptr);
            if ptr.is_null() {
                return Ok(None);
            }
            // SAFETY: `CredReadW` succeeded and `ptr` remains valid until `_guard` drops.
            let cred = unsafe { &*ptr };
            if cred.CredentialBlobSize == 0 || cred.CredentialBlob.is_null() {
                return Ok(None);
            }
            // SAFETY: `CredentialBlob` points to `CredentialBlobSize` initialized bytes owned by `cred`.
            let bytes = unsafe {
                std::slice::from_raw_parts(cred.CredentialBlob, cred.CredentialBlobSize as usize)
            };
            let token = std::str::from_utf8(bytes)
                .map_err(|_| CredentialError::InvalidUtf8)?
                .trim();
            if token.is_empty() {
                Ok(None)
            } else {
                Ok(Some(token.to_owned()))
            }
        }

        fn save(&self, token: &str) -> Result<(), CredentialError> {
            let token = token.trim();
            if token.is_empty() {
                return self.delete();
            }
            let mut blob = token.as_bytes().to_vec();
            let blob_len = u32::try_from(blob.len()).map_err(|_| CredentialError::TooLarge)?;
            if blob_len > CRED_MAX_CREDENTIAL_BLOB_SIZE {
                blob.fill(0);
                return Err(CredentialError::TooLarge);
            }
            let mut target = to_wide(&self.target);
            let mut user = to_wide(USERNAME);
            let credential = CREDENTIALW {
                Type: CRED_TYPE_GENERIC,
                TargetName: target.as_mut_ptr(),
                CredentialBlobSize: blob_len,
                CredentialBlob: blob.as_mut_ptr(),
                Persist: CRED_PERSIST_LOCAL_MACHINE,
                UserName: user.as_mut_ptr(),
                ..CREDENTIALW::default()
            };
            // SAFETY: Every pointer in `credential` references live buffers for the duration of `CredWriteW`.
            let ok = unsafe { CredWriteW(&credential, 0) };
            blob.fill(0);
            if ok == 0 {
                // SAFETY: Immediately retrieves the Win32 error code for the failed `CredWriteW` call.
                let code = unsafe { GetLastError() };
                return Err(os_error(code));
            }
            Ok(())
        }

        fn delete(&self) -> Result<(), CredentialError> {
            let target = to_wide(&self.target);
            // SAFETY: `target` is a NUL-terminated UTF-16 string.
            let ok = unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) };
            if ok == 0 {
                // SAFETY: Immediately retrieves the Win32 error code for the failed `CredDeleteW` call.
                let code = unsafe { GetLastError() };
                if code == ERROR_NOT_FOUND {
                    return Ok(());
                }
                return Err(os_error(code));
            }
            Ok(())
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::{CredentialError, TokenStore};

    #[derive(Debug, Default, Clone)]
    pub(crate) struct SystemTokenStore;

    impl TokenStore for SystemTokenStore {
        fn load(&self) -> Result<Option<String>, CredentialError> {
            Err(CredentialError::Unsupported)
        }

        fn save(&self, _token: &str) -> Result<(), CredentialError> {
            Err(CredentialError::Unsupported)
        }

        fn delete(&self) -> Result<(), CredentialError> {
            Err(CredentialError::Unsupported)
        }
    }
}

pub(crate) use platform::SystemTokenStore;

pub fn read_token() -> Result<Option<String>, CredentialError> {
    SystemTokenStore::default().load()
}

pub fn write_token(token: &str) -> Result<(), CredentialError> {
    SystemTokenStore::default().save(token)
}

pub fn clear_token() -> Result<(), CredentialError> {
    SystemTokenStore::default().delete()
}

pub async fn load_token() -> Result<Option<String>, CredentialError> {
    tokio::task::spawn_blocking(read_token).await?
}

pub async fn save_token(token: String) -> Result<(), CredentialError> {
    tokio::task::spawn_blocking(move || write_token(&token)).await?
}

pub async fn delete_token() -> Result<(), CredentialError> {
    tokio::task::spawn_blocking(clear_token).await?
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    struct Cleanup(SystemTokenStore);

    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = self.0.delete();
        }
    }

    #[test]
    fn windows_credential_store_round_trip_and_delete() {
        let target = format!("{SERVICE_NAME}.test.{}", std::process::id());
        let store = SystemTokenStore::with_target(target);
        let _cleanup = Cleanup(store.clone());

        store.delete().unwrap();
        assert_eq!(store.load().unwrap(), None);

        store.save("first-token-value").unwrap();
        assert_eq!(store.load().unwrap().as_deref(), Some("first-token-value"));

        store.save("updated-token-value").unwrap();
        assert_eq!(
            store.load().unwrap().as_deref(),
            Some("updated-token-value")
        );

        let oversized = "x".repeat(3000);
        assert!(matches!(
            store.save(&oversized),
            Err(CredentialError::TooLarge)
        ));
        assert_eq!(
            store.load().unwrap().as_deref(),
            Some("updated-token-value")
        );

        store.delete().unwrap();
        assert_eq!(store.load().unwrap(), None);
        store.delete().unwrap();
    }
}
