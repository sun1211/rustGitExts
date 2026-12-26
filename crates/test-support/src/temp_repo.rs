//! `TempRepo`: a real repository in a temp folder with an isolated HOME and git config.
//! A recipe is plain text, one step per line: `git <args>`, `write <path> <json-text>`,
//! `commit <path> <json-text> <json-message>` (commands only, no binaries; RULES P0-07).

use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::TempDir;

/// One recipe step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecipeStep {
    /// Run `git <args>`.
    Git(Vec<String>),
    /// Write a file (creating parent folders).
    Write { path: String, content: String },
    /// Write a file, `git add .` and `git commit -m`.
    Commit {
        path: String,
        content: String,
        message: String,
    },
}

/// A recipe line that cannot be parsed.
#[derive(Debug, PartialEq, Eq)]
pub struct RecipeError(pub String);

impl std::fmt::Display for RecipeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "bad recipe line: {}", self.0)
    }
}

/// Splits a line into words; double quotes group words and `\"` / `\\` / `\n` escapes work inside them.
fn split_words(line: &str) -> Option<Vec<String>> {
    let mut words = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut has_word = false;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                in_quotes = !in_quotes;
                has_word = true;
            }
            '\\' if in_quotes => match chars.next()? {
                'n' => cur.push('\n'),
                other => cur.push(other),
            },
            c if c.is_whitespace() && !in_quotes => {
                if has_word {
                    words.push(std::mem::take(&mut cur));
                    has_word = false;
                }
            }
            c => {
                cur.push(c);
                has_word = true;
            }
        }
    }
    if in_quotes {
        return None;
    }
    if has_word {
        words.push(cur);
    }
    Some(words)
}

/// Parses recipe text; blank lines and `#` comments are skipped.
pub fn parse_recipe(text: &str) -> Result<Vec<RecipeStep>, RecipeError> {
    let mut steps = Vec::new();
    for line in text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        let bad = || RecipeError(line.to_string());
        let words = split_words(line).ok_or_else(bad)?;
        let step = match words.as_slice() {
            [cmd, args @ ..] if cmd == "git" && !args.is_empty() => RecipeStep::Git(args.to_vec()),
            [cmd, path, content] if cmd == "write" => RecipeStep::Write {
                path: path.clone(),
                content: content.clone(),
            },
            [cmd, path, content, message] if cmd == "commit" => RecipeStep::Commit {
                path: path.clone(),
                content: content.clone(),
                message: message.clone(),
            },
            _ => return Err(bad()),
        };
        steps.push(step);
    }
    Ok(steps)
}

/// A real repository in a temp folder; deleted on drop.
pub struct TempRepo {
    // Why: kept so the folder lives as long as the repo.
    _dir: TempDir,
    root: PathBuf,
    home: PathBuf,
}

impl TempRepo {
    /// `git init -b main` with a test identity and an isolated HOME and global config.
    pub fn new() -> std::io::Result<Self> {
        Self::in_folder("repo")
    }

    /// Like [`TempRepo::new`], with the working tree in a folder called `folder` (screens show the folder name).
    pub fn in_folder(folder: &str) -> std::io::Result<Self> {
        let dir = tempfile::Builder::new().prefix("gitext-test-").tempdir()?;
        let home = dir.path().join("home");
        let root = dir.path().join(folder);
        std::fs::create_dir_all(&home)?;
        std::fs::create_dir_all(&root)?;
        let repo = Self {
            _dir: dir,
            root,
            home,
        };
        // Why: the code under test runs git with this process's environment. Git for Windows' system config turns on
        //      `core.autocrlf` and a credential manager that opens a window, so tests must not read it.
        #[cfg(windows)]
        std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
        repo.git(&["init", "-q", "-b", "main"])?;
        repo.git(&["config", "user.email", "e2e@example.com"])?;
        repo.git(&["config", "user.name", "E2E Tester"])?;
        Ok(repo)
    }

