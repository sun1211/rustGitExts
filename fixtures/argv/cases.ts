/** Representative inputs per builder: default, every option on, a path with spaces, unicode (P1-04). */
export interface Row {
  readonly label: string;
  readonly args: readonly unknown[];
}

const SP = "dir with space/file name.txt";
const UNI = "功能/ünï.txt";
const SHA = "a".repeat(40);

export const CASES: Record<string, Record<string, readonly Row[]>> = {
  read: {
    version: [{ label: "default", args: [] }],
    log: [
      { label: "default", args: [] },
      { label: "all options", args: [{ extraArgs: ["HEAD", "--not", "main"], maxCount: 500, skip: 20, firstParentOnly: true, topoOrder: true, paths: [SP, UNI], follow: true }] },
      { label: "skip 0 and empty paths", args: [{ skip: 0, paths: [] }] },
      { label: "unicode path", args: [{ paths: [UNI] }] },
    ],
    revListIds: [
      { label: "default", args: [] },
      { label: "all options", args: [{ topoOrder: true, firstParentOnly: true, maxCount: 500, extraArgs: ["HEAD"], paths: [SP] }] },
    ],
    status: [
      { label: "default", args: [] },
      { label: "background no untracked", args: [{ noOptionalLocks: true, includeUntracked: false }] },
    ],
    diffNameStatus: [
      { label: "default", args: [] },
      { label: "staged range paths", args: [{ staged: true, fromRevision: "a1", toRevision: "b2", paths: [SP, UNI] }] },
    ],
    diffNumstat: [
      { label: "default", args: [] },
      { label: "staged range", args: [{ staged: true, fromRevision: "a1", toRevision: "b2", paths: ["ignored"] }] },
    ],
    diffFile: [
      { label: "default", args: ["a.txt"] },
      { label: "all options", args: ["a.txt", { staged: true, contextLines: 9, whitespace: "all", fromRevision: "x", toRevision: "y" }] },
      { label: "no-index space path", args: [SP, { noIndex: true }] },
      { label: "whitespace eol and change", args: ["a.txt", { whitespace: "eol" }] },
      { label: "whitespace change unicode", args: [UNI, { whitespace: "change" }] },
    ],
    getRefs: [
      { label: "default", args: [] },
      { label: "heads", args: ["heads"] },
      { label: "remotes", args: ["remotes"] },
      { label: "tags", args: ["tags"] },
    ],
    branchTracking: [{ label: "default", args: [] }],
    branchesContaining: [
      { label: "local", args: [SHA] },
      { label: "with remote", args: [SHA, { remote: true }] },
    ],
    refsContaining: [{ label: "default", args: [SHA] }],
    tagsContaining: [{ label: "default", args: [SHA] }],
    lsTree: [
      { label: "default", args: ["HEAD"] },
      { label: "recursive path", args: ["HEAD", { recursive: true, path: SP }] },
      { label: "unicode path", args: ["main", { path: UNI }] },
    ],
    lsFilesStage: [{ label: "default", args: [] }],
    bisectLog: [{ label: "default", args: [] }],
    sparseCheckoutList: [{ label: "default", args: [] }],
    credentialFill: [{ label: "default", args: [] }],
    blame: [
      { label: "path only", args: ["a.txt"] },
      { label: "revision and space path", args: [SP, "v1.0"] },
      { label: "unicode", args: [UNI, "main"] },
    ],
    showObject: [
      { label: "id:path", args: [`${SHA}:${SP}`] },
      { label: "unicode", args: [`HEAD:${UNI}`] },
    ],
    catFile: [{ label: "default", args: [SHA] }],
    mergeBase: [
      { label: "two", args: [["main", "feature"]] },
      { label: "three", args: [["a", "b", "c"]] },
    ],
    catFileBatchCheck: [{ label: "default", args: [] }],
    revParse: [
      { label: "verify", args: [["--verify", "refs/heads/main"]] },
      { label: "toplevel", args: [["--show-toplevel"]] },
    ],
    writeCommitGraph: [
      { label: "default", args: [] },
      { label: "split", args: [{ split: true }] },
    ],
    listIgnoredDirectories: [{ label: "default", args: [] }],
    amInProgress: [{ label: "default", args: [] }],
    notesShow: [{ label: "default", args: [SHA] }],
    describe: [
      { label: "default", args: ["HEAD"] },
      { label: "tags and always", args: ["v1.0", { tags: true, always: true }] },
    ],
    stashList: [{ label: "default", args: [] }],
    reflog: [
      { label: "default", args: [] },
      { label: "ref", args: ["refs/heads/main"] },
    ],
    remoteVerbose: [{ label: "default", args: [] }],
    worktreeList: [{ label: "default", args: [] }],
    submoduleStatus: [{ label: "default", args: [] }],
    submoduleConfigList: [{ label: "default", args: [] }],
    configList: [
      { label: "default", args: [] },
      { label: "local", args: ["local"] },
      { label: "global", args: ["global"] },
      { label: "system", args: ["system"] },
      { label: "worktree", args: ["worktree"] },
    ],
    difftool: [
      { label: "default", args: [{}] },
      { label: "all options", args: [{ revisions: ["a1", "b2"], path: SP, cached: true }, ["diff.tool=meld", "difftool.meld.path=/usr/bin/meld"]] },
      { label: "unicode path", args: [{ path: UNI }] },
    ],
    grep: [
      { label: "default", args: ["TODO"] },
      { label: "ignore case revision", args: ["fix me", { ignoreCase: true, revision: "v1.0" }] },
      { label: "unicode pattern", args: ["功能"] },
    ],
  },

  "local-mutations": {
    stageFiles: [
      { label: "two paths", args: [["a.txt", SP]] },
      { label: "unicode", args: [[UNI]] },
      { label: "empty", args: [[]] },
    ],
    unstageFiles: [
      { label: "paths", args: [["a.txt", SP]] },
      { label: "unicode", args: [[UNI]] },
    ],
    assumeUnchangedFiles: [
      { label: "on", args: [["a.txt"], true] },
      { label: "off space", args: [[SP], false] },
    ],
    skipWorktreeFiles: [
      { label: "on", args: [["a.txt"], true] },
      { label: "off unicode", args: [[UNI], false] },
    ],
    stopTrackingFile: [
      { label: "plain", args: ["a.txt"] },
      { label: "space", args: [SP] },
    ],
    checkoutFiles: [
      { label: "paths only", args: [["a.txt"]] },
      { label: "with revision", args: [[SP, UNI], "HEAD~1"] },
    ],
    commit: [
      { label: "message file", args: [{ messageFile: "/tmp/msg" }] },
      { label: "all options", args: [{ amend: true, signOff: true, author: "A <a@b.c>", messageFile: "/tmp/m s", noVerify: true, gpgSign: true, gpgKeyId: "KEY1", allowEmpty: true, resetAuthor: true }] },
      { label: "gpg default key", args: [{ gpgSign: true }] },
      { label: "gpg off", args: [{ gpgSign: false }] },
      { label: "reset author without amend", args: [{ resetAuthor: true }] },
      { label: "empty author", args: [{ author: "" }] },
    ],
    commitFixup: [
      { label: "fixup", args: [SHA, "fixup"] },
      { label: "squash", args: [SHA, "squash"] },
      { label: "amend", args: [SHA, "amend"] },
    ],
    checkoutBranch: [
      { label: "default", args: ["main"] },
      { label: "merge", args: ["main", { localChanges: "merge" }] },
      { label: "reset", args: ["main", { localChanges: "reset" }] },
      { label: "new tracking", args: ["origin/feature", { remote: true, newBranchName: "feature" }] },
      { label: "new reset-if-exists", args: ["origin/feature", { remote: true, newBranchName: "feature", resetIfExists: true, localChanges: "merge" }] },
    ],
    checkoutRevision: [
      { label: "default", args: [SHA] },
      { label: "merge", args: [SHA, "merge"] },
      { label: "reset", args: ["v1.0", "reset"] },
    ],
    createBranch: [
      { label: "branch", args: ["feat", "main"] },
      { label: "checkout", args: ["feat", "main", true] },
      { label: "force", args: ["feat", SHA, false, true] },
      { label: "force ignored with checkout", args: ["feat", "main", true, true] },
    ],
    createOrphanBranch: [
      { label: "no start", args: ["orphan"] },
      { label: "start", args: ["orphan", "main"] },
    ],
    renameBranch: [{ label: "rename", args: ["old", "new"] }],
    deleteBranches: [
      { label: "default", args: [["a", "b"]] },
      { label: "force remote", args: [["origin/x"], { force: true, isRemote: true }] },
    ],
    createTag: [
      { label: "lightweight", args: ["v1", SHA, { operation: "lightweight" }] },
      { label: "annotate force message", args: ["  v1.0.0 ", SHA, { operation: "annotate", force: true, messageFile: "/tmp/tag msg" }] },
      { label: "sign default", args: ["v1", SHA, { operation: "sign-default-key" }] },
      { label: "sign key", args: ["v1", SHA, { operation: "sign-specific-key", signKeyId: "ABCD" }] },
      { label: "sign key missing id", args: ["v1", SHA, { operation: "sign-specific-key" }] },
    ],
    deleteTags: [
      { label: "two", args: [["v1", "v2"]] },
      { label: "empty", args: [[]] },
    ],
    reset: [
      { label: "hard", args: ["hard"] },
      { label: "mixed commit", args: ["mixed", { commit: "HEAD~2" }] },
      { label: "soft path", args: ["soft", { commit: "HEAD", path: SP }] },
      { label: "keep", args: ["keep"] },
      { label: "merge", args: ["merge"] },
    ],
    clean: [
      { label: "default dry-run", args: ["only-non-ignored"] },
      { label: "all force dirs", args: ["all", { dryRun: false, directories: true }] },
      { label: "ignored excludes paths", args: ["only-ignored", { dryRun: false, exclude: ["*.log", "keep me"], paths: [SP, UNI] }] },
    ],
    stashSave: [
      { label: "default", args: [] },
      { label: "all options", args: [{ untracked: true, keepIndex: true, stagedOnly: true, message: "wip: x", selectedFiles: [SP, UNI] }] },
      { label: "empty message", args: [{ message: "" }] },
    ],
    stashApply: [
      { label: "none", args: [] },
      { label: "named", args: ["stash@{2}"] },
    ],
    stashPop: [
      { label: "none", args: [] },
      { label: "named", args: ["stash@{2}"] },
    ],
    stashDrop: [
      { label: "none", args: [] },
      { label: "named", args: ["stash@{2}"] },
    ],
    cherryPick: [
      { label: "default", args: [SHA] },
      { label: "all options", args: [SHA, { commit: false, mainlineParent: 1, addReference: true }] },
    ],
    revert: [
      { label: "default", args: [SHA] },
      { label: "no commit mainline", args: [SHA, { autoCommit: false, mainlineParent: 2 }] },
    ],
    mergeBranch: [
      { label: "default", args: ["feature"] },
      { label: "all options", args: ["feature", { allowFastForward: false, squash: true, noCommit: true, strategy: "ours", allowUnrelatedHistories: true, messageFile: "/tmp/m m", logCount: 20 }] },
      { label: "log zero", args: ["feature", { logCount: 0 }] },
    ],
    rebase: [
      { label: "default", args: [{ branchName: "feature" }] },
      { label: "all options", args: [{ branchName: "feature", onto: "main", from: "base", interactive: true, autoSquash: false, preserveMerges: true, autoStash: true, ignoreDate: true, updateRefs: true, todoFile: "C:\\tmp\\to do" }] },
      { label: "quote in todo path", args: [{ branchName: "feature", interactive: true, todoFile: "/tmp/it's/todo" }] },
      { label: "no update refs", args: [{ branchName: "f", updateRefs: false }] },
    ],
    abortMerge: [{ label: "default", args: [] }],
    continueMerge: [{ label: "default", args: [] }],
    abortRebase: [{ label: "default", args: [] }],
    continueRebase: [{ label: "default", args: [] }],
    skipRebase: [{ label: "default", args: [] }],
    editTodoRebase: [{ label: "default", args: [] }],
    abortCherryPick: [{ label: "default", args: [] }],
    abortRevert: [{ label: "default", args: [] }],
    abortApplyMailbox: [{ label: "default", args: [] }],
    continueApplyMailbox: [{ label: "default", args: [] }],
    skipApplyMailbox: [{ label: "default", args: [] }],
    mergetool: [
      { label: "default", args: [] },
      { label: "path and overrides", args: [SP, ["merge.tool=meld", "mergetool.meld.path=/usr/bin/meld"]] },
    ],
    resolveConflict: [
      { label: "plain", args: ["a.txt"] },
      { label: "unicode", args: [UNI] },
    ],
    removeConflict: [{ label: "plain", args: ["a.txt"] }],
    startBisect: [{ label: "default", args: [] }],
    markBisectGood: [
      { label: "none", args: [] },
      { label: "id", args: [SHA] },
    ],
    markBisectBad: [
      { label: "none", args: [] },
      { label: "id", args: [SHA] },
    ],
    skipBisect: [{ label: "default", args: [] }],
    stopBisect: [{ label: "default", args: [] }],
    setSetting: [
      { label: "local", args: ["user.name", "A B"] },
      { label: "global", args: ["user.name", "功能", { global: true }] },
    ],
    unsetSetting: [
      { label: "local", args: ["user.name"] },
      { label: "global", args: ["user.name", { global: true }] },
    ],
    removeConfigSection: [{ label: "section", args: ["branch.old"] }],
    editNotes: [{ label: "note", args: [SHA, "/tmp/note msg"] }],
    addSubmodule: [
      { label: "default", args: ["https://h/r.git", "libs/r"] },
      { label: "branch force", args: ["https://h/r.git", SP, "dev", true] },
    ],
    submoduleUpdate: [
      { label: "default", args: [] },
      { label: "paths remote", args: [[SP, UNI], { remote: true }] },
    ],
    submoduleDeinit: [{ label: "path", args: [SP] }],
    removeFromIndex: [{ label: "path", args: [SP] }],
    submoduleSync: [
      { label: "none", args: [] },
      { label: "named", args: ["libs/r"] },
    ],
    worktreeAdd: [
      { label: "existing branch", args: ["../wt", "main"] },
      { label: "new branch", args: ["../wt dir", "main", { newBranch: "feat" }] },
    ],
    worktreeRemove: [
      { label: "default", args: ["../wt"] },
      { label: "force", args: ["../wt", true] },
    ],
    worktreePrune: [{ label: "default", args: [] }],
    sparseCheckoutInit: [
      { label: "cone", args: [] },
      { label: "no cone", args: [false] },
    ],
    sparseCheckoutSet: [
      { label: "patterns", args: [["src", SP]] },
      { label: "empty", args: [[]] },
    ],
    sparseCheckoutDisable: [{ label: "default", args: [] }],
    applyPatchCheck: [
      { label: "default", args: ["/tmp/p.patch"] },
      { label: "reverse cached", args: ["/tmp/p p.patch", { reverse: true, cached: true }] },
    ],
    applyPatch: [
      { label: "default", args: ["/tmp/p.patch"] },
      { label: "reverse cached", args: ["/tmp/p p.patch", { reverse: true, cached: true }] },
    ],
    applyMailboxPatch: [
      { label: "default", args: ["/tmp/m.mbox"] },
      { label: "all", args: ["/tmp/m.mbox", { signOff: true, ignoreWhitespace: true }] },
    ],
    formatPatch: [
      { label: "range", args: ["a1..b2", "/tmp/out"] },
      { label: "single", args: [SHA, "/tmp/out dir", { single: true }] },
    ],
    archive: [
      { label: "default zip", args: ["HEAD", "/tmp/a.zip"] },
      { label: "tar paths", args: ["v1", "/tmp/a.tar", "tar", [SP, UNI]] },
      { label: "single path string", args: ["v1", "/tmp/a.zip", "zip", "src"] },
    ],
    addFiles: [
      { label: "default", args: ["*.txt"] },
      { label: "force", args: ["*.txt", { force: true }] },
      { label: "dry run", args: [SP, { dryRun: true, force: true }] },
    ],
    initRepository: [
      { label: "plain", args: ["/tmp/r"] },
      { label: "bare", args: ["/tmp/r r", { bare: true }] },
    ],
    gc: [
      { label: "default", args: [] },
      { label: "aggressive", args: [true] },
    ],
    fsck: [
      { label: "default", args: [] },
      { label: "all options", args: [{ full: true, unreachable: true, noReflogs: true, lostFound: true }] },
      { label: "unreachable only", args: [{ unreachable: true }] },
      { label: "empty options", args: [{}] },
    ],
    prune: [{ label: "default", args: [] }],
  },

  remote: {
    fetch: [
      { label: "default", args: [] },
      { label: "all options", args: [{ remote: "origin", branch: "main", prune: true, pruneTags: true, fetchTags: true, all: true, unshallow: true }] },
      { label: "tag option all", args: [{ tagOption: "all" }] },
      { label: "tag option none", args: [{ remote: "up stream", tagOption: "none" }] },
    ],
    pull: [
      { label: "merge", args: [{ remote: "origin", strategy: "merge" }] },
      { label: "rebase autostash all", args: [{ remote: "origin", branch: "main", strategy: "rebase", autoStash: true, prune: true, pruneTags: true, tagOption: "all", unshallow: true }] },
      { label: "tag none", args: [{ remote: "origin", strategy: "merge", tagOption: "none" }] },
      { label: "fetch-only", args: [{ remote: "origin", branch: "main", strategy: "fetch-only" }] },
      { label: "fetch-only options", args: [{ remote: "origin", strategy: "fetch-only", prune: true, pruneTags: true, tagOption: "all", unshallow: true, autoStash: true }] },
    ],
    push: [
      { label: "default", args: [{ remote: "origin", fromBranch: "main" }] },
      { label: "to branch track", args: [{ remote: "origin", fromBranch: "main", toBranch: "release", track: true }] },
      { label: "force-with-lease", args: [{ remote: "origin", fromBranch: "main", force: "force-with-lease" }] },
      { label: "force", args: [{ remote: "origin", fromBranch: "main", force: "force" }] },
      { label: "empty from uses HEAD", args: [{ remote: "origin", fromBranch: "", toBranch: "main" }] },
      { label: "windows remote path trimmed", args: [{ remote: " C:\\repos\\central ", fromBranch: "main" }] },
    ],
    pushAll: [
      { label: "default", args: ["origin"] },
      { label: "force track", args: ["origin", { force: "force-with-lease", track: true }] },
    ],
    pushTag: [
      { label: "all tags", args: ["origin", { all: true }] },
      { label: "one tag with spaces", args: ["origin", { tag: "v 1.0" }] },
      { label: "none selected", args: ["origin"] },
      { label: "force", args: ["origin", { tag: "v1", force: "force" }] },
    ],
    pushMultiple: [
      { label: "two refs", args: ["origin", [{ localBranch: "a", remoteBranch: "a" }, { localBranch: "b" }]] },
      { label: "force ref", args: ["origin", [{ localBranch: "a", remoteBranch: "a", force: "force-with-lease" }]] },
      { label: "delete short", args: ["origin", [{ localBranch: "", remoteBranch: "old", delete: true }]] },
      { label: "delete tag", args: ["origin", [{ localBranch: "", remoteBranch: "refs/tags/v1", delete: true }]] },
      { label: "delete without remote branch", args: ["origin", [{ localBranch: "x", delete: true }]] },
      { label: "empty", args: ["origin", []] },
    ],
    deleteRemoteBranches: [
      { label: "two", args: ["origin", ["a", "b"]] },
      { label: "none", args: ["origin", []] },
    ],
    clone: [
      { label: "default", args: ["https://h/r.git", "/tmp/r"] },
      { label: "all options", args: [" https://h/r.git ", " /tmp/r r ", { bare: true, initSubmodules: true, branch: "dev", noCheckout: true, depth: 1, singleBranch: true }] },
      { label: "no single branch", args: ["https://h/r.git", "/tmp/r", { singleBranch: false }] },
      { label: "empty branch", args: ["https://h/r.git", "/tmp/r", { branch: "" }] },
      { label: "unicode target", args: ["https://h/r.git", UNI] },
    ],
    addRemote: [{ label: "add", args: ["origin", "https://h/r.git"] }],
    removeRemote: [{ label: "remove", args: ["origin"] }],
    renameRemote: [{ label: "rename", args: ["origin", "upstream"] }],
    setRemoteUrl: [
      { label: "fetch url", args: ["origin", "https://h/r.git"] },
      { label: "push url", args: ["origin", "ssh://h/r.git", { push: true }] },
    ],
    pruneRemote: [{ label: "prune", args: ["origin"] }],
  },
};
