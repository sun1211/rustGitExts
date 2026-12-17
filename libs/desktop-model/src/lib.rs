//! L1 library desktop-model: the pure rules the desktop shell needs and no UI toolkit may own: CLI verbs, external
//! merge/diff tool configuration, OS-integration text and links, update-flow rules, native dialog descriptions and
//! window chrome / window-state fitting.
//!
//! Ported from `$SRC` `packages/core/src/features/{cli-verbs,external-tools,os-integration,updates,native-dialogs,window-chrome}`.
//! Pure: no OS calls, no clock (callers pass `now`).

pub mod cli_verbs;
pub mod external_tools;
pub mod native_dialogs;
pub mod os_integration;
pub mod text;
pub mod updates;
pub mod window_chrome;
