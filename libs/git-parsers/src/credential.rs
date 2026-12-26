//! Parses `git credential fill`'s `key=value\n` stdout (the credential-helper protocol) and builds its stdin.
//! Ported: $SRC packages/core/src/git/parsers/credential.ts.

use crate::text::decode;

/// The credential git filled in. `Debug` never prints the password (RULES: no credentials in logs).
#[derive(Clone, Default, PartialEq, Eq)]
pub struct FilledCredential {
    pub protocol: Option<String>,
    pub host: Option<String>,
    pub path: Option<String>,
    pub username: Option<String>,
    pub password: Option<String>,
}

impl std::fmt::Debug for FilledCredential {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FilledCredential")
            .field("protocol", &self.protocol)
            .field("host", &self.host)
            .field("path", &self.path)
            .field("username", &self.username)
            .field("password", &self.password.as_ref().map(|_| "<redacted>"))
            .finish()
    }
}

/// Reads the known keys; unknown keys and lines without `=` are ignored, the last occurrence of a key wins.
pub fn parse_credential_output(bytes: &[u8]) -> FilledCredential {
    let text = decode(bytes);
    let mut result = FilledCredential::default();
    for line in text.split('\n') {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = Some(value.to_string());
        match key {
            "protocol" => result.protocol = value,
            "host" => result.host = value,
            "path" => result.path = value,
            "username" => result.username = value,
            "password" => result.password = value,
            _ => {}
        }
    }
    result
}

/// Builds the stdin block `git credential fill` expects: a `url=` line terminated by a blank line.
pub fn build_credential_input(url: &str) -> Vec<u8> {
    format!("url={url}\n\n").into_bytes()
}

/// Whether git's error text says the server refused who we are. Only then is a saved answer known to be wrong. Git says these in the
/// person's language for pushes and fetches; a translated message is not recognised, and the saved answer then stays.
pub fn is_authentication_failure(stderr: &str) -> bool {
    // 1. HTTP(S), then SSH (`Permission denied (publickey,password).`), which is never translated.
    stderr.contains("Authentication failed for")
        || stderr.contains("Permission denied (publickey")
        || stderr.contains("Permission denied, please try again")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn some(s: &str) -> Option<String> {
        Some(s.to_string())
    }

    // Ported: $SRC test/git/parsers/credential.test.ts
    #[test]
    fn parsers_b_credential_parses_key_value_lines() {
        let c =
            parse_credential_output(b"protocol=https\nhost=github.com\nusername=alice\npassword=hunter2\n");
        assert_eq!(
            c,
            FilledCredential {
                protocol: some("https"),
                host: some("github.com"),
                path: None,
                username: some("alice"),
                password: some("hunter2"),
            }
        );
    }

    #[test]
    fn parsers_b_credential_ignores_unknown_keys_and_malformed_lines() {
        let c = parse_credential_output(b"username=bob\nnot-a-line\nunknown=x\n");
        assert_eq!(
            c,
            FilledCredential {
                username: some("bob"),
                ..Default::default()
            }
        );
    }

    #[test]
    fn parsers_b_credential_empty_input_is_empty() {
        assert_eq!(parse_credential_output(b""), FilledCredential::default());
    }

    #[test]
    fn parsers_b_credential_input_is_a_url_line_and_a_blank_line() {
        assert_eq!(
            build_credential_input("https://github.com/x/y.git"),
            b"url=https://github.com/x/y.git\n\n".to_vec()
        );
    }

    // Edge (P1-08): the password never shows in Debug output; a value may contain `=`; last key wins.
    #[test]
    fn parsers_b_credential_edge_cases() {
        let c = parse_credential_output(b"password=s3cr=t\npassword=final\nusername=u\n");
        assert_eq!(c.password.as_deref(), Some("final"));
        let shown = format!("{:?}", parse_credential_output(b"password=hunter2\n"));
        assert!(
            !shown.contains("hunter2") && shown.contains("<redacted>"),
            "{shown}"
        );
        assert_eq!(
            parse_credential_output(b"password=a=b\n").password.as_deref(),
            Some("a=b")
        );
    }
}
