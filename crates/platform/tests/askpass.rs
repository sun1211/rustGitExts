//! P2-10 askpass bridge. `$SRC` has no unit file for it (its behaviour is covered by the 2 end-to-end `credential fill`
//! tests in node-git-runner.test.ts, ported here as the `real_git_*` tests) so the contract tests are written from the
//! spec: per-operation token, prompt round trip, cancel.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gx_platform::{
    run_askpass_client, start_askpass_session, start_askpass_session_with_timeout, AskpassSession, OnPrompt,
    ENV_PORT, ENV_TOKEN,
};
#[cfg(unix)]
use tempfile::tempdir;

fn env_of(session: &AskpassSession, name: &str) -> String {
    session
        .env()
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.clone())
        .unwrap()
}

fn start(on_prompt: OnPrompt) -> AskpassSession {
    start_askpass_session(Path::new("/usr/bin/gitext"), on_prompt).unwrap()
}

fn client(session: &AskpassSession, token: &str, prompt: &str) -> Option<String> {
    run_askpass_client(&session.port().to_string(), token, prompt)
}

#[test]
fn askpass_round_trips_a_prompt_and_its_answer() {
    let seen: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    let session = start(Arc::new(move |prompt| {
        sink.lock().unwrap().push(prompt.to_owned());
        Some("alice".to_owned())
    }));
    let token = env_of(&session, ENV_TOKEN);
    assert_eq!(
        client(&session, &token, "Username for 'https://github.com': "),
        Some("alice".to_owned())
    );
    assert_eq!(
        *seen.lock().unwrap(),
        vec!["Username for 'https://github.com': ".to_owned()]
    );
}

#[test]
fn askpass_answers_a_second_prompt_on_a_new_connection() {
    let session = start(Arc::new(|prompt| {
        Some(
            if prompt.contains("Username") {
                "alice"
            } else {
                "s3cret"
            }
            .to_owned(),
        )
    }));
    let token = env_of(&session, ENV_TOKEN);
    assert_eq!(
        client(&session, &token, "Username for 'x': "),
        Some("alice".to_owned())
    );
    assert_eq!(
        client(&session, &token, "Password for 'x': "),
        Some("s3cret".to_owned())
    );
}

#[test]
fn askpass_refuses_a_wrong_token_without_asking_the_user() {
    let asked = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&asked);
    let session = start(Arc::new(move |_| {
        counter.fetch_add(1, Ordering::SeqCst);
        Some("leak".to_owned())
    }));
    assert_eq!(client(&session, "not-the-token", "Password: "), None);
    assert_eq!(client(&session, "", "Password: "), None);
    // A token that is only a prefix of the real one.
    let token = env_of(&session, ENV_TOKEN);
    assert_eq!(client(&session, &token[..token.len() - 1], "Password: "), None);
    assert_eq!(
        asked.load(Ordering::SeqCst),
        0,
        "a refused connection must never reach the prompt callback"
    );
}

#[test]
fn askpass_gives_no_answer_when_the_user_cancels() {
    let session = start(Arc::new(|_| None));
    let token = env_of(&session, ENV_TOKEN);
    assert_eq!(client(&session, &token, "Password: "), None);
}

#[test]
fn askpass_tokens_differ_per_session_and_are_long() {
    let a = start(Arc::new(|_| None));
    let b = start(Arc::new(|_| None));
    let (ta, tb) = (env_of(&a, ENV_TOKEN), env_of(&b, ENV_TOKEN));
    assert_ne!(ta, tb);
    assert!(ta.len() >= 64 && ta.chars().all(|c| c.is_ascii_hexdigit()));
    // A token of one session does not open another session (same length, so only the byte comparison can refuse it).
    drop(b);
    let b = start(Arc::new(|_| Some("leak".to_owned())));
    assert_eq!(ta.len(), env_of(&b, ENV_TOKEN).len());
    assert_eq!(client(&b, &ta, "Password: "), None);
}

