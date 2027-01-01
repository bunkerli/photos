//! Where Bunkerli Photos keeps its data and secrets on Windows, read the way the app writes them:
//! `path_provider` and `flutter_secure_storage_windows` put both under
//! `%APPDATA%\<CompanyName>\<ProductName>` of the app's executable (`windows/runner/Runner.rc`),
//! the data in `Bunkerli` (`lib/app/storage.dart`) and each secret in its own AES-GCM file whose key
//! is a Credential Manager entry. A dev run's folder and secrets are never served.

use std::path::PathBuf;

use bunkerli_api::Credentials;
use serde::Deserialize;
use windows::Win32::Foundation::{NTSTATUS, STATUS_SUCCESS};
use windows::Win32::Security::Credentials::{CRED_TYPE_GENERIC, CREDENTIALW, CredFree, CredReadW};
use windows::Win32::Security::Cryptography::{
    BCRYPT_AES_ALGORITHM, BCRYPT_ALG_HANDLE, BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO, BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO_VERSION, BCRYPT_CHAINING_MODE,
    BCRYPT_FLAGS, BCRYPT_KEY_HANDLE, BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS, BCryptCloseAlgorithmProvider, BCryptDecrypt, BCryptDestroyKey, BCryptGenerateSymmetricKey,
    BCryptOpenAlgorithmProvider, BCryptSetProperty,
};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW};
use windows::Win32::UI::Shell::{FOLDERID_Profile, FOLDERID_RoamingAppData, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
use windows::core::{HSTRING, PCWSTR, w};

use super::ids::wide;

/// `CompanyName` and `ProductName` of `bunkerli_photos.exe`.
const COMPANY: &str = "com.bunkerli";
const PRODUCT: &str = "bunkerli_photos";
/// `flutter_secure_storage_windows`' prefix for the app's secrets: `<BINARY_NAME>_` and its own.
const SECRET_PREFIX: &str = "bunkerli_photos_VGhpcyBpcyB0aGUgcHJlZml4IGZv_";

fn known_folder(id: &windows::core::GUID) -> PathBuf {
    unsafe {
        match SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) {
            Ok(p) => {
                let path = PathBuf::from(p.to_string().unwrap_or_default());
                windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as _));
                path
            }
            Err(_) => PathBuf::new(),
        }
    }
}

fn support_dir() -> PathBuf {
    known_folder(&FOLDERID_RoamingAppData).join(COMPANY).join(PRODUCT)
}

/// The app's data folder: `session.json` and every vault's folder.
pub fn data_dir() -> PathBuf {
    support_dir().join("Bunkerli")
}

