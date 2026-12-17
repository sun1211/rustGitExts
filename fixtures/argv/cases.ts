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
};
