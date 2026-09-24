import { defineConfig } from "vitest/config";

// Node-runtime unit tests for @gitext/core (domain, git, features, services with fakes).
export default defineConfig({
  test: {
    environment: "node",
    include: ["test/**/*.test.ts"],
    exclude: ["test/integration/**"],
  },
});
