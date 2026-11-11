/**
 * The Browse window's own commands: everything the grid context menu, the toolbar, the commit pane and the
 * file lists offer that `GitExtCommands` does not (desktop `grid-context-menu.ts`, `toolbars.tsx`,
 * `commands.tsx`). Like `GitExtCommands`, handlers take their collaborators by constructor so the tests run
 * them against real repositories with a scripted `CommandUi` and a recording `WorkbenchActions`.
 *
 * Arguments come from three places: a webview context menu (`data-vscode-context`: the row's id, the selected
 * ids, a file), the palette or a keybinding (no argument: the grid's selection is used), or another command.
 * Ids and paths are re-checked here before anything reaches git: the webview is not trusted.
 *
 * Safety (CLAUDE.md rule 3): resetting changes, force-deleting a branch, dropping a stash, moving another
 * branch and the bisect/stash/reset flows that can lose work ask for a modal confirmation first.
 */
import { appendFile, mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import type { GitRef } from "@gitext/core/domain";
import type { OperationResult } from "@gitext/core/engines";
import type { RepositorySession } from "@gitext/core/services";
import {
  isObjectIdLike,
  isSafeRelativePath,
  type BrowseRequest,
  type ChangedFileModel,
  type FileTarget,
} from "../../shared/service-contract.js";
import type { OperationOutcome, OperationRunner } from "../services/operation-runner.js";
import { groupRefsByCommit } from "../services/view-models.js";
import type { CommandUi, PickItem } from "./command-ui.js";
import { validateRefName } from "./command-ui.js";
import type { DiffPlan } from "./diff-plan.js";
import { planDiff } from "./diff-plan.js";

/** What a webview context menu passes: the row (and the whole selection when several rows are selected). */
export interface BrowseCommandArg {
  readonly id?: string;
  readonly ids?: readonly string[];
  /** A file row of the changed-files list. */
  readonly fileTarget?: FileTarget;
}

/** The VS Code side of the Browse window the commands drive (implemented in `extension-host.ts`). */
export interface WorkbenchActions {
  /** Asks the Browse grid to move, search or filter (opens the panel when it is closed). */
  browse(request: BrowseRequest): void;
  /** The grid's selection, primary first (from `setSelection`). */
  selection(): readonly string[];
  /** One multi-file diff editor (`vscode.changes`) with a diff per file. */
  openDiffs(session: RepositorySession, title: string, plans: readonly DiffPlan[]): Promise<void>;
  /** A file at a revision, read-only, optionally at a line (1-based). */
  openRevisionFile(session: RepositorySession, ref: string, path: string, line?: number): Promise<void>;
  /** A save dialog; `undefined` when dismissed. */
  pickSaveFile(
    title: string,
    defaultPath: string,
    filters: Readonly<Record<string, readonly string[]>>,
  ): Promise<string | undefined>;
  openTerminal(cwd: string): void;
  revealInOS(path: string): Promise<void>;
  showCommandLog(): void;
  /** Opens a working-tree file (conflict resolution, "open file"). */
  openWorkingFile(session: RepositorySession, path: string): Promise<void>;
}

export interface BrowseCommandEnvironment {
  readonly ui: CommandUi;
  readonly runner: OperationRunner;
  readonly workbench: WorkbenchActions;
  getSession(): RepositorySession | undefined;
}

/** Copies of the five pieces of a commit the Copy ▸ submenu offers. */
export type CopyPart = "hash" | "shortHash" | "subject" | "message" | "author" | "date";

/** A temp file holding `text`, for git commands that read a message from a file (core never takes `-m`). */
async function withMessageFile<T>(text: string, use: (path: string) => Promise<T>): Promise<T> {
  const dir = await mkdtemp(join(tmpdir(), "gitext-message-"));
  const path = join(dir, "MESSAGE");
  await writeFile(path, text, "utf8");
  try {
    return await use(path);
  } finally {
    await rm(dir, { recursive: true, force: true });
  }
}

function short(id: string): string {
  return id.slice(0, 7);
}

export class BrowseCommands {
  private readonly env: BrowseCommandEnvironment;

  constructor(env: BrowseCommandEnvironment) {
    this.env = env;
  }

  // ---- Shared helpers ----

  private requireSession(): RepositorySession | undefined {
    const session = this.env.getSession();
    if (session === undefined) {
      this.env.ui.error("GitExt: open a git repository first.");
    }
    return session;
  }

  private run(
    label: string,
    session: RepositorySession,
    action: (signal: AbortSignal) => Promise<OperationResult>,
  ): Promise<OperationOutcome> {
    return this.env.runner.run(label, session, action);
  }

  /**
   * The commits a command acts on: the context menu's selection, else its row, else the grid's selection.
   * Anything that is not a hex id is dropped (and reported when nothing is left).
   */
  idsOf(arg: BrowseCommandArg | undefined): readonly string[] {
    const fromArg =
      arg?.ids !== undefined && arg.ids.length > 0 ? arg.ids : arg?.id === undefined ? [] : [arg.id];
    const candidates = fromArg.length > 0 ? fromArg : this.env.workbench.selection();
    // A context menu passes whatever the webview put in `data-vscode-context`: only hex ids go on to git
    return candidates.filter((id) => isObjectIdLike(id));
  }

  private firstId(arg: BrowseCommandArg | undefined): string | undefined {
    const id = this.idsOf(arg)[0];
    if (id === undefined) {
      this.env.ui.error("GitExt: select a commit in the Browse panel first.");
    }
    return id;
  }

  private async refsAt(session: RepositorySession, id: string): Promise<readonly GitRef[]> {
    const refs = await session.refs.getRefs();
    // An abbreviated id from a context menu still matches the full ids of the refs
    const grouped = groupRefsByCommit(refs);
    for (const [commit, list] of grouped) {
      if (commit.startsWith(id)) {
        return list;
      }
    }
    return [];
  }

  /** One name from `names`: none → `undefined` (and `emptyMessage`), one → it, several → a pick. */
  private async chooseName(
    names: readonly string[],
    title: string,
    emptyMessage: string,
  ): Promise<string | undefined> {
    if (names.length === 0) {
      this.env.ui.info(emptyMessage);
      return undefined;
    }
    if (names.length === 1) {
      return names[0];
    }
    return this.env.ui.pick(
      title,
      names.map((name) => ({ label: name, value: name })),
    );
  }

  // ---- Copy ▸ ----

  async copy(arg: BrowseCommandArg | undefined, part: CopyPart): Promise<void> {
    const session = this.requireSession();
    const ids = this.idsOf(arg);
    if (session === undefined || ids.length === 0) {
      this.reportNoSelection(ids);
      return;
    }
    const texts: string[] = [];
    for (const id of ids) {
      texts.push(await this.describePart(session, id, part));
    }
    // Several selected commits are copied one per line, newest first as listed
    await this.env.ui.copyToClipboard(texts.join("\n"));
  }

  private reportNoSelection(ids: readonly string[]): void {
    if (ids.length === 0) {
      this.env.ui.error("GitExt: select a commit in the Browse panel first.");
    }
  }

  private async describePart(session: RepositorySession, id: string, part: CopyPart): Promise<string> {
    // The plain hash needs no git call (and works for any id the grid shows)
    if (part === "hash" || part === "shortHash") {
      const full = (await session.info.resolveRevision(id)) ?? id;
      return part === "hash" ? full : short(full);
    }
    const revision = (await session.info.getCommitDetails(id as never)).revision;
    switch (part) {
      case "subject":
        return revision?.subject ?? "";
      case "message":
        return revision?.body ?? revision?.subject ?? "";
      case "author":
        return `${revision?.author ?? ""} <${revision?.authorEmail ?? ""}>`;
      case "date":
        return new Date((revision?.authorUnixTime ?? 0) * 1000).toLocaleString();
    }
  }

  /** "Copy commit info" of the commit pane (desktop `buildCopyText`). */
  async copyCommitInfo(arg: BrowseCommandArg | undefined): Promise<void> {
    const session = this.requireSession();
    const id = this.firstId(arg);
    if (session === undefined || id === undefined) {
      return;
    }
    const revision = (await session.info.getCommitDetails(id as never)).revision;
    if (revision === undefined) {
      return;
    }
    const text = [
      `Author:      ${revision.author ?? ""} <${revision.authorEmail ?? ""}>`,
      `Date:        ${new Date(revision.authorUnixTime * 1000).toLocaleString()}`,
      `Commit hash: ${revision.objectId}`,
      "",
      revision.body ?? revision.subject,
    ].join("\n");
    await this.env.ui.copyToClipboard(text);
  }

  /** Copies the name of a branch or tag on the commit (picked when there are several). */
  async copyRefName(arg: BrowseCommandArg | undefined): Promise<void> {
    const session = this.requireSession();
    const id = this.firstId(arg);
    if (session === undefined || id === undefined) {
      return;
    }
    const refs = (await this.refsAt(session, id)).filter(
      (ref) => ref.kind === "head" || ref.kind === "remote" || ref.kind === "tag",
    );
    const name = await this.chooseName(
      refs.map((ref) => ref.name),
      "Copy which name?",
      "GitExt: no branch or tag points at this commit.",
    );
    if (name !== undefined) {
      await this.env.ui.copyToClipboard(name);
    }
  }

  // ---- Branches at a commit ----

  /** Checks out a branch that points at the commit: a local one directly, a remote one as a new tracking branch. */
  async checkoutBranchAt(arg: BrowseCommandArg | undefined): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    const id = this.firstId(arg);
    if (session === undefined || id === undefined) {
      return undefined;
    }
    const current = await session.repository.getCurrentBranch();
    const refs = await this.refsAt(session, id);
    const candidates = refs.filter(
      (ref) =>
        (ref.kind === "head" && ref.name !== current) ||
        (ref.kind === "remote" && !ref.name.endsWith("/HEAD")),
    );
    const name = await this.chooseName(
      candidates.map((ref) => ref.name),
      "Checkout which branch?",
      "GitExt: no other branch points at this commit.",
    );
    const ref = candidates.find((candidate) => candidate.name === name);
    if (ref === undefined) {
      return undefined;
    }
    if (ref.kind === "remote") {
      // `origin/feature` becomes a local `feature` that tracks it, unless one exists already
      const localName = ref.name.slice(ref.remote.length + 1);
      const locals = await session.refs.getBranches();
      if (locals.some((local) => local.name === localName)) {
        return this.run(`Checkout ${localName}`, session, (signal) =>
          session.checkout.checkoutBranch(localName, {}, signal),
        );
      }
      return this.run(`Checkout ${ref.name}`, session, (signal) =>
        session.checkout.checkoutBranch(ref.name, { remote: true, newBranchName: localName }, signal),
      );
    }
    return this.run(`Checkout ${ref.name}`, session, (signal) =>
      session.checkout.checkoutBranch(ref.name, {}, signal),
    );
  }

  /** A local branch: the one(s) at the commit from a context menu, any local branch from the palette. */
  private async chooseLocalBranch(
    session: RepositorySession,
    arg: BrowseCommandArg | undefined,
    title: string,
    exclude: string | undefined,
  ): Promise<string | undefined> {
    const id = this.idsOf(arg)[0];
    const names =
      id === undefined
        ? (await session.refs.getBranches()).map((ref) => ref.name)
        : (await this.refsAt(session, id)).filter((ref) => ref.kind === "head").map((ref) => ref.name);
    return this.chooseName(
      names.filter((name) => name !== exclude),
      title,
      "GitExt: there is no such local branch here.",
    );
  }

  async renameBranch(arg: BrowseCommandArg | undefined): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    if (session === undefined) {
      return undefined;
    }
    const name = await this.chooseLocalBranch(session, arg, "Rename which branch?", undefined);
    if (name === undefined) {
      return undefined;
    }
    const newName = await this.env.ui.askText({
      title: `Rename branch ${name}`,
      prompt: "New name",
      value: name,
      validate: validateRefName,
    });
    if (newName === undefined || newName.trim() === name) {
      return undefined;
    }
    return this.run(`Rename ${name}`, session, (signal) =>
      session.branch.renameBranch(name, newName.trim(), signal),
    );
  }

  /**
   * Deletes a local branch (never the checked-out one). A branch that is not merged yet is only force-deleted
   * after a second, explicit confirmation: its commits may be lost (rule 3).
   */
  async deleteBranch(arg: BrowseCommandArg | undefined): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    if (session === undefined) {
      return undefined;
    }
    const current = await session.repository.getCurrentBranch();
    const name = await this.chooseLocalBranch(session, arg, "Delete which branch?", current);
    if (name === undefined) {
      return undefined;
    }
    const confirmed = await this.env.ui.confirm({
      message: `Delete branch "${name}"?`,
      confirmLabel: "Delete",
    });
    if (!confirmed) {
      return undefined;
    }
    const outcome = await this.run(`Delete ${name}`, session, (signal) =>
      session.branch.deleteBranches([name], {}, signal),
    );
    // `git branch -d` refuses an unmerged branch: offer the force delete, spelled out, instead of failing silently
    if (outcome.kind === "failed" && /not fully merged/i.test(outcome.message)) {
      const force = await this.env.ui.confirm({
        message: `"${name}" is not fully merged. Delete it anyway?`,
        detail: "Commits only reachable from this branch will no longer be listed and may be lost.",
        confirmLabel: "Force Delete",
      });
      if (force) {
        return this.run(`Delete ${name}`, session, (signal) =>
          session.branch.deleteBranches([name], { force: true }, signal),
        );
      }
    }
    return outcome;
  }

  /**
   * "Reset another branch to here": moves a local branch (not the checked-out one) to the commit, as the
   * desktop's `ResetAnotherBranchDialog` (`git branch -f`). Confirmed: the branch's newer commits leave it.
   */
  async resetAnotherBranch(arg: BrowseCommandArg | undefined): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    const id = this.firstId(arg);
    if (session === undefined || id === undefined) {
      return undefined;
    }
    const current = await session.repository.getCurrentBranch();
    const names = (await session.refs.getBranches())
      .map((ref) => ref.name)
      .filter((name) => name !== current);
    const name = await this.chooseNameAlways(names, `Reset which branch to ${short(id)}?`);
    if (name === undefined) {
      return undefined;
    }
    const confirmed = await this.env.ui.confirm({
      message: `Reset "${name}" to ${short(id)}?`,
      detail: "Commits on the branch after this one are no longer on it.",
      confirmLabel: "Reset Branch",
    });
    if (!confirmed) {
      return undefined;
    }
    return this.run(`Reset ${name} to ${short(id)}`, session, (signal) =>
      session.branch.createBranch(name, id, false, signal, true),
    );
  }

  /** Like `chooseName` but always a pick (the user must see which branch moves). */
  private async chooseNameAlways(names: readonly string[], title: string): Promise<string | undefined> {
    if (names.length === 0) {
      this.env.ui.info("GitExt: there is no other local branch.");
      return undefined;
    }
    return this.env.ui.pick(
      title,
      names.map((name) => ({ label: name, value: name })),
    );
  }

  /** "Merge into current branch…": the branch at the commit (or the commit itself), with the desktop's options. */
  async mergeInto(arg: BrowseCommandArg | undefined): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    const id = this.firstId(arg);
    if (session === undefined || id === undefined) {
      return undefined;
    }
    const current = await session.repository.getCurrentBranch();
    if (current === undefined) {
      this.env.ui.error("GitExt: HEAD is detached. Check out the branch to merge into first.");
      return undefined;
    }
    const refs = (await this.refsAt(session, id)).filter(
      (ref) =>
        (ref.kind === "head" && ref.name !== current) ||
        (ref.kind === "remote" && !ref.name.endsWith("/HEAD")),
    );
    // Merging a branch name gives the merge commit a readable message; a bare commit is merged by id
    const targets: PickItem<string>[] = [
      ...refs.map((ref) => ({ label: ref.name, value: ref.name })),
      { label: short(id), description: "this commit", value: id },
    ];
    const target =
      targets.length === 1 ? id : await this.env.ui.pick(`Merge into ${current}`, targets, "What to merge");
    if (target === undefined) {
      return undefined;
    }
    const mode = await this.env.ui.pick(
      `Merge ${target.length === 40 ? short(target) : target} into ${current}`,
      [
        { label: "Merge", description: "fast-forward when possible", value: "default" as const },
        {
          label: "Merge (no fast-forward)",
          description: "always create a merge commit",
          value: "no-ff" as const,
        },
        {
          label: "Squash",
          description: "stage the changes as one commit, without committing",
          value: "squash" as const,
        },
      ],
    );
    if (mode === undefined) {
      return undefined;
    }
    return this.run(`Merge ${target.length === 40 ? short(target) : target}`, session, (signal) =>
      session.merge.merge(
        target,
        mode === "no-ff" ? { allowFastForward: false } : mode === "squash" ? { squash: true } : {},
        signal,
      ),
    );
  }

  /** "Push branch…": pushes a local branch at the commit to its upstream, or publishes it. */
  async pushBranch(arg: BrowseCommandArg | undefined): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    if (session === undefined) {
      return undefined;
    }
    const name = await this.chooseLocalBranch(session, arg, "Push which branch?", undefined);
    if (name === undefined) {
      return undefined;
    }
    const tracking = (await session.repository.getBranchTracking()).find((entry) => entry.name === name);
    const slash = tracking?.upstream?.indexOf("/") ?? -1;
    if (tracking?.upstream !== undefined && slash > 0) {
      const upstream = tracking.upstream;
      return this.run(`Push ${name}`, session, (signal) =>
        session.remote.push(
          {
            remote: upstream.slice(0, slash),
            fromBranch: name,
            toBranch: upstream.slice(slash + 1),
            force: "none",
          },
          signal,
        ),
      );
    }
    const remotes = await session.repository.getRemotes();
    const remote = await this.chooseName(
      remotes.map((entry) => entry.name),
      "Push to which remote?",
      "GitExt: this repository has no remote.",
    );
    if (remote === undefined) {
      return undefined;
    }
    const confirmed = await this.env.ui.confirm({
      message: `Publish "${name}" to ${remote}?`,
      detail: `It will be pushed to ${remote}/${name} and tracked.`,
      confirmLabel: "Publish",
    });
    if (!confirmed) {
      return undefined;
    }
    return this.run(`Push ${name}`, session, (signal) =>
      session.remote.push({ remote, fromBranch: name, toBranch: name, force: "none", track: true }, signal),
    );
  }

  // ---- Tags ----

  /** Creates a lightweight or annotated tag at the commit (desktop `CreateTagDialog`). */
  async createTag(arg: BrowseCommandArg | undefined): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    const id = this.firstId(arg);
    if (session === undefined || id === undefined) {
      return undefined;
    }
    const name = await this.env.ui.askText({
      title: `Create tag at ${short(id)}`,
      prompt: "Tag name",
      validate: validateRefName,
    });
    if (name === undefined) {
      return undefined;
    }
    const kind = await this.env.ui.pick(`Tag ${name.trim()}`, [
      { label: "Lightweight tag", value: "lightweight" as const },
      { label: "Annotated tag", description: "with a message", value: "annotate" as const },
    ]);
    if (kind === undefined) {
      return undefined;
    }
    if (kind === "lightweight") {
      return this.run(`Create tag ${name.trim()}`, session, (signal) =>
        session.tag.createTag(name.trim(), id, { operation: "lightweight" }, signal),
      );
    }
    const message = await this.env.ui.askText({
      title: `Annotated tag ${name.trim()}`,
      prompt: "Tag message",
      validate: (text) => (text.trim().length === 0 ? "A message is required." : undefined),
    });
    if (message === undefined) {
      return undefined;
    }
    return withMessageFile(message, (file) =>
      this.run(`Create tag ${name.trim()}`, session, (signal) =>
        session.tag.createTag(name.trim(), id, { operation: "annotate", messageFile: file }, signal),
      ),
    );
  }

  /** Deletes a tag at the commit (from the palette: any tag). Local only; confirmed. */
  async deleteTag(arg: BrowseCommandArg | undefined): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    if (session === undefined) {
      return undefined;
    }
    const id = this.idsOf(arg)[0];
    const refs = id === undefined ? await session.refs.getRefs() : await this.refsAt(session, id);
    const names = [...new Set(refs.filter((ref) => ref.kind === "tag").map((ref) => ref.name))];
    const name = await this.chooseName(names, "Delete which tag?", "GitExt: no tag here.");
    if (name === undefined) {
      return undefined;
    }
    const confirmed = await this.env.ui.confirm({
      message: `Delete tag "${name}"?`,
      detail: "Only the local tag is deleted.",
      confirmLabel: "Delete",
    });
    if (!confirmed) {
      return undefined;
    }
    return this.run(`Delete tag ${name}`, session, (signal) => session.tag.deleteTags([name], signal));
  }

  // ---- Commits ----

  /** Cherry-picks every selected commit, oldest first (the grid lists newest first). */
  async cherryPickSelection(arg: BrowseCommandArg | undefined): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    const ids = this.idsOf(arg);
    if (session === undefined || ids.length < 2) {
      return undefined;
    }
    const confirmed = await this.env.ui.confirm({
      message: `Cherry-pick ${ids.length} commits onto the current branch?`,
      detail: "They are applied oldest first.",
      confirmLabel: "Cherry-pick",
    });
    if (!confirmed) {
      return undefined;
    }
    let outcome: OperationOutcome | undefined;
    for (const id of [...ids].reverse()) {
      outcome = await this.run(`Cherry-pick ${short(id)}`, session, (signal) =>
        session.cherryPick.cherryPick(id, { commit: true }, signal),
      );
      // A conflict stops the series: the user resolves it, then continues from the banner
      if (outcome.kind !== "succeeded") {
        return outcome;
      }
    }
    return outcome;
  }

  /** `git commit --fixup|--squash|--amend=<commit>` from the staged changes. */
  async createFixupCommit(
    arg: BrowseCommandArg | undefined,
    kind: "fixup" | "squash" | "amend",
  ): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    const id = this.firstId(arg);
    if (session === undefined || id === undefined) {
      return undefined;
    }
    return this.run(`Create ${kind} commit for ${short(id)}`, session, (signal) =>
      session.commit.fixup(id, kind, signal),
    );
  }

  /** "Rebase current branch on this commit…" (non-interactive; the interactive todo editor is V4-07). */
  async rebaseOnto(arg: BrowseCommandArg | undefined): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    const id = this.firstId(arg);
    if (session === undefined || id === undefined) {
      return undefined;
    }
    const current = await session.repository.getCurrentBranch();
    if (current === undefined) {
      this.env.ui.error("GitExt: HEAD is detached. Check out the branch to rebase first.");
      return undefined;
    }
    const mode = await this.env.ui.pick(`Rebase ${current} on ${short(id)}`, [
      { label: "Rebase", value: { autoStash: false, autoSquash: false } },
      {
        label: "Rebase, keeping local changes",
        description: "stash them first and re-apply after",
        value: { autoStash: true, autoSquash: false },
      },
      {
        label: "Rebase with autosquash",
        description: "fold fixup!/squash! commits",
        value: { autoStash: false, autoSquash: true },
      },
    ]);
    if (mode === undefined) {
      return undefined;
    }
    // Rebasing rewrites the branch's commits: confirmed like any history rewrite
    const confirmed = await this.env.ui.confirm({
      message: `Rebase "${current}" on ${short(id)}?`,
      detail: "The branch's commits are re-created on top of this commit.",
      confirmLabel: "Rebase",
    });
    if (!confirmed) {
      return undefined;
    }
    return this.run(`Rebase ${current}`, session, (signal) =>
      session.rebase.rebase(
        {
          branchName: id,
          ...(mode.autoStash ? { autoStash: true } : {}),
          ...(mode.autoSquash ? { autoSquash: true } : {}),
        },
        signal,
      ),
    );
  }

  /** "Archive this commit…": a zip or tar of the commit's tree, saved where the user picks. */
  async archive(arg: BrowseCommandArg | undefined): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    const id = this.firstId(arg);
    if (session === undefined || id === undefined) {
      return undefined;
    }
    const format = await this.env.ui.pick(`Archive ${short(id)}`, [
      { label: "Zip", value: "zip" as const },
      { label: "Tar", value: "tar" as const },
    ]);
    if (format === undefined) {
      return undefined;
    }
    const file = await this.env.workbench.pickSaveFile(
      `Archive ${short(id)}`,
      join(session.workingDir, `${short(id)}.${format}`),
      { [format === "zip" ? "Zip archive" : "Tar archive"]: [format] },
    );
    if (file === undefined) {
      return undefined;
    }
    return this.run(`Archive ${short(id)}`, session, (signal) =>
      session.archive.create(id, file, format, undefined, signal),
    );
  }

  /** "Add notes…" of the commit pane: sets (or replaces) the commit's `git notes`. */
  async editNotes(arg: BrowseCommandArg | undefined): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    const id = this.firstId(arg);
    if (session === undefined || id === undefined) {
      return undefined;
    }
    const existing = (await session.info.getCommitDetails(id as never)).revision?.notes ?? "";
    const text = await this.env.ui.askText({
      title: `Notes for ${short(id)}`,
      prompt: "Note text (replaces the current note)",
      value: existing.trim(),
    });
    if (text === undefined) {
      return undefined;
    }
    return withMessageFile(text, (file) =>
      this.run(`Edit notes of ${short(id)}`, session, (signal) => session.notes.edit(id, file, signal)),
    );
  }

  // ---- Navigation and find ----

  goTo(to: "parent" | "child" | "head"): void {
    this.env.workbench.browse({ kind: "navigate", to });
  }

  /** Opens Smart Search (hybrid commit search) over the grid; the Find bar and the filter keep their own meaning. */
  searchCommits(): void {
    this.env.workbench.browse({ kind: "search" });
  }

  findInList(): void {
    this.env.workbench.browse({ kind: "find" });
  }

  /** "Go to commit…": a hash, branch, tag or any revision expression. */
  async goToCommit(): Promise<void> {
    const session = this.requireSession();
    if (session === undefined) {
      return;
    }
    const expression = await this.env.ui.askText({
      title: "Go to commit",
      prompt: "A commit hash, branch, tag or revision expression (HEAD~3, main@{1}…)",
      validate: (text) => (text.trim().length === 0 ? "Type a revision." : undefined),
    });
    if (expression === undefined) {
      return;
    }
    // A revision expression is resolved by git, never spliced into another command
    const id = await session.info.resolveRevision(expression.trim());
    if (id === undefined) {
      this.env.ui.error(`GitExt: "${expression.trim()}" is not a revision of this repository.`);
      return;
    }
    this.env.workbench.browse({ kind: "reveal", id });
  }

  async goToMergeBase(arg: BrowseCommandArg | undefined): Promise<void> {
    const session = this.requireSession();
    const [first, second] = this.idsOf(arg);
    if (session === undefined || first === undefined || second === undefined) {
      this.env.ui.info("GitExt: select two commits to find their merge base.");
      return;
    }
    const base = await session.info.getMergeBase(first, second);
    if (base === undefined) {
      this.env.ui.error("GitExt: the selected commits have no common ancestor.");
      return;
    }
    this.env.workbench.browse({ kind: "reveal", id: base });
  }

  /** "Filter for this branch" (a branch name): shows only that branch's history. */
  filterForBranch(name: unknown): void {
    if (typeof name !== "string" || name.trim().length === 0 || name.startsWith("-")) {
      return;
    }
    this.env.workbench.browse({ kind: "filter", filter: { scope: "filtered", branchFilter: name.trim() } });
  }

  /** "Find in this commit's files…": `git grep` at the commit; picking a match opens the file at that line. */
  async grep(arg: BrowseCommandArg | undefined): Promise<void> {
    const session = this.requireSession();
    const id = this.firstId(arg);
    if (session === undefined || id === undefined) {
      return;
    }
    const pattern = await this.env.ui.askText({
      title: `Find in the files of ${short(id)}`,
      prompt: "Text or regular expression",
      validate: (text) => (text.length === 0 ? "Type something to find." : undefined),
    });
    if (pattern === undefined) {
      return;
    }
    const matches = await session.info.grep(pattern, { revision: id, ignoreCase: true });
    if (matches.length === 0) {
      this.env.ui.info(`GitExt: "${pattern}" is not in the files of ${short(id)}.`);
      return;
    }
    const chosen = await this.env.ui.pick(
      `${matches.length} match(es) in ${short(id)}`,
      matches.map((match) => ({
        label: match.text.trim(),
        description: `${match.path}:${match.lineNumber}`,
        value: match,
      })),
      "Pick a match to open the file at that line",
    );
    if (chosen !== undefined && isSafeRelativePath(chosen.path)) {
      await this.env.workbench.openRevisionFile(session, id, chosen.path, chosen.lineNumber);
    }
  }

  // ---- Compare ▸ ----

  /** One multi-file diff of everything that changed from `from` to `to` (`to` undefined: the working tree). */
  private async openComparison(
    session: RepositorySession,
    from: string,
    toRevision: string | undefined,
    title: string,
  ): Promise<void> {
    // HEAD or a branch name is resolved to its commit: the diff documents name commits by id only
    const to = toRevision === undefined ? undefined : await session.info.resolveRevision(toRevision);
    if (toRevision !== undefined && to === undefined) {
      this.env.ui.error(`GitExt: "${toRevision}" is not a revision of this repository.`);
      return;
    }
    const items = await session.repository.getChangedFiles(
      to === undefined ? { fromRevision: from } : { fromRevision: from, toRevision: to },
    );
    if (items.length === 0) {
      this.env.ui.info("GitExt: no differences.");
      return;
    }
    const plans = items.map((item): DiffPlan => {
      const file: ChangedFileModel = {
        path: item.name,
        oldPath: item.oldName,
        kind: item.isNew ? "added" : item.isDeleted ? "deleted" : item.isRenamed ? "renamed" : "modified",
        added: undefined,
        removed: undefined,
        isStaged: false,
      };
      if (to === undefined) {
        // The right side is the real file on disk, so it stays editable in the diff
        return planAgainstWorkingTree(from, file);
      }
      return planDiff({ kind: "range", fromId: from, toId: to, file });
    });
    await this.env.workbench.openDiffs(session, title, plans);
  }

  async compareSelected(arg: BrowseCommandArg | undefined): Promise<void> {
    const session = this.requireSession();
    const [newer, older] = this.idsOf(arg);
    if (session === undefined || newer === undefined || older === undefined) {
      this.env.ui.info("GitExt: select two commits to compare.");
      return;
    }
    // The grid lists newer commits first: compare from the older to the newer, as a "what changed" diff
    await this.openComparison(session, older, newer, `${short(older)} ↔ ${short(newer)}`);
  }

  async compareWithCurrent(arg: BrowseCommandArg | undefined): Promise<void> {
    const session = this.requireSession();
    const id = this.firstId(arg);
    if (session === undefined || id === undefined) {
      return;
    }
    await this.openComparison(session, id, "HEAD", `${short(id)} ↔ HEAD`);
  }

  async compareToWorkingDirectory(arg: BrowseCommandArg | undefined): Promise<void> {
    const session = this.requireSession();
    const id = this.firstId(arg);
    if (session === undefined || id === undefined) {
      return;
    }
    await this.openComparison(session, id, undefined, `${short(id)} ↔ Working Tree`);
  }

  async compareToBranch(arg: BrowseCommandArg | undefined): Promise<void> {
    const session = this.requireSession();
    const id = this.firstId(arg);
    if (session === undefined || id === undefined) {
      return;
    }
    const [locals, remotes] = await Promise.all([
      session.refs.getBranches(),
      session.refs.getRemoteBranches(),
    ]);
    const branch = await this.env.ui.pick(
      `Compare ${short(id)} to…`,
      [...locals, ...remotes.filter((ref) => !ref.name.endsWith("/HEAD"))].map((ref) => ({
        label: ref.name,
        value: ref.name,
      })),
    );
    if (branch !== undefined) {
      await this.openComparison(session, id, branch, `${short(id)} ↔ ${branch}`);
    }
  }

  // ---- Bisect ▸ ----

  async bisectStart(): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    if (session === undefined) {
      return undefined;
    }
    return this.run("Start bisect", session, (signal) => session.bisect.start(signal));
  }

  async bisectMark(
    arg: BrowseCommandArg | undefined,
    verdict: "good" | "bad",
  ): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    if (session === undefined) {
      return undefined;
    }
    // From the banner (no commit): the checked-out commit is judged; from the grid: that row
    const id = this.idsOf(arg)[0];
    return this.run(`Mark ${verdict}`, session, (signal) =>
      verdict === "good" ? session.bisect.markGood(id, signal) : session.bisect.markBad(id, signal),
    );
  }

  async bisectSkip(): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    return session === undefined
      ? undefined
      : this.run("Skip revision", session, (signal) => session.bisect.skip(signal));
  }

  async bisectStop(): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    if (session === undefined) {
      return undefined;
    }
    const confirmed = await this.env.ui.confirm({
      message: "Stop bisecting?",
      detail: "The bisect session ends and the original branch is checked out again.",
      confirmLabel: "Stop Bisect",
    });
    return confirmed ? this.run("Stop bisect", session, (signal) => session.bisect.stop(signal)) : undefined;
  }

  /** "Skip" of a rebase or a mailbox apply in progress. */
  async skipOperation(): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    if (session === undefined) {
      return undefined;
    }
    const state = await session.repository.getState();
    if (state.kind === "rebasing" || state.kind === "rebasing-interactive") {
      return this.run("Skip commit", session, (signal) => session.rebase.skip(signal));
    }
    if (state.kind === "applying-mailbox") {
      return this.run("Skip patch", session, (signal) => session.applyMailbox.skip(signal));
    }
    this.env.ui.info("GitExt: nothing to skip.");
    return undefined;
  }

  /** "Resolve…": picks a conflicted file and opens it (VS Code shows its conflict markers and merge actions). */
  async resolveConflicts(): Promise<void> {
    const session = this.requireSession();
    if (session === undefined) {
      return;
    }
    const conflicts = await session.conflicts.list();
    if (conflicts.length === 0) {
      this.env.ui.info("GitExt: there are no conflicts to resolve.");
      return;
    }
    const path = await this.env.ui.pick(
      "Resolve conflicts",
      conflicts.map((conflict) => ({ label: conflict.filename, value: conflict.filename as string })),
      "Pick a file to resolve; stage it when done, then Continue",
    );
    if (path !== undefined && isSafeRelativePath(path)) {
      await this.env.workbench.openWorkingFile(session, path);
    }
  }

  // ---- Working tree ----

  /**
   * "Reset changes…" of the uncommitted row (desktop `ResetChangesDialog`): discards every change in tracked
   * files, and optionally deletes new files. Always confirmed: the work cannot be recovered (rule 3).
   */
  async resetChanges(): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    if (session === undefined) {
      return undefined;
    }
    const files = (await session.status.refresh(true)).files.filter(
      (file) => !file.isIgnored && !file.isStatusOnly,
    );
    if (files.length === 0) {
      this.env.ui.info("GitExt: there are no changes to reset.");
      return undefined;
    }
    const hasNew = files.some((file) => file.isNew && !file.isTracked);
    const choice = await this.env.ui.pick("Reset changes", [
      { label: "Reset tracked files", description: "keep new (untracked) files", value: false },
      ...(hasNew ? [{ label: "Reset tracked files and delete new files", value: true }] : []),
    ]);
    if (choice === undefined) {
      return undefined;
    }
    const confirmed = await this.env.ui.confirm({
      message: "Discard all uncommitted changes?",
      detail: choice
        ? "Changes in tracked files are lost and new files are deleted. This cannot be undone."
        : "Changes in tracked files are lost. This cannot be undone.",
      confirmLabel: "Reset",
    });
    if (!confirmed) {
      return undefined;
    }
    const outcome = await this.run("Reset changes", session, (signal) =>
      session.reset.reset("hard", {}, signal),
    );
    if (outcome.kind === "succeeded" && choice) {
      return this.run("Delete new files", session, (signal) =>
        session.clean.clean("only-non-ignored", { dryRun: false, directories: true }, signal),
      );
    }
    return outcome;
  }

  /** The working-tree file a context-menu row names (must be a working-tree or index file). */
  private worktreeFile(arg: BrowseCommandArg | undefined): ChangedFileModel | undefined {
    const target = arg?.fileTarget;
    if (target === undefined || target.kind !== "worktree" || !isSafeRelativePath(target.file.path)) {
      this.env.ui.error("GitExt: pick a file of the working tree.");
      return undefined;
    }
    return target.file;
  }

  async stageFile(arg: BrowseCommandArg | undefined, stage: boolean): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    const file = this.worktreeFile(arg);
    if (session === undefined || file === undefined) {
      return undefined;
    }
    return this.run(`${stage ? "Stage" : "Unstage"} ${file.path}`, session, (signal) =>
      stage
        ? session.staging.stageFiles([file.path], signal)
        : session.staging.unstageFiles([file.path], signal),
    );
  }

  /** Discards one file's working-tree changes (a new file is deleted). Confirmed: this cannot be undone. */
  async discardFile(arg: BrowseCommandArg | undefined): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    const file = this.worktreeFile(arg);
    if (session === undefined || file === undefined) {
      return undefined;
    }
    const isNew = file.kind === "untracked";
    const confirmed = await this.env.ui.confirm({
      message: isNew ? `Delete "${file.path}"?` : `Discard the changes to "${file.path}"?`,
      detail: "This cannot be undone.",
      confirmLabel: isNew ? "Delete" : "Discard",
    });
    if (!confirmed) {
      return undefined;
    }
    if (isNew) {
      return this.run(`Delete ${file.path}`, session, (signal) =>
        session.clean.clean(
          "only-non-ignored",
          { dryRun: false, directories: true, paths: [file.path] },
          signal,
        ),
      );
    }
    return this.run(`Discard ${file.path}`, session, (signal) =>
      session.staging.checkoutFiles([file.path], signal),
    );
  }

  async assumeUnchanged(
    arg: BrowseCommandArg | undefined,
    on: boolean,
  ): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    const file = this.worktreeFile(arg);
    return session === undefined || file === undefined
      ? undefined
      : this.run(`Assume unchanged ${file.path}`, session, (signal) =>
          session.staging.assumeUnchanged([file.path], on, signal),
        );
  }

  async skipWorktree(arg: BrowseCommandArg | undefined, on: boolean): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    const file = this.worktreeFile(arg);
    return session === undefined || file === undefined
      ? undefined
      : this.run(`Skip worktree ${file.path}`, session, (signal) =>
          session.staging.skipWorktree([file.path], on, signal),
        );
  }

  /** "Stop tracking": removes the file from the index but keeps it on disk. Confirmed. */
  async stopTracking(arg: BrowseCommandArg | undefined): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    const file = this.worktreeFile(arg);
    if (session === undefined || file === undefined) {
      return undefined;
    }
    const confirmed = await this.env.ui.confirm({
      message: `Stop tracking "${file.path}"?`,
      detail: "The file stays on disk; the next commit removes it from the repository.",
      confirmLabel: "Stop Tracking",
    });
    return confirmed
      ? this.run(`Stop tracking ${file.path}`, session, (signal) =>
          session.staging.stopTrackingFile(file.path, signal),
        )
      : undefined;
  }

  /** "Add to .gitignore": appends the file's path (anchored to the repository root) to the root `.gitignore`. */
  async addToGitignore(arg: BrowseCommandArg | undefined): Promise<void> {
    const session = this.requireSession();
    const file = this.worktreeFile(arg);
    if (session === undefined || file === undefined) {
      return;
    }
    const gitignore = join(session.workingDir, ".gitignore");
    const existing = await readFile(gitignore, "utf8").catch(() => "");
    const pattern = `/${file.path}`;
    if (existing.split(/\r?\n/).includes(pattern)) {
      this.env.ui.info(`GitExt: "${pattern}" is already in .gitignore.`);
      return;
    }
    // Keep the file's last line intact: a missing final newline would glue the pattern onto it
    const prefix = existing.length > 0 && !existing.endsWith("\n") ? "\n" : "";
    await appendFile(gitignore, `${prefix}${pattern}\n`, "utf8");
    // The file watcher may miss a write to an ignored-files list: tell the views the working tree changed
    session.bus.notify(session.repoId, "worktree");
  }

  /** Copies a changed file's path (relative, or absolute in the working tree). */
  async copyFilePath(arg: BrowseCommandArg | undefined, absolute: boolean): Promise<void> {
    const session = this.requireSession();
    const path = arg?.fileTarget === undefined ? undefined : targetPath(arg.fileTarget);
    if (session === undefined || path === undefined || !isSafeRelativePath(path)) {
      return;
    }
    await this.env.ui.copyToClipboard(absolute ? join(session.workingDir, path) : path);
  }

  /** Opens a commit's file as it was at that commit (read-only). */
  async openFileAtRevision(arg: BrowseCommandArg | undefined): Promise<void> {
    const session = this.requireSession();
    const target = arg?.fileTarget;
    if (session === undefined || target === undefined) {
      return;
    }
    const ref =
      target.kind === "commit"
        ? target.commitId
        : target.kind === "range"
          ? target.toId
          : target.kind === "revision"
            ? target.commitId
            : undefined;
    const path = targetPath(target);
    if (
      ref !== undefined &&
      isObjectIdLike(ref) &&
      isSafeRelativePath(path) &&
      (target.kind !== "commit" || target.file.kind !== "deleted")
    ) {
      await this.env.workbench.openRevisionFile(session, ref, path);
    }
  }

  // ---- Stash ----

  async stash(
    options: { readonly staged?: boolean; readonly askMessage?: boolean } = {},
  ): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    if (session === undefined) {
      return undefined;
    }
    let message: string | undefined;
    let untracked = false;
    if (options.askMessage === true) {
      message = await this.env.ui.askText({ title: "Create a stash", prompt: "Message (optional)" });
      if (message === undefined) {
        return undefined;
      }
      const include = await this.env.ui.pick("Include untracked files?", [
        { label: "Tracked changes only", value: false },
        { label: "Also stash untracked files", value: true },
      ]);
      if (include === undefined) {
        return undefined;
      }
      untracked = include;
    }
    const label = options.staged === true ? "Stash staged" : "Stash";
    return this.run(label, session, (signal) =>
      session.stash.save(
        {
          ...(options.staged === true ? { stagedOnly: true } : {}),
          ...(untracked ? { untracked: true } : {}),
          ...(message !== undefined && message.trim().length > 0 ? { message: message.trim() } : {}),
        },
        signal,
      ),
    );
  }

  async stashPop(): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    return session === undefined
      ? undefined
      : this.run("Stash pop", session, (signal) => session.stash.pop(undefined, signal));
  }

  /** "Manage stashes…": pick a stash, then apply, pop, or drop it (dropping is confirmed). */
  async manageStashes(): Promise<OperationOutcome | undefined> {
    const session = this.requireSession();
    if (session === undefined) {
      return undefined;
    }
    const stashes = await session.stash.list();
    if (stashes.length === 0) {
      this.env.ui.info("GitExt: there are no stashes.");
      return undefined;
    }
    const stash = await this.env.ui.pick(
      "Stashes",
      stashes.map((entry) => ({
        label: entry.reflogSelector,
        description: entry.message,
        value: entry.reflogSelector,
      })),
    );
    if (stash === undefined) {
      return undefined;
    }
    const action = await this.env.ui.pick(stash, [
      { label: "Apply", description: "keep the stash", value: "apply" as const },
      { label: "Pop", description: "apply and remove the stash", value: "pop" as const },
      { label: "Drop", description: "delete the stash", value: "drop" as const },
    ]);
    if (action === undefined) {
      return undefined;
    }
    if (action === "drop") {
      const confirmed = await this.env.ui.confirm({
        message: `Drop ${stash}?`,
        detail: "The stashed changes are deleted.",
        confirmLabel: "Drop",
      });
      return confirmed
        ? this.run(`Drop ${stash}`, session, (signal) => session.stash.drop(stash, signal))
        : undefined;
    }
    return this.run(`${action === "pop" ? "Pop" : "Apply"} ${stash}`, session, (signal) =>
      action === "pop" ? session.stash.pop(stash, signal) : session.stash.apply(stash, signal),
    );
  }

  // ---- Toolbar utilities ----

  openTerminal(): void {
    const session = this.requireSession();
    if (session !== undefined) {
      this.env.workbench.openTerminal(session.workingDir);
    }
  }

  async revealInOS(): Promise<void> {
    const session = this.requireSession();
    if (session !== undefined) {
      await this.env.workbench.revealInOS(session.workingDir);
    }
  }

  showCommandLog(): void {
    this.env.workbench.showCommandLog();
  }
}

function targetPath(target: FileTarget): string {
  return target.kind === "revision" ? target.path : target.file.path;
}

/** A commit's file against the real file on disk (Compare to working directory). */
function planAgainstWorkingTree(from: string, file: ChangedFileModel): DiffPlan {
  const name = file.path.slice(file.path.lastIndexOf("/") + 1);
  const title = `${name} (${short(from)} ↔ Working Tree)`;
  if (file.kind === "added") {
    return { left: { kind: "empty" }, right: { kind: "file", path: file.path }, title };
  }
  if (file.kind === "deleted") {
    return { left: { kind: "git", ref: from, path: file.path }, right: { kind: "empty" }, title };
  }
  return {
    left: { kind: "git", ref: from, path: file.oldPath ?? file.path },
    right: { kind: "file", path: file.path },
    title,
  };
}
