import { describe, expect, it } from "vitest";
import { CredentialService } from "../../src/services/credential-service.js";
import { FakeGitRepository } from "../../src/testing/fakes.js";

describe("CredentialService", () => {
  it("fill() delegates to the repository, threading interactive hooks through", async () => {
    const repository = new FakeGitRepository();
    repository.filledCredential = { username: "alice", password: "secret" };
    const service = new CredentialService(repository);
    const onCredentialPrompt = async () => "answer";

    const result = await service.fill("https://example.com/repo.git", { onCredentialPrompt });
    expect(result).toEqual({ username: "alice", password: "secret" });
    expect(repository.interactiveHooks).toEqual([{ onCredentialPrompt }]);
  });
});
