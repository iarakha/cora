//! Password manager rules (FR-SEC-07), independent of the platform. Secrets live only in the
//! operating system's secure storage behind [`SecretStore`]; nothing here writes them to a file,
//! and [`Secret`] never prints its value.

use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fmt, sync::Mutex};
use url::{Host, Url};

/// A password. `Debug` is redacted so that logging a command or event cannot leak it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Secret(String);

impl Secret {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// The value itself; use only to hand it to secure storage or to the page being filled.
    pub fn expose(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(…)")
    }
}

/// One saved account: where it belongs and the user name. The password is asked for separately.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Login {
    /// `scheme://host[:port]`, as made by [`origin_of`].
    pub origin: String,
    pub username: String,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum StoreError {
    /// The secure storage is locked or the user refused access.
    #[error("secure storage is locked or access was refused")]
    Locked,
    #[error("secure storage failed ({0})")]
    Failed(i32),
}

/// The operating system's secure storage, one namespace per profile.
pub trait SecretStore {
    fn list(&self) -> Result<Vec<Login>, StoreError>;
    fn secret(&self, login: &Login) -> Result<Option<Secret>, StoreError>;
    fn save(&self, login: &Login, secret: &Secret) -> Result<(), StoreError>;
    /// Removing a login that is not there is not an error.
    fn delete(&self, login: &Login) -> Result<(), StoreError>;

    fn delete_all(&self) -> Result<(), StoreError> {
        for login in self.list()? {
            self.delete(&login)?;
        }
        Ok(())
    }
}

/// For tests: keeps logins in memory only.
#[derive(Debug, Default)]
pub struct MemoryStore(Mutex<BTreeMap<Login, Secret>>);

impl MemoryStore {
    fn map(&self) -> std::sync::MutexGuard<'_, BTreeMap<Login, Secret>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl SecretStore for MemoryStore {
    fn list(&self) -> Result<Vec<Login>, StoreError> {
        Ok(self.map().keys().cloned().collect())
    }

    fn secret(&self, login: &Login) -> Result<Option<Secret>, StoreError> {
        Ok(self.map().get(login).cloned())
    }

    fn save(&self, login: &Login, secret: &Secret) -> Result<(), StoreError> {
        self.map().insert(login.clone(), secret.clone());
        Ok(())
    }

    fn delete(&self, login: &Login) -> Result<(), StoreError> {
        self.map().remove(login);
        Ok(())
    }
}

/// The origin passwords may be saved for or filled on: HTTPS anywhere, or plain HTTP on this
/// Mac only (local development). Anything else would send a password unencrypted.
pub fn origin_of(url: &str) -> Option<String> {
    let parsed = Url::parse(url).ok()?;
    let local = match parsed.host()? {
        Host::Domain(d) => d == "localhost" || d.ends_with(".localhost"),
        Host::Ipv4(ip) => ip.is_loopback(),
        Host::Ipv6(ip) => ip.is_loopback(),
    };
    match parsed.scheme() {
        "https" => {}
        "http" if local => {}
        _ => return None,
    }
    Some(parsed.origin().ascii_serialization())
}

/// The origin for a site typed by hand ("example.com", "localhost:3000").
pub fn origin_from_input(site: &str) -> Option<String> {
    let site = site.trim();
    if site.is_empty() || site.chars().any(char::is_whitespace) {
        return None;
    }
    if site.contains("://") {
        return origin_of(site);
    }
    // A local name without a scheme means the dev server, which is plain HTTP.
    origin_of(&format!("http://{site}")).or_else(|| origin_of(&format!("https://{site}")))
}

/// What the user reads instead of the origin: `host` or `host:port`.
pub fn site_label(origin: &str) -> &str {
    origin.split_once("://").map_or(origin, |(_, host)| host)
}

/// Whether a submitted login is worth offering to save.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveKind {
    New,
    Update,
    Unchanged,
}

pub fn save_kind(
    store: &dyn SecretStore,
    login: &Login,
    secret: &Secret,
) -> Result<SaveKind, StoreError> {
    Ok(match store.secret(login)? {
        None => SaveKind::New,
        Some(old) if old == *secret => SaveKind::Unchanged,
        Some(_) => SaveKind::Update,
    })
}

/// Add or edit a login by hand. `secret` is `None` when the password field was left as it was.
pub fn put(
    store: &dyn SecretStore,
    original: Option<&Login>,
    login: &Login,
    secret: Option<&Secret>,
) -> Result<bool, StoreError> {
    let secret = match (secret.filter(|s| !s.is_empty()), original) {
        (Some(new), _) => new.clone(),
        (None, Some(original)) => match store.secret(original)? {
            Some(old) => old,
            None => return Ok(false),
        },
        (None, None) => return Ok(false),
    };
    store.save(login, &secret)?;
    if let Some(original) = original.filter(|o| *o != login) {
        store.delete(original)?;
    }
    Ok(true)
}

/// Logins read from a password export (U-25). Secrets stay in memory until saved.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct CsvImport {
    pub logins: Vec<(Login, Secret)>,
    /// Rows without a usable address (not HTTPS, or HTTP away from this Mac) or without a password.
    pub skipped: usize,
}

/// Columns a browser or password manager may name in its export, lowercased.
const URL_COLUMNS: [&str; 5] = ["url", "login_uri", "website", "web site", "origin"];
const USER_COLUMNS: [&str; 5] = ["username", "login_username", "user name", "login", "email"];
const PASSWORD_COLUMNS: [&str; 2] = ["password", "login_password"];