#[test]
fn askpass_environment_points_git_and_ssh_at_the_executable() {
    let session = start(Arc::new(|_| None));
    assert_eq!(env_of(&session, "GIT_ASKPASS"), "/usr/bin/gitext");
    assert_eq!(env_of(&session, "SSH_ASKPASS"), "/usr/bin/gitext");
    assert_eq!(env_of(&session, "SSH_ASKPASS_REQUIRE"), "force");
    assert_eq!(env_of(&session, ENV_PORT), session.port().to_string());
}

#[test]
fn askpass_keeps_the_answer_exactly_as_typed() {
    for answer in ["", "  spaced  ", "pä55 wörd 日本 😀", "a\nb"] {
        let expected = answer.to_owned();
        let session = start(Arc::new(move |_| Some(answer.to_owned())));
        let token = env_of(&session, ENV_TOKEN);
        assert_eq!(
            client(&session, &token, "Password: "),
            Some(expected),
            "answer {answer:?}"
        );
    }
}

#[test]
fn askpass_folds_a_newline_in_the_prompt_into_a_space() {
    let seen: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    let session = start(Arc::new(move |prompt| {
        sink.lock().unwrap().push(prompt.to_owned());
        Some("x".to_owned())
    }));
    let token = env_of(&session, ENV_TOKEN);
    assert!(client(&session, &token, "line one\nline two").is_some());
    assert_eq!(*seen.lock().unwrap(), vec!["line one line two".to_owned()]);
}

#[test]
fn askpass_refuses_an_oversized_line() {
    let asked = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&asked);
    let session = start(Arc::new(move |_| {
        counter.fetch_add(1, Ordering::SeqCst);
        Some("x".to_owned())
    }));
    let token = env_of(&session, ENV_TOKEN);
    let huge = "p".repeat(20_000);
    assert_eq!(client(&session, &token, &huge), None);
    assert_eq!(asked.load(Ordering::SeqCst), 0);
}

#[test]
fn askpass_a_line_of_exactly_the_limit_is_refused_and_one_byte_less_is_accepted() {
    let session = start(Arc::new(|_| Some("ok".to_owned())));
    let token = env_of(&session, ENV_TOKEN);
    // The limit is 8192 bytes per line including the newline.
    assert_eq!(client(&session, &token, &"p".repeat(8191)), Some("ok".to_owned()));
    assert_eq!(client(&session, &token, &"p".repeat(8192)), None);
}

#[test]
fn askpass_drops_a_client_that_stalls_longer_than_the_read_timeout() {
    let session = start_askpass_session_with_timeout(
        Path::new("/x"),
        Arc::new(|_| Some("ok".to_owned())),
        Duration::from_millis(200),
    )
    .unwrap();
    let token = env_of(&session, ENV_TOKEN);
    let mut stalled = TcpStream::connect(("127.0.0.1", session.port())).unwrap();
    // Half a request: the token but no prompt line.
    stalled.write_all(format!("{token}\n").as_bytes()).unwrap();
    stalled.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    let started = Instant::now();
    let mut buffer = [0u8; 8];
    // The server closes its side after its own timeout: read ends with 0 bytes, long before OUR 3 s limit.
    assert_eq!(stalled.read(&mut buffer).unwrap(), 0);
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "took {:?}",
        started.elapsed()
    );
}

#[test]
fn askpass_a_stalled_client_does_not_block_another() {
    let session = start(Arc::new(|_| Some("ok".to_owned())));
    let token = env_of(&session, ENV_TOKEN);
    // Connects and says nothing.
    let _stalled = TcpStream::connect(("127.0.0.1", session.port())).unwrap();
    assert_eq!(client(&session, &token, "Password: "), Some("ok".to_owned()));
}

#[test]
fn askpass_a_slow_user_does_not_block_another_prompt() {
    let session = start(Arc::new(|prompt| {
        if prompt.contains("slow") {
            std::thread::sleep(Duration::from_millis(600));
        }
        Some(prompt.to_owned())
    }));
    let token = env_of(&session, ENV_TOKEN);
    let port = session.port().to_string();
    let slow = {
        let (port, token) = (port.clone(), token.clone());
        std::thread::spawn(move || run_askpass_client(&port, &token, "slow"))
    };
    std::thread::sleep(Duration::from_millis(100));
    let started = Instant::now();
    assert_eq!(client(&session, &token, "fast"), Some("fast".to_owned()));
    assert!(
        started.elapsed() < Duration::from_millis(400),
        "second prompt waited for the first"
    );
    assert_eq!(slow.join().unwrap(), Some("slow".to_owned()));
}

