// The repositories the integration and end-to-end suites open, and the git commands a scenario uses to change them from outside VS Code (what a terminal or another
// tool does while the extension is running). This is test setup only: the code under test reaches git exclusively through `@gitext/core`.
// The demo repository has the same history as `test/support/fixture-repo.ts` (the unit tests' fixture), so a scenario reads the same in both.
import { execFileSync } from "node:child_process";
import { mkdirSync, realpathSync, writeFileSync } from "node:fs";
import { devNull } from "node:os";
import { dirname, join } from "node:path";

/** An identity and a git that reads no user or system configuration, so a developer's settings cannot change a result. */
const ENV = {
  GIT_AUTHOR_NAME: "A. Kim",
  GIT_AUTHOR_EMAIL: "kim@example.com",
  GIT_COMMITTER_NAME: "A. Kim",
  GIT_COMMITTER_EMAIL: "kim@example.com",
  GIT_CONFIG_GLOBAL: devNull,
  GIT_CONFIG_SYSTEM: devNull,
  // A prompt would hang a run that nobody watches
  GIT_TERMINAL_PROMPT: "0",
};

/** Commit time of the n-th fixture commit, one day apart, so the order is the same on every run. */
const stamp = (day) => {
  const date = `2026-01-${String(day).padStart(2, "0")}T10:00:00Z`;
  return { GIT_AUTHOR_DATE: date, GIT_COMMITTER_DATE: date };
};