    /// Builds a repository by running a recipe.
    pub fn from_recipe(text: &str) -> Result<Self, String> {
        let steps = parse_recipe(text).map_err(|e| e.to_string())?;
        let repo = Self::new().map_err(|e| e.to_string())?;
        for step in steps {
            match step {
                RecipeStep::Git(args) => {
                    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
                    repo.git(&refs).map_err(|e| e.to_string())?;
                }
                RecipeStep::Write { path, content } => {
                    repo.write(&path, &content).map_err(|e| e.to_string())?
                }
                RecipeStep::Commit {
                    path,
                    content,
                    message,
                } => {
                    repo.commit_file(&path, &content, &message)
                        .map_err(|e| e.to_string())?;
                }
            }
        }
        Ok(repo)
    }

    /// The working tree folder.
    pub fn path(&self) -> &Path {
        &self.root
    }

    /// The environment every git call of this repo uses: no global or system config, fixed identity dates.
    pub fn env(&self) -> Vec<(String, String)> {
        let home = self.home.to_string_lossy().into_owned();
        vec![
            ("HOME".into(), home.clone()),
            ("XDG_CONFIG_HOME".into(), home.clone()),
            ("GIT_CONFIG_GLOBAL".into(), format!("{home}/.gitconfig")),
            ("GIT_CONFIG_NOSYSTEM".into(), "1".into()),
            ("GIT_OPTIONAL_LOCKS".into(), "0".into()),
            ("GIT_TERMINAL_PROMPT".into(), "0".into()),
            ("LC_ALL".into(), "C".into()),
        ]
    }

    /// Runs `git <args>` in the repo and returns trimmed stdout; a non-zero exit is an error with stderr.
    pub fn git(&self, args: &[&str]) -> std::io::Result<String> {
        let out = Command::new("git")
            .args(args)
            .current_dir(&self.root)
            .envs(self.env())
            .output()?;
        if !out.status.success() {
            let msg = format!(
                "git {} failed: {}",
                args.join(" "),
                String::from_utf8_lossy(&out.stderr)
            );
            return Err(std::io::Error::other(msg));
        }
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    }

    /// Like [`Self::git`] with extra environment variables (fixed commit dates for pictures that show them).
    pub fn git_env(&self, args: &[&str], extra: &[(&str, &str)]) -> std::io::Result<String> {
        // 1. The same isolated environment as `git`, then the caller's variables on top.
        let out = Command::new("git")
            .args(args)
            .current_dir(&self.root)
            .envs(self.env())
            .envs(extra.iter().copied())
            .output()?;
        // 2. A non-zero exit is an error that carries git's own message.
        if !out.status.success() {
            let msg = format!(
                "git {} failed: {}",
                args.join(" "),
                String::from_utf8_lossy(&out.stderr)
            );
            return Err(std::io::Error::other(msg));
        }
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    }

