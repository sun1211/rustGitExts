/**
 * A synthetic history and a labelled query set for the search evaluation (ADR 0019, "Evaluation").
 * Subjects are written the way a Git GUI project's commits read; every query names the one subject it
 * should find. The set mixes the three kinds of query hybrid search must serve:
 *   identifier  exact tokens (issue keys, function names)      → lexical wins
 *   paraphrase  the commit says it in other words              → semantic wins
 *   mixed       shared words and shared meaning                → fusion wins
 */
import type { FakeCommitSpec } from "../../../src/testing/index.js";

/** Commits, newest first. */
export const SEARCH_CORPUS: readonly FakeCommitSpec[] = [
  { subject: "feat(ui): add a dark theme toggle to the toolbar", author: "Ana Silva", paths: ["src/ui/toolbar.tsx"] },
  { subject: "fix: crash on empty repository (GX-1234)", body: "Opening a repository without commits threw while laying out the graph.", author: "Bo Li", paths: ["src/graph/layout.ts"] },
  { subject: "refactor(parsers): split parseLogRecord into header and body steps", author: "Ana Silva", paths: ["src/parsers/log.ts"] },
  { subject: "perf: cache the graph layout between pages", body: "The layout was recomputed for every page of history.", author: "Chen Wei", paths: ["src/graph/layout.ts"] },
  { subject: 'Revert "feat: add quick filter bar"', body: "This reverts commit 1f2e3d4.", author: "Bo Li", paths: ["src/ui/filter.tsx"] },
  { subject: "fix: sanitize commit messages before rendering them", body: "A crafted message could inject markup into the details pane (XSS).", author: "Dana Cruz", paths: ["src/ui/details.tsx"] },
  { subject: "net: add retry logic with exponential backoff for fetch", body: "Transient network errors no longer abort the whole fetch.", author: "Chen Wei", paths: ["src/net/fetch.ts"] },
  { subject: "docs: fix typo in the README installation section", author: "Eli Park", paths: ["README.md"] },
  { subject: "test: stabilize flaky hotkeys end-to-end spec", author: "Eli Park", paths: ["e2e/hotkeys.spec.ts"] },
  { subject: "build: bump electron to the latest release", author: "Dana Cruz", paths: ["package.json"] },
  { subject: "feat(stash): add a stash dialog with keep-index option", author: "Ana Silva", paths: ["src/ui/stash.tsx"] },
  { subject: "fix(auth): resolve authentication failure on single sign-on login", author: "Dana Cruz", paths: ["src/auth/sso.ts"] },
  { subject: "chore: update dependencies and the lockfile", author: "Eli Park", paths: ["pnpm-lock.yaml"] },
  { subject: "refactor: rename BranchService methods for consistency", author: "Bo Li", paths: ["src/services/branch.ts"] },
  { subject: "feat(log): write diagnostics to a rotating log file", author: "Chen Wei", paths: ["src/log/file-sink.ts"] },
  { subject: "fix: wrong ahead/behind count after a force push", author: "Ana Silva", paths: ["src/services/remote.ts"] },
  { subject: "style: format sources with prettier", author: "Eli Park", paths: ["src/index.ts"] },
  { subject: "feat(i18n): add French translation catalog", author: "Dana Cruz", paths: ["i18n/fr.json"] },
  { subject: "fix(windows): handle long paths when scanning repositories", author: "Chen Wei", paths: ["src/scan.ts"] },
  { subject: "feat: add keyboard shortcuts for staging hunks", author: "Bo Li", paths: ["src/ui/staging.tsx"] },
  { subject: "perf(graph): draw only the visible rows of the revision grid", author: "Chen Wei", paths: ["src/graph/paint.ts"] },
  { subject: "docs: describe the settings file format", author: "Eli Park", paths: ["docs/settings.md"] },
  { subject: "feat(merge): offer an abort button during conflict resolution", author: "Ana Silva", paths: ["src/ui/merge.tsx"] },
  { subject: "fix: avoid a race between status refresh and commit", author: "Bo Li", paths: ["src/services/status.ts"] },
  { subject: "ci: run the unit tests on macOS and Windows runners", author: "Dana Cruz", paths: [".github/workflows/ci.yml"] },
  { subject: "feat(blame): show the commit summary in the gutter tooltip", author: "Ana Silva", paths: ["src/ui/blame.tsx"] },
  { subject: "refactor: extract the credential prompt into its own module", author: "Bo Li", paths: ["src/auth/prompt.ts"] },
  { subject: "fix: tag list is empty when refs are packed", author: "Chen Wei", paths: ["src/refs.ts"] },
  { subject: "feat: remember window size and position between sessions", author: "Eli Park", paths: ["src/main/window.ts"] },
  { subject: "fix(ui): dialog buttons overflow in narrow windows", author: "Dana Cruz", paths: ["src/ui/dialog.tsx"] },
  { subject: "chore: remove unused icons and dead code", author: "Eli Park", paths: ["src/ui/icons.tsx"] },
  { subject: "feat(cli): open a repository from the command line", author: "Bo Li", paths: ["src/cli.ts"] },
  { subject: "test(core): cover the rebase todo parser", author: "Ana Silva", paths: ["test/rebase.test.ts"] },
  { subject: "fix: submodule status shows modified for clean submodules", author: "Chen Wei", paths: ["src/submodules.ts"] },
  { subject: "feat(diff): highlight whitespace-only changes", author: "Dana Cruz", paths: ["src/diff.ts"] },
  { subject: "docs: add a contributing guide", author: "Eli Park", paths: ["CONTRIBUTING.md"] },
  { subject: "feat: clone with a progress bar and cancel button", author: "Ana Silva", paths: ["src/ui/clone.tsx"] },
  { subject: "fix(hooks): run the pre-commit hook with the right working directory", author: "Bo Li", paths: ["src/hooks.ts"] },
  { subject: "perf: avoid reading blobs when listing changed files", author: "Chen Wei", paths: ["src/status.ts"] },
  { subject: "feat(settings): add a page for external diff tools", author: "Dana Cruz", paths: ["src/ui/settings.tsx"] },
  { subject: "fix: typo in the push dialog label", author: "Eli Park", paths: ["src/ui/push.tsx"] },
  { subject: "chore: initial commit", author: "Ana Silva", paths: ["README.md"] },
];

