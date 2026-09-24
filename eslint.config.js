// Root ESLint flat config: shared rules for every package and app.
// Convention §7 (TS rules) and §8 (no inline conditions in JSX rendering).
import tsPlugin from "@typescript-eslint/eslint-plugin";
import tsParser from "@typescript-eslint/parser";
import importPlugin from "eslint-plugin-import";
import reactPlugin from "eslint-plugin-react";
import reactHooksPlugin from "eslint-plugin-react-hooks";
import unicornPlugin from "eslint-plugin-unicorn";

// Convention §8.3: the exact selector set that forbids conditional rendering decisions in JSX.
const renderRuleSelectors = [
  {
    selector: "JSXExpressionContainer ConditionalExpression",
    message:
      "No conditional expression inside JSX (including props and map callbacks). Use a named function (convention §8).",
  },
  {
    selector: "JSXExpressionContainer LogicalExpression",
    message:
      "No logical expression inside JSX (including props and map callbacks). Use a named function (convention §8).",
  },
  {
    selector: "JSXExpressionContainer > CallExpression > ArrowFunctionExpression.callee",
    message: "No IIFE in JSX. Use a named render function (convention §8).",
  },
];

export default [
  {
    ignores: [
      "**/dist/**",
      "**/build/**",
      "**/out/**",
      "**/.turbo/**",
      "**/coverage/**",
      "**/node_modules/**",
      "docs/researchs/gitextension_origin_windows/**",
      "**/*.d.ts",
    ],
  },
  {
    files: ["**/*.ts", "**/*.tsx"],
    languageOptions: {
      parser: tsParser,
      parserOptions: {
        sourceType: "module",
        ecmaFeatures: { jsx: true },
      },
    },
    plugins: {
      "@typescript-eslint": tsPlugin,
      import: importPlugin,
      unicorn: unicornPlugin,
      react: reactPlugin,
      "react-hooks": reactHooksPlugin,
    },
    rules: {
      "@typescript-eslint/no-explicit-any": "error",
      "@typescript-eslint/no-unused-vars": ["warn", { argsIgnorePattern: "^_" }],
      "no-restricted-syntax": [
        "error",
        // Convention §7: no TS `enum`, use `as const` objects instead.
        { selector: "TSEnumDeclaration", message: "No TS enum (convention §7). Use `as const` + a derived union type." },
      ],
      "no-console": ["warn", { allow: [] }],
      "unicorn/no-null": "off",
      "import/no-default-export": "error",
      "import/extensions": ["error", "always", { ignorePackages: true }],
    },
  },
  {
    // Convention §8: applies to every .tsx surface in the repo.
    files: ["**/*.tsx"],
    languageOptions: {
      parser: tsParser,
      parserOptions: { sourceType: "module", ecmaFeatures: { jsx: true } },
    },
    rules: {
      "no-restricted-syntax": ["error", ...renderRuleSelectors],
    },
  },
  {
    files: ["**/entry.*", "**/*.entry.ts", "**/*.entry.tsx"],
    rules: {
      "no-console": "off",
    },
  },
];

export { renderRuleSelectors };