    /// The repository of the Electron reference pictures (`docs/plan/05-rust-migration/parity/tools/
    /// capture-electron-native.mjs`): two branches with a no-ff merge, tags `v1.0` and annotated `v1.1`, a remote `origin`,
    /// one stash, and a modified tracked file plus an untracked file. Every commit is dated 2025-03-01 10:00:00 by
    /// `Demo Dev <dev@example.com>`. Returns the repository and the bare remote's folder (kept alive by the caller).
    pub fn demo() -> Result<(Self, tempfile::TempDir), String> {
        // The reference pictures were taken in a folder called `demo-repo`; the toolbar's repository pill shows it.
        let repo = Self::in_folder("demo-repo").map_err(|e| e.to_string())?;
        // The capture script configures the repository itself (`user.email` and `user.name`), which the grid reads to tint "authored" rows.
        repo.git(&["config", "user.email", "dev@example.com"])
            .map_err(|e| e.to_string())?;
        repo.git(&["config", "user.name", "Demo Dev"])
            .map_err(|e| e.to_string())?;
        // 1. The identity and dates of the reference repository.
        let dated: [(&str, &str); 5] = [
            ("GIT_AUTHOR_DATE", "2025-03-01T10:00:00"),
            ("GIT_COMMITTER_DATE", "2025-03-01T10:00:00"),
            ("GIT_AUTHOR_NAME", "Demo Dev"),
            ("GIT_COMMITTER_NAME", "Demo Dev"),
            ("GIT_AUTHOR_EMAIL", "dev@example.com"),
        ];
        let dated: Vec<(&str, &str)> = dated
            .into_iter()
            .chain([("GIT_COMMITTER_EMAIL", "dev@example.com")])
            .collect();
        let step = |args: &[&str]| repo.git_env(args, &dated).map(|_| ()).map_err(|e| e.to_string());
        let commit = |file: &str, content: &str, message: &str| -> Result<(), String> {
            repo.write(file, content).map_err(|e| e.to_string())?;
            step(&["add", "."])?;
            step(&["commit", "-q", "-m", message])
        };
        // 2. main: two commits and the v1.0 tag.
        commit("README.md", "# Demo\n", "Initial commit")?;
        commit("src/app.ts", "export const a = 1;\n", "Add app module")?;
        step(&["tag", "v1.0"])?;
        // 3. feature/login: two commits, the second with a body.
        step(&["checkout", "-q", "-b", "feature/login"])?;
        commit(
            "src/login.ts",
            "export const login = () => 1;\n",
            "Add login form",
        )?;
        commit(
            "src/login.ts",
            "export const login = () => 2;\nexport const logout = () => 0;\n",
            "Fix login redirect\n\nLong body line explaining the change.",
        )?;
        // 4. Back on main: one more commit, a no-ff merge and the annotated tag v1.1.
        step(&["checkout", "-q", "main"])?;
        commit("docs/guide.md", "guide\n", "Write the guide")?;
        step(&[
            "merge",
            "-q",
            "--no-ff",
            "feature/login",
            "-m",
            "Merge branch 'feature/login'",
        ])?;
        step(&["tag", "-a", "v1.1", "-m", "Release 1.1"])?;
        // 5. A bare remote named origin that has main.
        let remote = tempfile::Builder::new()
            .prefix("gitext-demo-remote-")
            .tempdir()
            .map_err(|e| e.to_string())?;
        let remote_path = remote.path().to_string_lossy().into_owned();
        Command::new("git")
            .args(["init", "-q", "--bare", "-b", "main"])
            .arg(&remote_path)
            .envs(repo.env())
            .status()
            .map_err(|e| e.to_string())?;
        step(&["remote", "add", "origin", &remote_path])?;
        step(&["push", "-q", "origin", "main"])?;
        // 6. One stash, then a modified tracked file and an untracked file (the "2 files" of the working tree row).
        repo.write("src/app.ts", "export const a = 2;\n")
            .map_err(|e| e.to_string())?;
        step(&["stash", "push", "-q", "-m", "WIP on app"])?;
        repo.write("src/app.ts", "export const a = 3;\n")
            .map_err(|e| e.to_string())?;
        repo.write("notes.txt", "untracked\n")
            .map_err(|e| e.to_string())?;
        Ok((repo, remote))
    }

    /// Writes a file (creating parent folders).
    pub fn write(&self, path: &str, content: &str) -> std::io::Result<()> {
        let full = self.root.join(path);
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(full, content)
    }

