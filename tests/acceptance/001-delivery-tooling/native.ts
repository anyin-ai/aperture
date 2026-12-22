import { execFileSync } from "node:child_process";
import { mkdirSync, readdirSync, symlinkSync } from "node:fs";
import { join } from "node:path";
import { expect } from "@playwright/test";
import type { JSONReport } from "@playwright/test/reporter";
import { checkout, git, grade, read, run, temporary, write, type Proposal } from "./fixture.ts";
import { boot, config } from "./history.ts";

export function report(path: string) {
  return JSON.parse(read(path)) as JSONReport;
}

export function capture(
  pr: Proposal,
  scope: "red" | "required" | "replacement",
  product: string,
  folders: string[],
  tests = pr.base,
  failures = 0,
) {
  const { repo } = pr;
  const runner = temporary();
  const dir = join(pr.input, scope);
  mkdirSync(dir);
  const modules = join(grade, "tests/acceptance/node_modules");
  mkdirSync(join(runner, "node_modules"));
  symlinkSync(join(modules, "@playwright"), join(runner, "node_modules/@playwright"));
  write(join(runner, "package.json"), '{"type":"module","private":true}');
  write(join(runner, "playwright.config.ts"), git(repo, "show", `${pr.base}:${config}`));
  for (const name of folders) {
    const root = `tests/acceptance/${name}`;
    for (const path of git(repo, "ls-tree", "-r", "--name-only", tests, root).split("\n")) {
      const file = join(runner, path.slice("tests/acceptance/".length));
      write(
        file,
        execFileSync("git", ["-C", repo, "show", `${tests}:${path}`], { encoding: "utf8" }),
      );
      expect(git(repo, "hash-object", file)).toBe(git(repo, "rev-parse", `${tests}:${path}`));
    }
  }
  const before = checkout(repo, product);
  expect(git(repo, "status", "--porcelain")).toBe("");
  const args = ["exec", "playwright", "test", `--output=${join(runner, "output")}`];
  const env = { PRODUCT: repo, PATH: `${modules}/.bin:${process.env.PATH ?? ""}` };
  const list = run(runner, [...args, "--list", "--reporter=json"], env);
  expect(list.status, list.stderr).toBe(0);
  write(join(dir, "list.json"), list.stdout);
  const found = report(join(dir, "list.json"));
  expect(found.errors).toEqual([]);
  expect(found.suites.length).toBeGreaterThan(0);
  const result = run(
    runner,
    [...args, "--retries=0", "--forbid-only", "--reporter=json,blob", "--trace=on"],
    {
      ...env,
      PLAYWRIGHT_JSON_OUTPUT_FILE: join(dir, "results.json"),
      PLAYWRIGHT_BLOB_OUTPUT_DIR: join(dir, "blob"),
    },
  );
  write(join(dir, "exit.txt"), `${result.status}\n`);
  expect(result.status, result.stderr + result.stdout).toBe(failures ? 1 : 0);
  expect(git(repo, "rev-parse", "HEAD")).toBe(before);
  expect(git(repo, "status", "--porcelain")).toBe("");
  if (scope === "red") pr.env.PRODUCT_SHA = before;
  const results = report(join(dir, "results.json"));
  expect(results.errors).toEqual([]);
  expect(results.stats).toMatchObject({ unexpected: failures, skipped: 0, flaky: 0 });
  for (const suite of found.suites) {
    const executed = results.suites.find((item) => item.file === suite.file);
    expect(executed?.specs.map((s) => s.id)).toEqual(suite.specs.map((s) => s.id));
    if (suite.file.startsWith(`${boot}/`)) expect(suite.specs).toHaveLength(8);
  }
  const [zip] = readdirSync(join(dir, "blob"));
  if (!zip) throw new Error("Missing Playwright blob");
  const events = execFileSync("unzip", ["-p", join(dir, "blob", zip), "report.jsonl"], {
    encoding: "utf8",
  });
  expect(events).toContain('"method":"onTestEnd"');
  return { found, results, events, dir };
}

export function control(pr: Proposal) {
  const { results } = capture(pr, "required", pr.base, [boot]);
  expect(results.stats.expected).toBe(8);
  return pr;
}
