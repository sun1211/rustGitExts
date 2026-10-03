/**
 * Fixture repositories for the real-git tests (V0-06). Built with the system `git` in a temp folder:
 * test setup only, the code under test still reaches git exclusively through `@gitext/core`.
 */
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { devNull, tmpdir } from "node:os";
import { dirname, join } from "node:path";

export interface Fixture {
  /** The working copy (`main` checked out). */
  readonly dir: string;
  /** A bare repository used as `origin`. */
  readonly remote: string;
  /** Run git in the working copy and return trimmed stdout. */
  git(...args: string[]): string;
  /** Run git in another folder. */
  gitIn(cwd: string, ...args: string[]): string;
  write(relativePath: string, content: string): void;
  readonly root: string;
  cleanup(): void;
}

const IDENTITY = {
  GIT_AUTHOR_NAME: "A. Kim",
  GIT_AUTHOR_EMAIL: "kim@example.com",
  GIT_COMMITTER_NAME: "A. Kim",
  GIT_COMMITTER_EMAIL: "kim@example.com",
  GIT_CONFIG_GLOBAL: devNull,
  GIT_CONFIG_SYSTEM: devNull,
  GIT_TERMINAL_PROMPT: "0",
};

function run(cwd: string, args: readonly string[], extraEnv: Record<string, string> = {}): string {
  return execFileSync("git", [...args], {
    cwd,
    env: { ...process.env, ...IDENTITY, ...extraEnv },
    encoding: "utf8",
  }).trim();
}

/** Commit time of the n-th fixture commit, one day apart, so ordering is deterministic. */
function stamp(day: number): Record<string, string> {
  const date = `2026-01-${String(day).padStart(2, "0")}T10:00:00Z`;
  return { GIT_AUTHOR_DATE: date, GIT_COMMITTER_DATE: date };
}

/**
 * History (oldest first): Initial commit → Add auth module → [feature/login: Login form] / [main: Bump changelog] →
 * Merge branch 'feature/login' (tag v1.0.0). `origin` has main; the working copy tracks it and is in sync.
 */
export function createFixture(): Fixture {
  const root = realpathSync(mkdtempSync(join(tmpdir(), "gitext-vscode-")));
  const dir = join(root, "demo-repo");
  const remote = join(root, "origin.git");
  mkdirSync(dir);
  const write = (relativePath: string, content: string): void => {
    const target = join(dir, relativePath);
    mkdirSync(dirname(target), { recursive: true });
    writeFileSync(target, content);
  };
  const git = (...args: string[]): string => run(dir, args);

  git("init", "-q", "-b", "main");
  write("README.md", "# demo\n");
  write("src/app.ts", "export const app = 1;\n");
  git("add", ".");
  run(dir, ["commit", "-q", "-m", "Initial commit"], stamp(1));

  write("src/auth/login.ts", "export const login = () => 1;\n");
  write("src/app.ts", "export const app = 2;\n");
  git("add", ".");
  run(
    dir,
    ["commit", "-q", "-m", "Add auth module\n\nIntroduces the login helper and bumps the app constant."],
    stamp(2),
  );

  git("checkout", "-q", "-b", "feature/login");
  write("src/auth/login.ts", "export const login = () => 2;\nexport const logout = () => 0;\n");
  git("add", ".");
  run(dir, ["commit", "-q", "-m", "Login form"], stamp(3));

  git("checkout", "-q", "main");
  write("CHANGELOG.md", "v1.0.0\n");
  git("add", ".");
  run(dir, ["commit", "-q", "-m", "Bump changelog"], stamp(4));
  run(dir, ["merge", "-q", "--no-ff", "-m", "Merge branch 'feature/login'", "feature/login"], stamp(5));
  git("tag", "v1.0.0");

  execFileSync("git", ["init", "-q", "--bare", "-b", "main", remote], {
    env: { ...process.env, ...IDENTITY },
  });
  git("remote", "add", "origin", remote);
  git("push", "-q", "-u", "origin", "main");

  return {
    dir,
    remote,
    root,
    git,
    gitIn: (cwd, ...args) => run(cwd, args),
    write,
    cleanup: () => rmSync(root, { recursive: true, force: true }),
  };
}

/** Adds a commit to `origin/main` from a second clone, so the working copy is one commit behind after a fetch. */
export function pushFromAnotherClone(fixture: Fixture, fileName: string, message: string): string {
  const other = join(fixture.root, "other-clone");
  run(fixture.root, ["clone", "-q", fixture.remote, other]);
  writeFileSync(join(other, fileName), `${message}\n`);
  run(other, ["add", "."]);
  run(other, ["commit", "-q", "-m", message], stamp(10));
  run(other, ["push", "-q", "origin", "main"]);
  return run(other, ["rev-parse", "HEAD"]);
}
