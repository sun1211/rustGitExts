//! Pure rules of the auto-update flow: which release channel to follow, when the weekly check is due, and the text shown
//! for each state. The updater itself lives in the desktop shell.

use crate::text::{collapse_spaces, js_number_string, js_round, js_trim, replace_url_tokens, slice_utf16};
use serde::{Deserialize, Serialize};

/// Where the update flow stands.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum UpdateStatus {
    Unavailable {
        reason: String,
    },
    Idle,
    Checking,
    #[serde(rename = "none")]
    UpToDate {
        current: String,
    },
    Available {
        version: String,
        #[serde(default)]
        notes: Option<String>,
    },
    Downloading {
        percent: f64,
    },
    Ready {
        version: String,
    },
    Error {
        message: String,
    },
}

/// The release channel to follow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateChannel {
    Latest,
    Rc,
}

/// Release channel: release candidates only for users who opted in.
pub fn update_channel(allow_release_candidates: bool) -> UpdateChannel {
    if allow_release_candidates {
        UpdateChannel::Rc
    } else {
        UpdateChannel::Latest
    }
}

/// One week in milliseconds.
pub const WEEK_MS: i64 = 7 * 24 * 60 * 60 * 1000;

/// A weekly check is due when it never ran, or the last run is at least a week old. A clock that went backwards counts as due.
pub fn is_weekly_check_due(last_checked_at: Option<i64>, now: i64) -> bool {
    match last_checked_at {
        None => true,
        Some(last) => now < last || now - last >= WEEK_MS,
    }
}

/// Update errors can echo the feed URL (which may carry a token): never show or log one.
pub fn sanitize_update_error(message: &str) -> String {
    // 1. A URL becomes "the update server"; white space is collapsed and trimmed
    let replaced = replace_url_tokens(message, "the update server");
    let collapsed = collapse_spaces(&replaced);
    let cleaned = js_trim(&collapsed);
    // 2. Nothing left: a generic sentence; otherwise at most 300 UTF-16 units
    if cleaned.is_empty() {
        "The update check failed.".to_owned()
    } else {
        slice_utf16(cleaned, 300)
    }
}

/// One line for the Check for Updates dialog.
pub fn describe_update_status(status: &UpdateStatus) -> String {
    match status {
        UpdateStatus::Unavailable { reason } => reason.clone(),
        UpdateStatus::Idle => String::new(),
        UpdateStatus::Checking => "Checking for updates\u{2026}".to_owned(),
        UpdateStatus::UpToDate { current } => format!("GitExt {current} is up to date."),
        UpdateStatus::Available { version, .. } => format!("GitExt {version} is available."),
        UpdateStatus::Downloading { percent } => {
            format!("Downloading\u{2026} {}%", js_number_string(js_round(*percent)))
        }
        UpdateStatus::Ready { version } => {
            format!("GitExt {version} is ready to install. Restart to finish updating.")
        }
        UpdateStatus::Error { message } => message.clone(),
    }
}
