import { execFileSync } from "node:child_process";
import { expect, test } from "@playwright/test";
import {
  checkout,
  cleanup,
  commit,
  feature,
  git,
  land,
  proposal,
  review,
  type Proposal,
} from "./fixture.ts";
import {
  boot,
  command,
  example,
  handoff,
  imports,
  old,
  oldTest,
  program,
  repository,
  required,
  scenario,
  spec,
} from "./history.ts";
import { capture, control } from "./native.ts";

test.afterEach(cleanup);

const id = "900/@AC-1/1/test";
const version = "version 2";
const source = imports + example(version);

interface Event {
  method: string;
  params: {
    step?: {
      id: string;
      parentStepId?: string;
      title: string;
      category: string;
      error?: { message: string; location: { line: number; column: number } };
      location?: { line: number; column: number };
      params?: { expected: string };
    };
  };
}

function observe(pr: Proposal, product: string, change = "", tests = pr.head) {
  const passes = change === "already passed";
  const { events, results } = capture(pr, "red", product, [old], tests, passes ? 0 : 1);
  expect(results.suites[0]?.specs).toHaveLength(1);
  const result = results.suites[0]?.specs[0]?.tests[0]?.results[0];
  const steps = events
    .trim()
    .split("\n")
    .map((line) => JSON.parse(line) as Event);
  const starts = steps.flatMap((e) =>
    e.method === "onStepBegin" && e.params.step ? [e.params.step] : [],
  );
  const firstError = steps.find((e) => e.method === "onStepEnd" && e.params.step?.error)?.params
    .step;
  const actions = starts.filter((s) => s.category === "test.step");
  const assertions = starts.filter((s) => s.category === "expect");
  const [ready, added] = assertions;
  expect(pr.env.PRODUCT_SHA).toBe(product);
  if (change === "setup") {
    expect(result?.error?.message).toContain("ENOENT");
    expect(actions.at(-1)?.title).toBe("When reading status");
    expect(assertions).toHaveLength(0);
    return;
  }
  expect(ready?.params?.expected).toBe("ready");
  expect(ready?.parentStepId).toBe(actions[2]?.id);
  if (change === "earlier step") {
    expect(firstError?.id).toBe(ready?.id);
    expect(actions).toHaveLength(3);
    return;
  }
  expect(actions.map((s) => s.title)).toEqual([
    "Given the command",
    "When reading status",
    "Then ready",
    "And new: version 2",
  ]);
  expect(result?.steps?.[2]?.error).toBeUndefined();
  if (change === "timed out") {
    expect(result?.status).toBe("timedOut");
  } else if (change === "no assertion") {
    expect(assertions).toHaveLength(1);
    expect(firstError?.id).toBe(actions[3]?.id);
    expect(firstError?.error?.message).toContain("plain throw");
  } else {
    expect(added?.parentStepId).toBe(actions[3]?.id);
    expect(added?.params?.expected).toContain(version);
    if (passes) {
      expect(firstError).toBeUndefined();
      expect(result?.status).toBe("passed");
    } else {
      expect(firstError?.id).toBe(added?.id);
      expect(firstError?.error?.message).toContain("ready");
      expect(firstError?.error?.message).toContain(version);
      expect(firstError?.error?.location).toMatchObject({
        line: added?.location?.line,
        column: added?.location?.column,
      });
    }
  }
}

function approved(output = program()) {
  const repo = repository();
  if (output !== program()) commit(repo, { [command]: output });
  handoff(repo, old, "spec-author", spec(old, scenario(version)));
  checkout(repo);
  return repo;
}

function testPR(repo: string, change = "") {
  const check = 'expect(text).toContain("version 2")';
  let text = source;
  if (change === "no assertion") text = text.replace(check, '{ throw new Error("plain throw"); }');
  if (change === "timed out") {
    text = text.replace(check, "{ test.setTimeout(500); return new Promise(() => {}); }");
  }
  if (change === "setup") text = text.replace("process.execPath, [file]", 'file + ".missing", []');
  const tip = commit(repo, { [oldTest]: text }, feature("900", "test-author"));
  const pr = control(proposal(repo, tip));
  let product = pr.base;
  if (change === "wrong base") {
    checkout(repo, tip);
    product = commit(repo, { [command]: program("version 1") }, feature("900", "implementer"));
    expect(git(repo, "rev-parse", `${product}^`)).toBe(tip);
    expect(product).not.toBe(pr.base);
  }
  observe(pr, product, change);
  return pr;
}