#[test]
fn askpass_close_stops_the_server_and_is_idempotent() {
    let mut session = start(Arc::new(|_| Some("x".to_owned())));
    let port = session.port();
    let token = env_of(&session, ENV_TOKEN);
    session.close();
    session.close();
    assert_eq!(run_askpass_client(&port.to_string(), &token, "Password: "), None);
}

#[test]
fn askpass_client_without_a_listening_server_fails() {
    // Port 1 is never an askpass server; a malformed port is no session at all.
    assert_eq!(run_askpass_client("1", "t", "p"), None);
    assert_eq!(run_askpass_client("not-a-port", "t", "p"), None);
    assert_eq!(run_askpass_client("", "t", "p"), None);
}

#[test]
fn askpass_raw_client_that_sends_only_a_token_gets_nothing() {
    let session = start(Arc::new(|_| Some("x".to_owned())));
    let token = env_of(&session, ENV_TOKEN);
    let mut stream = TcpStream::connect(("127.0.0.1", session.port())).unwrap();
    stream.write_all(format!("{token}\n").as_bytes()).unwrap();
    stream.shutdown(std::net::Shutdown::Write).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    assert!(answer.is_empty());
}

// ---- end to end with the real git (ported from node-git-runner.test.ts) ----

/// A stand-in for the `gitext` executable in askpass mode: speaks the wire format with bash's `/dev/tcp`.
#[cfg(unix)]
fn write_helper(dir: &Path) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join("askpass-helper.sh");
    let script = "#!/bin/bash\n\
        exec 3<>\"/dev/tcp/127.0.0.1/${GITEXT_ASKPASS_PORT}\" || exit 1\n\
        printf '%s\\n%s\\n' \"$GITEXT_ASKPASS_TOKEN\" \"$1\" >&3\n\
        IFS= read -r answer <&3 || exit 1\n\
        printf '%s' \"$answer\"\n";
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[cfg(unix)]
fn credential_fill(session: &AskpassSession, home: &Path) -> std::process::Output {
    use std::process::{Command, Stdio};
    let mut command = Command::new("git");
    command
        .args(["credential", "fill"])
        .current_dir(home)
        .env_clear()
        .env("PATH", std::env::var("PATH").unwrap())
        .env("HOME", home)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (key, value) in session.env() {
        command.env(key, value);
    }
    let mut child = command.spawn().unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"url=https://example.com/repo.git\n\n")
        .unwrap();
    child.wait_with_output().unwrap()
}

#[cfg(unix)]
#[test]
fn askpass_real_git_credential_fill_gets_the_answers_through_askpass() {
    let dir = tempdir().unwrap();
    let helper = write_helper(dir.path());
    let prompts: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&prompts);
    let session = start_askpass_session(
        &helper,
        Arc::new(move |prompt| {
            sink.lock().unwrap().push(prompt.to_owned());
            Some(
                if prompt.to_lowercase().contains("username") {
                    "alice"
                } else {
                    "s3cret"
                }
                .to_owned(),
            )
        }),
    )
    .unwrap();
    let out = credential_fill(&session, dir.path());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(stdout.contains("username=alice"), "{stdout}");
    assert!(stdout.contains("password=s3cret"), "{stdout}");
    assert!(!prompts.lock().unwrap().is_empty());
}

#[cfg(unix)]
#[test]
fn askpass_real_git_reports_an_ordinary_failure_when_the_user_cancels() {
    let dir = tempdir().unwrap();
    let helper = write_helper(dir.path());
    let session = start_askpass_session(&helper, Arc::new(|_| None)).unwrap();
    let out = credential_fill(&session, dir.path());
    // The declined helper exits non-zero, so `credential fill` fails loudly instead of returning an empty credential.
    assert!(!out.status.success());
    assert!(!String::from_utf8_lossy(&out.stdout).contains("password="));
}
