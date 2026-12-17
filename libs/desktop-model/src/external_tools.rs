//! External tools (mergetool, difftool): the `-c` overrides that make git honour the generic `mergetool.path` /
//! `difftool.cmd` keys the Config settings page edits, and the helpers behind its Browse button. Pure: the caller
//! supplies the config lookup.

use crate::text::{is_js_space, js_trim};

/// Which tool a setting is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExternalToolKind {
    Editor,
    Mergetool,
    Difftool,
}

/// The tools a custom command can be built for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CustomToolKind {
    Mergetool,
    Difftool,
}

impl CustomToolKind {
    /// The git config section name (`mergetool` / `difftool`).
    fn section(self) -> &'static str {
        match self {
            CustomToolKind::Mergetool => "mergetool",
            CustomToolKind::Difftool => "difftool",
        }
    }
}

/// The selected tool and the overrides to pass to git.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalToolConfig {
    /// `merge.tool` / `diff.tool`.
    pub tool: Option<String>,
    /// Generic `mergetool.path`/`.cmd` values git itself would ignore, as `-c` values.
    pub overrides: Vec<String>,
}

/// Tool names git ships a driver for (`git mergetool --tool-help`); anything else needs a custom `cmd`.
const GIT_BUILTIN_TOOLS: [&str; 35] = [
    "vimdiff",
    "vimdiff1",
    "vimdiff2",
    "vimdiff3",
    "nvimdiff",
    "nvimdiff1",
    "nvimdiff2",
    "nvimdiff3",
    "gvimdiff",
    "gvimdiff1",
    "gvimdiff2",
    "gvimdiff3",
    "vscode",
    "bc",
    "bc3",
    "bc4",
    "emerge",
    "winmerge",
    "araxis",
    "opendiff",
    "kdiff3",
    "meld",
    "p4merge",
    "xxdiff",
    "tkdiff",
    "diffuse",
    "diffmerge",
    "ecmerge",
    "examdiff",
    "guiffy",
    "kompare",
    "tortoisemerge",
    "smerge",
    "codecompare",
    "deltawalker",
];

/// Whether git has a built-in driver for `tool`.
pub fn is_builtin_tool(tool: &str) -> bool {
    GIT_BUILTIN_TOOLS.contains(&tool)
}

/// A tool name for an arbitrary executable: its file name without extension (`/x/My Diff.exe` -> `My-Diff`).
pub fn tool_name_from_path(executable: &str) -> String {
    // 1. The file name is what follows the last "/" or "\" (the whole text when there is none)
    let file_name = executable.rsplit(['/', '\\']).next().unwrap_or(executable);
    // 2. Strip ONE known extension, ASCII case-insensitively (JS `/i` without the `u` flag)
    let without_extension = ["exe", "cmd", "bat", "app", "sh"]
        .iter()
        .find_map(|extension| {
            let cut = file_name.len().checked_sub(extension.len() + 1)?;
            let tail = file_name.get(cut..)?;
            (tail.starts_with('.') && tail[1..].eq_ignore_ascii_case(extension)).then(|| &file_name[..cut])
        })
        .unwrap_or(file_name);
    // 3. Every run of white space becomes a single "-"
    let mut out = String::with_capacity(without_extension.len());
    let mut in_run = false;
    for c in without_extension.chars() {
        if is_js_space(c) {
            if !in_run {
                out.push('-');
            }
            in_run = true;
        } else {
            out.push(c);
            in_run = false;
        }
    }
    out
}

/// The custom `cmd` that runs `executable` as `kind` (git substitutes $BASE/$LOCAL/$REMOTE/$MERGED).
pub fn default_tool_command(kind: CustomToolKind, executable: &str) -> String {
    let args = match kind {
        CustomToolKind::Mergetool => "\"$LOCAL\" \"$REMOTE\" \"$BASE\" \"$MERGED\"",
        CustomToolKind::Difftool => "\"$LOCAL\" \"$REMOTE\"",
    };
    format!("\"{executable}\" {args}")
}

/// A config value trimmed, or `None` when absent or blank.
fn non_empty(value: Option<String>) -> Option<String> {
    let value = value?;
    let trimmed = js_trim(&value);
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

/// Reads the selected tool and the generic path/cmd git would ignore, as `-c` overrides.
pub fn read_tool_config(kind: CustomToolKind, lookup: &dyn Fn(&str) -> Option<String>) -> ExternalToolConfig {
    // 1. git's own fallback: with no `diff.tool`, `git difftool` uses `merge.tool`
    let primary = non_empty(lookup(match kind {
        CustomToolKind::Mergetool => "merge.tool",
        CustomToolKind::Difftool => "diff.tool",
    }));
    let tool = primary.or_else(|| {
        if kind == CustomToolKind::Difftool {
            non_empty(lookup("merge.tool"))
        } else {
            None
        }
    });
    let Some(tool) = tool else {
        return ExternalToolConfig {
            tool: None,
            overrides: Vec::new(),
        };
    };
    let section = kind.section();
    let mut overrides = Vec::new();
    // 2. git only reads `<kind>.<tool>.path|cmd`; the settings page edits the generic keys, so feed them in
    for field in ["path", "cmd"] {
        let specific = non_empty(lookup(&format!("{section}.{tool}.{field}")));
        let generic = non_empty(lookup(&format!("{section}.{field}")));
        if let (None, Some(generic)) = (specific, generic) {
            overrides.push(format!("{section}.{tool}.{field}={generic}"));
        }
    }
    ExternalToolConfig {
        tool: Some(tool),
        overrides,
    }
}

/// A config lookup over `git config --list` entries: the last entry for a key wins, like git.
pub fn create_config_lookup(entries: Vec<(String, String)>) -> impl Fn(&str) -> Option<String> {
    move |key| {
        entries
            .iter()
            .rev()
            .find(|(entry_key, _)| entry_key == key)
            .map(|(_, value)| value.clone())
    }
}