/** Runs git in `cwd` and returns its trimmed output (throws when git fails). */
export function git(cwd, ...args) {
  // (stderr is piped, so it is in the error when git fails and not on the screen when a best-effort call, such as an abort with nothing to abort, does)
  return execFileSync("git", args, { cwd, env: { ...process.env, ...ENV }, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).trim();
}

/** Same, with a fixed commit time (`day` of January 2026). */
export function gitAt(cwd, day, ...args) {
  return execFileSync("git", args, { cwd, env: { ...process.env, ...ENV, ...stamp(day) }, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).trim();
}

/** Writes a file inside a repository (creating folders as needed). */
export function writeIn(repo, relativePath, content) {
  const target = join(repo, relativePath);
  mkdirSync(dirname(target), { recursive: true });
  writeFileSync(target, content);
}

/** Writes a file and commits it with `message` at `day`; returns the new commit's hash. */
export function commitFile(repo, relativePath, content, message, day) {
  writeIn(repo, relativePath, content);
  git(repo, "add", relativePath);
  gitAt(repo, day, "commit", "-q", "-m", message);
  return git(repo, "rev-parse", "HEAD");
}

/**
 * Adds a commit to `origin/main` from a second clone, so the demo repository is one commit behind after a fetch.
 * Returns the new commit's hash.
 */
export function pushFromAnotherClone(work, fileName, message, day = 10) {
  const other = join(work, `other-clone-${day}`);
  git(work, "clone", "-q", join(work, "origin.git"), other);
  const hash = commitFile(other, fileName, `${message}\n`, message, day);
  git(other, "push", "-q", "origin", "main");
  return hash;
}

/**
 * Builds the workspace the VS Code window opens:
 *
 *   <work>/origin.git          bare remote of the demo repository (outside the workspace, so discovery does not list it)
 *   <work>/workspace/demo-repo         main (merged feature/login, tag v1.0.0), origin tracked and in sync
 *   <work>/workspace/tools/scripts-repo  a small second repository, two folders deep, no remote
 *   <work>/workspace/notes.txt         a file that belongs to no repository
 *
 * History of demo-repo (oldest first): Initial commit, Add auth module, [feature/login: Login form], [main: Bump changelog],
 * Merge branch 'feature/login' (tag v1.0.0).
 */
export function buildWorkspace(work) {
  // realpath: macOS reports /private/var for a temp folder, and the extension sees the real path
  const root = realpathSync(work);
  const workspace = join(root, "workspace");
  const demo = join(workspace, "demo-repo");
  const remote = join(root, "origin.git");
  const scripts = join(workspace, "tools", "scripts-repo");

  // 1. The demo repository
  mkdirSync(demo, { recursive: true });
  git(demo, "init", "-q", "-b", "main");
  writeIn(demo, "README.md", "# demo\n");
  writeIn(demo, "src/app.ts", "export const app = 1;\n");
  git(demo, "add", ".");
  gitAt(demo, 1, "commit", "-q", "-m", "Initial commit");
  writeIn(demo, "src/auth/login.ts", "export const login = () => 1;\n");
  writeIn(demo, "src/app.ts", "export const app = 2;\n");
  git(demo, "add", ".");
  gitAt(demo, 2, "commit", "-q", "-m", "Add auth module\n\nIntroduces the login helper and bumps the app constant.");
  git(demo, "checkout", "-q", "-b", "feature/login");
  writeIn(demo, "src/auth/login.ts", "export const login = () => 2;\nexport const logout = () => 0;\n");
  git(demo, "add", ".");
  gitAt(demo, 3, "commit", "-q", "-m", "Login form");
  git(demo, "checkout", "-q", "main");
  writeIn(demo, "CHANGELOG.md", "v1.0.0\n");
  git(demo, "add", ".");
  gitAt(demo, 4, "commit", "-q", "-m", "Bump changelog");
  gitAt(demo, 5, "merge", "-q", "--no-ff", "-m", "Merge branch 'feature/login'", "feature/login");
  git(demo, "tag", "v1.0.0");
  // 2. Its remote, tracked
  execFileSync("git", ["init", "-q", "--bare", "-b", "main", remote], { env: { ...process.env, ...ENV } });
  git(demo, "remote", "add", "origin", remote);
  git(demo, "push", "-q", "-u", "origin", "main");

  // 3. The second repository, nested, and a plain file
  mkdirSync(scripts, { recursive: true });
  git(scripts, "init", "-q", "-b", "main");
  writeIn(scripts, "build.sh", "#!/bin/sh\necho build\n");
  git(scripts, "add", ".");
  gitAt(scripts, 6, "commit", "-q", "-m", "Add build script");
  writeIn(scripts, "deploy.sh", "#!/bin/sh\necho deploy\n");
  git(scripts, "add", ".");
  gitAt(scripts, 7, "commit", "-q", "-m", "Add deploy script");
  writeFileSync(join(workspace, "notes.txt"), "not part of any repository\n");

  return { root, workspace, demo, remote, scripts };
}

/** Folder of a workspace that holds no repository (for the "no repository" screens). */
export function buildEmptyFolder(work) {
  const folder = join(realpathSync(work), "empty-folder");
  mkdirSync(folder, { recursive: true });
  writeFileSync(join(folder, "readme.txt"), "no git here\n");
  return folder;
}

/**
 * A function that puts the demo repository (and its remote) back as `buildWorkspace` left it: an operation left half way is aborted, the working tree cleaned,
 * `main` checked out at its first commit, and extra branches, tags, stashes and the remote's new commits dropped.
 * Call this once, right after the workspace is built (it records the starting point), and call the returned function between scenarios.
 */
export function createRestorer({ demo, remote }) {
  const initial = { head: git(demo, "rev-parse", "HEAD"), branches: new Set(git(demo, "for-each-ref", "--format=%(refname:short)", "refs/heads").split("\n")) };
  return function restore() {
    for (const abort of [["merge", "--abort"], ["rebase", "--abort"], ["cherry-pick", "--abort"], ["revert", "--abort"]]) {
      try { git(demo, ...abort); } catch { /* none in progress */ }
    }
    git(demo, "checkout", "-q", "-f", "main");
    git(demo, "reset", "-q", "--hard", initial.head);
    git(demo, "clean", "-fdq");
    git(demo, "stash", "clear");
    for (const branch of git(demo, "for-each-ref", "--format=%(refname:short)", "refs/heads").split("\n")) {
      if (!initial.branches.has(branch)) git(demo, "branch", "-D", "-q", branch);
    }
    for (const tag of git(demo, "tag", "--list").split("\n").filter((t) => t && t !== "v1.0.0")) git(demo, "tag", "-d", tag);
    // The remote's main and the tracking branch go back too (a push or another clone's commit moved them)
    git(remote, "update-ref", "refs/heads/main", initial.head);
    git(demo, "update-ref", "refs/remotes/origin/main", initial.head);
  };
}
