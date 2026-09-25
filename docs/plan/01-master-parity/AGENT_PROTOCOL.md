# Agent Protocol: how humans and AI agents work on GitExt

This protocol is for everyone who implements tasks: the owner, Claude Code CLI (local), Claude Code cloud sessions, and Copilot CLI. Follow it exactly. It is what lets several agents work in parallel without stepping on each other, and it lets anyone pick up a half-finished task.

---

## 1. Roles

| Role | Who | Does |
|---|---|---|
| **Owner** | the human | Picks priorities, answers questions, reviews and merges PRs, runs `human` tasks (accounts, certificates, product decisions) |
| **Implementer** | any agent or the owner | Executes one task card end to end (§4) |
| **Reviewer agent** (optional) | any agent asked by the owner | Runs `/code-review` or a checklist review on a PR (§8) and posts findings |

Agent identifiers used in `STATUS.md` and PRs: `tam`, `claude-cli`, `claude-cloud`, `copilot-cli`. Add `#n` to tell parallel sessions apart (`claude-cloud#2`).

---

## 2. Which agent for which task

| Agent | Best for | Avoid |
|---|---|---|
| **Claude Code cloud** | `Agent fit: any` tasks: core domain/git/parsers/features/services with tests, protocol, data importers, doc tasks. Many can run in parallel | Anything needing an Electron window, OS dialogs, signing, or a device |
| **Claude Code CLI (local)** | `local-mac` / `local-win` / `local-any`: Electron main/adapters, E2E, perf jobs, spikes, OS integration, installers; also any task | — |
| **Copilot CLI** | `S`/`M` tasks with a very clear card: test ports, small parsers, UI components following an existing pattern, settings pages, i18n/doc chores | Cross-cutting design tasks (protocol, composition root, graph layout) |
| **Owner** | `human` tasks, ADR approvals, reviews, merges | — |

---

## 3. Standard context pack (load before every task)

Read **only** these, in order. Don't load the whole repo.

1. `CLAUDE.md` (repo root; Copilot reads `AGENTS.md`, which has the same content).
2. `docs/convention.md`: §0, §7, §7.1, §8, and the sections the card names.
3. `docs/plan/01-master-parity/README.md` §5–§7 (card format, hot files, shared rules).
4. **Your task card**, in its phase file.
5. The card's **Read first** list: original sources under `$ORIG` = `docs/researchs/gitextension_origin_windows`, and architect/convention sections.
6. The handoff notes of the tasks listed in **Depends on** (`docs/plan/01-master-parity/handoffs/<ID>.md`), if they exist.

Cloud agents: run `git submodule update --init --recursive` first. Without it, `$ORIG` is empty.

---

## 4. Lifecycle of a task

```
todo ──claim──► in-progress (draft PR open) ──ready──► in-review ──merge──► done
                     │                                     │
                     └──► blocked (question) ◄─────────────┘
```

### 4.1 Pick

1. Open `docs/plan/01-master-parity/STATUS.md`. Choose a row with **Status `todo`** whose **Depends on** tasks are all `done`. Prefer your lane and the current wave.
2. Check the task isn't already claimed: `gh pr list --state open --search "[P1-12]"`. An open PR with that ID means it's taken.

### 4.2 Claim (within the first 10 minutes)

1. Create a branch and worktree:
   ```
   git fetch origin && git worktree add ../gitext-wt/P1-12 -b task/P1-12-log-parser origin/main
   ```
   The branch name is `task/<ID>-<kebab-short-title>`.
2. Make a first commit that changes **only your row** in `STATUS.md`: Status → `in-progress`, Owner → your id.
3. Push and open a **draft PR** titled `[P1-12] Log parser (RevisionReader port)`, with the PR template (§7). The draft PR **is** the claim.

### 4.3 Execute

1. Follow the card's **Steps** in order. Commit after each meaningful step (Conventional Commits, scope from convention §17), for example `feat(parsers): parse log header fields`.
2. Stay inside **Creates / modifies**. If you must touch another file:
   - a hot file → follow README §6
   - anything else → note it in the PR under "Out-of-card changes" with the reason
3. **Port tests with the code.** For each C# test in the card's mapping, write the TS test. Keep test *names* recognizable (`TryParseRevision normal` → `"parses a normal revision record"`) and reference the original test in a comment (`// Original: RevisionReaderTests.TryParseRevision_test(normal)`).
4. Run **Verify** commands locally (or in the cloud session) before marking the PR ready.

### 4.4 Blocked or questions

If the card is ambiguous, contradicts the architecture or convention, or needs a decision:

1. Set your row's Status → `blocked`, with a one-line reason in **Notes**.
2. Write the question in the PR description under **Questions for owner**. Number each question, and give options plus your recommendation.
3. If there's other work that doesn't depend on the answer, keep going. Otherwise stop, and push what you have with a handoff note (§5).

