//! Opt-in crash reports (FR-SEC-08, 01 OD-17). A report holds only the Lethe version, the macOS
//! version, the time and where in the code it failed. The panic message is left out on purpose: it
//! can quote data the program was handling, such as a page address.

use std::{fs, io, path::Path};

pub const FILE_NAME: &str = "crash-report.txt";

/// A source path without the build machine's folders (they would name a user account).
pub fn short_location(file: &str) -> &str {
    if let Some(at) = file.find("/registry/src/") {
        let rest = &file[at + "/registry/src/".len()..];
        return rest
            .split_once('/')
            .map_or(rest, |(_, crate_path)| crate_path);
    }
    if let Some(at) = file.find("crates/") {
        return &file[at..];
    }
    if file.starts_with('/') {
        return file.rsplit('/').next().unwrap_or(file);
    }
    file
}

pub fn format_report(
    app_version: &str,
    os_version: &str,
    unix_seconds: u64,
    location: Option<(&str, u32, u32)>,
) -> String {
    let location = location.map_or_else(
        || "unknown".to_owned(),
        |(file, line, column)| format!("{}:{line}:{column}", short_location(file)),
    );
    format!(
        "Lethe crash report\nLethe version: {app_version}\nmacOS: {os_version}\n\
         Time (Unix seconds): {unix_seconds}\nFailed at: {location}\n"
    )
}

/// Write the report only when the user has turned crash reports on.
pub fn write_if_enabled(enabled: bool, path: &Path, report: &str) -> io::Result<()> {
    if enabled {
        fs::write(path, report)?;
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn build_folders_are_removed_from_locations() {
        assert_eq!(
            short_location("/Users/someone/.cargo/registry/src/index-1/wry-0.58.2/src/lib.rs"),
            "wry-0.58.2/src/lib.rs"
        );
        assert_eq!(
            short_location("/Users/someone/lethe/crates/lethe-app/src/main.rs"),
            "crates/lethe-app/src/main.rs"
        );
        assert_eq!(short_location("/opt/build/other.rs"), "other.rs");
    }

    #[test]
    fn report_has_only_the_four_facts_and_is_written_only_after_opt_in() {
        let report = format_report(
            "1.0.0",
            "Version 26.0",
            5,
            Some(("crates/a/src/b.rs", 3, 9)),
        );
        assert_eq!(report.lines().count(), 5);
        assert!(report.contains("Failed at: crates/a/src/b.rs:3:9"));
        let path = std::env::temp_dir().join(format!("lethe-crash-{}.txt", std::process::id()));
        let _ = fs::remove_file(&path);
        write_if_enabled(false, &path, &report).unwrap();
        assert!(!path.exists());
        write_if_enabled(true, &path, &report).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), report);
        let _ = fs::remove_file(&path);
    }
}
