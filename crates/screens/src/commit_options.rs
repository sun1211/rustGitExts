//! The Commit dialog's "Options" menu (spec `commit-dialog.tsx`: `CommitOptionsState`, `DEFAULT_OPTIONS`, `buildCommitToolbar`, and the
//! `commitNow` lines that turn the options into the commit's flags).

use gx_ui_kit::widgets::popover_menu::{Entry, Lead, Row};
use serde_json::{json, Map, Value};

/// The key the options are remembered under (`usePersistedState("commit.options", ...)`).
pub const PREF_KEY: &str = "commit.options";

/// How the commit is signed (`GpgMode`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GpgMode {
    /// Whatever git's configuration says.
    #[default]
    Default,
    /// Never sign (`--no-gpg-sign`).
    None,
    /// Sign with the default key (`--gpg-sign`).
    Sign,
    /// Sign with a named key (`--gpg-sign=<key>`).
    Key,
}

impl GpgMode {
    /// The word the original stores.
    fn word(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::None => "none",
            Self::Sign => "sign",
            Self::Key => "key",
        }
    }

    fn from_word(word: &str) -> Option<Self> {
        [Self::Default, Self::None, Self::Sign, Self::Key]
            .into_iter()
            .find(|mode| mode.word() == word)
    }
}

/// What the Options menu holds (`CommitOptionsState`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitOptions {
    /// Close the dialog after a commit that worked.
    pub close_after_commit: bool,
    /// Close the dialog once nothing is left to commit.
    pub close_when_all_committed: bool,
    pub sign_off: bool,
    pub no_verify: bool,
    pub gpg: GpgMode,
    pub gpg_key: String,
    /// `name <mail>`; empty means the configured identity.
    pub author: String,
}

impl Default for CommitOptions {
    /// `DEFAULT_OPTIONS`.
    fn default() -> Self {
        Self {
            close_after_commit: true,
            close_when_all_committed: false,
            sign_off: false,
            no_verify: false,
            gpg: GpgMode::Default,
            gpg_key: String::new(),
            author: String::new(),
        }
    }
}

impl CommitOptions {
    /// The options as stored; a missing value, junk, or a part of the wrong type is the default for that part (`readStored`: "falls
    /// back to `initial`").
    pub fn from_pref(value: Option<&Value>) -> Self {
        let mut options = Self::default();
        let Some(Value::Object(map)) = value else {
            return options;
        };
        let flag = |name: &str, into: &mut bool| {
            if let Some(Value::Bool(on)) = map.get(name) {
                *into = *on;
            }
        };
        flag("closeAfterCommit", &mut options.close_after_commit);
        flag("closeWhenAllCommitted", &mut options.close_when_all_committed);
        flag("signOff", &mut options.sign_off);
        flag("noVerify", &mut options.no_verify);
        if let Some(mode) = map
            .get("gpg")
            .and_then(Value::as_str)
            .and_then(GpgMode::from_word)
        {
            options.gpg = mode;
        }
        if let Some(key) = map.get("gpgKey").and_then(Value::as_str) {
            options.gpg_key = key.to_owned();
        }
        if let Some(author) = map.get("author").and_then(Value::as_str) {
            options.author = author.to_owned();
        }
        options
    }

    /// The options as they are stored.
    pub fn to_pref(&self) -> Value {
        json!({
            "closeAfterCommit": self.close_after_commit,
            "closeWhenAllCommitted": self.close_when_all_committed,
            "signOff": self.sign_off,
            "noVerify": self.no_verify,
            "gpg": self.gpg.word(),
            "gpgKey": self.gpg_key,
            "author": self.author,
        })
    }

    /// What the options add to `commit.create` (`commitNow`): `signOff`, `noVerify`, a trimmed non-empty `author`, and the signing choice.
    /// A flag that is off is left out: it is core's default.
    pub fn flags(&self) -> Map<String, Value> {
        let mut flags = Map::new();
        if self.sign_off {
            flags.insert("signOff".to_owned(), Value::Bool(true));
        }
        if self.no_verify {
            flags.insert("noVerify".to_owned(), Value::Bool(true));
        }
        let author = self.author.trim();
        if !author.is_empty() {
            flags.insert("author".to_owned(), Value::String(author.to_owned()));
        }
        match self.gpg {
            GpgMode::Default => {}
            GpgMode::None => {
                flags.insert("gpgSign".to_owned(), Value::Bool(false));
            }
            GpgMode::Sign => {
                flags.insert("gpgSign".to_owned(), Value::Bool(true));
            }
            GpgMode::Key => {
                flags.insert("gpgSign".to_owned(), Value::Bool(true));
                flags.insert("gpgKeyId".to_owned(), Value::String(self.gpg_key.clone()));
            }
        }
        flags
    }