pub fn profile_dir() -> PathBuf {
    known_folder(&FOLDERID_Profile)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AccountMeta {
    server_url: String,
    username: String,
    vault_id: String,
}

#[derive(Deserialize)]
struct SessionIndex {
    accounts: Vec<AccountMeta>,
}

/// A remembered account: where it belongs (its secrets are read when the vault opens).
#[derive(Clone)]
pub struct Account {
    pub server_url: String,
    pub username: String,
    pub vault_id: String,
}

pub fn accounts() -> Vec<Account> {
    let Ok(bytes) = std::fs::read(data_dir().join("session.json")) else { return Vec::new() };
    let Ok(index) = serde_json::from_slice::<SessionIndex>(&bytes) else { return Vec::new() };
    index.accounts.into_iter().map(|a| Account { server_url: a.server_url, username: a.username, vault_id: a.vault_id }).collect()
}

#[derive(Deserialize)]
struct SessionSecret {
    key: String,
    token: String,
}

/// The remembered session of `vault_id` (`SessionStore.load`), or none once it is signed out.
pub fn credentials(vault_id: &str) -> Option<Credentials> {
    let account = accounts().into_iter().find(|a| a.vault_id == vault_id)?;
    let secret = read_secret(&format!("com.bunkerli.session.{vault_id}"))?;
    let secret: SessionSecret = serde_json::from_str(&secret).ok()?;
    Some(Credentials { server_url: account.server_url, username: account.username, vault_id: account.vault_id, vault_key_hex: secret.key, token: secret.token })
}

fn encryption_key() -> Option<Vec<u8>> {
    let target = HSTRING::from(format!("key_{SECRET_PREFIX}"));
    unsafe {
        let mut cred: *mut CREDENTIALW = std::ptr::null_mut();
        CredReadW(&target, CRED_TYPE_GENERIC, None, &mut cred).ok()?;
        let key = std::slice::from_raw_parts((*cred).CredentialBlob, (*cred).CredentialBlobSize as usize).to_vec();
        CredFree(cred as _);
        (key.len() == 16).then_some(key)
    }
}

/// A secret as `flutter_secure_storage_windows` wrote it: nonce (12 bytes), tag (16), then the
/// AES-128-GCM ciphertext of the value and a NUL.
fn read_secret(key: &str) -> Option<String> {
    let file = std::fs::read(support_dir().join(format!("{SECRET_PREFIX}{key}.secure"))).ok()?;
    if file.len() <= 28 {
        return None;
    }
    let aes = encryption_key()?;
    let (nonce, rest) = file.split_at(12);
    let (tag, cipher) = rest.split_at(16);
    let plain = decrypt(&aes, nonce, tag, cipher)?;
    let end = plain.iter().position(|b| *b == 0).unwrap_or(plain.len());
    String::from_utf8(plain[..end].to_vec()).ok()
}

fn decrypt(key: &[u8], nonce: &[u8], tag: &[u8], cipher: &[u8]) -> Option<Vec<u8>> {
    fn ok(s: NTSTATUS) -> Option<()> {
        (s == STATUS_SUCCESS).then_some(())
    }
    unsafe {
        let mut alg = BCRYPT_ALG_HANDLE::default();
        ok(BCryptOpenAlgorithmProvider(&mut alg, BCRYPT_AES_ALGORITHM, PCWSTR::null(), BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS(0)))?;
        let result = (|| {
            let mode: Vec<u8> = wide("ChainingModeGCM").iter().flat_map(|c| c.to_le_bytes()).collect();
            ok(BCryptSetProperty(alg.into(), BCRYPT_CHAINING_MODE, &mode, 0))?;
            let mut handle = BCRYPT_KEY_HANDLE::default();
            ok(BCryptGenerateSymmetricKey(alg, &mut handle, None, key, 0))?;
            let mut nonce = nonce.to_vec();
            let mut tag = tag.to_vec();
            let info = BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
                cbSize: std::mem::size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as u32,
                dwInfoVersion: BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO_VERSION,
                pbNonce: nonce.as_mut_ptr(),
                cbNonce: nonce.len() as u32,
                pbTag: tag.as_mut_ptr(),
                cbTag: tag.len() as u32,
                ..Default::default()
            };
            let mut out = vec![0u8; cipher.len()];
            let mut written = 0u32;
            let status = BCryptDecrypt(handle, Some(cipher), Some(&info as *const _ as _), None, Some(&mut out), &mut written, BCRYPT_FLAGS(0));
            let _ = BCryptDestroyKey(handle);
            ok(status)?;
            out.truncate(written as usize);
            Some(out)
        })();
        let _ = BCryptCloseAlgorithmProvider(alg, 0);
        result
    }
}

/// Whether this process runs from the MSIX package, whose manifest starts it at sign-in and
/// declares its COM classes; otherwise it does both in the registry itself.
pub fn packaged() -> bool {
    let mut len = 0u32;
    let status = unsafe { windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName(&mut len, None) };
    status.0 != 15700
}

/// Starts at every sign-in (unpackaged installs: the Run key; the package has a startup task).
pub fn start_at_sign_in() {
    if packaged() {
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    let value = wide(&format!("\"{}\"", exe.display()));
    let status = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
            w!("BunkerliFiles"),
            REG_SZ.0,
            Some(value.as_ptr() as _),
            (value.len() * 2) as u32,
        )
    };
    if status.is_err() {
        log::warn!("could not start at sign-in: {status:?}");
    }
}