    /// Writes a file, stages everything, commits, and returns the new HEAD id.
    pub fn commit_file(&self, path: &str, content: &str, message: &str) -> std::io::Result<String> {
        self.write(path, content)?;
        self.git(&["add", "."])?;
        self.git(&["commit", "-q", "-m", message])?;
        self.git(&["rev-parse", "HEAD"])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Spec: the capture script runs `git config user.email dev@example.com` and `user.name "Demo Dev"` in the repository, so
    /// the reference grid tints every commit as "authored by me" (the configured email equals the commits' author).
    #[test]
    fn demo_repo_is_configured_like_the_reference_repository() {
        let (repo, _remote) = TempRepo::demo().unwrap();
        assert_eq!(
            repo.git(&["config", "--local", "user.email"]).unwrap(),
            "dev@example.com"
        );
        assert_eq!(repo.git(&["config", "--local", "user.name"]).unwrap(), "Demo Dev");
    }

    /// Spec: the Electron capture script's repository (`capture-electron-native.mjs`): 6 commits, tags v1.0 and v1.1,
    /// branches feature/login and main, remote origin, one stash, two changed paths; all commits by Demo Dev on 2025-03-01.
    #[test]
    fn demo_repo_matches_the_reference_recipe() {
        // The folder is named like the reference's, because screens show it.
        assert_eq!(
            TempRepo::demo()
                .unwrap()
                .0
                .path()
                .file_name()
                .and_then(|n| n.to_str()),
            Some("demo-repo")
        );
        let (repo, _remote) = TempRepo::demo().unwrap();
        assert_eq!(repo.git(&["rev-list", "--count", "HEAD"]).unwrap(), "6");
        assert_eq!(repo.git(&["tag", "--list"]).unwrap(), "v1.0\nv1.1");
        assert_eq!(
            repo.git(&["branch", "--format=%(refname:short)"]).unwrap(),
            "feature/login\nmain"
        );
        assert_eq!(repo.git(&["remote"]).unwrap(), "origin");
        assert_eq!(
            repo.git(&["stash", "list"]).unwrap(),
            "stash@{0}: On main: WIP on app"
        );
        // `git()` trims the output, which drops the leading space of the first porcelain line.
        assert_eq!(
            repo.git(&["status", "--porcelain"]).unwrap(),
            "M src/app.ts\n?? notes.txt"
        );
        // UTC is `+00:00` in older versions of git and `Z` in newer ones.
        assert_eq!(
            repo.git(&["log", "-1", "--format=%an <%ae> %aI", "main"])
                .unwrap()
                .split(['+', 'Z'])
                .next()
                .unwrap(),
            "Demo Dev <dev@example.com> 2025-03-01T10:00:00"
        );
        assert_eq!(
            repo.git(&["log", "-1", "--format=%P", "main"])
                .unwrap()
                .split(' ')
                .count(),
            2
        );
    }

    #[test]
    fn recipe_parses_all_three_step_kinds() {
        let text = "# comment\n\ngit checkout -b \"feature x\"\nwrite a.txt \"hi\\nthere\"\ncommit b.txt \"x\" \"msg with spaces\"\n";
        let steps = parse_recipe(text).unwrap();
        assert_eq!(
            steps,
            vec![
                RecipeStep::Git(vec!["checkout".into(), "-b".into(), "feature x".into()]),
                RecipeStep::Write {
                    path: "a.txt".into(),
                    content: "hi\nthere".into()
                },
                RecipeStep::Commit {
                    path: "b.txt".into(),
                    content: "x".into(),
                    message: "msg with spaces".into()
                },
            ]
        );
    }

    // Edge: unknown verb, wrong arity and an unterminated quote are rejected.
    #[test]
    fn recipe_rejects_bad_lines() {
        assert!(parse_recipe("frob x").is_err());
        assert!(parse_recipe("write only-path").is_err());
        assert!(parse_recipe("git \"unterminated").is_err());
        assert!(parse_recipe("git").is_err());
    }

    #[test]
    fn builds_a_real_repo_from_a_recipe() {
        let repo = TempRepo::from_recipe(
            "commit a.txt \"one\" \"first\"\ngit checkout -q -b topic\ncommit b.txt \"two\" \"second\"",
        )
        .unwrap();
        assert_eq!(repo.git(&["rev-parse", "--abbrev-ref", "HEAD"]).unwrap(), "topic");
        assert_eq!(repo.git(&["log", "--format=%s"]).unwrap(), "second\nfirst");
        assert_eq!(repo.git(&["rev-list", "--count", "HEAD"]).unwrap(), "2");
    }

    // Edge: the repo is isolated from the user's global config, and a failing git step is an error.
    #[test]
    fn isolated_config_and_failing_step() {
        let repo = TempRepo::new().unwrap();
        assert_eq!(
            repo.git(&["config", "--global", "--list"]).unwrap_or_default(),
            ""
        );
        assert!(TempRepo::from_recipe("git no-such-subcommand").is_err());
    }

    #[test]
    fn dropped_repo_is_deleted() {
        let path = {
            let repo = TempRepo::new().unwrap();
            repo.path().to_path_buf()
        };
        assert!(!path.exists());
    }
}
