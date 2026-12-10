//! The browsing data page (U-15): which sites keep something for the active profile, how much is
//! on disk, and removing one site's data or all of it. WebKit tells no sizes per site, so only the
//! two totals are measured, from the profile's own folders.

use crate::{Error, Ev};
use block2::RcBlock;
use lethe_core::ipc::SiteDataView;
use objc2::{MainThreadMarker, rc::Retained};
use objc2_foundation::{NSArray, NSBundle, NSDate, NSUUID};
use objc2_web_kit::{WKWebsiteDataRecord, WKWebsiteDataStore};
use std::{
    path::{Path, PathBuf},
    ptr::NonNull,
};
use tao::{event_loop::EventLoopProxy, window::WindowId};

/// The store of the active profile (FR-SET-10): a profile other than the default has its own.
fn active_store(mtm: MainThreadMarker) -> Retained<WKWebsiteDataStore> {
    // SAFETY: main thread, as the marker shows; both are plain class constructors.
    unsafe {
        match crate::profile::current_profile_data_store() {
            Some(id) => WKWebsiteDataStore::dataStoreForIdentifier(&NSUUID::from_bytes(id), mtm),
            None => WKWebsiteDataStore::defaultDataStore(mtm),
        }
    }
}

/// Ask for the sites and the sizes; the answer is `Ev::DataOverview`.
pub(crate) fn query(window: WindowId, tx: EventLoopProxy<Ev>) -> Result<(), Error> {
    let mtm = MainThreadMarker::new().ok_or(Error::NotMainThread)?;
    let folders = Folders::of(crate::profile::current_profile_data_store());
    let done = RcBlock::new(move |records: NonNull<NSArray<WKWebsiteDataRecord>>| {
        // SAFETY: WebKit passes a live array for the duration of the handler, on the main thread.
        let sites = describe(unsafe { records.as_ref() });
        let (folders, tx) = (folders.clone(), tx.clone());
        // Walking the folders can take a moment, so it happens off the main thread.
        std::thread::spawn(move || {
            let _ = tx.send_event(Ev::DataOverview {
                window,
                cache_bytes: folders.cache.iter().map(|p| size_of(p)).sum(),
                site_bytes: folders.site.iter().map(|p| size_of(p)).sum(),
                sites,
            });
        });
    });
    // SAFETY: main thread; the handler matches the declared block type.
    unsafe {
        let types = WKWebsiteDataStore::allWebsiteDataTypes(mtm);
        active_store(mtm).fetchDataRecordsOfTypes_completionHandler(&types, &done);
    }
    Ok(())
}

/// Remove what `site` keeps, or what every site keeps; ends with `Ev::WebsiteDataCleared`.
pub(crate) fn remove(site: Option<String>, tx: EventLoopProxy<Ev>) -> Result<(), Error> {
    let mtm = MainThreadMarker::new().ok_or(Error::NotMainThread)?;
    let finished = move |tx: EventLoopProxy<Ev>| {
        RcBlock::new(move || {
            let _ = tx.send_event(Ev::WebsiteDataCleared);
        })
    };
    // SAFETY: main thread; sets, dates and blocks have the types WebKit declares.
    unsafe {
        let types = WKWebsiteDataStore::allWebsiteDataTypes(mtm);
        let Some(site) = site else {
            let since = NSDate::dateWithTimeIntervalSince1970(0.0);
            active_store(mtm).removeDataOfTypes_modifiedSince_completionHandler(
                &types,
                &since,
                &finished(tx),
            );
            return Ok(());
        };
        let found = RcBlock::new(move |records: NonNull<NSArray<WKWebsiteDataRecord>>| {
            let Some(mtm) = MainThreadMarker::new() else {
                return;
            };
            let matching: Vec<Retained<WKWebsiteDataRecord>> = records
                .as_ref()
                .to_vec()
                .into_iter()
                .filter(|record| record.displayName().to_string() == site)
                .collect();
            let types = WKWebsiteDataStore::allWebsiteDataTypes(mtm);
            active_store(mtm).removeDataOfTypes_forDataRecords_completionHandler(
                &types,
                &NSArray::from_retained_slice(&matching),
                &finished(tx.clone()),
            );
        });
        active_store(mtm).fetchDataRecordsOfTypes_completionHandler(&types, &found);
    }
    Ok(())
}

fn describe(records: &NSArray<WKWebsiteDataRecord>) -> Vec<SiteDataView> {
    let mut sites: Vec<SiteDataView> = records
        .to_vec()
        .into_iter()
        .filter_map(|record| {
            // SAFETY: plain getters of a live record on the main thread.
            let (site, types) = unsafe { (record.displayName(), record.dataTypes()) };
            let kinds: Vec<String> = types.to_vec().iter().map(|t| t.to_string()).collect();
            let site = site.to_string();
            (!site.is_empty()).then(|| SiteDataView {
                site,
                types: labels(&kinds),
            })
        })
        .collect();
    sites.sort_by(|a, b| a.site.cmp(&b.site));
    sites
}

