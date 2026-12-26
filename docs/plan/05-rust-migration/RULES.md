# Rules · GitExt Rust migration

Every agent reads this file before every task: the master orchestrator and every sub-agent. The rules come from four
sources:

- the owner's master rules (§1);
- the project rules of GitExt (`$SRC` `CLAUDE.md` and `docs/convention.md`; "conv §" below is the latter), written here in Rust form (§2);
- the reusable blueprint rules (`reusable-rules.md`), the same ones ShareX Rust uses (§3);
- the owner's VERIFY and TESTING rules (§4, §5).

§6 says who does what. §7 is the execution contract of the resource plan and of every step that must be proven on the
real app. If a rule here and another doc disagree, this file wins for the migration.

**What "SPEC" means here** (in this order of trust):

1. **The spec** is what `$SRC` (`sun1211/git_extension`, `main` @ `89f2a32`, v1.2.0) does, as written in the step's phase file, `$SRC`'s flow
   and design docs, and the cited `$SRC` source. For a ported behaviour, `$SRC` defines the spec.
2. **The `$SRC` tests** (unit, integration, E2E) hold the expected values of that spec.
3. **The Rust code** comes last. It never decides what is right.

---

## 1. Master common rules

### Answers

1. Address the specific point directly, in every answer and explanation.
2. Avoid unnecessary or unrelated explanations and long background.
3. Give enough context that someone with little background can understand the answer.

### Scope and design

4. The SPEC is the source of truth. It outranks the tests, and the tests outrank the code.
5. Define the behaviour and the interface before you write any code.
6. Change only what the task needs. Smaller is better.
7. Reuse existing code before you write new code.
8. No new dependencies, layers or abstractions unless the spec needs them.
9. No speculative features and no "future-proofing".
10. Don't touch unrelated code.

### Tests and evidence

11. Tests prove BEHAVIOUR, not lines of code.
12. Tests and behaviour come from the spec, never from the code.
13. Evidence comes from real command output, never from your own claims or the AI's claims.
14. When you are unsure, ask. Never invent behaviour.

### Reporting

15. For each conclusion, quote the evidence word for word and explain why it supports the conclusion.
16. Report honestly what was tested, what was assumed, and what is still open.

---

## 2. Project rules (inherited from `$SRC` `CLAUDE.md` + `docs/convention.md`, in Rust form)

### 2.1 Core rules

| # | Rule | From |
|---|---|---|
| 1 | Non-UI logic lives below the UI layer: contracts, libs, kernel, features without `ui`. Git runs only through `libs/git-commands` + the `GitRunner` trait, with argv and never a shell (`sh -c`, `cmd /C`) | CLAUDE.md 1, conv §0.1–0.2, §11 |
| 2 | **Never lose user work.** Force-with-lease, auto-stash + pop, confirmations, abort paths, `git apply --check` before line staging, atomic writes. These live in core features, never in UI (ARCHITECTURE §12) | CLAUDE.md 2, conv §11.4 |
| 3 | No credentials, tokens, remote URLs with userinfo, file contents, diffs, commit messages, author emails or full repo paths in logs, crash reports or committed test output. The command log redacts with `libs/redact` | CLAUDE.md 3, conv §13 |
| 4 | **No inline decisions in egui drawing code.** `render_*` functions only draw a view model. Each `if`/`match` arm calls one `render_*` function or pushes one intent. Decisions live in named, unit-tested `*_vm` / `is_*` / `can_*` functions | CLAUDE.md 4, conv §8 |
| 5 | **Comment every step as you write it**: numbered steps, guards, branches, argv choices, parser fields and delimiters, regexes, limits, unit math, cache eviction, safety policies, state transitions, cancellation and stale results, workarounds, ported behaviour. One line of about 100 characters above the step. Tags: `// Why:`, `// Ported: $SRC <path>`, `// Original: Type.Member`, `// WORKAROUND:`, `// TODO(#issue):` | CLAUDE.md 5, conv §7.1 |
| 6 | Commits: Conventional Commits `type(scope): summary`, footer `Refs: P5-02`. **No `Co-Authored-By:` and no AI trailer** | CLAUDE.md 6, conv §17.1 |
| 7 | **Keep the E2E report in sync.** When you add, change, remove or re-run an E2E, visual or perf case, update its row in `apps/gitext/tests/e2e/E2E-REPORT.md` with the latest result (pass/fail, date, machine) | CLAUDE.md 7 |
| 8 | `$ORIG` (`docs/researchs/gitextension_origin_windows/` @ `a4d51838f5`) and `$SRC` are read-only. Cite `$ORIG` by `Type.Member` | CLAUDE.md traps |

