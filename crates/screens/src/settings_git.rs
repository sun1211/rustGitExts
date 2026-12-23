//! The git half of the Settings dialog (`settings/generic-page.tsx`, `settings-dialog.tsx`): the four sources a git page reads (the merged
//! view, the repository's own file, the user's file, the machine's file), the edits made to them that wait for OK or Apply (`gitDraft`),
//! and how a git value turns into a control's value and back. Nothing here draws or sends: every rule is a unit test.

use gx_desktop_model::external_tools::{
    default_tool_command, is_builtin_tool, tool_name_from_path, CustomToolKind,
};
use gx_feature_settings::ConfigEntryView;
use gx_settings_model::{SettingDef, SettingKind, SettingTool, SettingValue, SettingsPageDef};
use serde_json::{json, Value};

use crate::settings_pages::{number_text, Values};

/// Which `git config` source a git page shows and edits (`GitScope`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GitScope {
    Effective,
    Local,
    Global,
    System,
}

impl GitScope {
    /// The four, in the order the radios list them.
    pub const ALL: [GitScope; 4] = [
        GitScope::Effective,
        GitScope::Local,
        GitScope::Global,
        GitScope::System,
    ];

    /// The word the core uses for the scope (`settings.loadConfig`'s `scope`, the answer's `scope`).
    pub fn name(self) -> &'static str {
        match self {
            GitScope::Effective => "effective",
            GitScope::Local => "local",
            GitScope::Global => "global",
            GitScope::System => "system",
        }
    }

    /// The scope the core's word stands for.
    pub fn from_name(name: &str) -> Option<GitScope> {
        GitScope::ALL.into_iter().find(|s| s.name() == name)
    }

    /// The radio's label.
    pub fn label(self) -> &'static str {
        match self {
            GitScope::Effective => "Effective",
            GitScope::Local => "Local for current repository",
            GitScope::Global => "Global for all repositories",
            GitScope::System => "System",
        }
    }

    /// What the source is, behind the "?" next to its radio (`SCOPE_HELP`).
    pub fn help(self) -> &'static str {
        match self {
            GitScope::Effective => "The merged view git actually uses here: this repository's config layered over Global, then System.\n\nRead-only: there's no single file to write a change back to. Pick Local or Global to edit.",
            GitScope::Local => "This repository's own .git/config.\n\nChanges here apply only to this repository, and win over Global and System.",
            GitScope::Global => "Your user-wide ~/.gitconfig.\n\nChanges here apply to every repository you open (unless a repository overrides them locally).",
            GitScope::System => "The machine-wide git config file, shared by every user on this computer.\n\nRead-only here.",
        }
    }

    /// The merged view and the system file cannot be written (`isGitReadOnly`).
    pub fn read_only(self) -> bool {
        matches!(self, GitScope::Effective | GitScope::System)
    }
}

/// One pending edit of a git key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitChange {
    /// The registry key (`git:user.name`), which names the edit when git refuses it.
    pub key: String,
    /// The git key (`user.name`).
    pub git_key: String,
    /// The text to store; empty removes the key.
    pub value: String,
    /// The source it was made in, and will be written to.
    pub scope: GitScope,
}

/// Edits of one source that follow each other: what one `settings.applyConfig` writes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitBatch {
    pub scope: GitScope,
    pub changes: Vec<GitChange>,
}

impl GitBatch {
    /// The parameters of `settings.applyConfig` for this batch.
    pub fn params(&self, repo_path: Option<&str>) -> Value {
        let mut params = json!({
            "scope": self.scope.name(),
            "changes": self.changes.iter().map(|c| json!({
                "key": c.git_key,
                "value": c.value,
                "label": c.key,
            })).collect::<Vec<_>>(),
        });
        if let Some(path) = repo_path {
            params["repoPath"] = json!(path);
        }
        params
    }
}

/// The edits that wait for OK or Apply (`GitDraft`: an object keyed by registry key, so an edit of a key that already has one replaces it
/// where it stands).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitDraft {
    changes: Vec<GitChange>,
}

