//! Native open and folder panels for backup export and import (`FR-SET-12`).
#![forbid(unsafe_code)]

use std::path::PathBuf;

/// Ask where to put the backup folder. `None` when the person cancels.
pub fn choose_export_folder() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Choose where to save the backup")
        .pick_folder()
}

/// Ask for a bookmarks HTML file or a settings file. `None` when the person cancels.
pub fn choose_backup_file() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Choose a backup file")
        .add_filter("Bookmarks or settings", &["html", "htm", "toml"])
        .pick_file()
}
