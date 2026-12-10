//! Saved logins as generic password items in the login Keychain (FR-SEC-07). Each profile has its
//! own service name, so profiles never see each other's passwords.

use lethe_core::passwords::{Login, Secret, SecretStore, StoreError};
use objc2_core_foundation::{
    CFArray, CFBoolean, CFData, CFDictionary, CFRetained, CFString, CFType,
};
use objc2_security::{
    SecItemAdd, SecItemCopyMatching, SecItemDelete, SecItemUpdate, kSecAttrAccount, kSecAttrLabel,
    kSecAttrService, kSecClass, kSecClassGenericPassword, kSecMatchLimit, kSecMatchLimitAll,
    kSecReturnAttributes, kSecReturnData, kSecValueData,
};
use std::ptr::NonNull;

const SERVICE_PREFIX: &str = "app.lethebrowser.Lethe.passwords.";

// OSStatus values from `SecBase.h`.
const SUCCESS: i32 = 0;
const NOT_FOUND: i32 = -25300;
const DUPLICATE: i32 = -25299;
const USER_CANCELED: i32 = -128;
const AUTH_FAILED: i32 = -25293;
const INTERACTION_NOT_ALLOWED: i32 = -25308;

pub struct KeychainStore {
    service: String,
}

type Query = CFRetained<CFDictionary<CFString, CFType>>;

fn dictionary(pairs: &[(&CFString, &CFType)]) -> Query {
    let (keys, values): (Vec<&CFString>, Vec<&CFType>) = pairs.iter().copied().unzip();
    CFDictionary::from_slices(&keys, &values)
}

fn check(status: i32) -> Result<(), StoreError> {
    match status {
        SUCCESS => Ok(()),
        USER_CANCELED | AUTH_FAILED | INTERACTION_NOT_ALLOWED => Err(StoreError::Locked),
        other => Err(StoreError::Failed(other)),
    }
}

/// Run `SecItemCopyMatching`; `None` when nothing matches.
fn copy_matching(query: &Query) -> Result<Option<CFRetained<CFType>>, StoreError> {
    let mut result: *const CFType = std::ptr::null();
    // SAFETY: a valid dictionary and out pointer.
    let status = unsafe { SecItemCopyMatching(query.as_opaque(), &mut result) };
    if status == NOT_FOUND {
        return Ok(None);
    }
    check(status)?;
    // SAFETY: on success the call returned a retained object that we now own.
    Ok(NonNull::new(result.cast_mut()).map(|p| unsafe { CFRetained::from_raw(p) }))
}

/// The account attribute holds the origin and user name together, as JSON.
fn account_of(login: &Login) -> String {
    serde_json::to_string(&(&login.origin, &login.username)).unwrap_or_default()
}

fn login_from_account(account: &str) -> Option<Login> {
    let (origin, username): (String, String) = serde_json::from_str(account).ok()?;
    Some(Login { origin, username })
}

impl KeychainStore {
    pub fn new(profile_id: &str) -> Self {
        Self {
            service: format!("{SERVICE_PREFIX}{profile_id}"),
        }
    }

    fn with_item<T>(&self, login: &Login, run: impl FnOnce(&[(&CFString, &CFType)]) -> T) -> T {
        let service = CFString::from_str(&self.service);
        let account = CFString::from_str(&account_of(login));
        // SAFETY: reading Security framework string constants.
        let (class_key, class, service_key, account_key) = unsafe {
            (
                kSecClass,
                kSecClassGenericPassword,
                kSecAttrService,
                kSecAttrAccount,
            )
        };
        run(&[
            (class_key, class.as_ref()),
            (service_key, service.as_ref()),
            (account_key, account.as_ref()),
        ])
    }
}

