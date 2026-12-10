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

/// Ask for a bookmarks HTML file exported by another browser. `None` when the person cancels.
pub fn choose_bookmarks_file() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Choose a bookmarks file")
        .add_filter("Bookmarks (HTML)", &["html", "htm"])
        .pick_file()
}

/// Closing the last private window would stop `count` downloads. True when the person agrees.
pub(crate) fn confirm_cancel_downloads(count: usize) -> bool {
    let title = if count == 1 {
        "Cancel 1 download?".to_owned()
    } else {
        format!("Cancel {count} downloads?")
    };
    let answer = rfd::MessageDialog::new()
        .set_title(title)
        .set_description("Downloads from a private window stop when its last window closes.")
        .set_buttons(rfd::MessageButtons::OkCancelCustom(
            "Close and cancel".into(),
            "Keep window open".into(),
        ))
        .show();
    matches!(answer, rfd::MessageDialogResult::Custom(label) if label == "Close and cancel")
}
