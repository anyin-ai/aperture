import { join } from "node:path";
import { expect, test } from "@playwright/test";
import { attempt } from "./actions.ts";
import {
  checkout,
  cleanup,
  commit,
  copy,
  feature,
  git,
  land,
  listed,
  read,
  review,
  write,
} from "./fixture.ts";
import { command, heldOut, next, pending, program, verdict, verify, workflow } from "./history.ts";

test.afterEach(cleanup);

function delivery(advisory = false) {
  const repo = pending(false, advisory);
  const a = commit(repo, { [command]: program("version 3") }, feature("901", "implementer"));
  const b = verify(repo, a, next, [1]);
  expect(git(repo, "rev-parse", `${b}^`)).toBe(a);
  expect(git(repo, "diff", "--name-only", a, b).split("\n")).toEqual([verdict, heldOut]);
  expect(git(repo, "show", `${b}:${verdict}`)).toContain(`Verified: ${a}`);
  return { repo, a, b };
}

const changes = ["an implementer fix", "a clean merge bringing in main", "a test data update"];
for (const [i, change] of changes.entries()) {
  test(`@AC-57 row=${i + 1} reverify after ${change}`, async () => {
    const first = await test.step(`Given A verified, then ${change} at C and fresh CI`, () => {
      const { repo, a, b } = delivery();
      let c: string;
      if (i === 0) {
        c = commit(
          repo,
          { [command]: program("version 3", "build 8") },
          feature("901", "implementer"),
        );
      } else {
        const path = i === 1 ? "README.md" : "tests/data/status.txt";
        const start = checkout(repo);
        const base = land(repo, commit(repo, { [path]: "Run the command.\n" }));
        expect(git(repo, "diff", "--name-only", start, base)).toBe(path);
        checkout(repo, b);
        git(repo, "merge", "--no-ff", "-qm", "Sync main", base);
        c = git(repo, "rev-parse", "HEAD");
        expect(git(repo, "show", "-s", "--format=%P", c)).toBe(`${b} ${base}`);
        expect(git(repo, "diff", "--name-only", b, c)).toBe(path);
        expect(git(repo, "rev-parse", `${c}^{tree}`)).toBe(
          git(repo, "merge-tree", "--write-tree", b, base),
        );
      }
      expect(git(repo, "show", `${c}:${verdict}`)).toContain(`Verified: ${a}`);
      return { repo, a, c, pr: attempt(repo, c).pr };
    });
    const second = await test.step("And a new verifier verdict naming C", () => {
      const { repo, c } = first;
      checkout(repo, c);
      const text = read(join(repo, verdict)).replace(first.a, c);
      const tip = commit(repo, { [verdict]: text }, feature("901", "verifier"));
      expect(git(repo, "diff", "--name-only", c, tip)).toBe(verdict);
      expect(git(repo, "show", `${tip}:${verdict}`)).toContain(`Verified: ${c}`);
      return attempt(repo, tip).pr;
    });
    const [a, b] = await test.step("When the developer reviews both", () =>
      [review(first.pr), review(second)] as const);
    await test.step("Then new: the original rejects unverified C", () => {
      expect.soft(a.stdout).toMatch(/\bunverified\b/);
      expect.soft(a.decision).toContain(first.c);
      expect.soft(a.status).toBe(1);
    });
    await test.step("And the new verdict verifies C", () => {
      expect.soft(b.stdout).toMatch(/\bverified\b/);
      expect.soft(b.decision).toContain(first.c);
      expect(b.status).toBe(0);
    });
  });
}

function complete({ repo, b }: ReturnType<typeof delivery>) {
  const run = attempt(repo, b);
  expect(run.jobs.map((job) => [job.name, job.run_id, job.run_attempt, job.conclusion])).toEqual([
    ["acceptance", 71, 2, "success"],
    ["unit", 71, 2, "success"],
  ]);
  expect(run.artifacts).toHaveLength(2);
  for (const [i, producer] of ["acceptance", "unit"].entries()) {
    expect(run.needs[producer]?.outputs).toEqual({
      head: b,
      base: run.pr.base,
      merge: run.m,
      product_sha: run.m,
      workflow: `${workflow}@${run.pr.base}`,
      run: "71",
      attempt: "2",
      producer,
      artifact_id: String(run.artifacts[i]?.id),
      digest: run.artifacts[i]?.digest,
    });
  }
  return run;
}

test("@AC-58 a verifier commit changes the checkout that needs CI", async () => {
  const change = await test.step("Given A verified with verdict and held-out tests at B", () =>
    delivery());
  const run = await test.step("And protected W ran both producers on M in run 71 attempt 2", () =>
    complete(change));
  const result = await test.step("When the developer reviews the delivery", () => review(run.pr));
  await test.step("Then new: the review distinguishes A, B, D, M, W, run and attempt", () => {
    expect.soft(result.stdout).toMatch(new RegExp(`\\bverified\\b\\W+${change.a}\\b`, "i"));
    expect.soft(result.stdout).toMatch(new RegExp(`\\bhead\\b\\W+${change.b}\\b`, "i"));
    expect.soft(result.stdout).toMatch(new RegExp(`\\bbase\\b\\W+${run.pr.base}\\b`, "i"));
    expect.soft(result.stdout).toMatch(new RegExp(`\\bmerge\\b\\W+${run.m}\\b`, "i"));
    expect.soft(result.stdout).toContain(run.w);
    expect.soft(result.stdout).toMatch(/\brun\W+71\b/i);
    expect.soft(result.stdout).toMatch(/\battempt\W+2\b/i);
  });
  await test.step("And both successful producers and native evidence are named", () => {
    expect.soft(result.stdout).toMatch(/\bacceptance\b.*(?:Playwright|results\.json)/i);
    expect.soft(result.stdout).toMatch(/\bunit\b.*junit/i);
    for (const producer of ["acceptance", "unit"]) {
      expect.soft(result.stdout).toMatch(listed(producer, "(?:success|passed|pass|ok)"));
    }
    expect(result.status).toBe(0);
  });
});

