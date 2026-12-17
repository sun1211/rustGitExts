//! Interactive-rebase todo list: turns the arranged rows into the todo text git expects.

use serde::{Deserialize, Serialize};

/// One row's action. `reword` is never written as git's own `reword` (it opens an editor a GUI cannot answer).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RebaseAction {
    Pick,
    Reword,
    Edit,
    Squash,
    Fixup,
    Drop,
}

impl RebaseAction {
    /// The word git writes for the action.
    pub fn word(self) -> &'static str {
        match self {
            RebaseAction::Pick => "pick",
            RebaseAction::Reword => "reword",
            RebaseAction::Edit => "edit",
            RebaseAction::Squash => "squash",
            RebaseAction::Fixup => "fixup",
            RebaseAction::Drop => "drop",
        }
    }
}

/// One row of the todo list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RebaseTodoEntry {
    pub action: RebaseAction,
    pub object_id: String,
    pub subject: String,
    /// For `reword`: the replacement message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// A subject cannot contain a newline in the todo file; every run of CR/LF becomes one space.
fn single_line(subject: &str) -> String {
    let mut result = String::with_capacity(subject.len());
    let mut in_break = false;
    for c in subject.chars() {
        // 1. A CR or LF starts (or continues) a run that collapses to a single space
        if c == '\r' || c == '\n' {
            if !in_break {
                result.push(' ');
            }
            in_break = true;
        } else {
            // 2. Any other character is copied and ends the run
            result.push(c);
            in_break = false;
        }
    }
    result
}

/// Builds the todo text. `reword` becomes `pick` plus an `exec git commit --amend -F <file>` line, because git's own
/// `reword` opens an editor; `message_file_for(index)` supplies that file's path (the caller writes the message there).
pub fn build_rebase_todo(entries: &[RebaseTodoEntry], message_file_for: impl Fn(usize) -> String) -> String {
    let mut lines: Vec<String> = Vec::with_capacity(entries.len());
    for (index, entry) in entries.iter().enumerate() {
        match entry.action {
            // 1. `reword`: a plain pick, then amend with the message file the caller prepared
            RebaseAction::Reword => {
                lines.push(format!(
                    "pick {} {}",
                    entry.object_id,
                    single_line(&entry.subject)
                ));
                // 1a. The path is single-quoted for git's shell: `\` -> `/` (Windows), `'` -> `'\''`
                let file = message_file_for(index).replace('\\', "/").replace('\'', "'\\''");
                lines.push(format!("exec git commit --amend -F '{file}'"));
            }
            // 2. Every other action (drop included) is `<word> <id> <subject>`
            other => lines.push(format!(
                "{} {} {}",
                other.word(),
                entry.object_id,
                single_line(&entry.subject)
            )),
        }
    }
    // 3. Git wants a trailing newline
    format!("{}\n", lines.join("\n"))
}

/// The first kept entry cannot be `squash`/`fixup` (nothing to fold into). Returns the problem, or `None` when valid.
pub fn validate_rebase_todo(entries: &[RebaseTodoEntry]) -> Option<String> {
    // 1. The first entry that is not dropped decides
    let Some(first) = entries.iter().find(|entry| entry.action != RebaseAction::Drop) else {
        return Some("Every commit is dropped; there is nothing to rebase.".to_owned());
    };
    // 2. Folding the very first kept commit into nothing is rejected by git
    if matches!(first.action, RebaseAction::Squash | RebaseAction::Fixup) {
        return Some(format!(
            "The first commit cannot be \"{}\": there is no earlier commit to combine it with.",
            first.action.word()
        ));
    }
    None
}
