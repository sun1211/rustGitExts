//! L1 library scripts-model: script definitions, trigger events, `{token}` substitution and the execution plan
//! (architect §4.3 `features/scripts`, Appendix D). Ported: $SRC packages/core/src/features/scripts/*.
//! Pure: nothing here starts a process; the kernel runs the [`ScriptExecutionPlan`] through the platform launcher.

mod events;
mod execution;
mod schema;
mod tokens;

pub use events::{is_cancellable_script_event, ScriptEvent};
pub use execution::{build_script_execution_plan, split_script_arguments, ScriptExecutionPlan};
pub use schema::{encode_script_definitions, parse_script_definitions, ScriptDefinition, ScriptsFile};
pub use tokens::{answer_with_default, substitute_script_tokens, ScriptContext, ScriptRevisionContext};