### 2.2 Git execution (conv §11)

- Every git call is a `GitCommand { argv, accesses_remote, changes_repo_state, kind }`. Both flags must be accurate.
- Build argv only with `ArgBuilder`. Put `--` before paths. Reject option-looking refs, remotes and URLs.
- Global `-c` options come only from the catalog.
- Parse only machine-readable output (`-z`, `--porcelain=2`, fixed `--format`), as bytes, in `libs/git-parsers`.
  Reads run with `LC_ALL=C` and `LANGUAGE=`. The Contract log format and the notes marker do not change.
- One repo session = one `GitModule`. Every read takes a `CancelToken`. Log, blame, diff and search use "latest
  request wins", and cancelling kills the git process tree. Git ≥ 2.43.0.
- **Bounded data** (conv §11.6): history, file lists, diffs and blobs are paged or streamed. Check a size from git or
  the user before you allocate. Every limit is a `SCREAMING_SNAKE_CASE` const with a doc comment and a test. The UI
  thread never does whole-repository work.

### 2.3 Code (Rust)

- No `unwrap`, `expect` or `panic!` outside tests (clippy `unwrap_used`, `expect_used`, `panic` = deny).
- Errors are typed (`thiserror`), named `<Kind>Error`. User text comes from one `describe_error` per feature.
  Cancellation is not an error.
- Finite states are `enum`s, not combinations of booleans. Absent is `Option`. Units go in names (`…_px`, `…_ms`,
  `…_bytes`). Indices are validated at the boundary.
- No mutable globals. No `unsafe` outside `crates/platform/src/native/**`, and each block has a `// SAFETY:` note.
- Platform differences are data. `#[cfg(target_os)]` only in `crates/platform` and `apps/gitext`.
- Strings go through i18n with the **same keys** as `$SRC` `@gitext/i18n`. Never join translated fragments. Git
  output is shown verbatim.
- Colours, spacing and fonts come only from tokens (ported from `@gitext/tokens`).
- Assets are open-licensed or taken from `$SRC`/`$ORIG`, each listed in `ATTRIBUTION.md`. Never a proprietary
  font or icon.
- Data files: atomic write (temp file + rename), unknown keys kept, readers accept every known version.
- Nothing runs while nothing happens (`resource/PLAN.md`; checked by `cargo xtask idle-audit --enforce` and `cargo xtask resource-rules`; an exception needs a
  count and a reason in `xtask/resource-allow.toml`):
  - No wait shorter than a second in a loop that can run at rest.
  - An immediate repaint only after something happened, never in every frame.
  - A list or cache that grows with the repository has a limit with a name (`MAX_…`, `…_LIMIT`) and a test (`features/tests/memory_budget.rs`).
  - A thread has a name, or its entry says how long it lives.

### 2.4 Naming

| Thing | Convention |
|---|---|
| Crates | `gx-<name>` (`gx-git-parsers`, `gx-feature-commit`) |
| Files / modules | `snake_case.rs` |
| Traits | nouns, no `I` prefix (`SecureStore`) |
| Adapters | `<Tech><Trait>` (`StdGitRunner`, `KeyringSecureStore`) |
| Parsers / codecs | `parse_*`, `encode_*`, `decode_*`, `validate_*` |
| Commands | `<feature>.<verb>` (`commit.create`); `$SRC` app command ids are kept as-is |
| Test ids | the `$SRC` `data-testid` value, unchanged |
| Constants / booleans | `SCREAMING_SNAKE_CASE` / `is_`, `has_`, `can_`, `should_` |

---

## 3. Reusable rules (from `reusable-rules.md`, the same as ShareX Rust)

