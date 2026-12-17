//! Script token substitution (architect Appendix D). Ported: $SRC `features/scripts/tokens.ts`. Pure over a
//! [`ScriptContext`] the caller assembles from real git data: this module never touches a repository.
//!
//! Deviation from `$SRC` (which does `result.replace(fullMatch, replacement)` once per token): every token is replaced
//! exactly where it stands, in ONE pass, and the replacement text is never read again. `$SRC` mis-handled values that
//! contain `$&`, `$$`, `` $` `` or `$'` (JS replacement patterns: a commit subject `costs $$` lost a dollar), and a value
//! that contained another `{token}` made later tokens replace the wrong place. A token the table does not know stays as
//! typed (`{sconstructor}` was replaced by nothing in `$SRC`, through a JS prototype lookup).

/// The subset of a revision's fields a script token can reference (selected `s*` or checkout `c*`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScriptRevisionContext {
    pub hash: String,
    pub tag: Option<String>,
    pub branch: Option<String>,
    pub local_branch: Option<String>,
    pub remote_branch: Option<String>,
    pub remote_branch_name: Option<String>,
    pub remote: Option<String>,
    pub remote_url: Option<String>,
    pub remote_path_from_url: Option<String>,
    pub subject: String,
    pub message: String,
    pub author: String,
    pub committer: String,
    pub author_date: String,
    pub commit_date: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScriptContext {
    /// The revision selected in the history grid, if any (`{sHash}` ...).
    pub selected: Option<ScriptRevisionContext>,
    /// `{sHashes}`: every selected revision.
    pub selected_hashes: Vec<String>,
    /// The currently checked-out revision (`{cHash}` ...).
    pub current: Option<ScriptRevisionContext>,
    pub working_dir: String,
    pub repo_name: String,
    pub user_files: Vec<String>,
    pub plugin_name: Option<String>,
}

/// The answer used when nothing can prompt: the default value as written in the token. Pass it (as `&mut
/// answer_with_default`) where there is no UI.
pub fn answer_with_default(_label: &str, default: &str) -> String {
    default.to_string()
}

/// A revision field by its token suffix (`Hash`, `Tag`, ...), `None` for a suffix the table does not have.
fn revision_field<'a>(revision: Option<&'a ScriptRevisionContext>, suffix: &str) -> Option<&'a str> {
    let text = |value: &'a Option<String>| value.as_deref().unwrap_or("");
    Some(match (suffix, revision) {
        ("Hash", Some(r)) => r.hash.as_str(),
        ("Tag", Some(r)) => text(&r.tag),
        ("Branch", Some(r)) => text(&r.branch),
        ("LocalBranch", Some(r)) => text(&r.local_branch),
        ("RemoteBranch", Some(r)) => text(&r.remote_branch),
        ("RemoteBranchName", Some(r)) => text(&r.remote_branch_name),
        ("Subject", Some(r)) => r.subject.as_str(),
        ("Message", Some(r)) => r.message.as_str(),
        ("Author", Some(r)) => r.author.as_str(),
        ("Committer", Some(r)) => r.committer.as_str(),
        ("AuthorDate", Some(r)) => r.author_date.as_str(),
        ("CommitDate", Some(r)) => r.commit_date.as_str(),
        // A known suffix with no revision selected is empty text (not "undefined").
        (
            "Hash" | "Tag" | "Branch" | "LocalBranch" | "RemoteBranch" | "RemoteBranchName" | "Subject"
            | "Message" | "Author" | "Committer" | "AuthorDate" | "CommitDate",
            None,
        ) => "",
        _ => return None,
    })
}

