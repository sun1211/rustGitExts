import { describe, expect, it } from "vitest";
import { FakeGitRepository } from "../../src/testing/index.js";
import { RepositoryInfoService } from "../../src/services/repository-info-service.js";
import type { ObjectId } from "../../src/domain/primitives.js";

const ID = "a".repeat(40) as ObjectId;

describe("RepositoryInfoService", () => {
  it("splits containing refs into local branches, remote branches (minus HEAD aliases) and tags", async () => {
    const repository = new FakeGitRepository();
    repository.branchesContaining = ["refs/heads/main", "refs/heads/feature/x", "refs/remotes/origin/main", "refs/remotes/origin/HEAD"];
    repository.tagsContaining = ["v1", "v2"];
    repository.describeResult = "v1-3-gabc";
    const details = await new RepositoryInfoService(repository).getCommitDetails(ID);
    expect(details.localBranches).toEqual(["main", "feature/x"]);
    expect(details.remoteBranches).toEqual(["origin/main"]);
    expect(details.tags).toEqual(["v1", "v2"]);
    expect(details.describe).toBe("v1-3-gabc");
  });

  it("reports a detached HEAD as an undefined current branch in the overview", async () => {
    const repository = new FakeGitRepository();
    repository.currentBranch = undefined;
    const overview = await new RepositoryInfoService(repository).getOverview();
    expect(overview.currentBranch).toBeUndefined();
    expect(overview.tracking).toEqual([]);
  });
});

describe("RepositoryInfoService.resolveRevision", () => {
  it("returns the commit id git prints, and refuses option-looking or empty input", async () => {
    const repository = new FakeGitRepository();
    repository.defaultExecuteResult = { kind: "succeeded", stdout: `${ID}\n`, stderr: "", exitCode: 0 };
    const service = new RepositoryInfoService(repository);
    expect(await service.resolveRevision("HEAD~1")).toBe(ID);
    expect(repository.executedCommands[0]?.argv).toEqual(["rev-parse", "--verify", "--quiet", "HEAD~1^{commit}"]);
    expect(await service.resolveRevision("--all")).toBeUndefined();
    expect(await service.resolveRevision("   ")).toBeUndefined();
  });

  it("returns undefined when git cannot resolve the expression", async () => {
    const repository = new FakeGitRepository();
    repository.defaultExecuteResult = { kind: "failed", stdout: "", stderr: "", exitCode: 1 };
    expect(await new RepositoryInfoService(repository).resolveRevision("nope")).toBeUndefined();
  });
});
