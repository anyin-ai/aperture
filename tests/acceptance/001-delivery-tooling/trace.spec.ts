import { join } from "node:path";
import { expect, test } from "@playwright/test";
import type { JSONReport } from "@playwright/test/reporter";
import {
  checkout,
  cleanup,
  commit,
  copy,
  feature,
  git,
  listed,
  proposal,
  review,
  write,
} from "./fixture.ts";
import { boot, old, repository, required, scenario, spec } from "./history.ts";
import { capture, control, report } from "./native.ts";

test.afterEach(cleanup);

const original = scenario("version 2");
const invalid = [
  ["exactly one When", original.replace("  Then", "  When the developer runs it again\n  Then")],
  ["missing @AC", original.replace("@AC-1 ", "")],
  ["one persona", original.replace("@mode-test", "@persona-visitor @mode-test")],
  ["duplicate", `${original}\n\n${scenario("build 7")}`],
] as const;

for (const [i, [reason, changed]] of invalid.entries()) {
  test(`@AC-48 row=${i + 1} review before tests: ${reason.replace("@", "")}`, async () => {
    const first = await test.step("Given a spec PR for 900 without tests", () => {
      const repo = repository();
      checkout(repo);
      const head = commit(repo, spec(old, original), feature("900", "spec-author"));
      expect(git(repo, "ls-tree", head, `tests/acceptance/${old}`)).toBe("");
      expect(git(repo, "show", `${head}:specs/${old}/spec.md`)).toContain(original);
      return control(proposal(repo, head));
    });
    const second = await test.step(`And a copy violating ${reason}`, () => {
      const { repo } = first;
      checkout(repo);
      const head = commit(repo, spec(old, changed), feature("900", "spec-author"));
      expect(git(repo, "diff", "--name-only", first.head, head)).toBe(`specs/${old}/spec.md`);
      expect(git(repo, "show", `${head}:specs/${old}/spec.md`)).toContain(changed);
      return { ...copy(first), head };
    });
    const [a, b] = await test.step("When the developer reviews both", () =>
      [review(first), review(second)] as const);
    await test.step("Then new: the original is approved on merge for 900", () => {
      expect.soft(a.stdout).toMatch(listed("900", "approved on merge"));
      expect.soft(a.status).toBe(0);
    });
    await test.step(`And the copy names the scenario and ${reason}`, () => {
      expect.soft(b.stdout).toContain(reason);
      expect
        .soft(b.stdout)
        .toMatch(reason === "missing @AC" ? /Show version 2/ : /Show (version 2|build 7)|@AC-1\b/);
      expect(b.status).toBe(1);
    });
  });
}

const target = "900/@AC-1/2/ory";

function outline() {
  const repo = repository(true);
  required(repo, "outline");
  checkout(repo);
  const pr = proposal(repo, commit(repo, { "README.md": "Run status locally.\n" }));
  const { found, results } = capture(pr, "required", pr.base, [boot, old]);
  expect(results.stats.expected).toBe(12);
  for (const data of [found, results]) {
    const specs = rows(data);
    expect(specs.map((s) => s.title)).toEqual([
      "@AC-1 row=1 Show version 2",
      "@AC-1 row=2 Show build 7",
    ]);
    for (const item of specs) {
      expect(item.tests.map((t) => t.projectName)).toEqual(["test", "ory"]);
      if (data === results) {
        for (const t of item.tests) {
          expect(t.results).toMatchObject([{ status: "passed", retry: 0 }]);
        }
      }
    }
  }
  return pr;
}

function rows(data: JSONReport) {
  const suite = data.suites.find((item) => item.file === "900-old/old.spec.ts");
  if (!suite) throw new Error("Missing outline");
  return suite.specs;
}

const discovery = [
  ["omits ory", target],
  ["repeats row 1 in test", "duplicate"],
  ["substitutes @AC-10", "@AC-10"],
  ["moves row 2", "901/@AC-1/2/ory"],
  ["adds a criterion", "one criterion"],
] as const;

