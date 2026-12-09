import js from "@eslint/js";
import tseslint from "typescript-eslint";

const USE_EFFECT_BANNED =
  "useEffect is banned in product code: an effect needs nuance (dependencies, cleanup, races, double runs) that agents misuse. " +
  "Do the work in a server component, or in the event handler that causes it. " +
  "This follows the repo rule 'a strict ban beats a judgment call' (AGENTS.md, Code Is Memory). " +
  "The one escape hatch is an eslint-disable-next-line comment that cites this rule id and a reason.";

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
          paths: [
            {
              name: "react",
              importNames: ["useEffect"],
              message: USE_EFFECT_BANNED,
            },
          ],
          patterns: [
            {
              group: ["**/services/**"],
              message:
                "TypeScript code never imports a service. Call core-api through the edge (AGENTS.md, Where Code Goes).",
            },
          ],
        },
      ],
      "no-restricted-properties": [
        "error",
        {
          object: "React",
          property: "useEffect",
          message: USE_EFFECT_BANNED,
        },
      ],
    },
  },
);