impl GitDraft {
    /// A control changed: `value` for `key` in `scope`.
    pub fn set(&mut self, key: &str, git_key: &str, value: String, scope: GitScope) {
        let change = GitChange {
            key: key.to_owned(),
            git_key: git_key.to_owned(),
            value,
            scope,
        };
        match self.changes.iter_mut().find(|c| c.key == key) {
            Some(existing) => *existing = change,
            None => self.changes.push(change),
        }
    }

    /// The text waiting for `key`, when it was edited in `scope` (an edit made in another source is not shown here, but is kept).
    pub fn pending(&self, key: &str, scope: GitScope) -> Option<&str> {
        self.changes
            .iter()
            .find(|c| c.key == key && c.scope == scope)
            .map(|c| c.value.as_str())
    }

    /// Whether nothing waits (`Object.keys(gitDraft).length === 0`).
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    /// Throws the edits away (after they were written).
    pub fn clear(&mut self) {
        self.changes.clear();
    }

    /// The edits in the order they were first made, as runs of the same source: the original writes them one after another and stops at the
    /// first refusal, so a run is one command and the order is kept. The merged view and the system file are never written.
    pub fn batches(&self) -> Vec<GitBatch> {
        let mut batches: Vec<GitBatch> = Vec::new();
        for change in self.changes.iter().filter(|c| !c.scope.read_only()) {
            match batches.last_mut() {
                Some(last) if last.scope == change.scope => last.changes.push(change.clone()),
                _ => batches.push(GitBatch {
                    scope: change.scope,
                    changes: vec![change.clone()],
                }),
            }
        }
        batches
    }
}

/// The text of `git_key` in `entries` (`readGitValue`: the last entry with exactly that key, or nothing). Git lists a key's variable name in
/// lower case, so a registry key with capitals (`i18n.filesEncoding`) never matches: the original reads it as empty too.
pub fn entry_value(entries: &[ConfigEntryView], git_key: &str) -> String {
    entries
        .iter()
        .rev()
        .find(|e| e.key == git_key)
        .map(|e| e.value.clone())
        .unwrap_or_default()
}

/// A git text as a control's value (`fromGitString`): a box is on only for the text `true`.
pub fn from_git(text: &str, def: &SettingDef) -> SettingValue {
    if def.kind == SettingKind::Boolean {
        SettingValue::Bool(text == "true")
    } else {
        SettingValue::Text(text.to_owned())
    }
}

/// A control's value as the text git stores (`toGitString`).
pub fn to_git(value: &SettingValue, def: &SettingDef) -> String {
    if def.kind == SettingKind::Boolean {
        return if *value == SettingValue::Bool(true) {
            "true"
        } else {
            "false"
        }
        .to_owned();
    }
    match value {
        SettingValue::Text(text) => text.clone(),
        SettingValue::Number(number) => number_text(*number),
        SettingValue::Bool(on) => on.to_string(),
    }
}

/// One edit a Browse button makes: the registry key of the setting and the text to store in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolEdit {
    pub key: String,
    pub value: String,
}

/// What picking an executable for a merge or diff tool edits (`renderToolBrowse`): the tool keeps the name already chosen, or is named after
/// the executable; a tool git ships a driver for only needs its `path`, any other gets a custom `cmd` that runs the executable (git cannot
/// run an unknown tool name without one). `tool_key` is the tool row's own registry key (`git:merge.tool`).
pub fn tool_browse_edits(tool: SettingTool, tool_key: &str, current: &str, picked: &str) -> [ToolEdit; 2] {
    let (kind, section) = match tool {
        SettingTool::Mergetool => (CustomToolKind::Mergetool, "mergetool"),
        SettingTool::Difftool => (CustomToolKind::Difftool, "difftool"),
    };
    // 1. The name already chosen stays; otherwise the executable's file name is the tool's name.
    let name = if current.is_empty() {
        tool_name_from_path(picked)
    } else {
        current.to_owned()
    };
    // 2. A built-in tool is relocated with its path; any other needs the command that runs it.
    let (detail, value) = if is_builtin_tool(&name) {
        ("path", picked.to_owned())
    } else {
        ("cmd", default_tool_command(kind, picked))
    };
    [
        ToolEdit {
            key: tool_key.to_owned(),
            value: name,
        },
        ToolEdit {
            key: format!("git:{section}.{detail}"),
            value,
        },
    ]
}