for (const [i, [change, detail]] of discovery.entries()) {
  test(`@AC-49 row=${i + 1} discovery ${change.replace("@", "")}`, async () => {
    const first = await test.step("Given two rows in both projects", outline);
    const second = await test.step(`And discovery ${change}`, () => {
      const pr = copy(first);
      const path = join(pr.input, "required/list.json");
      const data = report(path);
      const specs = rows(data);
      const row = specs[1];
      if (!row) throw new Error("Missing second row");
      if (i === 0) row.tests.splice(1, 1);
      if (i === 1) {
        const ory = row.tests.splice(1);
        specs.push({ ...row, tests: ory });
        row.title = row.title.replace("row=2", "row=1");
      }
      if (i === 2) {
        row.title = row.title.replace("@AC-1", "@AC-10");
        row.tags = ["AC-10"];
      }
      if (i === 3) {
        specs.splice(1, 1);
        row.file = "901-new/new.spec.ts";
        data.suites.push({ title: row.file, file: row.file, line: 0, column: 0, specs: [row] });
      }
      if (i === 4) {
        row.title += " @AC-2";
        row.tags.push("AC-2");
      }
      write(path, JSON.stringify(data));
      const changed = report(path).suites.flatMap((suite) => suite.specs);
      const entries = changed.filter((s) => s.title.includes("build 7"));
      expect(entries.flatMap((s) => s.tests)).toHaveLength(i === 0 ? 1 : 2);
      if (i === 0) expect(entries[0]?.tests[0]?.projectName).toBe("test");
      if (i === 1) {
        expect(
          rows(report(path)).map((s) => [s.title.slice(0, 11), s.tests.map((t) => t.projectName)]),
        ).toEqual([
          ["@AC-1 row=1", ["test", "ory"]],
          ["@AC-1 row=1", ["test"]],
          ["@AC-1 row=2", ["ory"]],
        ]);
      }
      if (i === 2) expect(entries[0]?.title).toMatch(/^@AC-10 /);
      if (i === 3) expect(entries[0]?.file).toBe("901-new/new.spec.ts");
      if (i === 4) expect(entries[0]?.title).toMatch(/^@AC-1 .* @AC-2$/);
      return pr;
    });
    const [a, b] = await test.step("When the developer reviews both", () =>
      [review(first), review(second)] as const);
    await test.step("Then new: the original lists all four passing cases", () => {
      for (const id of ["900/@AC-1/1/test", "900/@AC-1/1/ory", "900/@AC-1/2/test", target]) {
        expect.soft(a.stdout).toMatch(listed(id, "passed"));
      }
      expect.soft(a.status).toBe(0);
    });
    await test.step(`And discovery identifies ${detail}`, () => {
      expect.soft(b.stdout).toContain("discovery");
      expect.soft(b.stdout).toContain(detail);
      expect(b.status).toBe(1);
    });
  });
}

const execution = ["missing", "duplicate", "skipped", "expected failure", "retry", "wrong project"];

for (const [i, result] of execution.entries()) {
  test(`@AC-50 row=${i + 1} required execution: ${result}`, async () => {
    const [first, second] = await test.step(`Given both discover ${target} once`, () => {
      const pr = outline();
      const other = copy(pr);
      for (const { input } of [pr, other]) {
        const row = rows(report(join(input, "required/list.json")))[1];
        expect(row?.tests.filter((t) => t.projectName === "ory")).toHaveLength(1);
      }
      return [pr, other] as const;
    });
    await test.step(`And only the second execution has ${result}`, () => {
      const path = join(second.input, "required/results.json");
      const data = report(path);
      const entry = rows(data)[1]?.tests[1];
      const attempt = entry?.results[0];
      if (!entry || !attempt) throw new Error("Missing ory execution");
      if (result === "missing") entry.results = [];
      if (result === "duplicate") entry.results.push(structuredClone(attempt));
      if (result === "skipped") {
        entry.status = "skipped";
        attempt.status = "skipped";
      }
      if (result === "expected failure") {
        entry.expectedStatus = "failed";
        attempt.status = "failed";
      }
      if (result === "retry") attempt.retry = 1;
      if (result === "wrong project") entry.projectName = entry.projectId = "test";
      write(path, JSON.stringify(data));
      const actual = rows(report(path))[1]?.tests[1];
      if (i === 0) expect(actual?.results).toEqual([]);
      if (i === 1) expect(actual?.results).toEqual([attempt, attempt]);
      if (i === 2) expect(actual?.results[0]?.status).toBe("skipped");
      if (i === 3) {
        expect(actual).toMatchObject({ expectedStatus: "failed", results: [{ status: "failed" }] });
      }
      if (i === 4) expect(actual?.results[0]?.retry).toBe(1);
      if (i === 5) expect(actual?.projectName).toBe("test");
    });
    const [a, b] = await test.step("When the developer reviews both", () =>
      [review(first), review(second)] as const);
    await test.step(`Then new: ${target} passed in the original`, () => {
      expect.soft(a.stdout).toMatch(listed(target, "passed"));
      expect.soft(a.status).toBe(0);
    });
    await test.step(`And the copy rejects ${target} as ${result}`, () => {
      expect.soft(b.stdout).toContain(target);
      expect.soft(b.stdout).toContain(result);
      expect(b.status).toBe(1);
    });
  });
}
