//! What this process is for: git's askpass helper, or the app (optionally a smoke run).

use gx_desktop_model::cli_verbs::{parse_cli_args, CliInvocation};
use gx_platform::{ENV_PORT, ENV_TOKEN};

/// The process mode.
#[derive(Debug, PartialEq, Eq)]
pub enum Mode {
    /// Git ran us as `GIT_ASKPASS` / `SSH_ASKPASS`: ask the app and print the answer.
    Askpass {
        prompt: String,
        port: String,
        token: String,
    },
    /// The normal app.
    App {
        cli: CliInvocation,
        smoke_exit: bool,
        args: Vec<String>,
    },
}

/// Decides the mode from the arguments (without the executable) and an environment lookup.
pub fn decide_mode(args: &[String], env: &dyn Fn(&str) -> Option<String>) -> Mode {
    // 1. The askpass bridge is identified by its environment plus one prompt argument.
    if let (Some(port), Some(token), Some(prompt)) = (env(ENV_PORT), env(ENV_TOKEN), args.first()) {
        if !prompt.starts_with("--") {
            return Mode::Askpass {
                prompt: prompt.clone(),
                port,
                token,
            };
        }
    }
    // 2. Otherwise the app: `--smoke-exit` closes it after the first frame.
    let smoke_exit = args.iter().any(|a| a == "--smoke-exit");
    Mode::App {
        cli: parse_cli_args(args),
        smoke_exit,
        args: args.to_vec(),
    }
}