    /// Chooses a row of the menu.
    pub fn apply(&mut self, choice: Choice) {
        match choice {
            Choice::CloseEach => self.close_after_commit = !self.close_after_commit,
            Choice::CloseAll => self.close_when_all_committed = !self.close_when_all_committed,
            Choice::SignOff => self.sign_off = !self.sign_off,
            Choice::NoVerify => self.no_verify = !self.no_verify,
            Choice::Gpg(mode) => self.gpg = mode,
            // These two ask for text first; their answers arrive through `set_gpg_key` and `set_author`.
            Choice::AskGpgKey | Choice::AskAuthor => {}
        }
    }

    /// The answer of "Sign with specific GPG…" (`set({ gpg: "key", gpgKey: key })`): the mode becomes "specific" with that key.
    pub fn set_gpg_key(&mut self, key: String) {
        self.gpg = GpgMode::Key;
        self.gpg_key = key;
    }

    /// The answer of "Set author…" (`set({ author })`): kept as typed; the flags trim it and leave an empty one out.
    pub fn set_author(&mut self, author: String) {
        self.author = author;
    }
}

/// What a row of the menu does when it is chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    CloseEach,
    CloseAll,
    SignOff,
    NoVerify,
    Gpg(GpgMode),
    /// "Sign with specific GPG…": asks for the key id.
    AskGpgKey,
    /// "Set author…": asks for the author.
    AskAuthor,
}

/// The row ids of the original (`close-each`, `signoff`, ...) with their action.
pub fn choice_of(id: &str) -> Option<Choice> {
    Some(match id {
        "close-each" => Choice::CloseEach,
        "close-all" => Choice::CloseAll,
        "signoff" => Choice::SignOff,
        "no-verify" => Choice::NoVerify,
        "gpg-default" => Choice::Gpg(GpgMode::Default),
        "gpg-none" => Choice::Gpg(GpgMode::None),
        "gpg-sign" => Choice::Gpg(GpgMode::Sign),
        "gpg-key" => Choice::AskGpgKey,
        "author" => Choice::AskAuthor,
        _ => return None,
    })
}

