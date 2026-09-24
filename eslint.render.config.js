// `pnpm lint:render`: runs only the convention §8 rendering rule over every .tsx file.
// Kept as a separate, fast config so UI tasks can check it in isolation.
import tsParser from "@typescript-eslint/parser";
import { renderRuleSelectors } from "./eslint.config.js";

export default [
  {
    ignores: ["**/dist/**", "**/node_modules/**", "docs/researchs/gitextension_origin_windows/**"],
  },
  {
    files: ["**/*.tsx"],
    languageOptions: {
      parser: tsParser,
      parserOptions: { sourceType: "module", ecmaFeatures: { jsx: true } },
    },
    rules: {
      "no-restricted-syntax": ["error", ...renderRuleSelectors],
    },
  },
];