impl SecretStore for KeychainStore {
    fn list(&self) -> Result<Vec<Login>, StoreError> {
        let service = CFString::from_str(&self.service);
        let yes = CFBoolean::new(true);
        // SAFETY: reading Security framework string constants.
        let query = unsafe {
            dictionary(&[
                (kSecClass, kSecClassGenericPassword.as_ref()),
                (kSecAttrService, service.as_ref()),
                (kSecMatchLimit, kSecMatchLimitAll.as_ref()),
                (kSecReturnAttributes, yes.as_ref()),
            ])
        };
        let Some(found) = copy_matching(&query)? else {
            return Ok(Vec::new());
        };
        let Ok(items) = found.downcast::<CFArray>() else {
            return Ok(Vec::new());
        };
        // SAFETY: with return-attributes and match-all the result is an array of dictionaries
        // keyed by strings.
        let items: CFRetained<CFArray<CFDictionary<CFString, CFType>>> =
            unsafe { CFRetained::cast_unchecked(items) };
        let mut logins: Vec<Login> = (0..items.len())
            .filter_map(|i| items.get(i))
            .filter_map(|item| {
                // SAFETY: reading a Security framework string constant.
                let account = item.get(unsafe { kSecAttrAccount })?;
                login_from_account(&account.downcast_ref::<CFString>()?.to_string())
            })
            .collect();
        logins.sort();
        Ok(logins)
    }

    fn secret(&self, login: &Login) -> Result<Option<Secret>, StoreError> {
        let yes = CFBoolean::new(true);
        let found = self.with_item(login, |item| {
            let mut pairs = item.to_vec();
            // SAFETY: reading a Security framework string constant.
            pairs.push((unsafe { kSecReturnData }, yes.as_ref()));
            copy_matching(&dictionary(&pairs))
        })?;
        Ok(found
            .and_then(|f| f.downcast::<CFData>().ok())
            .and_then(|data| String::from_utf8(data.to_vec()).ok())
            .map(Secret::new))
    }

    fn save(&self, login: &Login, secret: &Secret) -> Result<(), StoreError> {
        let data = CFData::from_bytes(secret.expose().as_bytes());
        let label = CFString::from_str(&format!(
            "Lethe password for {}",
            lethe_core::passwords::site_label(&login.origin)
        ));
        self.with_item(login, |item| {
            // SAFETY: reading Security framework string constants.
            let (value_key, label_key) = unsafe { (kSecValueData, kSecAttrLabel) };
            let mut pairs = item.to_vec();
            pairs.push((value_key, data.as_ref()));
            pairs.push((label_key, label.as_ref()));
            // SAFETY: a valid dictionary; no result is requested.
            let status =
                unsafe { SecItemAdd(dictionary(&pairs).as_opaque(), std::ptr::null_mut()) };
            if status != DUPLICATE {
                return check(status);
            }
            let changes = dictionary(&[(value_key, data.as_ref())]);
            // SAFETY: valid dictionaries.
            check(unsafe { SecItemUpdate(dictionary(item).as_opaque(), changes.as_opaque()) })
        })
    }

    fn delete(&self, login: &Login) -> Result<(), StoreError> {
        self.with_item(login, |item| {
            // SAFETY: a valid dictionary.
            let status = unsafe { SecItemDelete(dictionary(item).as_opaque()) };
            if status == NOT_FOUND {
                Ok(())
            } else {
                check(status)
            }
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn account_attribute_round_trips() {
        let login = Login {
            origin: "https://example.com".into(),
            username: "a \"quoted\"\nname".into(),
        };
        assert_eq!(login_from_account(&account_of(&login)), Some(login));
    }

    /// Writes to the real login Keychain under a throwaway service and removes it again, so it
    /// only runs when asked: `cargo test -p lethe-platform-macos -- --ignored keychain`.
    #[test]
    #[ignore = "touches the login Keychain"]
    fn keychain_round_trip() {
        let store = KeychainStore::new(&format!("test-{}", std::process::id()));
        let login = Login {
            origin: "https://example.test".into(),
            username: "lethe-test".into(),
        };
        store.save(&login, &Secret::new("test-value-1")).unwrap();
        store.save(&login, &Secret::new("test-value-2")).unwrap();
        assert_eq!(store.list().unwrap(), vec![login.clone()]);
        assert_eq!(
            store.secret(&login).unwrap(),
            Some(Secret::new("test-value-2"))
        );
        store.delete_all().unwrap();
        assert!(store.list().unwrap().is_empty());
        assert_eq!(store.secret(&login).unwrap(), None);
    }
}
