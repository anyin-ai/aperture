import js from "@eslint/js";
import tseslint from "typescript-eslint";

export default tseslint.config(
  {
    ignores: ["**/node_modules/**", "**/.next/**", "bazel-*/**", "**/test-results/**"],
  },
  js.configs.recommended,
  ...tseslint.configs.strict,
  {
    rules: {
      "no-restricted-imports": [
        "error",
        {
          patterns: [
            {
              group: ["**/services/**"],
              message:
                "TypeScript code never imports a service. Call core-api through the edge (AGENTS.md, Where Code Goes).",
            },
          ],
        },
      ],
    },
  },
);