/// What a git page's controls read and write: the entries of the source being shown, with the dialog's pending edits over them.
pub struct GitValues<'a> {
    pub draft: &'a mut GitDraft,
    pub entries: &'a [ConfigEntryView],
    pub scope: GitScope,
}

impl Values for GitValues<'_> {
    fn value(&self, def: &SettingDef) -> SettingValue {
        // 1. An edit made in this source wins over what git holds.
        let git_key = def.git_key.as_deref().unwrap_or(&def.key);
        let text = match self.draft.pending(&def.key, self.scope) {
            Some(pending) => pending.to_owned(),
            None => entry_value(self.entries, git_key),
        };
        from_git(&text, def)
    }

    fn set(&mut self, def: &SettingDef, value: SettingValue) -> bool {
        let git_key = def.git_key.as_deref().unwrap_or(&def.key);
        self.draft.set(&def.key, git_key, to_git(&value, def), self.scope);
        true
    }

    /// A page of the merged view or the system file offers nothing to change (`isReadOnly`); the registry's git settings depend on no other.
    fn enabled(&self, _page: &SettingsPageDef, _def: &SettingDef) -> bool {
        !self.scope.read_only()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gx_settings_model::settings_pages;

    fn def(page: &str, git_key: &str) -> &'static SettingDef {
        settings_pages()
            .iter()
            .find(|p| p.id == page)
            .expect("page")
            .groups
            .iter()
            .flat_map(|g| g.settings.iter())
            .find(|s| s.git_key.as_deref() == Some(git_key))
            .expect("setting")
    }

    fn entry(key: &str, value: &str) -> ConfigEntryView {
        ConfigEntryView {
            key: key.to_owned(),
            value: value.to_owned(),
            origin: None,
        }
    }

    /// Spec (`renderSourceStrip`, `SCOPE_HELP`, `isGitReadOnly`): four sources in this order with these words; the merged view and the
    /// system file are read-only.
    #[test]
    fn the_four_sources_have_the_originals_words() {
        let labels: Vec<_> = GitScope::ALL.iter().map(|s| s.label()).collect();
        assert_eq!(
            labels,
            [
                "Effective",
                "Local for current repository",
                "Global for all repositories",
                "System"
            ]
        );
        let read_only: Vec<_> = GitScope::ALL.iter().map(|s| s.read_only()).collect();
        assert_eq!(read_only, [true, false, false, true]);
        assert!(GitScope::Effective
            .help()
            .starts_with("The merged view git actually uses here"));
        assert!(GitScope::Effective
            .help()
            .ends_with("Pick Local or Global to edit."));
        assert!(GitScope::Local
            .help()
            .starts_with("This repository's own .git/config."));
        assert!(GitScope::Global
            .help()
            .starts_with("Your user-wide ~/.gitconfig."));
        assert!(GitScope::System.help().ends_with("Read-only here."));
        // The core's words round-trip.
        for scope in GitScope::ALL {
            assert_eq!(GitScope::from_name(scope.name()), Some(scope));
        }
        assert_eq!(GitScope::from_name("worktree"), None);
    }

    /// Spec (`readGitValue`): an edit made at the scope being shown wins; an edit made at another scope is not shown (but is kept).
    #[test]
    fn a_pending_edit_is_shown_only_at_the_scope_it_was_made_in() {
        let name = def("gitconfig", "user.name");
        let entries = [entry("user.name", "Stored")];
        let mut draft = GitDraft::default();
        {
            let mut local = GitValues {
                draft: &mut draft,
                entries: &entries,
                scope: GitScope::Local,
            };
            assert_eq!(local.value(name), SettingValue::Text("Stored".into()));
            assert!(local.set(name, SettingValue::Text("Typed".into())));
            assert_eq!(local.value(name), SettingValue::Text("Typed".into()));
        }
        // At the global scope the box shows what the global entries hold, not the local edit.
        let global = GitValues {
            draft: &mut draft,
            entries: &entries,
            scope: GitScope::Global,
        };
        assert_eq!(global.value(name), SettingValue::Text("Stored".into()));
        assert!(!draft.is_empty());
    }

    /// Spec (`fromGitString` / `toGitString`): a boolean is on for the text `true` only and is written as `true` or `false`; a text is as it is.
    #[test]
    fn booleans_and_texts_convert_as_the_original_does() {
        let rebase = def("gitadvanced", "pull.rebase");
        assert_eq!(from_git("true", rebase), SettingValue::Bool(true));
        assert_eq!(from_git("false", rebase), SettingValue::Bool(false));
        assert_eq!(from_git("TRUE", rebase), SettingValue::Bool(false));
        assert_eq!(from_git("", rebase), SettingValue::Bool(false));
        assert_eq!(to_git(&SettingValue::Bool(true), rebase), "true");
        assert_eq!(to_git(&SettingValue::Bool(false), rebase), "false");
        let name = def("gitconfig", "user.name");
        assert_eq!(from_git("x y", name), SettingValue::Text("x y".into()));
        assert_eq!(to_git(&SettingValue::Text("x y".into()), name), "x y");
    }

    /// Spec (`readGitValue`: `[...entries].reverse().find(entry.key === gitKey)`): the last entry wins, a key that is not there is empty, and
    /// the comparison is exact, so git's lower-case listing never matches a key written with capitals.
    #[test]
    fn the_last_entry_wins_and_the_key_is_compared_exactly() {
        let entries = [
            entry("user.name", "first"),
            entry("user.email", "e"),
            entry("user.name", "second"),
            entry("i18n.filesencoding", "utf-16"),
        ];
        assert_eq!(entry_value(&entries, "user.name"), "second");
        assert_eq!(entry_value(&entries, "user.email"), "e");
        assert_eq!(entry_value(&entries, "core.editor"), "");
        assert_eq!(entry_value(&entries, "i18n.filesEncoding"), "");
    }

    /// Spec (`renderToolBrowse`, `external-tools.test.ts` "picking an executable for the mergetool names the tool and writes its command"):
    /// a tool that was not chosen yet is named after the executable and gets a custom command that runs it, with the arguments git
    /// substitutes for that kind of tool.
    #[test]
    fn picking_an_executable_for_a_new_tool_names_it_and_writes_its_command() {
        let [name, detail] = tool_browse_edits(
            SettingTool::Mergetool,
            "git:merge.tool",
            "",
            "/tools/e2e-merge.sh",
        );
        assert_eq!(
            (name.key.as_str(), name.value.as_str()),
            ("git:merge.tool", "e2e-merge")
        );
        assert_eq!(
            (detail.key.as_str(), detail.value.as_str()),
            (
                "git:mergetool.cmd",
                "\"/tools/e2e-merge.sh\" \"$LOCAL\" \"$REMOTE\" \"$BASE\" \"$MERGED\""
            )
        );
        let [name, detail] =
            tool_browse_edits(SettingTool::Difftool, "git:diff.tool", "", "/tools/e2e-diff.sh");
        assert_eq!(name.value, "e2e-diff");
        assert_eq!(detail.key, "git:difftool.cmd");
        assert_eq!(detail.value, "\"/tools/e2e-diff.sh\" \"$LOCAL\" \"$REMOTE\"");
    }

    /// Spec ("keeps an already chosen tool name and, for a built-in one, only sets its path"): the chosen name stays; a built-in one takes
    /// the executable as its `path`, one that git has no driver for gets a `cmd`.
    #[test]
    fn a_chosen_tool_keeps_its_name_and_a_built_in_one_only_takes_a_path() {
        let [name, detail] = tool_browse_edits(
            SettingTool::Mergetool,
            "git:merge.tool",
            "meld",
            "/x/my-meld-wrapper.sh",
        );
        assert_eq!(name.value, "meld");
        assert_eq!(
            (detail.key.as_str(), detail.value.as_str()),
            ("git:mergetool.path", "/x/my-meld-wrapper.sh")
        );
        let [name, detail] = tool_browse_edits(SettingTool::Difftool, "git:diff.tool", "my-own", "/x/d");
        assert_eq!(name.value, "my-own");
        assert_eq!(detail.key, "git:difftool.cmd");
    }

    /// Spec (`isReadOnly`): nothing is editable while the merged view or the system file is shown.
    #[test]
    fn read_only_sources_offer_nothing_to_edit() {
        let page = settings_pages()
            .iter()
            .find(|p| p.id == "gitconfig")
            .expect("page");
        let name = def("gitconfig", "user.name");
        let mut draft = GitDraft::default();
        for (scope, editable) in [
            (GitScope::Effective, false),
            (GitScope::Local, true),
            (GitScope::Global, true),
            (GitScope::System, false),
        ] {
            let values = GitValues {
                draft: &mut draft,
                entries: &[],
                scope,
            };
            assert_eq!(values.enabled(page, name), editable, "{scope:?}");
        }
    }

    /// Spec (`gitDraft` is an object keyed by registry key): an edit of a key that already has one replaces it where it stands, so the
    /// order of the writes is the order the keys were first edited.
    #[test]
    fn an_edit_replaces_the_earlier_one_in_place() {
        let mut draft = GitDraft::default();
        draft.set("git:user.name", "user.name", "a".into(), GitScope::Local);
        draft.set("git:user.email", "user.email", "b".into(), GitScope::Local);
        draft.set("git:user.name", "user.name", "c".into(), GitScope::Local);
        let batches = draft.batches();
        assert_eq!(batches.len(), 1);
        let values: Vec<_> = batches[0]
            .changes
            .iter()
            .map(|c| (c.git_key.as_str(), c.value.as_str()))
            .collect();
        assert_eq!(values, [("user.name", "c"), ("user.email", "b")]);
        // The same key edited in another source moves the edit there.
        draft.set("git:user.name", "user.name", "d".into(), GitScope::Global);
        assert_eq!(draft.pending("git:user.name", GitScope::Local), None);
        assert_eq!(draft.pending("git:user.name", GitScope::Global), Some("d"));
    }

    /// Spec (`save`: `for ... of Object.entries(gitDraft)`, `continue` for system and effective): the edits go out in order, each run of one
    /// source as one batch; the merged view and the system file are skipped.
    #[test]
    fn batches_keep_the_order_and_skip_read_only_sources() {
        let mut draft = GitDraft::default();
        draft.set("git:a.a", "a.a", "1".into(), GitScope::Local);
        draft.set("git:b.b", "b.b", "2".into(), GitScope::Global);
        draft.set("git:c.c", "c.c", "3".into(), GitScope::System);
        draft.set("git:d.d", "d.d", "4".into(), GitScope::Local);
        draft.set("git:e.e", "e.e", "5".into(), GitScope::Local);
        let shape: Vec<_> = draft
            .batches()
            .iter()
            .map(|b| {
                (
                    b.scope,
                    b.changes.iter().map(|c| c.git_key.clone()).collect::<Vec<_>>(),
                )
            })
            .collect();
        assert_eq!(
            shape,
            [
                (GitScope::Local, vec!["a.a".to_owned()]),
                (GitScope::Global, vec!["b.b".to_owned()]),
                (GitScope::Local, vec!["d.d".to_owned(), "e.e".to_owned()]),
            ]
        );
        draft.clear();
        assert!(draft.is_empty());
        assert!(draft.batches().is_empty());
    }

    /// The parameters of a batch: git keys with the registry key as their label, an empty value for a key to remove, the folder for the
    /// local source.
    #[test]
    fn a_batch_asks_the_core_for_its_keys_values_and_labels() {
        let mut draft = GitDraft::default();
        draft.set("git:user.name", "user.name", "Dev".into(), GitScope::Local);
        draft.set("git:user.email", "user.email", String::new(), GitScope::Local);
        let params = draft.batches()[0].params(Some("/repo"));
        assert_eq!(
            params,
            json!({
                "scope": "local",
                "repoPath": "/repo",
                "changes": [
                    { "key": "user.name", "value": "Dev", "label": "git:user.name" },
                    { "key": "user.email", "value": "", "label": "git:user.email" },
                ],
            })
        );
        assert!(draft.batches()[0].params(None).get("repoPath").is_none());
    }
}