Never silently change the architecture. A deviation needs an ADR draft in the same PR (`docs/adr/NNNN-*.md`, status `Proposed`).

### 4.5 Finish

1. Every **Acceptance** box is checked in the PR description, each with evidence (test name, command output, screenshot for UI).
2. Write the handoff note `docs/plan/01-master-parity/handoffs/<ID>.md` (§5).
3. Update your `STATUS.md` row: Status → `in-review`, PR → `#123`.
4. If you learned something the card didn't say, update the phase file or later cards (for example "P1-21 must also expose X"). Mark such edits in the PR as "Plan updates".
5. Mark the PR **ready for review**. The owner merges, and on merge the row becomes `done`. The owner, or the next task's first commit, flips it.

### 4.6 Abandon or hand over

If you can't finish (session ending, context limit):

1. Push all work.
2. Write the handoff note with the **exact next step**.
3. Set the row to `todo` with Notes `partial: see PR #123`, and leave the draft PR open.

The next agent continues **on the same branch**.

---

## 5. Handoff note (`docs/plan/01-master-parity/handoffs/<ID>.md`)

Keep it short. It is the memory between agents.

```md
# P1-12 · Log parser: handoff
- **State:** done | partial
- **PR:** #123 · **Branch:** task/P1-12-log-parser · **Agent:** claude-cloud#2
- **What exists now:** packages/core/src/git/parsers/log.ts (parseLogStream, parseLogRecord), 14 fixtures in packages/core/fixtures/log/
- **Public API added:** `parseLogStream(chunks, opts) → AsyncIterable<readonly GitRevision[]>` …
- **Decisions made (and why):** notes marker kept as the exact original bytes; bodies decoded lazily …
- **Deviations from card / convention:** none | …
- **Known gaps / follow-ups:** reflog selector untested on Windows → added card P1-12b
- **Next step (if partial):** implement batch splitting at 500 records; test `splits batches` is failing on purpose
- **Verify:** `pnpm --filter @gitext/core test -- parsers/log` → 31 passed
```

---

## 6. STATUS.md rules

- **Columns:** `ID | Title | Lane | Size | Fit | Depends on | Status | Owner | PR | Notes`.
- **Status values:** `todo`, `in-progress`, `blocked`, `in-review`, `done`, `dropped` (only by the owner).
- Change **only your own row**. When rebasing leads to a conflict on `STATUS.md`, keep both sides' rows. Rows are independent lines, so resolving is mechanical.
- The owner runs a weekly "board sync". It fixes stale `in-progress` rows (no commit for 3 days → `todo`, with Notes `stale, see PR`).

---

## 7. PR template (`.github/pull_request_template.md`, created in P0-02)

```md
## [<ID>] <title>

**Card:** docs/plan/01-master-parity/phase-N-*.md#<anchor> · **Lane:** … · **Agent:** …

### What changed
- …

### Original ported (if any)
- `$ORIG/src/...` → `packages/...`
- Tests: `$ORIG/tests/...` → `packages/.../test/...` (N of M ported; skipped: … because …)

### Acceptance
- [ ] … (evidence)

### Verification
    <commands + short output>

### Contracts / capabilities touched
- Contract fixtures updated: yes/no · Capability impact (desktop/web/mobile): …

### Out-of-card changes
- …

### Plan updates
- …

### Questions for owner
1. …
```

---

## 8. Review checklist (owner or reviewer agent)

- [ ] Only this card's scope. Hot-file rules followed (README §6).
- [ ] Convention §0 respected: no platform imports in core, git only via commands + runner, one-way dependencies.
- [ ] **§8:** no inline conditions in JSX (the `pnpm lint:render` check is green).
- [ ] **§7.1:** non-trivial steps, guards, argv choices, parsers, regexes, and workarounds have short inline comments, with `// Original:` / `// Spec:` tags where relevant.
- [ ] Tests ported and passing. New behaviour has tests. Real-git integration tests added when the engine changed.
- [ ] No secrets or user data in logs or comments (§13). `undefined`, not `null`. No `enum`, no default export.
- [ ] The handoff note exists. The STATUS row is updated. The architect §13 migration-map row is updated when a user-visible feature landed.

---

## 9. Communication conventions

- **Everything important is written in the repo**: cards, handoffs, ADRs, PR descriptions. Chat context is not shared between agents.
- Reference tasks by ID (`P3-07`), original code by `Type.Member` (`FormCommit.DoCommit`), and docs by file + section (`convention §11.4`).
- Record decisions as ADRs (`docs/adr/`). Record questions in PRs, and the answers in the ADR or the card.
- If you discover that a card is wrong, fix the card in your PR (Plan updates). Don't work around it silently.