function acceptanceComparison(line: string, field: string, expected: string, observed: string) {
  if (!listed("\\bacceptance\\b", field).test(line)) return false;
  if (field === "producer" && !/\bacceptance\b.*\bacceptance\b/i.test(line)) return false;
  const names = (value: string, label: RegExp) => {
    const literal = value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    const token = `(?<![\\w./@-])${literal}(?![\\w/@-]|\\.\\w)`;
    const marker = label.exec(line);
    if (!marker) return new RegExp(token).test(line);
    const text = line.slice(marker.index + marker[0].length);
    return new RegExp(`^\\W*(?:${field}\\W+)?${token}`).test(text);
  };
  return (
    names(expected, /\bexpected\b/i) && names(observed, /\b(?:observed|actual|got|received)\b/i)
  );
}

const fields = [
  "head",
  "base",
  "merge",
  "workflow",
  "run",
  "attempt",
  "producer",
  "digest",
] as const;
for (const [i, field] of fields.entries()) {
  test(`@AC-59 row=${i + 1} acceptance evidence differs in ${field}`, async () => {
    const first = await test.step("Given the complete run of scenario 58", () =>
      complete(delivery()));
    const second = await test.step(`And only the acceptance ${field} differs`, () => {
      const pr = copy(first.pr);
      const needs = structuredClone(first.needs);
      const outputs = needs.acceptance?.outputs;
      const expected = outputs?.[field];
      if (!outputs || !expected) throw new Error(`Missing ${field}`);
      const earlier = git(pr.repo, "rev-parse", `${pr.base}^`);
      const observed = {
        head: git(pr.repo, "rev-parse", `${pr.head}^`),
        base: earlier,
        merge: earlier,
        workflow: `${workflow}@${earlier}`,
        run: "70",
        attempt: "1",
        producer: "unit",
        digest: first.artifacts[1]?.digest,
      }[field];
      if (!observed) throw new Error("Missing alternate observation");
      expect(observed).not.toBe(expected);
      outputs[field] = observed;
      const path = join(pr.input, "needs.json");
      write(path, JSON.stringify(needs));
      expect(JSON.parse(read(path))).toEqual({
        ...first.needs,
        acceptance: {
          ...first.needs.acceptance,
          outputs: { ...first.needs.acceptance?.outputs, [field]: observed },
        },
      });
      return { pr, expected, observed };
    });
    const [a, b] = await test.step("When the developer reviews both", () =>
      [review(first.pr), review(second.pr)] as const);
    await test.step("Then new: acceptance is credited to the current run", () => {
      expect.soft(a.stdout).toMatch(/\bacceptance\b.*\b71\b|\b71\b.*\bacceptance\b/);
      expect.soft(a.status).toBe(0);
    });
    await test.step(`And acceptance names the expected and observed ${field}`, () => {
      const { expected, observed } = second;
      const lines = b.decision.split(/\r?\n/);
      expect
        .soft(
          lines.some((line) => acceptanceComparison(line, field, expected, observed)),
          `acceptance ${field}: expected ${expected}, observed ${observed}\n${b.decision}`,
        )
        .toBe(true);
      expect(b.status).toBe(1);
    });
  });
}

const problems = [
  "skipped job",
  "cancelled job",
  "advisory job",
  "missing report",
  "malformed report",
  "failed result",
];
for (const [i, problem] of problems.entries()) {
  test(`@AC-60 row=${i + 1} newer unit attempt: ${problem}`, async () => {
    const first = await test.step("Given a successful run at the same tip", () =>
      complete(delivery(problem === "advisory job")));
    const second = await test.step(`And the new unit attempt has ${problem}`, () => {
      const { repo, head } = first.pr;
      const run = attempt(repo, head, problem, 1, false, first.m);
      expect(run.pr.env.GITHUB_RUN_ATTEMPT).toBe("3");
      expect(run.jobs[0]).toMatchObject({
        name: "acceptance",
        run_attempt: 3,
        conclusion: "success",
      });
      expect(run.jobs[1]).toMatchObject({
        name: "unit",
        run_attempt: 3,
        conclusion: ["skipped", "cancelled", "failure"][i] ?? "success",
      });
      if (problem === "advisory job") {
        expect(git(repo, "show", `main:${workflow}`)).toContain(
          "continue-on-error: ${{ github.run_attempt == '3' }}",
        );
        expect(run.needs.unit?.result).toBe("success");
      }
      return run;
    });
    const [a, b] = await test.step("When the developer reviews each attempt in order", () =>
      [review(first.pr), review(second.pr)] as const);
    await test.step("Then new: the first credits unit with its native result", () => {
      expect.soft(a.stdout).toMatch(/\bunit\b.*junit/i);
      expect.soft(a.stdout).toMatch(listed("unit", "(?:success|passed|pass|ok)"));
      expect.soft(a.status).toBe(0);
    });
    await test.step(`And attempt 3 names unit and ${problem}`, () => {
      expect.soft(b.stdout).toMatch(/\battempt\W+3\b/i);
      expect.soft(b.stdout).toContain("unit");
      expect.soft(b.stdout).toContain(problem);
      expect(b.status).toBe(1);
    });
  });
}
