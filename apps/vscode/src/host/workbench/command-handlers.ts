/**
 * The behaviour of every `gitext.*` command (G4: commands are the API). Handlers are plain methods that
 * take their collaborators by constructor, so `register-commands.ts` binds them to VS Code and the
 * tests drive them against real git repositories with a scripted `CommandUi`.
 *
 * Safety (CLAUDE.md rule 3): destructive or history-rewriting actions (force push, hard reset) ask for a
 * modal confirmation here, and the safe variants (force-with-lease, auto-stash on rebase pulls) are the
 * only ones offered; core services still apply their own guards.
 */
import { mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import type { RepoState } from "@gitext/core/domain";
import type { ForcePushMode, ResetMode } from "@gitext/core/git";
import type { InteractiveHooks } from "@gitext/core/interfaces";
import type { OperationResult } from "@gitext/core/engines";
import type { RepositorySession } from "@gitext/core/services";
import { canAbortOperation, canContinueOperation, hasUnresolvedConflicts } from "@gitext/core/domain";
import { isObjectIdLike } from "../../shared/service-contract.js";
import type { CommandUi, PickItem } from "./command-ui.js";
import { validateRefName } from "./command-ui.js";
import type { OperationOutcome, OperationRunner } from "../services/operation-runner.js";

/** The argument VS Code passes to a command run from a webview context menu (`data-vscode-context`). */
export interface CommitCommandArg {
  readonly id?: string;
}

export interface CommandEnvironment {
  readonly ui: CommandUi;
  readonly runner: OperationRunner;
  readonly hooks: () => InteractiveHooks;
  getSession(): RepositorySession | undefined;
}

type OperationAction = (session: RepositorySession) => Promise<OperationResult>;

/** Commit message temp file: core never accepts a raw `-m` string (shell and length issues). */
async function writeMessageFile(
  message: string,
): Promise<{ readonly path: string; cleanup(): Promise<void> }> {
  const dir = await mkdtemp(join(tmpdir(), "gitext-commit-"));
  const path = join(dir, "COMMIT_EDITMSG");
  await writeFile(path, message, "utf8");
  return { path, cleanup: () => rm(dir, { recursive: true, force: true }) };
}

/** `origin/feature/x` → `{ remote: "origin", branch: "feature/x" }`: the remote name never contains a slash. */
export function splitUpstream(
  upstream: string,
): { readonly remote: string; readonly branch: string } | undefined {
  const slash = upstream.indexOf("/");
  if (slash <= 0 || slash === upstream.length - 1) {
    return undefined;
  }
  return { remote: upstream.slice(0, slash), branch: upstream.slice(slash + 1) };
}

export class GitExtCommands {
  private readonly env: CommandEnvironment;

  constructor(env: CommandEnvironment) {
    this.env = env;
  }

  private requireSession(): RepositorySession | undefined {
    const session = this.env.getSession();
    if (session === undefined) {
      this.env.ui.error("GitExt: open a git repository first.");
    }
    return session;
  }

  private async run(
    label: string,
    session: RepositorySession,
    action: OperationAction,
  ): Promise<OperationOutcome> {
    return this.env.runner.run(label, session, () => action(session));
  }

  /** The commit a webview context-menu command was invoked for. */
  private commitIdOf(arg: CommitCommandArg | undefined): string | undefined {
    if (arg?.id === undefined) {
      this.env.ui.error("GitExt: select a commit in the Browse panel first.");
      return undefined;
    }
    // The id comes from a webview context menu: never splice anything but a hex id into git arguments
    if (!isObjectIdLike(arg.id)) {
      this.env.ui.error("GitExt: that is not a commit id.");
      return undefined;
    }
    return arg.id;
  }

  // ---- Remote operations ----

  async fetch(
    options: { readonly all?: boolean; readonly prune?: boolean } = {},
  ): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    if (session === undefined) {
      return undefined;
    }
    const label = options.all === true ? "Fetch all remotes" : "Fetch";
    return this.env.runner.run(label, session, (signal) =>
      session.remote.fetch(
        {
          ...(options.all === true ? { all: true } : {}),
          ...(options.prune === true ? { prune: true } : {}),
        },
        signal,
        this.env.hooks(),
      ),
    );
  }

  async pull(strategy: "merge" | "rebase"): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    if (session === undefined) {
      return undefined;
    }
    const branch = await session.repository.getCurrentBranch();
    if (branch === undefined) {
      this.env.ui.error("GitExt: HEAD is detached. Check out a branch before pulling.");
      return undefined;
    }
    const tracking = (await session.repository.getBranchTracking()).find((entry) => entry.name === branch);
    const target = tracking?.upstream === undefined ? undefined : splitUpstream(tracking.upstream);
    if (target === undefined) {
      this.env.ui.error(`GitExt: "${branch}" has no upstream branch. Push it first to publish it.`);
      return undefined;
    }
    const label = strategy === "rebase" ? "Pull (rebase)" : "Pull";
    return this.env.runner.run(label, session, (signal) =>
      // A rebase pull stashes and re-applies local changes itself instead of refusing: nothing is lost
      session.remote.pull(
        {
          remote: target.remote,
          branch: target.branch,
          strategy,
          ...(strategy === "rebase" ? { autoStash: true } : {}),
        },
        signal,
        this.env.hooks(),
      ),
    );
  }

  async push(force: ForcePushMode = "none"): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    if (session === undefined) {
      return undefined;
    }
    const branch = await session.repository.getCurrentBranch();
    if (branch === undefined) {
      this.env.ui.error("GitExt: HEAD is detached. Check out a branch before pushing.");
      return undefined;
    }
    if (force === "force-with-lease") {
      const confirmed = await this.env.ui.confirm({
        message: `Force-push "${branch}" with lease?`,
        detail: "The remote branch is overwritten only if nobody else pushed to it since your last fetch.",
        confirmLabel: "Push (Force with Lease)",
      });
      if (!confirmed) {
        return undefined;
      }
    }
    const tracking = (await session.repository.getBranchTracking()).find((entry) => entry.name === branch);
    const upstream = tracking?.upstream === undefined ? undefined : splitUpstream(tracking.upstream);
    if (upstream !== undefined) {
      return this.env.runner.run("Push", session, (signal) =>
        session.remote.push(
          { remote: upstream.remote, fromBranch: branch, toBranch: upstream.branch, force },
          signal,
          this.env.hooks(),
        ),
      );
    }
    // First push of a new branch: publish it and set the upstream
    const remote = await this.chooseRemote(session);
    if (remote === undefined) {
      return undefined;
    }
    const confirmed = await this.env.ui.confirm({
      message: `Publish "${branch}" to ${remote}?`,
      detail: `The branch has no upstream. It will be pushed to ${remote}/${branch} and tracked.`,
      confirmLabel: "Publish",
    });
    if (!confirmed) {
      return undefined;
    }
    return this.env.runner.run("Push", session, (signal) =>
      session.remote.push(
        { remote, fromBranch: branch, toBranch: branch, force, track: true },
        signal,
        this.env.hooks(),
      ),
    );
  }

  private async chooseRemote(session: RepositorySession): Promise<string | undefined> {
    const remotes = await session.repository.getRemotes();
    if (remotes.length === 0) {
      this.env.ui.error("GitExt: this repository has no remote. Add one with `git remote add`.");
      return undefined;
    }
    const first = remotes[0];
    if (remotes.length === 1 && first !== undefined) {
      return first.name;
    }
    return this.env.ui.pick(
      "Push to which remote?",
      remotes.map((remote) => ({ label: remote.name, description: remote.fetchUrl, value: remote.name })),
    );
  }

  // ---- Commit ----

  async commit(options: { readonly amend?: boolean } = {}): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    if (session === undefined) {
      return undefined;
    }
    const amend = options.amend === true;
    const snapshot = await session.status.refresh(true);
    const changed = snapshot.files.filter((file) => !file.isIgnored && !file.isStatusOnly);
    if (changed.length === 0 && !amend) {
      this.env.ui.info("GitExt: there are no changes to commit.");
      return undefined;
    }
    const stagedPaths = new Set(changed.filter((file) => file.staged === "index").map((file) => file.name));
    const items: PickItem<string>[] = [];
    for (const file of changed) {
      // A file with staged and unstaged parts is listed once
      if (!items.some((item) => item.value === file.name)) {
        // With something staged only that is preselected (the user prepared it); with nothing staged, everything is
        items.push({
          label: file.name,
          description: describeStatus(file),
          value: file.name,
          picked: stagedPaths.size === 0 || stagedPaths.has(file.name),
        });
      }
    }
    let chosen: readonly string[] = [];
    if (items.length > 0) {
      const picked = await this.env.ui.pickMany(
        amend ? "Files to include in the amended commit" : "Files to commit",
        items,
        "Select the files to include",
      );
      if (picked === undefined) {
        return undefined;
      }
      chosen = picked;
    }
    if (chosen.length === 0 && !amend) {
      this.env.ui.info("GitExt: no files selected, nothing committed.");
      return undefined;
    }
    const previousMessage = amend ? await this.lastCommitMessage(session) : "";
    const message = await this.env.ui.askText({
      title: amend ? "Amend commit" : "Commit",
      prompt: "Commit message",
      value: previousMessage,
      placeHolder: "Describe the change",
      validate: (text) => (text.trim().length === 0 ? "A commit message is required." : undefined),
    });
    if (message === undefined) {
      return undefined;
    }
    const messageFile = await writeMessageFile(message);
    try {
      return await this.env.runner.run(amend ? "Amend commit" : "Commit", session, async (signal) => {
        // The staging area is made to match the choice exactly: unchosen staged files are unstaged, chosen ones staged
        const toStage = chosen.filter((path) => !stagedPaths.has(path));
        const toUnstage = [...stagedPaths].filter((path) => !chosen.includes(path));
        if (toUnstage.length > 0) {
          await session.staging.unstageFiles(toUnstage, signal);
        }
        if (toStage.length > 0) {
          const staged = await session.staging.stageFiles(toStage, signal);
          if (staged.kind !== "succeeded") {
            return staged;
          }
        }
        return session.commit.commit(
          { message, messageFile: messageFile.path, ...(amend ? { amend: true } : {}) },
          signal,
        );
      });
    } finally {
      await messageFile.cleanup();
    }
  }

  private async lastCommitMessage(session: RepositorySession): Promise<string> {
    const id = await session.info.resolveRevision("HEAD");
    if (id === undefined) {
      return "";
    }
    const details = await session.info.getCommitDetails(id);
    return details.revision?.body ?? details.revision?.subject ?? "";
  }

  // ---- Branches, tags, checkout ----

  async checkoutBranch(): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    if (session === undefined) {
      return undefined;
    }
    const [locals, remotes, current] = await Promise.all([
      session.refs.getBranches(),
      session.refs.getRemoteBranches(),
      session.repository.getCurrentBranch(),
    ]);
    const items: PickItem<{ readonly name: string; readonly isRemote: boolean }>[] = [
      ...locals.map((ref) => ({
        label: ref.name,
        description: ref.name === current ? "current" : "",
        value: { name: ref.name, isRemote: false },
      })),
      ...remotes
        .filter((ref) => !ref.name.endsWith("/HEAD"))
        .map((ref) => ({
          label: ref.name,
          description: "remote",
          value: { name: ref.name, isRemote: true },
        })),
    ];
    const choice = await this.env.ui.pick("Checkout branch", items, "Select a branch to check out");
    if (choice === undefined) {
      return undefined;
    }
    if (choice.isRemote) {
      // `origin/feature` becomes a new local `feature` that tracks it
      const slash = choice.name.indexOf("/");
      const localName = choice.name.slice(slash + 1);
      return this.run(`Checkout ${choice.name}`, session, (s) =>
        s.checkout.checkoutBranch(choice.name, { remote: true, newBranchName: localName }),
      );
    }
    return this.run(`Checkout ${choice.name}`, session, (s) => s.checkout.checkoutBranch(choice.name));
  }

  async checkoutBranchByName(name: string): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    if (session === undefined) {
      return undefined;
    }
    const remotes = await session.refs.getRemoteBranches();
    const isRemote = remotes.some((ref) => ref.name === name);
    if (isRemote) {
      const localName = name.slice(name.indexOf("/") + 1);
      return this.run(`Checkout ${name}`, session, (s) =>
        s.checkout.checkoutBranch(name, { remote: true, newBranchName: localName }),
      );
    }
    return this.run(`Checkout ${name}`, session, (s) => s.checkout.checkoutBranch(name));
  }

  async createBranch(): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    if (session === undefined) {
      return undefined;
    }
    const name = await this.env.ui.askText({
      title: "Create branch",
      prompt: "New branch name (created from HEAD and checked out)",
      validate: validateRefName,
    });
    if (name === undefined) {
      return undefined;
    }
    return this.run(`Create branch ${name.trim()}`, session, (s) =>
      s.branch.createBranch(name.trim(), "HEAD", true),
    );
  }

  async createBranchAt(arg: CommitCommandArg | undefined): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    const id = this.commitIdOf(arg);
    if (session === undefined || id === undefined) {
      return undefined;
    }
    const name = await this.env.ui.askText({
      title: `Create branch at ${id.slice(0, 7)}`,
      prompt: "New branch name (checked out after creation)",
      validate: validateRefName,
    });
    if (name === undefined) {
      return undefined;
    }
    return this.run(`Create branch ${name.trim()}`, session, (s) =>
      s.branch.createBranch(name.trim(), id, true),
    );
  }

  async createTagAt(arg: CommitCommandArg | undefined): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    const id = this.commitIdOf(arg);
    if (session === undefined || id === undefined) {
      return undefined;
    }
    const name = await this.env.ui.askText({
      title: `Create tag at ${id.slice(0, 7)}`,
      prompt: "Tag name",
      validate: validateRefName,
    });
    if (name === undefined) {
      return undefined;
    }
    return this.run(`Create tag ${name.trim()}`, session, (s) =>
      s.tag.createTag(name.trim(), id, { operation: "lightweight" }),
    );
  }

  async checkoutRevision(arg: CommitCommandArg | undefined): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    const id = this.commitIdOf(arg);
    if (session === undefined || id === undefined) {
      return undefined;
    }
    return this.run(`Checkout ${id.slice(0, 7)}`, session, (s) => s.checkout.checkoutRevision(id));
  }

  // ---- History actions ----

  async cherryPick(arg: CommitCommandArg | undefined): Promise<OperationOutcome | undefined> {
    return this.applyCommit(arg, "Cherry-pick", (session, id, mainline) =>
      session.cherryPick.cherryPick(id, {
        commit: true,
        ...(mainline === undefined ? {} : { mainlineParent: mainline }),
      }),
    );
  }

  async revert(arg: CommitCommandArg | undefined): Promise<OperationOutcome | undefined> {
    return this.applyCommit(arg, "Revert", (session, id, mainline) =>
      session.revert.revert(id, {
        autoCommit: true,
        ...(mainline === undefined ? {} : { mainlineParent: mainline }),
      }),
    );
  }

  /** Cherry-pick/revert share the merge-commit question: which parent is the mainline? */
  private async applyCommit(
    arg: CommitCommandArg | undefined,
    verb: string,
    action: (
      session: RepositorySession,
      id: string,
      mainlineParent: number | undefined,
    ) => Promise<OperationResult>,
  ): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    const id = this.commitIdOf(arg);
    if (session === undefined || id === undefined) {
      return undefined;
    }
    const details = await session.info.getCommitDetails(id as never);
    const parents = details.revision?.parentIds ?? [];
    let mainline: number | undefined;
    if (parents.length > 1) {
      mainline = await this.env.ui.pick(
        `${verb}: ${id.slice(0, 7)} is a merge commit`,
        parents.map((parent, index) => ({
          label: `Parent ${index + 1}`,
          description: parent.slice(0, 7),
          value: index + 1,
        })),
        "Which parent is the mainline?",
      );
      if (mainline === undefined) {
        return undefined;
      }
    }
    const confirmed = await this.env.ui.confirm({
      message: `${verb} ${id.slice(0, 7)} onto the current branch?`,
      detail: `${details.revision?.subject ?? ""}`,
      confirmLabel: verb,
    });
    if (!confirmed) {
      return undefined;
    }
    return this.run(`${verb} ${id.slice(0, 7)}`, session, (s) => action(s, id, mainline));
  }

  async resetCurrentBranch(arg: CommitCommandArg | undefined): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    const id = this.commitIdOf(arg);
    if (session === undefined || id === undefined) {
      return undefined;
    }
    const mode = await this.env.ui.pick<ResetMode>(
      `Reset current branch to ${id.slice(0, 7)}`,
      [
        { label: "Soft", description: "keep index and working tree", value: "soft" },
        { label: "Mixed", description: "keep working tree, reset index", value: "mixed" },
        { label: "Hard", description: "discard all local changes", value: "hard" },
      ],
      "How should the reset treat your changes?",
    );
    if (mode === undefined) {
      return undefined;
    }
    if (mode === "hard") {
      // Hard reset throws away uncommitted work: always an explicit, modal confirmation (rule 3)
      const confirmed = await this.env.ui.confirm({
        message: `Hard reset to ${id.slice(0, 7)}?`,
        detail: "All uncommitted changes in tracked files will be lost. This cannot be undone.",
        confirmLabel: "Hard Reset",
      });
      if (!confirmed) {
        return undefined;
      }
    }
    return this.run(`Reset (${mode}) to ${id.slice(0, 7)}`, session, (s) =>
      s.reset.reset(mode, { commit: id }),
    );
  }

  async merge(): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    if (session === undefined) {
      return undefined;
    }
    const [locals, remotes, current] = await Promise.all([
      session.refs.getBranches(),
      session.refs.getRemoteBranches(),
      session.repository.getCurrentBranch(),
    ]);
    const names = [
      ...locals.map((ref) => ref.name),
      ...remotes.filter((ref) => !ref.name.endsWith("/HEAD")).map((ref) => ref.name),
    ].filter((name) => name !== current);
    const branch = await this.env.ui.pick(
      "Merge into the current branch",
      names.map((name) => ({ label: name, value: name })),
      "Select the branch to merge",
    );
    if (branch === undefined) {
      return undefined;
    }
    return this.run(`Merge ${branch}`, session, (s) => s.merge.merge(branch));
  }

  // ---- In-progress operations ----

  async continueOperation(): Promise<OperationOutcome | undefined> {
    return this.settleOperation("continue");
  }

  async abortOperation(): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    if (session === undefined) {
      return undefined;
    }
    const state = await session.repository.getState();
    if (!canAbortOperation(state)) {
      this.env.ui.info("GitExt: no operation in progress to abort.");
      return undefined;
    }
    // Aborting discards the operation's progress, so it is confirmed like any destructive action
    const confirmed = await this.env.ui.confirm({
      message: `Abort the ${state.kind} in progress?`,
      detail: "Changes made by the operation so far are discarded.",
      confirmLabel: "Abort",
    });
    if (!confirmed) {
      return undefined;
    }
    return this.run(`Abort ${state.kind}`, session, (s) => operationCall(s, state, "abort"));
  }

  private async settleOperation(kind: "continue"): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    if (session === undefined) {
      return undefined;
    }
    const state = await session.repository.getState();
    // Git refuses to continue with unmerged files; say so up front instead of running a command that must fail
    if (!canContinueOperation(state) || hasUnresolvedConflicts(state)) {
      this.env.ui.info(
        "GitExt: nothing to continue. Resolve conflicts first, or no operation is in progress.",
      );
      return undefined;
    }
    return this.run(`Continue ${state.kind}`, session, (s) => operationCall(s, state, kind));
  }

  // ---- Clipboard ----

  async copyCommitHash(arg: CommitCommandArg | undefined): Promise<void> {
    const id = this.commitIdOf(arg);
    if (id !== undefined) {
      await this.env.ui.copyToClipboard(id);
    }
  }

  async copyCommitSubject(arg: CommitCommandArg | undefined): Promise<void> {
    const session = this.requireSession();
    const id = this.commitIdOf(arg);
    if (session === undefined || id === undefined) {
      return;
    }
    const details = await session.info.getCommitDetails(id as never);
    await this.env.ui.copyToClipboard(details.revision?.subject ?? "");
  }
}

