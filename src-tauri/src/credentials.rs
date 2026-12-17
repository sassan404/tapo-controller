use std::sync::Arc;
use keyring::Entry;
use serde::{Deserialize, Serialize};
use log::{error, info};
use tauri_plugin_store::StoreExt;
use tokio::sync::RwLock;

use crate::storage::Storage;

const SERVICE_NAME: &str = "tapo-controller";
const PASSWORD_KEY: &str = "tapo-password";
const SAVED_CREDENTIALS_FILE: &str = "credentials.json";

/// The signed-in account. It has no `Debug` and no `Serialize`, so the password cannot be
/// printed or written to a file by accident.
#[derive(Clone, PartialEq, Deserialize)]
pub struct Login {
    pub email: String,
    pub password: String,
}

impl Login {
    pub fn is_complete(&self) -> bool {
        !self.email.is_empty() && !self.password.is_empty()
    }
}

/// `None` while signed out. Startup holds the write lock until the saved password is read.
pub type LoginState = Arc<RwLock<Option<Login>>>;

/// What the sign-in form is filled with.
#[derive(Debug, Clone, Default, Serialize)]
pub struct SavedCredentials {
    pub email: String,
    #[serde(rename = "rememberMe")]
    pub remember_me: bool,
}

pub fn load_saved_credentials(app: &tauri::AppHandle) -> Result<SavedCredentials, String> {
    let store = app.store(SAVED_CREDENTIALS_FILE)
        .map_err(|e| format!("Failed to open store: {}", e))?;

    Ok(SavedCredentials {
        email: store.get("email").and_then(|email| email.as_str().map(String::from)).unwrap_or_default(),
        remember_me: store.get("rememberMe").and_then(|remember_me| remember_me.as_bool()).unwrap_or(false),
    })
}

pub fn store_saved_credentials(app: &tauri::AppHandle, email: &str, remember_me: bool) -> Result<(), String> {
    let store = app.store(SAVED_CREDENTIALS_FILE)
        .map_err(|e| format!("Failed to open store: {}", e))?;

    store.set("email", email);
    store.set("rememberMe", remember_me);
    store.save().map_err(|e| format!("Failed to save store: {}", e))
}

/// Finds the login to start with, and removes the old file that held the password in plain text.
/// The keychain is passed in, so that tests do not touch the real one. Blocks while it is unlocked.
pub fn restore_login(
    storage: &Storage,
    saved_credentials: SavedCredentials,
    save_password: impl FnOnce(&str) -> Result<(), String>,
    get_password: impl FnOnce() -> Option<String>,
) -> Option<Login> {
    let login = if !saved_credentials.remember_me {
        None
    } else if let Some(old_login) = storage.load_old_login() {
        if let Err(e) = save_password(&old_login.password) {
            error!("The old login could not be moved to the keychain: {}", e);
        }
        Some(old_login)
    } else {
        get_password()
            .map(|password| Login { email: saved_credentials.email, password })
            .filter(Login::is_complete)
    };

    if let Err(e) = storage.delete_old_login() {
        error!("The old login file could not be deleted: {}", e);
    }
    login
}

/// Save password to OS keyring (Windows Credential Manager / Linux Secret Service / macOS Keychain)
pub fn save_password_to_keyring(password: &str) -> Result<(), String> {
    let entry = Entry::new(SERVICE_NAME, PASSWORD_KEY)
        .map_err(|e| format!("Failed to create keyring entry: {}", e))?;
    entry.set_password(password)
        .map_err(|e| format!("Failed to save password to keyring: {}", e))?;
    info!("Password saved to OS keyring");
    Ok(())
}

/// Get password from OS keyring
pub fn get_password_from_keyring() -> Option<String> {
    match Entry::new(SERVICE_NAME, PASSWORD_KEY).and_then(|entry| entry.get_password()) {
        Ok(password) => Some(password),
        Err(keyring::Error::NoEntry) => None,
        Err(e) => {
            error!("Failed to read password from keyring: {}", e);
            None
        }
    }
}