export type SearchQueryKind = "identifier" | "paraphrase" | "mixed";

export interface LabelledQuery {
  readonly query: string;
  /** The subject of the single commit the query should find. */
  readonly expectedSubject: string;
  readonly kind: SearchQueryKind;
}

/** Queries with the commit each should surface. */
export const SEARCH_QUERIES: readonly LabelledQuery[] = [
  // identifier: only an exact token leads to the commit
  { query: "GX-1234", expectedSubject: "fix: crash on empty repository (GX-1234)", kind: "identifier" },
  { query: "parseLogRecord", expectedSubject: "refactor(parsers): split parseLogRecord into header and body steps", kind: "identifier" },
  { query: "BranchService", expectedSubject: "refactor: rename BranchService methods for consistency", kind: "identifier" },
  { query: "pre-commit hook", expectedSubject: "fix(hooks): run the pre-commit hook with the right working directory", kind: "identifier" },
  // paraphrase: the query shares no word with the commit that answers it
  // (Not "undo the last change": it shares the word "change" with another commit, a legitimate competitor)
  { query: "undo previous work", expectedSubject: 'Revert "feat: add quick filter bar"', kind: "paraphrase" },
  { query: "security vulnerability", expectedSubject: "fix: sanitize commit messages before rendering them", kind: "paraphrase" },
  { query: "make it faster", expectedSubject: "perf: cache the graph layout between pages", kind: "paraphrase" },
  { query: "reconnect after timeout", expectedSubject: "net: add retry logic with exponential backoff for fetch", kind: "paraphrase" },
  { query: "login problem", expectedSubject: "fix(auth): resolve authentication failure on single sign-on login", kind: "paraphrase" },
  { query: "dependency upgrade", expectedSubject: "build: bump electron to the latest release", kind: "paraphrase" },
  // mixed: shared words and shared meaning
  { query: "retry logic", expectedSubject: "net: add retry logic with exponential backoff for fetch", kind: "mixed" },
  { query: "fix typo in readme", expectedSubject: "docs: fix typo in the README installation section", kind: "mixed" },
  { query: "flaky test", expectedSubject: "test: stabilize flaky hotkeys end-to-end spec", kind: "mixed" },
  { query: "stash dialog", expectedSubject: "feat(stash): add a stash dialog with keep-index option", kind: "mixed" },
  { query: "graph layout cache", expectedSubject: "perf: cache the graph layout between pages", kind: "mixed" },
];