/// Tokens whose names do not follow the `s`/`c` + suffix table.
fn resolve_special_token(token: &str, ctx: &ScriptContext) -> Option<String> {
    let remote = |r: &Option<ScriptRevisionContext>, pick: fn(&ScriptRevisionContext) -> &Option<String>| {
        r.as_ref().and_then(|rev| pick(rev).clone()).unwrap_or_default()
    };
    Some(match token {
        "sHash" => ctx.selected.as_ref().map(|r| r.hash.clone()).unwrap_or_default(),
        "sHashes" => ctx.selected_hashes.join(" "),
        "sRemote" => remote(&ctx.selected, |r| &r.remote),
        "sRemoteUrl" => remote(&ctx.selected, |r| &r.remote_url),
        "sRemotePathFromUrl" => remote(&ctx.selected, |r| &r.remote_path_from_url),
        "cHash" => ctx.current.as_ref().map(|r| r.hash.clone()).unwrap_or_default(),
        "cDefaultRemote" => remote(&ctx.current, |r| &r.remote),
        "cDefaultRemoteUrl" => remote(&ctx.current, |r| &r.remote_url),
        "cDefaultRemotePathFromUrl" => remote(&ctx.current, |r| &r.remote_path_from_url),
        "WorkingDir" => ctx.working_dir.clone(),
        "RepoName" => ctx.repo_name.clone(),
        "UserFiles" => ctx.user_files.join(" "),
        "plugin.name" => ctx.plugin_name.clone().unwrap_or_default(),
        _ => return None,
    })
}

fn resolve_plain_token(token: &str, ctx: &ScriptContext) -> Option<String> {
    if let Some(special) = resolve_special_token(token, ctx) {
        return Some(special);
    }
    // 1. `s<Suffix>` reads the selected revision, `c<Suffix>` the checked-out one.
    if let Some(suffix) = token.strip_prefix('s').filter(|s| !s.is_empty()) {
        if let Some(value) = revision_field(ctx.selected.as_ref(), suffix) {
            return Some(value.to_string());
        }
    }
    if let Some(suffix) = token.strip_prefix('c').filter(|s| !s.is_empty()) {
        if let Some(value) = revision_field(ctx.current.as_ref(), suffix) {
            return Some(value.to_string());
        }
    }
    None
}

/// `UserInput:<label>=<default>`: the label is up to the first `=`, the default is everything after it (newlines too).
fn parse_user_input(token: &str) -> Option<(&str, &str)> {
    token.strip_prefix("UserInput:")?.split_once('=')
}