1. **Precedence:** these rules → `ARCHITECTURE.md` (design) → the phase file (scope) → `$SRC` (behaviour) → code. A
   deviation needs an owner-approved row in `stages/README.md` §6.
2. **Side effects only through core-owned interfaces** (platform traits). Adapters translate the OS API and make
   no decisions.
3. **One-way dependencies**, checked by `cargo xtask layers` (ARCHITECTURE §5).
4. **Each file has one home.** A new top-level folder, a new crate, a new dependency, a contract change, a boundary
   exception or a disabled lint needs an owner-approved decision, recorded in the step's "Result" note.
5. **Where does new code go?** Ask in this order:
   1. OS API or window chrome? → `crates/platform` or `apps/gitext`.
   2. Visual widget? → `crates/ui-kit`.
   3. Screen of one feature? → that feature's `ui` module.
   4. State, policy or orchestration? → a feature (commands and jobs).
   5. Pure rule, format, parser or model? → a `libs/*` crate.
6. **Every platform trait has a fake and a contract suite**, and every native implementation runs that suite.
7. **Test hooks** (`GITEXT_E2E_*`, control channel, fakes) are read only in the composition root, and only in the
   `e2e` build.
8. **Regression tests go in the lowest layer** where the bug lives, and start with a comment that names the bug.
9. **Definition of done** (for each step):
   - every task is verified per §4 with verdict PASS, with the evidence in the step's Result note;
   - `cargo xtask ci` is green;
   - the E2E report is updated;
   - the status row is updated by the master.
   A step with a FAIL is not done. A step with a NOT VERIFIED task is `PARTIAL` until the owner runs or accepts it.
10. **Uncommitted files you did not create** belong to another session. Do not edit, format, delete or commit them.
11. **Same error 3 times** → the master marks the step `BLOCKED <first error line>` and moves to the next step.
12. **E2E environment**:
    - the screen is awake (`caffeinate -dimsu`) and unlocked;
    - no one is using the machine;
    - notifications are off.
    A run spoiled by a locked screen is re-run, not counted as a failure.

---

## 4. VERIFY: evidence required, no assumptions

For EACH task you implemented, prove that it works by actually running something. Reading the code, "should work" or
"the logic looks correct" is NOT verification.

Per task:

1. **Acceptance criteria.** Restate in 1–2 testable lines what "done" means.
2. **Verify method.** Pick the strongest one available:
   E2E (real UI flow in the running app) > integration test (test kernel + real git, contract suite) > unit test >
   manual run with real input.
   If a test is missing, write it first and confirm it FAILS without the change (or on the old code), then PASSES
   with it.
3. **Run it.** Show the exact command and the real output (trimmed, not paraphrased).
4. **Edge cases, error conditions, boundaries.** Run at least:
   - 1 invalid or empty input;
   - 1 boundary value;
   - 1 error value;
   - 1 failure path (network, IO, permission, git failure, cancellation) where relevant.
5. **Verdict.** PASS / FAIL / NOT VERIFIED (+ reason).

What cannot be run here (wrong OS, no display, no certificate) is NOT VERIFIED, with the exact command and the
machine it needs. Never guess a result.