/// The rows of the menu, top to bottom, ticked as the options are.
pub fn rows(o: &CommitOptions) -> Vec<Entry> {
    let row = |id: &str, test_id: &'static str, label: &str, on: bool| {
        Entry::Row(Row {
            id: id.to_owned(),
            test_id: test_id.to_owned(),
            label: label.to_owned(),
            lead: Lead::Check(on),
            shortcut: None,
            enabled: true,
            tooltip: None,
        })
    };
    vec![
        row(
            "close-each",
            "commit-options-close-each",
            "Close dialog after each commit",
            o.close_after_commit,
        ),
        row(
            "close-all",
            "commit-options-close-all",
            "Close dialog when all changes are committed",
            o.close_when_all_committed,
        ),
        Entry::Rule,
        row("signoff", "commit-options-signoff", "Sign-off commit", o.sign_off),
        row("no-verify", "commit-options-no-verify", "No verify", o.no_verify),
        Entry::Rule,
        row(
            "gpg-default",
            "commit-options-gpg-default",
            "Git default GPG signing",
            o.gpg == GpgMode::Default,
        ),
        row(
            "gpg-none",
            "commit-options-gpg-none",
            "Do not sign commit",
            o.gpg == GpgMode::None,
        ),
        row(
            "gpg-sign",
            "commit-options-gpg-sign",
            "Sign with default GPG",
            o.gpg == GpgMode::Sign,
        ),
        row(
            "gpg-key",
            "commit-options-gpg-key",
            "Sign with specific GPG…",
            o.gpg == GpgMode::Key,
        ),
        Entry::Rule,
        // "Set author…" has no `checked` in the original: its slot stays empty.
        row("author", "commit-options-author", "Set author…", false),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use gx_ui_kit::widgets::popover_menu::{Entry, Lead};
    use serde_json::json;

    /// Spec (`DEFAULT_OPTIONS`): only "Close dialog after each commit" is on; nothing is signed off or skipped; git's own GPG choice.
    #[test]
    fn the_defaults_are_the_originals() {
        let o = CommitOptions::default();
        assert!(o.close_after_commit && !o.close_when_all_committed && !o.sign_off && !o.no_verify);
        assert_eq!(
            (o.gpg, o.gpg_key.as_str(), o.author.as_str()),
            (GpgMode::Default, "", "")
        );
    }

    /// Spec (`readStored`: "Storage can be unavailable or hold junk, so every access is guarded and falls back to `initial`"): what
    /// was stored is read back; a missing or wrong-typed part is the default for that part.
    #[test]
    fn stored_options_come_back_and_junk_is_the_default() {
        let stored = json!({
            "closeAfterCommit": false, "closeWhenAllCommitted": true, "signOff": true, "noVerify": true,
            "gpg": "key", "gpgKey": "ABCD", "author": "A <a@x.org>"
        });
        let o = CommitOptions::from_pref(Some(&stored));
        assert!(!o.close_after_commit && o.close_when_all_committed && o.sign_off && o.no_verify);
        assert_eq!(
            (o.gpg, o.gpg_key.as_str(), o.author.as_str()),
            (GpgMode::Key, "ABCD", "A <a@x.org>")
        );
        // The round trip is the same object.
        assert_eq!(CommitOptions::from_pref(Some(&o.to_pref())), o);
        // A partial object keeps the defaults for the rest.
        let partial = CommitOptions::from_pref(Some(&json!({ "signOff": true })));
        assert!(partial.sign_off && partial.close_after_commit);
        // Nothing, or junk, is all defaults.
        for junk in [
            None,
            Some(json!("text")),
            Some(json!([1])),
            Some(json!(7)),
            Some(json!({ "signOff": "yes", "gpg": "weird" })),
        ] {
            assert_eq!(
                CommitOptions::from_pref(junk.as_ref()),
                CommitOptions::default(),
                "{junk:?}"
            );
        }
    }

    fn labels(entries: &[Entry]) -> Vec<String> {
        entries
            .iter()
            .map(|e| match e {
                Entry::Row(r) => format!(
                    "{}{}",
                    if r.lead == Lead::Check(true) {
                        "[x] "
                    } else {
                        "[ ] "
                    },
                    r.label
                ),
                _ => "---".to_owned(),
            })
            .collect()
    }

    /// Spec (`buildCommitToolbar`, the "commit-options" menu): the rows, their order, their separators and which one is ticked.
    #[test]
    fn the_menu_lists_the_originals_rows_with_the_ticks_of_the_options() {
        assert_eq!(
            labels(&rows(&CommitOptions::default())),
            [
                "[x] Close dialog after each commit",
                "[ ] Close dialog when all changes are committed",
                "---",
                "[ ] Sign-off commit",
                "[ ] No verify",
                "---",
                "[x] Git default GPG signing",
                "[ ] Do not sign commit",
                "[ ] Sign with default GPG",
                "[ ] Sign with specific GPG…",
                "---",
                "[ ] Set author…",
            ]
        );
        let all = CommitOptions {
            close_after_commit: false,
            close_when_all_committed: true,
            sign_off: true,
            no_verify: true,
            gpg: GpgMode::Sign,
            ..CommitOptions::default()
        };
        let shown = labels(&rows(&all));
        assert_eq!(shown[0], "[ ] Close dialog after each commit");
        assert_eq!(shown[1], "[x] Close dialog when all changes are committed");
        assert_eq!(
            (shown[3].as_str(), shown[4].as_str()),
            ("[x] Sign-off commit", "[x] No verify")
        );
        assert_eq!(
            (shown[6].as_str(), shown[7].as_str(), shown[8].as_str()),
            (
                "[ ] Git default GPG signing",
                "[ ] Do not sign commit",
                "[x] Sign with default GPG"
            )
        );
        // The specific-key row is ticked while that mode is on; "Set author…" has a tick slot but is never ticked.
        let keyed = CommitOptions {
            gpg: GpgMode::Key,
            gpg_key: "ABCD".to_owned(),
            author: "A <a@x.org>".to_owned(),
            ..CommitOptions::default()
        };
        let shown = labels(&rows(&keyed));
        assert_eq!(shown[9], "[x] Sign with specific GPG…");
        assert_eq!(shown[11], "[ ] Set author…");
    }

    /// Spec (`promptGpgKey`, `promptAuthor`): the two rows that end in "…" ask for text instead of changing an option at once;
    /// the answer of the first sets the mode to "specific" and the key, the answer of the second only the author.
    #[test]
    fn the_two_rows_that_ask_for_text_and_what_their_answers_set() {
        assert_eq!(choice_of("gpg-key"), Some(Choice::AskGpgKey));
        assert_eq!(choice_of("author"), Some(Choice::AskAuthor));
        let mut o = CommitOptions::default();
        o.set_gpg_key("ABCD".to_owned());
        assert_eq!((o.gpg, o.gpg_key.as_str()), (GpgMode::Key, "ABCD"));
        assert_eq!(
            Value::Object(o.flags()),
            json!({ "gpgSign": true, "gpgKeyId": "ABCD" })
        );
        o.set_author("Ann <ann@x.org>".to_owned());
        assert_eq!(o.author, "Ann <ann@x.org>");
        assert_eq!(o.flags()["author"], json!("Ann <ann@x.org>"));
        // An empty author answer is "use the configured identity": no flag at all.
        o.set_author(String::new());
        assert!(!o.flags().contains_key("author"));
        // The answers survive a restart.
        assert_eq!(CommitOptions::from_pref(Some(&o.to_pref())), o);
    }

    /// Spec (`onSelect`): a toggle row flips its option; a GPG row sets exactly that mode.
    #[test]
    fn choosing_a_row_flips_a_toggle_or_sets_the_signing_mode() {
        let mut o = CommitOptions::default();
        for (id, expect) in [("close-each", false), ("close-each", true)] {
            o.apply(choice_of(id).unwrap());
            assert_eq!(o.close_after_commit, expect, "{id}");
        }
        o.apply(choice_of("close-all").unwrap());
        o.apply(choice_of("signoff").unwrap());
        o.apply(choice_of("no-verify").unwrap());
        assert!(o.close_when_all_committed && o.sign_off && o.no_verify);
        for (id, mode) in [
            ("gpg-none", GpgMode::None),
            ("gpg-sign", GpgMode::Sign),
            ("gpg-default", GpgMode::Default),
        ] {
            o.apply(choice_of(id).unwrap());
            assert_eq!(o.gpg, mode, "{id}");
        }
        assert!(choice_of("no-such-row").is_none());
    }

    /// Spec (`commitNow`): `signOff`, `noVerify`, `author` (trimmed, only when not empty), `gpgSign` false for "none", true for "sign", and
    /// true with `gpgKeyId` for "key"; the default sends no signing flag at all. A false flag is left out (it is core's default).
    #[test]
    fn the_options_become_the_commits_flags() {
        assert!(CommitOptions::default().flags().is_empty());
        let flags = |o: CommitOptions| serde_json::Value::Object(o.flags());
        assert_eq!(
            flags(CommitOptions {
                sign_off: true,
                no_verify: true,
                ..CommitOptions::default()
            }),
            json!({ "signOff": true, "noVerify": true })
        );
        assert_eq!(
            flags(CommitOptions {
                author: "  A <a@x.org>  ".to_owned(),
                ..CommitOptions::default()
            }),
            json!({ "author": "A <a@x.org>" })
        );
        assert_eq!(
            flags(CommitOptions {
                author: "   ".to_owned(),
                ..CommitOptions::default()
            }),
            json!({})
        );
        assert_eq!(
            flags(CommitOptions {
                gpg: GpgMode::None,
                ..CommitOptions::default()
            }),
            json!({ "gpgSign": false })
        );
        assert_eq!(
            flags(CommitOptions {
                gpg: GpgMode::Sign,
                ..CommitOptions::default()
            }),
            json!({ "gpgSign": true })
        );
        assert_eq!(
            flags(CommitOptions {
                gpg: GpgMode::Key,
                gpg_key: "ABCD".to_owned(),
                ..CommitOptions::default()
            }),
            json!({ "gpgSign": true, "gpgKeyId": "ABCD" })
        );
    }
}