/// WebKit's data type names as the words the page shows, in a fixed order.
fn labels(kinds: &[String]) -> Vec<String> {
    const WORDS: [(&str, &[&str]); 5] = [
        ("Cookies", &["Cookies"]),
        ("cache", &["Cache"]),
        ("local storage", &["LocalStorage", "SessionStorage"]),
        ("databases", &["IndexedDB", "WebSQL"]),
        ("service workers", &["ServiceWorker"]),
    ];
    let mut found: Vec<String> = WORDS
        .iter()
        .filter(|(_, parts)| kinds.iter().any(|k| parts.iter().any(|p| k.contains(p))))
        .map(|(word, _)| (*word).to_owned())
        .collect();
    if found.is_empty() {
        found.push("other data".to_owned());
    }
    found
}

/// Where WebKit keeps one profile's data on disk.
#[derive(Clone, Default)]
struct Folders {
    cache: Vec<PathBuf>,
    site: Vec<PathBuf>,
}

impl Folders {
    fn of(profile: Option<[u8; 16]>) -> Self {
        let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
            return Self::default();
        };
        // An unbundled build (`cargo run`) is known to WebKit by its process name.
        let app = NSBundle::mainBundle()
            .bundleIdentifier()
            .map(|id| id.to_string())
            .or_else(|| {
                let exe = std::env::current_exe().ok()?;
                Some(exe.file_name()?.to_string_lossy().into_owned())
            });
        let Some(app) = app else {
            return Self::default();
        };
        Self::under(&home.join("Library"), &app, profile)
    }

    fn under(library: &Path, app: &str, profile: Option<[u8; 16]>) -> Self {
        let webkit = library.join("WebKit").join(app);
        match profile {
            Some(id) => {
                let hex: String = id.iter().map(|b| format!("{b:02X}")).collect();
                // APFS ignores case by default, so this finds the folder however WebKit wrote it.
                let name = format!(
                    "{}-{}-{}-{}-{}",
                    &hex[..8],
                    &hex[8..12],
                    &hex[12..16],
                    &hex[16..20],
                    &hex[20..]
                );
                let base = webkit.join("WebsiteDataStore").join(name);
                Self {
                    cache: ["NetworkCache", "CacheStorage", "MediaCache"]
                        .map(|f| base.join(f))
                        .into(),
                    site: ["Cookies", "LocalStorage", "IndexedDB", "Origins"]
                        .map(|f| base.join(f))
                        .into(),
                }
            }
            None => {
                let data = webkit.join("WebsiteData");
                let cookies = library.join("HTTPStorages");
                Self {
                    cache: vec![library.join("Caches").join(app).join("WebKit")],
                    site: vec![
                        data.join("Default"),
                        data.join("LocalStorage"),
                        data.join("IndexedDB"),
                        cookies.join(app),
                        cookies.join(format!("{app}.binarycookies")),
                    ],
                }
            }
        }
    }
}

/// Bytes in a file or folder. Links are not followed; what cannot be read counts as nothing.
fn size_of(path: &Path) -> u64 {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return 0;
    };
    if meta.is_file() {
        return meta.len();
    }
    if !meta.is_dir() {
        return 0;
    }
    std::fs::read_dir(path).map_or(0, |entries| {
        entries.flatten().map(|e| size_of(&e.path())).sum()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_types_become_a_few_words() {
        let kinds = [
            "WKWebsiteDataTypeDiskCache",
            "WKWebsiteDataTypeIndexedDBDatabases",
            "WKWebsiteDataTypeCookies",
            "WKWebsiteDataTypeFetchCache",
        ]
        .map(String::from);
        assert_eq!(labels(&kinds), ["Cookies", "cache", "databases"]);
        assert_eq!(labels(&["Something".to_owned()]), ["other data"]);
    }

    #[test]
    fn a_profile_has_its_own_folders() {
        let folders = Folders::under(Path::new("/L"), "app", Some([0xab; 16]));
        assert_eq!(
            folders.cache[0],
            Path::new(
                "/L/WebKit/app/WebsiteDataStore/ABABABAB-ABAB-ABAB-ABAB-ABABABABABAB/NetworkCache"
            )
        );
        let default = Folders::under(Path::new("/L"), "app", None);
        assert_eq!(default.cache, [PathBuf::from("/L/Caches/app/WebKit")]);
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn sizes_add_up_through_folders() {
        let dir = std::env::temp_dir().join(format!("lethe-size-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("inner")).unwrap();
        std::fs::write(dir.join("a"), [0_u8; 10]).unwrap();
        std::fs::write(dir.join("inner/b"), [0_u8; 5]).unwrap();
        let total = size_of(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!((total, size_of(&dir)), (15, 0));
    }
}
