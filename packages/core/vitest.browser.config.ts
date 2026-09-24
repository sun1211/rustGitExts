import { defineConfig } from "vitest/config";

// Same core unit tests, run in a real browser engine (Playwright/Chromium) to prove
// core has no accidental Node dependency (architect §2.2).
export default defineConfig({
  test: {
    include: ["test/**/*.test.ts"],
    exclude: ["test/integration/**", "test/support/**"],
    browser: {
      enabled: true,
      provider: "playwright",
      instances: [{ browser: "chromium" }],
      headless: true,
    },
  },
});
