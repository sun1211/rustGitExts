//! Turns a [`ScriptDefinition`] and a [`ScriptContext`] into a ready-to-launch command (architect §4.3
//! `features/scripts`). Ported: $SRC `features/scripts/execution.ts`.

use crate::schema::ScriptDefinition;
use crate::tokens::{substitute_script_tokens, ScriptContext};

/// What to run: the program, its argv and the working directory. Never a shell line (convention §11).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptExecutionPlan {
    pub command: String,
    pub args: Vec<String>,
    pub cwd: String,
}

/// JS `\s`: tab, VT, FF, space, NBSP, U+FEFF, line terminators and the Unicode space separators (not U+0085).
fn is_js_space(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}'
}

/// Splits a token-substituted argument string into argv, honouring `"double quoted"` segments (a script author's
/// `-m "{sSubject}"` should not split on the substituted spaces). A quote with no closing quote is an ordinary
/// character; a quote in the middle of a word does not start a segment; empty segments are dropped.
pub fn split_script_arguments(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut args = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if is_js_space(c) {
            i += 1;
            continue;
        }
        // 1. A quote that has a closing quote later: everything between is one argument (the quotes are dropped).
        if c == '"' {
            if let Some(close) = chars[i + 1..].iter().position(|ch| *ch == '"') {
                let segment: String = chars[i + 1..i + 1 + close].iter().collect();
                if !segment.is_empty() {
                    args.push(segment);
                }
                i += close + 2;
                continue;
            }
        }
        // 2. Otherwise a run of non-space characters (quotes inside it included).
        let start = i;
        while i < chars.len() && !is_js_space(chars[i]) {
            i += 1;
        }
        args.push(chars[start..i].iter().collect());
    }
    args
}

/// Substitutes tokens in `script.command` / `script.arguments`, then splits the arguments into argv.
pub fn build_script_execution_plan(
    script: &ScriptDefinition,
    ctx: &ScriptContext,
    prompt: &mut dyn FnMut(&str, &str) -> String,
) -> ScriptExecutionPlan {
    let command = substitute_script_tokens(&script.command, ctx, &mut *prompt);
    let arguments = substitute_script_tokens(&script.arguments, ctx, &mut *prompt);
    ScriptExecutionPlan {
        command,
        args: split_script_arguments(&arguments),
        cwd: ctx.working_dir.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::{answer_with_default, ScriptRevisionContext};
    use serde_json::Map;

    fn script(command: &str, arguments: &str) -> ScriptDefinition {
        ScriptDefinition {
            id: "1".into(),
            name: "test".into(),
            command: command.into(),
            arguments: arguments.into(),
            event: None,
            enabled: true,
            ask_confirmation: true,
            run_in_background: false,
            extra: Map::new(),
        }
    }

    // Ported: $SRC test/features/scripts/execution.test.ts
    #[test]
    fn scripts_split_on_whitespace() {
        assert_eq!(split_script_arguments("a b c"), ["a", "b", "c"]);
    }

    #[test]
    fn scripts_split_keeps_a_double_quoted_segment_as_one_argument() {
        assert_eq!(
            split_script_arguments("commit -m \"fix the thing\""),
            ["commit", "-m", "fix the thing"]
        );
    }

    #[test]
    fn scripts_split_returns_an_empty_list_for_empty_or_blank_text() {
        assert!(split_script_arguments("").is_empty());
        assert!(split_script_arguments("   ").is_empty());
    }

    #[test]
    fn scripts_plan_substitutes_tokens_in_command_and_arguments_then_splits_argv() {
        let current = ScriptRevisionContext {
            hash: "abc".into(),
            branch: Some("main".into()),
            subject: "s".into(),
            message: "m".into(),
            author: "a".into(),
            committer: "c".into(),
            author_date: "d".into(),
            commit_date: "d".into(),
            ..ScriptRevisionContext::default()
        };
        let ctx = ScriptContext {
            working_dir: "/repo".into(),
            repo_name: "repo".into(),
            current: Some(current),
            ..ScriptContext::default()
        };
        let plan = build_script_execution_plan(
            &script("notify-send", "\"On branch {cBranch}\""),
            &ctx,
            &mut answer_with_default,
        );
        assert_eq!(plan.command, "notify-send");
        assert_eq!(plan.args, ["On branch main"]);
        assert_eq!(plan.cwd, "/repo");
    }

    // Edge (P2-04): unbalanced and mid-word quotes, empty quotes, unicode paths and spaces.
    #[test]
    fn scripts_split_edge_quotes_and_unicode() {
        assert_eq!(split_script_arguments("\"abc def"), ["\"abc", "def"]);
        assert_eq!(split_script_arguments("a\"b c\" d"), ["a\"b", "c\"", "d"]);
        assert_eq!(split_script_arguments("\"\" x \"\""), ["x"]);
        assert_eq!(split_script_arguments("\"a\"\"b\""), ["a", "b"]);
        assert_eq!(
            split_script_arguments("--path=\"/tmp/dir x\""),
            ["--path=\"/tmp/dir", "x\""]
        );
        assert_eq!(
            split_script_arguments("\"C:\\Users\\Zoë Ünï\\repo\" 😀\u{a0}end"),
            ["C:\\Users\\Zoë Ünï\\repo", "😀", "end"]
        );
    }
}