/// Clear password from OS keyring
pub fn clear_password_from_keyring() -> Result<(), String> {
    let entry = Entry::new(SERVICE_NAME, PASSWORD_KEY)
        .map_err(|e| format!("Failed to create keyring entry: {}", e))?;
    match entry.delete_credential() {
        Ok(()) => {
            info!("Password cleared from OS keyring");
            Ok(())
        }
        Err(keyring::Error::NoEntry) => Ok(()), // Already cleared
        Err(e) => Err(format!("Failed to clear password from keyring: {}", e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::fs;
    use std::path::{Path, PathBuf};

    const OLD_LOGIN: &str = r#"{ "email": "old@example.com", "password": "old password", "device_ip": null }"#;

    /// An app data folder of its own for each test, inside the build folder.
    struct TestFolder(PathBuf);

    impl TestFolder {
        fn new(old_file: Option<&str>) -> Self {
            let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("target/credentials-tests")
                .join(uuid::Uuid::new_v4().to_string());
            fs::create_dir_all(folder.join("data")).unwrap();
            if let Some(content) = old_file {
                fs::write(folder.join("data/credentials.json"), content).unwrap();
            }
            Self(folder)
        }

        /// Returns the email and password to start with. `keychain` is `Err` when it is locked.
        fn restore(
            &self,
            remember_me: bool,
            keychain: &RefCell<Result<Option<String>, String>>,
        ) -> Option<(String, String)> {
            let saved_credentials = SavedCredentials { email: "saved@example.com".to_string(), remember_me };
            let login = restore_login(
                &Storage::new(self.0.clone()),
                saved_credentials,
                |password| {
                    let mut keychain = keychain.borrow_mut();
                    if let Err(e) = &*keychain {
                        return Err(e.clone());
                    }
                    *keychain = Ok(Some(password.to_string()));
                    Ok(())
                },
                || keychain.borrow().clone().ok().flatten(),
            );
            assert!(!self.0.join("data/credentials.json").exists(), "the old file must be gone");
            login.map(|login| (login.email, login.password))
        }
    }

    impl Drop for TestFolder {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).ok();
        }
    }

    fn keychain_with(password: &str) -> RefCell<Result<Option<String>, String>> {
        RefCell::new(Ok(Some(password.to_string())))
    }

    fn locked_keychain() -> RefCell<Result<Option<String>, String>> {
        RefCell::new(Err("locked".to_string()))
    }

    fn login(email: &str, password: &str) -> Option<(String, String)> {
        Some((email.to_string(), password.to_string()))
    }

    #[test]
    fn old_login_moves_to_the_keychain() {
        let keychain = RefCell::new(Ok(None));
        let restored = TestFolder::new(Some(OLD_LOGIN)).restore(true, &keychain);
        assert_eq!(restored, login("old@example.com", "old password"));
        assert_eq!(keychain.into_inner(), Ok(Some("old password".to_string())));
    }

    #[test]
    fn old_login_is_used_once_when_the_keychain_is_locked() {
        let folder = TestFolder::new(Some(OLD_LOGIN));
        assert_eq!(folder.restore(true, &locked_keychain()), login("old@example.com", "old password"));
        assert_eq!(folder.restore(true, &locked_keychain()), None);
    }

    #[test]
    fn old_login_is_dropped_without_remember_me() {
        let keychain = keychain_with("saved password");
        assert_eq!(TestFolder::new(Some(OLD_LOGIN)).restore(false, &keychain), None);
        assert_eq!(keychain.into_inner(), Ok(Some("saved password".to_string())));
    }

    #[test]
    fn unusable_old_file_does_not_replace_the_saved_password() {
        for content in ["", "not JSON", r#"{ "email": "", "password": "" }"#, r#"{ "email": "old@example.com", "password": "" }"#] {
            let keychain = keychain_with("saved password");
            let restored = TestFolder::new(Some(content)).restore(true, &keychain);
            assert_eq!(restored, login("saved@example.com", "saved password"));
            assert_eq!(keychain.into_inner(), Ok(Some("saved password".to_string())));
        }
    }

    #[test]
    fn saved_password_is_used_only_with_remember_me() {
        let folder = TestFolder::new(None);
        let keychain = keychain_with("saved password");
        assert_eq!(folder.restore(true, &keychain), login("saved@example.com", "saved password"));
        assert_eq!(folder.restore(false, &keychain), None);
    }

    #[test]
    fn empty_or_locked_keychain_asks_to_sign_in() {
        let folder = TestFolder::new(None);
        assert_eq!(folder.restore(true, &RefCell::new(Ok(None))), None);
        assert_eq!(folder.restore(true, &keychain_with("")), None);
        assert_eq!(folder.restore(true, &locked_keychain()), None);
    }
}