/// Replaces every `{token}` in `template` with its value from `ctx` (architect Appendix D). An unrecognised token is
/// left as typed (a typo in a user's script should not silently vanish into nothing). `{UserInput:label=default}` asks
/// `prompt` (blocking: the caller runs this off the UI thread; `answer_with_default` answers with the default).
pub fn substitute_script_tokens(
    template: &str,
    ctx: &ScriptContext,
    prompt: &mut dyn FnMut(&str, &str) -> String,
) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    // 1. Find each `{` ... `}` with at least one character and no braces between them (`\{([^{}]+)\}`).
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let close = after
            .find(['{', '}'])
            .filter(|at| *at > 0 && after[*at..].starts_with('}'));
        let Some(close) = close else {
            // 2. Not a token: keep the brace and look again after it.
            out.push_str(&rest[..=open]);
            rest = after;
            continue;
        };
        let token = &after[..close];
        let replacement = match parse_user_input(token) {
            Some((label, default)) => Some(prompt(label, default)),
            None => resolve_plain_token(token, ctx),
        };
        out.push_str(&rest[..open]);
        match replacement {
            Some(value) => out.push_str(&value),
            None => {
                out.push('{');
                out.push_str(token);
                out.push('}');
            }
        }
        rest = &after[close + 1..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn revision(hash: &str) -> ScriptRevisionContext {
        ScriptRevisionContext {
            hash: hash.into(),
            subject: "s".into(),
            message: "m".into(),
            author: "a".into(),
            committer: "c".into(),
            author_date: "d".into(),
            commit_date: "d".into(),
            ..ScriptRevisionContext::default()
        }
    }

    fn base() -> ScriptContext {
        ScriptContext {
            working_dir: "/repo".into(),
            repo_name: "repo".into(),
            ..ScriptContext::default()
        }
    }

    fn sub(template: &str, ctx: &ScriptContext) -> String {
        substitute_script_tokens(template, ctx, &mut answer_with_default)
    }

    // Ported: $SRC test/features/scripts/tokens.test.ts
    #[test]
    fn scripts_tokens_substitute_selected_revision_tokens() {
        let selected = ScriptRevisionContext {
            hash: "abc123".into(),
            subject: "Fix bug".into(),
            message: "Fix bug\n\nDetails".into(),
            author: "Alice".into(),
            committer: "Alice".into(),
            author_date: "2024-01-01".into(),
            commit_date: "2024-01-01".into(),
            branch: Some("feature".into()),
            ..ScriptRevisionContext::default()
        };
        let ctx = ScriptContext {
            selected: Some(selected),
            ..base()
        };
        assert_eq!(
            sub("commit {sHash} on {sBranch}: {sSubject}", &ctx),
            "commit abc123 on feature: Fix bug"
        );
    }

    #[test]
    fn scripts_tokens_substitute_current_checkout_tokens() {
        let current = ScriptRevisionContext {
            branch: Some("main".into()),
            ..revision("def456")
        };
        let ctx = ScriptContext {
            current: Some(current),
            ..base()
        };
        assert_eq!(sub("{cBranch}@{cHash}", &ctx), "main@def456");
    }

    #[test]
    fn scripts_tokens_substitute_working_dir_repo_name_and_user_files() {
        let ctx = ScriptContext {
            user_files: vec!["a.txt".into(), "b.txt".into()],
            ..base()
        };
        assert_eq!(
            sub("{WorkingDir} {RepoName} {UserFiles}", &ctx),
            "/repo repo a.txt b.txt"
        );
    }

    #[test]
    fn scripts_tokens_prompt_for_user_input_and_use_the_answer() {
        let mut ask = |label: &str, default: &str| format!("{label}:{default}:answered");
        let out = substitute_script_tokens("tag {UserInput:Tag name=v1.0}", &base(), &mut ask);
        assert_eq!(out, "tag Tag name:v1.0:answered");
    }

    #[test]
    fn scripts_tokens_fall_back_to_the_default_value_without_a_prompt_handler() {
        assert_eq!(sub("{UserInput:Label=fallback}", &base()), "fallback");
    }

    #[test]
    fn scripts_tokens_leave_an_unrecognized_token_untouched() {
        assert_eq!(sub("run {notAToken}", &base()), "run {notAToken}");
    }

    #[test]
    fn scripts_tokens_replace_every_occurrence_of_a_repeated_token() {
        let ctx = ScriptContext {
            selected: Some(revision("abc")),
            ..base()
        };
        assert_eq!(sub("{sHash} and {sHash}", &ctx), "abc and abc");
    }

    #[test]
    fn scripts_tokens_empty_selected_or_current_fields_become_empty_strings() {
        assert_eq!(sub("[{sHash}][{cBranch}]", &base()), "[][]");
    }

    // Edge (P2-04): the three `$SRC` defects fixed by one-pass substitution, a unicode path, odd braces.
    #[test]
    fn scripts_tokens_edge_one_pass_unicode_and_odd_braces() {
        // 1. A value with JS replacement patterns is inserted literally.
        let costly = ScriptRevisionContext {
            subject: "costs $$ and $& and $1".into(),
            ..revision("h")
        };
        let ctx = ScriptContext {
            selected: Some(costly),
            ..base()
        };
        assert_eq!(sub("[{sSubject}]", &ctx), "[costs $$ and $& and $1]");
        // 2. A value that looks like a token is not substituted again, and does not shift later tokens.
        let tricky = ScriptRevisionContext {
            subject: "{sHash}".into(),
            ..revision("abc")
        };
        let ctx = ScriptContext {
            selected: Some(tricky),
            ..base()
        };
        assert_eq!(sub("{sSubject} {sHash}", &ctx), "{sHash} abc");
        // 3. An unknown token is kept even when its name collides with a JS object member.
        assert_eq!(
            sub("{sconstructor}{stoString}{s}{c}", &base()),
            "{sconstructor}{stoString}{s}{c}"
        );
        // Unicode working dir, unbalanced and empty braces.
        let ctx = ScriptContext {
            working_dir: "/Users/Zoë/проект 😀".into(),
            ..base()
        };
        assert_eq!(
            sub("{WorkingDir}/{ }{{WorkingDir}}{}} {", &ctx),
            "/Users/Zoë/проект 😀/{ }{/Users/Zoë/проект 😀}{}} {"
        );
        // A `UserInput` label may not hold `=`; the default may (and may span lines).
        assert_eq!(sub("{UserInput:a=b=c\nd}", &base()), "b=c\nd");
        assert_eq!(sub("{UserInput:noequals}", &base()), "{UserInput:noequals}");
    }
}
