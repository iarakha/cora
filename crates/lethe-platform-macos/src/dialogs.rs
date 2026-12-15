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

/// Ask for a password export (CSV) from another browser or password manager (U-25).
pub fn choose_passwords_file() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Choose a passwords file")
        .add_filter("Passwords (CSV)", &["csv"])
        .pick_file()
}

/// Move a file to the Trash of the volume it is on. The Trash of the home folder is used for
/// files there; a file elsewhere is left alone and an error says so.
pub fn move_to_trash(path: &std::path::Path) -> Result<(), String> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or("HOME unset")?;
    if !path.starts_with(&home) {
        return Err("Only files in your home folder can be moved to the Trash from here".into());
    }
    let trash = home.join(".Trash");
    let name = path.file_name().ok_or("No file name")?.to_owned();
    let mut target = trash.join(&name);
    let mut n = 1;
    while target.exists() {
        let stem = std::path::Path::new(&name)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let ext = std::path::Path::new(&name)
            .extension()
            .map(|e| format!(".{}", e.to_string_lossy()))
            .unwrap_or_default();
        target = trash.join(format!("{stem} {n}{ext}"));
        n += 1;
    }
    std::fs::rename(path, &target).map_err(|e| format!("Could not move it to the Trash: {e}"))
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
