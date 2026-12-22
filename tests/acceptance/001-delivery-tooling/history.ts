import { join } from "node:path";
import { checkout, commit, feature, git, land, read, temporary, type Files } from "./fixture.ts";

export const boot = "000-boot";
export const old = "900-old";
export const next = "901-new";
export const config = "tests/acceptance/playwright.config.ts";
export const workflow = ".github/workflows/ci.yml";
export const command = "status.mjs";
export const oldTest = `tests/acceptance/${old}/old.spec.ts`;
export const newTest = `tests/acceptance/${next}/new.spec.ts`;
export const support = `tests/acceptance/${next}/fixture.ts`;
export const verdict = `specs/${next}/verification.md`;
export const heldOut = `tests/verifier/${next}/status.test.mjs`;

export function program(...lines: string[]) {
  return `console.log(${JSON.stringify(["ready", ...lines].join("\n"))});\n`;
}

export function block(body: string) {
  return `\`\`\`gherkin\n${body}\n\`\`\``;
}

export function scenario(value: string, id = 1) {
  return block(`@AC-${id} @persona-developer @mode-test
Scenario: Show ${value}
  Given the status command is installed
  When the developer runs it
  Then the output includes "ready"
  And the output includes "${value}"`);
}

export function spec(slug: string, scenarios: string, pairs = "None."): Files {
  return {
    [`specs/${slug}/spec.md`]: `# ${slug}

## Risk tier

Tier 2.

## Non-goals

No remote calls.

## Supersedes

${pairs}

## Scenarios

${scenarios}
`,
    [`specs/${slug}/plan.md`]: "## What enters\n\nThe additional status lines.\n",
  };
}

export const imports = `import { test, expect } from "@playwright/test";
import { execFileSync } from "node:child_process";
import { join } from "node:path";
`;

export function example(value: string, id = 1) {
  return `test("@AC-${id} Show ${value}", async () => {
  const file = await test.step("Given the command", () => join(process.env.PRODUCT, "status.mjs"));
  const text = await test.step("When reading status", () => execFileSync(process.execPath, [file], { encoding: "utf8" }));
  await test.step("Then ready", () => expect(text).toContain("ready"));
  await test.step("And new: ${value}", () => expect(text).toContain("${value}"));
});
`;
}

export function repository(both = false, advisory = false) {
  const repo = temporary();
  git(repo, "init", "-qb", "main");
  git(repo, "config", "user.name", "Developer");
  git(repo, "config", "user.email", "developer@example.invalid");
  const checks = Array.from({ length: 8 }, (_, i) => `check ${i + 1}`);
  const projects = both
    ? [{ name: "test" }, { name: "ory", testIgnore: "**/000-boot/**" }]
    : [{ name: "test" }];
  commit(repo, {
    "README.md": "Local status\n",
    "quality/roles.yaml": read(join(import.meta.dirname, "roles.yaml")),
    "docs/glossary.md": "| Developer | A person working in a checkout. |\n@persona-developer\n",
    [config]: `export default ${JSON.stringify({ workers: 1, projects })};\n`,
    [workflow]: `name: CI
on: workflow_dispatch
jobs:
  acceptance:
    runs-on: ubuntu-latest
    steps:
      - run: pnpm exec playwright test
  unit:
    runs-on: ubuntu-latest
    continue-on-error: ${advisory ? "${{ github.run_attempt == '3' }}" : "false"}
    steps:
      - run: node --test
`,
    [command]: program(),
    "checks.mjs": program(...checks),
    ...spec(
      boot,
      checks
        .map((name, i) => scenario(name, i + 1))
        .join("\n\n")
        .replaceAll("status command", "checks command"),
    ),
    [`tests/acceptance/${boot}/boot.spec.ts`]:
      imports +
      checks
        .map((name, i) => example(name, i + 1))
        .join("")
        .replaceAll(command, "checks.mjs"),
  });
  return repo;
}

export function handoff(repo: string, slug: string, role: string, files: Files) {
  checkout(repo);
  return land(repo, commit(repo, files, feature(slug.slice(0, 3), role)));
}

export function verify(
  repo: string,
  change: string,
  slug: string,
  ids: number[],
  trailers = feature(slug.slice(0, 3), "verifier"),
) {
  const evidence = ids.map((id) => `@AC-${id}: passed, status output observed in Playwright.`);
  return commit(
    repo,
    {
      [`specs/${slug}/verification.md`]: `Verdict: PASS\nVerified: ${change}\nRequired: ${slug}\n\n${evidence.join("\n")}\n`,
      [`tests/verifier/${slug}/status.test.mjs`]: `import { execFileSync } from "node:child_process";
import { match } from "node:assert/strict";
match(execFileSync(process.execPath, ["status.mjs"], { encoding: "utf8" }), /^ready\\n/);
`,
    },
    trailers,
  );
}

export function required(repo: string, kind: "pair" | "outline" | "single" | "regression") {
  const outline = kind === "outline";
  const two = kind === "pair";
  const values = two || outline ? ["version 2", "build 7"] : ["version 2"];
  const scenarios = outline
    ? block(`@AC-1 @persona-developer
Scenario Outline: Show a line
  Given the status command is installed
  When the developer runs it
  Then the output includes "ready"
  And the output includes "<line>"

  Examples:
    | line      |
    | version 2 |
    | build 7   |`)
    : values.map((value, i) => scenario(value, i + 1)).join("\n\n");
  const before = handoff(repo, old, "spec-author", spec(old, scenarios));
  const body = outline
    ? `for (const [i, line] of ["version 2", "build 7"].entries()) {
${example("line").replace('"@AC-1 Show line"', "`@AC-1 row=${i + 1} Show ${line}`").replace('"line"', "line")}}`
    : values.map((value, i) => example(value, i + 1)).join("");
  handoff(repo, old, "test-author", {
    [oldTest]: imports + body,
    [`tests/acceptance/${old}/data.txt`]: "local\n",
  });
  checkout(repo);
  const text = kind === "regression" ? program("version 20") : program(...values);
  const a = commit(repo, { [command]: text }, feature("900", "implementer"));
  land(repo, verify(repo, a, old, two ? [1, 2] : [1]));
  return before;
}

export function pending(two = false, advisory = false) {
  const repo = repository(false, advisory);
  required(repo, two ? "pair" : "single");
  const values = two ? ["version 3", "build 8"] : ["version 3"];
  const pairs = values.map((_, i) => `- \`900 @AC-${i + 1}\`. Replaced by \`@AC-${i + 1}\`.`);
  const scenarios = values.map((v, i) => scenario(v, i + 1)).join("\n\n");
  handoff(repo, next, "spec-author", spec(next, scenarios, pairs.join("\n")));
  handoff(repo, next, "test-author", {
    [support]: 'export const status = "status.mjs";\n',
    [newTest]:
      imports +
      'import { status } from "./fixture.ts";\n' +
      values.map((v, i) => example(v, i + 1).replace('"status.mjs"', "status")).join(""),
  });
  checkout(repo);
  return repo;
}
