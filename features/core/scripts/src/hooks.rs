//! Scripts bound to an operation (P7-10c): which `Before*` and `After*` events a command has, and the ready-to-run hooks the
//! `operations` job takes. The events per command are those of the Windows original (`FormCommit`, `FormPull`, `FormPush`,
//! `FormCheckoutBranch`, `FormMergeBranch`, ...); the Electron app never ran them (owner decision 2026-12-24: the plan).
//!
//! Not built: revision tokens (`{sHash}`, `{cBranch}`, ...) in event scripts; only `{WorkingDir}` and the repository's name are
//! filled. An After script would need the commit made by the operation, which is not known when the hooks are built.

use gx_git_commands::operation::{Hook, Hooks};
use gx_scripts_model::{
    answer_with_default, build_script_execution_plan, ScriptContext, ScriptDefinition, ScriptEvent,
};
use serde_json::Value;

/// The events before and after `command` with these params; `None` when no script can be bound to it. A caller that does not
/// stand for a person's action (the window's Refresh) passes `"scripts": false`.
pub fn events_of(command: &str, params: &Value) -> Option<(Vec<ScriptEvent>, Vec<ScriptEvent>)> {
    use ScriptEvent::*;
    if params.get("scripts") == Some(&Value::Bool(false)) {
        return None;
    }
    let (before, after) = match command {
        "commit.create" | "commit.fixup" => (vec![BeforeCommit], vec![AfterCommit]),
        "remote.fetch" => (vec![BeforeFetch], vec![AfterFetch]),
        // A pull that only fetches has the fetch events; one that merges or rebases has both, the pull's around the fetch's.
        "remote.pull" if params.get("strategy").and_then(Value::as_str) == Some("fetchOnly") => {
            (vec![BeforeFetch], vec![AfterFetch])
        }
        "remote.pull" => (vec![BeforePull, BeforeFetch], vec![AfterFetch, AfterPull]),
        "remote.push"
        | "remote.pushAll"
        | "remote.pushRefs"
        | "remote.pushTags"
        | "remote.deleteBranches" => (vec![BeforePush], vec![AfterPush]),
        "branches.checkoutBranch" | "branches.checkoutRevision" => {
            (vec![BeforeCheckout], vec![AfterCheckout])
        }
        "history.merge" => (vec![BeforeMerge], vec![AfterMerge]),
        _ => return None,
    };
    Some((before, after))
}

/// One script as a hook. A `before` script that is waited for may stop the operation.
fn hook(script: &ScriptDefinition, context: &ScriptContext, before: bool) -> Hook {
    let plan = build_script_execution_plan(script, context, &mut answer_with_default);
    Hook {
        command: plan.command,
        args: plan.args,
        cwd: Some(plan.cwd),
        cancels: before && !script.run_in_background,
        name: script.name.clone(),
        ask: script.ask_confirmation,
        background: script.run_in_background,
    }
}

/// The hooks of the enabled scripts bound to `command`, in event order then list order; `None` when there are none.
pub fn hooks_for(
    scripts: &[ScriptDefinition],
    command: &str,
    params: &Value,
    context: &ScriptContext,
) -> Option<Hooks> {
    let (before, after) = events_of(command, params)?;
    let bound = |events: &[ScriptEvent], is_before: bool| -> Vec<Hook> {
        events
            .iter()
            .flat_map(|event| {
                scripts
                    .iter()
                    .filter(|s| s.enabled && s.event == Some(*event))
                    .map(|s| hook(s, context, is_before))
            })
            .collect()
    };
    let hooks = Hooks {
        before: bound(&before, true),
        after: bound(&after, false),
    };
    (hooks != Hooks::default()).then_some(hooks)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn script(name: &str, event: ScriptEvent, enabled: bool, background: bool) -> ScriptDefinition {
        ScriptDefinition {
            id: name.into(),
            name: name.into(),
            command: "run".into(),
            arguments: "{WorkingDir}/x".into(),
            event: Some(event),
            enabled,
            ask_confirmation: false,
            run_in_background: background,
            extra: Default::default(),
        }
    }

    // Spec (Windows original): each operation has its own pair; a merging pull has the pull's and the fetch's.
    #[test]
    fn every_operation_has_the_events_of_the_original() {
        use ScriptEvent::*;
        let none = json!({});
        assert_eq!(
            events_of("commit.create", &none),
            Some((vec![BeforeCommit], vec![AfterCommit]))
        );
        assert_eq!(
            events_of("remote.fetch", &none),
            Some((vec![BeforeFetch], vec![AfterFetch]))
        );
        assert_eq!(
            events_of("remote.pull", &json!({ "strategy": "merge" })),
            Some((vec![BeforePull, BeforeFetch], vec![AfterFetch, AfterPull]))
        );
        assert_eq!(
            events_of("remote.pull", &json!({ "strategy": "fetchOnly" })),
            Some((vec![BeforeFetch], vec![AfterFetch]))
        );
        assert_eq!(
            events_of("remote.pushTags", &none),
            Some((vec![BeforePush], vec![AfterPush]))
        );
        assert_eq!(
            events_of("branches.checkoutRevision", &none),
            Some((vec![BeforeCheckout], vec![AfterCheckout]))
        );
        assert_eq!(
            events_of("history.merge", &none),
            Some((vec![BeforeMerge], vec![AfterMerge]))
        );
        assert_eq!(events_of("history.rebase", &none), None);
        assert_eq!(events_of("remote.fetch", &json!({ "scripts": false })), None);
    }

    // Spec: only enabled scripts of the events; only a waited-for before script may stop; tokens are filled.
    #[test]
    fn hooks_are_the_enabled_scripts_of_the_commands_events() {
        use ScriptEvent::*;
        let scripts = [
            script("off", BeforeCommit, false, false),
            script("first", BeforeCommit, true, false),
            script("back", BeforeCommit, true, true),
            script("push", BeforePush, true, false),
            script("after", AfterCommit, true, false),
        ];
        let context = ScriptContext {
            working_dir: "/repo".into(),
            ..ScriptContext::default()
        };
        let hooks = hooks_for(&scripts, "commit.create", &json!({}), &context).unwrap_or_default();
        let before: Vec<(&str, bool, bool)> = hooks
            .before
            .iter()
            .map(|h| (h.name.as_str(), h.cancels, h.background))
            .collect();
        assert_eq!(before, [("first", true, false), ("back", false, true)]);
        assert_eq!(hooks.after.len(), 1);
        assert!(!hooks.after[0].cancels);
        assert_eq!(hooks.before[0].args, ["/repo/x"]);
        assert_eq!(hooks.before[0].cwd.as_deref(), Some("/repo"));
        assert_eq!(hooks_for(&scripts, "remote.fetch", &json!({}), &context), None);
    }
}