/// Read a CSV export of Chrome, Safari, Firefox, Bitwarden or 1Password: a header row naming the
/// address, user name and password columns, then one login per row. `None` when the header has no
/// address or password column.
pub fn parse_csv(raw: &str) -> Option<CsvImport> {
    let mut rows = csv_rows(raw.trim_start_matches('\u{feff}')).into_iter();
    let header: Vec<String> = rows
        .next()?
        .iter()
        .map(|c| c.trim().to_lowercase())
        .collect();
    let find = |names: &[&str]| header.iter().position(|h| names.contains(&h.as_str()));
    let url = find(&URL_COLUMNS)?;
    let password = find(&PASSWORD_COLUMNS)?;
    let user = find(&USER_COLUMNS);
    let mut out = CsvImport::default();
    let mut seen = std::collections::BTreeSet::new();
    for row in rows {
        if row.iter().all(|c| c.trim().is_empty()) {
            continue;
        }
        let cell = |i: usize| row.get(i).map(|c| c.trim()).unwrap_or_default();
        let secret = row.get(password).cloned().unwrap_or_default();
        let origin = origin_of(cell(url));
        match origin {
            Some(origin) if !secret.is_empty() => {
                let login = Login {
                    origin,
                    username: user.map(|i| cell(i).to_owned()).unwrap_or_default(),
                };
                if seen.insert(login.clone()) {
                    out.logins.push((login, Secret::new(secret)));
                }
            }
            _ => out.skipped += 1,
        }
    }
    Some(out)
}

/// RFC 4180 rows: commas, quoted cells, doubled quotes and line breaks inside quotes.
fn csv_rows(raw: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        match (quoted, c) {
            (true, '"') if chars.peek() == Some(&'"') => {
                chars.next();
                cell.push('"');
            }
            (true, '"') => quoted = false,
            (true, _) => cell.push(c),
            (false, '"') if cell.is_empty() => quoted = true,
            (false, ',') => row.push(std::mem::take(&mut cell)),
            (false, '\r') => {}
            (false, '\n') => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            (false, _) => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn login(username: &str) -> Login {
        Login {
            origin: "https://example.com".into(),
            username: username.into(),
        }
    }

    #[test]
    fn debug_output_never_contains_the_password() {
        let secret = Secret::new("not-a-real-password");
        assert_eq!(format!("{secret:?}"), "Secret(…)");
    }

    #[test]
    fn only_https_and_local_http_have_an_origin() {
        assert_eq!(
            origin_of("https://Example.com/login?x=1"),
            Some("https://example.com".into())
        );
        assert_eq!(
            origin_of("http://127.0.0.1:8444/login"),
            Some("http://127.0.0.1:8444".into())
        );
        assert_eq!(origin_of("http://example.com/login"), None);
        assert_eq!(origin_of("file:///tmp/a.html"), None);
        assert_eq!(
            origin_from_input("example.com"),
            Some("https://example.com".into())
        );
        assert_eq!(
            origin_from_input("localhost:3000"),
            Some("http://localhost:3000".into())
        );
        assert_eq!(origin_from_input("two words"), None);
        assert_eq!(site_label("http://localhost:3000"), "localhost:3000");
    }

    #[test]
    fn save_offer_and_edit_keep_one_entry_per_account() {
        let store = MemoryStore::default();
        let first = Secret::new("test-one");
        assert_eq!(
            save_kind(&store, &login("a"), &first).unwrap(),
            SaveKind::New
        );
        store.save(&login("a"), &first).unwrap();
        assert_eq!(
            save_kind(&store, &login("a"), &first).unwrap(),
            SaveKind::Unchanged
        );
        assert_eq!(
            save_kind(&store, &login("a"), &Secret::new("test-two")).unwrap(),
            SaveKind::Update
        );
        // Renaming without touching the password keeps it and removes the old entry.
        assert!(put(&store, Some(&login("a")), &login("b"), None).unwrap());
        assert_eq!(store.list().unwrap(), vec![login("b")]);
        assert_eq!(store.secret(&login("b")).unwrap(), Some(first));
        assert!(!put(&store, None, &login("c"), None).unwrap());
        store.delete_all().unwrap();
        assert!(store.list().unwrap().is_empty());
    }

    #[test]
    fn reads_password_exports_of_several_browsers() {
        let chrome = "name,url,username,password,note\n\
            Example,https://example.com/login,ann,\"p,a\"\"ss\",\n\
            Old,http://insecure.example/,bob,x,\n\
            Dev,http://localhost:3000/,dev,local,\n\
            Empty,https://empty.example/,cy,,\n";
        let got = parse_csv(chrome).unwrap();
        assert_eq!(got.skipped, 2);
        assert_eq!(got.logins.len(), 2);
        assert_eq!(got.logins[0].0.origin, "https://example.com");
        assert_eq!(got.logins[0].0.username, "ann");
        assert_eq!(got.logins[0].1.expose(), "p,a\"ss");
        assert_eq!(got.logins[1].0.origin, "http://localhost:3000");

        let safari = "\u{feff}Title,URL,Username,Password,Notes,OTPAuth\r\nA,https://a.test/,u,\"multi\nline\",,\r\n";
        let got = parse_csv(safari).unwrap();
        assert_eq!(got.logins[0].1.expose(), "multi\nline");

        let bitwarden = "folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp\n\
            ,,login,B,,,0,https://b.test,me,pw,\n";
        assert_eq!(
            parse_csv(bitwarden).unwrap().logins[0].0.origin,
            "https://b.test"
        );

        let firefox = "\"url\",\"username\",\"password\",\"httpRealm\"\n\"https://f.test\",\"f\",\"pw\",\"\"\n\"https://f.test\",\"f\",\"pw\",\"\"\n";
        assert_eq!(parse_csv(firefox).unwrap().logins.len(), 1);

        assert!(parse_csv("title,notes\nA,B\n").is_none());
    }
}