function describeStatus(file: {
  readonly isNew: boolean;
  readonly isDeleted: boolean;
  readonly isRenamed: boolean;
  readonly isUnmerged: boolean;
  readonly staged: string;
}): string {
  const parts: string[] = [];
  if (file.isUnmerged) {
    parts.push("conflict");
  } else if (file.isNew) {
    parts.push("new");
  } else if (file.isDeleted) {
    parts.push("deleted");
  } else if (file.isRenamed) {
    parts.push("renamed");
  } else {
    parts.push("modified");
  }
  if (file.staged === "index") {
    parts.push("staged");
  }
  return parts.join(", ");
}

/** The continue/abort call of the operation named by `state`; bisect and "clean" have none. */
function operationCall(
  session: RepositorySession,
  state: RepoState,
  action: "continue" | "abort",
): Promise<OperationResult> {
  switch (state.kind) {
    case "merging":
      return action === "continue" ? session.merge.continue() : session.merge.abort();
    case "rebasing":
    case "rebasing-interactive":
      return action === "continue" ? session.rebase.continue() : session.rebase.abort();
    case "cherry-picking":
      return action === "continue" ? session.cherryPick.continue() : session.cherryPick.abort();
    case "reverting":
      return action === "continue" ? session.revert.continue() : session.revert.abort();
    case "applying-mailbox":
      return action === "continue" ? session.applyMailbox.continue() : session.applyMailbox.abort();
    case "bisecting":
      return session.bisect.stop();
    case "clean":
      return Promise.resolve({
        kind: "failed",
        stdout: "",
        stderr: "No operation is in progress.",
        exitCode: 1,
      });
  }
}
