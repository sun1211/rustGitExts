//! The system's open and save dialogs (`rfd`; macOS and Windows). Each call blocks until the person answered; `None` = cancelled.
//! An e2e build never comes here: its harness answers in their place.

use gx_screens::BrowseField;

/// What a picker is asked to choose: a file for a Browse button of the Settings dialog, a folder for everything else.
pub fn wants_file(field: Option<BrowseField>) -> bool {
    matches!(field, Some(BrowseField::SettingsFile | BrowseField::PatchFile))
}

/// Asks for a folder, or for a file when `field` needs one.
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub fn pick(field: Option<BrowseField>) -> Option<String> {
    let dialog = rfd::FileDialog::new();
    let picked = if wants_file(field) {
        dialog.pick_file()
    } else {
        dialog.pick_folder()
    };
    picked.map(|path| path.to_string_lossy().into_owned())
}

/// Tells the person what is wrong and waits until they have read it (`dialog.showErrorBox`).
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub fn error(title: &str, text: &str) {
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title(title)
        .set_description(text)
        .show();
}

/// No dialog on this platform yet: the text goes where a terminal shows it.
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn error(title: &str, text: &str) {
    eprintln!("{title}: {text}");
}

/// Asks where to write a file, `name` suggested.
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub fn save(name: &str) -> Option<String> {
    let picked = rfd::FileDialog::new().set_file_name(name).save_file();
    picked.map(|path| path.to_string_lossy().into_owned())
}

/// No dialog on this platform yet: the person "cancelled".
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn pick(_field: Option<BrowseField>) -> Option<String> {
    None
}

/// No dialog on this platform yet: the person "cancelled".
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn save(_name: &str) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    // Spec: only the Settings dialog's Browse wants a file; every other picker wants a folder.
    #[test]
    fn only_the_settings_browse_wants_a_file() {
        assert!(wants_file(Some(BrowseField::SettingsFile)));
        for folder in [
            None,
            Some(BrowseField::CloneFrom),
            Some(BrowseField::CloneTo),
            Some(BrowseField::OpenDirectory),
            Some(BrowseField::WorktreeDirectory),
        ] {
            assert!(!wants_file(folder), "{folder:?}");
        }
    }
}