After all tasks, run the full `cargo xtask ci` (and the step's E2E suites) to catch regressions, and report the
pass/fail counts.

**Report table** (in the step's Result note and in every sub-agent report):

```markdown
| Task | Criteria | Method | Command | Result (evidence, verbatim) | Verdict |
|---|---|---|---|---|---|
```

Then list:

- the failures found and the fixes made (with re-run output);
- the full-suite counts;
- everything still NOT VERIFIED, with its command.

---

## 5. TESTING RULES (apply to every test you write or modify)

1. A test is only valid if it can FAIL when the code is wrong. Coverage is not proof.
2. Derive tests from the SPEC / acceptance criteria, never from reading the implementation. If no spec exists, STOP
   and ask, or write down the assumed requirements first.
3. Expected values are hardcoded from the spec (for a port: from the `$SRC` test or from running `$SRC`). Never
   compute them with the same logic as the code under test.
4. Never mock the unit under test. Mock only true boundaries: network, third-party APIs, clock, randomness.
   Integration tests use real git and a real file system. E2E uses the real app and real services, except paid third
   parties.
5. Assert exact outcomes: the returned value, the repo state (`git log`, `git status`), the files written, the events
   emitted, the error type and message. Forbidden as the only assertion: not-null, truthy, `is_ok()`, "was called",
   snapshot.
6. Forbidden: empty tests or tests without assertions, `assert!(true)`, catching that swallows failures,
   `#[ignore]`/`todo!()` tests, `sleep` used to hide races, unseeded randomness.
7. Every test names the requirement or edge case it covers (test name or comment). For a ported test, add
   `// Ported: <$SRC file> "<case name>"`.
8. For each behaviour, test the happy path AND the failure paths AND the boundaries: 0, 1, max, max+1, empty, null,
   duplicate, unicode, concurrent, timeout, partial failure.
9. After tests pass, prove they are real: break the code on purpose (red check), or run mutation testing
   (`cargo mutants` on the changed crate). Report surviving mutants. Do not claim done before this.
10. Never edit production code to make a test pass unless you report it as a bug found. Never weaken or delete a
    failing test to get green.
11. If you find a bug, first write a failing test that reproduces it, then report it. Do not silently fix and hide
    it.
12. Report honestly. List what is NOT covered and any assumption you made. Never write "all tests pass" without the
    command output.

**Port-specific:**

- Port each `$SRC` test to the Rust level ARCHITECTURE §17.2 names, with the same case name, the same test ids and
  the same expected values.
- A weak `$SRC` test (one that cannot fail, or checks less than its name says) is ported as a strong test of what its
  name says. Note it in the report.
- E2E tests wait for a state (`wait_for`, settled), never for time.

---

## 6. Who does what: master orchestrator + sub-agents

```
                ┌──────────────────────────── MASTER (orchestrator) ────────────────────────────┐
                │ plans · writes the brief · delegates · reviews · re-runs · updates status ·   │
                │ commits · NEVER writes production code or tests                               │
                └───────┬──────────────────────────┬───────────────────────────┬────────────────┘
          brief (§6.2)  │                          │ brief + spec only          │ brief + both reports
                        ▼                          ▼                            ▼
              ┌──── IMPLEMENTER ────┐    ┌────── TESTER ───────┐      ┌────── VERIFIER ──────┐
              │ writes the code     │    │ writes the tests    │      │ separate worktree;   │
              │ (worktree A)        │    │ from the spec only  │      │ runs everything,     │
              │ no acceptance tests │    │ (worktree B); never │      │ red checks, edge     │
              │                     │    │ reads the code      │      │ cases; fixes nothing │
              └─────────┬───────────┘    └─────────┬───────────┘      └──────────┬───────────┘
                        │ IMPL report              │ TEST report                  │ VERIFY report
                        └──────────────────────────┴──────────────► MASTER ◄──────┘
                                                                       │
                                     PASS → master re-runs the gates, writes the Result note, sets the status, commits
                                     FAIL → back to IMPLEMENTER (or TESTER) with the failing output; 3 rounds max → BLOCKED
```

### 6.1 Roles

| Role | Does | Reads | Must not |
|---|---|---|---|
| **MASTER** (one per session; the main agent) | Picks the next step (`stages/README.md` §1, §5). Writes the brief. Starts the sub-agents. Reviews their reports against these rules. Re-runs the "Done when" commands **itself**. Decides PASS/FAIL. Writes the step's Result note. Updates §5 status. Commits. Answers sub-agent questions or asks the owner | everything | write or edit production code or tests; accept a report without re-running its commands; commit a step that is not PASS |
| **IMPLEMENTER** (sub-agent A) | Implements the brief's tasks in order, with step comments. Adds a missing shared widget or helper to its shared crate first, with a test. Runs `cargo xtask ci`. Reports | the brief, the `$SRC` files it lists, `ARCHITECTURE.md`, this file | write the step's acceptance tests; change a test or expected value; touch files outside the brief; commit |
| **TESTER** (sub-agent B) | Ports the `$SRC` tests the brief lists and writes the behaviour, edge and failure tests from the spec, at the level the brief gives. Shows them failing against the current code (or a stub) first. Updates E2E-REPORT rows. Reports | the brief, the `$SRC` tests and specs it lists, the public API (signatures) only | read `src/` of the crates under test; weaken a failing test; commit |
| **VERIFIER** (sub-agent C, separate worktree) | Runs every test and the "Done when" commands. Red-checks every new test (or ≥ 5 per step): smallest code break → RED → restore → GREEN. Runs the §4 edge cases. Flags weak assertions, sleeps, ignored tests and mocked units. Optionally runs `cargo mutants`. Reports a verdict per task | the brief, the diff, both reports | fix code or tests; commit |

### 6.2 Brief (master → sub-agents)

```markdown
# Brief · <step id> <title>   (round <n>)
- Goal: <one line from the phase file>
- Spec: <$SRC source files + docs to read; the behaviour in 3–6 bullets>
- Interface: <Rust signatures / commands / test ids defined BEFORE code (rule 5)>
- Tasks: 1. … 2. …   (from the phase file "Do" column, in order)
- Tests to port: <$SRC test files + case counts> → <Rust test files>; edge cases required: <list>
- Files allowed: <paths>   ·   Files that must not change: <paths>
- Done when: <commands with expected results, from the phase file>
- Out of scope: <…>
```

### 6.3 Sub-agent report (each sub-agent → master)

```markdown
# <ROLE> report · <step id> (round <n>)
- Files changed: <paths>                       (VERIFIER: none)
- Tasks: <per task: done / not done + why>
- Verification table (§4): | Task | Criteria | Method | Command | Result (verbatim) | Verdict |
- Red checks (TESTER, VERIFIER): <break → RED output → restore → GREEN output>
- Bugs found (with a failing test), assumptions, open questions
- NOT VERIFIED: <command + machine>
```

### 6.4 Master review checklist (before PASS)

1. The diff stays inside the brief's "Files allowed" (`git diff --stat`).
2. Read the diff against §1–§3: layers, safety, privacy, comments, no decisions in `render_*`, no new dependency
   without approval.
3. The tests come from the spec: `// Ported:` tags, hardcoded expected values, no mocked unit, no sleep, no
   `#[ignore]`.
4. The master runs `cargo xtask ci` and the step's "Done when" commands **itself**. It pastes the real output into
   the Result note.
5. The master does its own red check on 2 tests the VERIFIER did not pick.
6. Every task is PASS, or NOT VERIFIED with a command, which makes the step `PARTIAL`.
7. Update the E2E report, the step's Result note and the §5 status. Then commit one step per commit series
   (`Refs: <step>`).

### 6.5 When a sub-agent is stuck

- **Missing fact:** search `$SRC`, then `$ORIG`. If it is still missing, the sub-agent stops and reports the
  question with 2 options and a recommendation. The master answers it, or asks the owner.
- **A test looks wrong:** never change it. Report it with the `$SRC` evidence. The master decides, and asks the owner
  if needed.
- **3 failed rounds on the same error** → the master sets the step to `BLOCKED <first error line>` and takes the next
  step. A blocked step never ends the session.

### 6.6 Session start (master)

```sh
git status --short && git log --oneline -5     # foreign uncommitted files? leave them alone (§3.10)
cargo xtask ci 2>&1 | tail -5                  # green before starting; red = fix the regression first
```

Then pick the step, write the brief, and start IMPLEMENTER and TESTER in parallel (separate worktrees). Start
VERIFIER when both have reported.

### 6.7 Execution mode (owner's standing instruction)

The owner's instruction for the current work is **direct implementation**: one agent plans, writes the tests, implements,
verifies and commits each task, and **does not use or assign sub-agents**. §6.1-§6.6 describe the master + sub-agent
model; they apply again only when the owner switches back (decision RD8 in `resource/PLAN.md`). Everything else in this
file (the VERIFY and TESTING rules, the rules about evidence, the definition of done) applies in both modes. In direct
mode the red check of §5.9 and the re-run of the "Done when" commands are done by the same agent, so each is shown with
its real output in the step's Result note: a claim without output does not count.

---

## 7. Execution contract (resource plan, parity cards, and any step that needs a real-run proof)

Taken from the ShareX resource plan (Revision 4, with its review of the UI parity work) and checked against this project's
experience. `resource/PLAN.md` §10 and `parity/PLAN.md` apply it row by row.

| # | Rule | What it means in practice |
|---|---|---|
| EC1 | Every listed step, in the order given | A step is never skipped, merged, split without being listed, or dropped without the owner's written approval. A step has one state: `NOT STARTED`, `IN PROGRESS`, `DONE`, `PARTIAL <missing>`, `BLOCKED: <reason>`, `awaiting-verdict`, or `NOT VERIFIED (owner)` |
| EC2 | No substitution | The approach written in the card is the approach. A different approach or a workaround needs the owner's explicit approval first; an approach that looks impossible is reported with evidence and the owner is asked (a STOP) |
| EC3 | No extra work | No refactoring, no new feature, no cleanup beyond the step. Measurement aids that are not product code (tools outside the build) are the only addition |
| EC4 | Done means shown running | `cargo xtask ci` green, a green unit test or a green E2E suite is **necessary and never enough**. Every step names its **real-run proof**: the real app launched on `mac-primary` (a plain release build for absolute numbers; the e2e build, which is the same app with a control channel and OS fakes, for logic and relative numbers) and driven the way a user drives it, with OS tools reading the result. The verbatim output is pasted. Where the deliverable is a static check or a document, the real run is that tool on the real repository **plus a deliberate break that makes it fail** |
| EC5 | Red first | A new test is shown failing on the current code for the right reason, then green, then red-checked: break the implementation on purpose, show the test fail, restore, `diff -q` |
| EC6 | Before → after, same command | Every number a step claims has a "before" taken at the start of the step with the same command on the same machine, and an "after". No before, no pass |
| EC7 | Nothing is changed to pass | No gate, threshold, test, expected value, reference picture or baseline file is edited to turn a result green. A gate or an expected value changes only with the owner's answer, and **before** the results it judges |
| EC8 | Stop, never work around | The only places that may stop a script are in its STOP table. Any other failure is recorded in the step's detail with the failing command and its output; the step is never replaced by something that passes. **Two attempts**, then `BLOCKED: <reason>` and the next step |
| EC9 | The owner-run list is closed | Only the items of the plan's `NOT VERIFIED (owner)` table are left to the owner; everything else the agent runs itself |
| EC10 | Commits | One Conventional Commit per finished step (or listed sub-step), made when the step is finished, `Refs: <id>`, **no `Co-Authored-By:` and no AI trailer** (§2.1 rule 6 overrides any tool default). Pushing needs a separate instruction |
| EC11 | Regression sweep after a product change | A step that changes product code is not `DONE` until its **after** run also covers the other targets: the binary size, one idle run, the suites of the previous `DONE` step, and, if it touched `ui-kit`, `screens` or `shell`, `cargo xtask e2e --suite parity` + `cargo xtask parity` equal to `parity/STATUS.md`. A number worse than the plan's reproducibility band is a FAIL of the step; the fix is a new commit. Reason: in the UI parity work one change to a shared widget broke tests and pictures of other states and was found late |
| EC12 | A gate must prove it can fail | Every gate command a step names prints how many items it checked; **0 checked is not a pass**. A new check is shown failing on a deliberate break before anything relies on it |
| EC13 | A red the step cannot explain | Run it alone 10 times: 10 of 10 green is a flake, written to the plan's "Flakes" list with the command and the count, and the step goes on; any red among the 10 is a bug of the step. A flaky test is never wrapped in a retry, edited or ignored |
| EC14 | A measured gate near its limit | If the 3-run median of a hard gate lies within ±10 % of its limit, seven more runs are made (ten in all) before the verdict; the table shows min, median and max. The limit does not move |
| EC15 | Resume after a break | The state of a script is its status board. A new session reads §7 and the plan's rules, STOP table and pre-flight, then **only its row and its card**. Before the first command: `git status`, `git log -1`, and the pre-flight lines that read the machine (displays, disk, other processes) |

**Evidence block**, pasted for every real-run line: `step · criterion · command · verbatim output · verdict PASS | FAIL | NOT VERIFIED`.
A FAIL is not done: the fix is a new commit and the proof is run again from the start.