test("@AC-53 a new observation is missing on the base", async () => {
  const repo = await test.step("Given the base prints ready and exits 0", () => {
    const dir = approved();
    expect(execFileSync(process.execPath, [command], { cwd: dir, encoding: "utf8" })).toBe(
      "ready\n",
    );
    return dir;
  });
  const pr = await test.step("And the new scenario also requires version 2", () => {
    expect(git(repo, "show", `main:specs/${old}/spec.md`)).toContain(scenario(version));
    return testPR(repo);
  });
  const result = await test.step("When the developer reviews the test PR", () => review(pr));
  await test.step("Then new: the base has a ready pass followed by a version 2 failure", () => {
    expect
      .soft(result.stdout)
      .toMatch(
        /(?:pass\w*.*ready|ready.*pass\w*)[\s\S]*?(?:fail\w*.*version 2|version 2.*fail\w*)/i,
      );
    expect.soft(result.stdout).toContain(pr.base);
  });
  await test.step("And the case is RED and pending on merge", () => {
    expect.soft(result.stdout).toContain(id);
    expect.soft(result.stdout).toContain("RED");
    expect.soft(result.stdout).toContain("pending on merge");
    expect(result.status).toBe(0);
  });
});

const changes = [
  "already passed",
  "earlier step",
  "no assertion",
  "timed out",
  "setup",
  "wrong base",
];
for (const [i, reason] of changes.entries()) {
  test(`@AC-54 row=${i + 1} first new observation: ${reason}`, async () => {
    const first = await test.step("Given a test PR with the version 2 assertion failure", () =>
      testPR(approved()));
    const second = await test.step(`And a copy with ${reason}`, () => {
      const output = [program(version), 'console.log("starting");\n'][i];
      return testPR(approved(output), reason);
    });
    const [a, b] = await test.step("When the developer reviews both", () =>
      [review(first), review(second)] as const);
    await test.step("Then new: the original demonstrates RED", () => {
      expect.soft(a.stdout).toMatch(/\bRED\b/);
      expect.soft(a.status).toBe(0);
    });
    await test.step(`And the copy names ${id} and ${reason}`, () => {
      expect.soft(b.stdout).toContain(id);
      expect.soft(b.stdout).toContain(reason);
      expect(b.status).toBe(1);
    });
  });
}

function repair(change = "") {
  const repo = repository();
  const before = required(repo, change === "regression" ? "regression" : "single");
  const blob = git(repo, "rev-parse", `main:${oldTest}`);
  const disputes = `specs/${old}/disputes.md`;
  const decision = `Status: accepted\nCase: ${id}\nPath: ${oldTest}\nOld blob: ${blob}\nPre-feature: ${before}\n`;
  checkout(repo);
  if (change !== "no consent") land(repo, commit(repo, { [disputes]: decision }));
  const base = checkout(repo);
  const repaired = source
    .replace('test("@AC', 'const line = "version 2\\n";\ntest("@AC')
    .replace('toContain("version 2")', "toContain(line)");
  const files = {
    [oldTest]: repaired,
    ...(change === "no consent" ? { [disputes]: decision } : {}),
    ...(change === "outside dispute" ? { [`tests/acceptance/${old}/data.txt`]: "extra\n" } : {}),
  };
  const head = commit(repo, files, feature("900", "test-author", "independent-repair"));
  expect(git(repo, "ls-tree", "--name-only", base, disputes)).toBe(
    change === "no consent" ? "" : disputes,
  );
  expect(git(repo, "show", `${head}:${disputes}`)).toBe(decision.trim());
  expect(git(repo, "rev-parse", `${head}:${oldTest}`)).not.toBe(blob);
  const pr = proposal(repo, head);
  const tests = change === "wrong test" ? base : head;
  expect(git(repo, "rev-parse", `${tests}:${oldTest}`)).toBe(
    change === "wrong test" ? blob : git(repo, "rev-parse", `${head}:${oldTest}`),
  );
  observe(pr, before, "", tests);
  const fails = change === "regression";
  const { results } = capture(pr, "required", base, [boot, old], head, fails ? 1 : 0);
  const current = results.suites.find((s) => s.file.startsWith(old))?.specs[0]?.tests[0];
  expect(current?.results[0]?.status).toBe(fails ? "failed" : "passed");
  if (fails) expect(current?.results[0]?.error?.message).toContain("version 20");
  expect(results.stats.expected).toBe(fails ? 8 : 9);
  return { pr, before };
}

const repairs = ["no consent", "outside dispute", "wrong test", "regression"];
for (const [i, reason] of repairs.entries()) {
  test(`@AC-56 row=${i + 1} authorized repair: ${reason}`, async () => {
    const { pr, before } =
      await test.step("Given an authorized repair with RED and a current pass", () => repair());
    const other = await test.step(`And a copy with ${reason}`, () => repair(reason));
    const [a, b] = await test.step("When the developer reviews both", () =>
      [review(pr), review(other.pr)] as const);
    await test.step("Then new: the original names the repaired case and both revisions", () => {
      expect.soft(a.stdout).toContain(id);
      expect.soft(a.stdout).toContain(before);
      expect.soft(a.stdout).toContain(pr.base);
      expect.soft(a.status).toBe(0);
    });
    await test.step(`And the copy names ${id} and ${reason}`, () => {
      expect.soft(b.stdout).toContain(id);
      expect.soft(b.stdout).toContain(reason);
      expect(b.status).toBe(1);
    });
  });
}
