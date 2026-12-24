import { deepEqual, equal, ok, rejects, throws } from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import console from "node:console";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join } from "node:path";
import process from "node:process";
import { test } from "node:test";
import { suite, json } from "./evidence.mjs";
import Observations, { proof } from "./reporter.mjs";

const cli = createRequire(import.meta.url).resolve("@playwright/test/cli");
const folder = "000-boot";
const source = `import { test, expect } from "@playwright/test";
test("@AC-1 Search results", async () => {
  for (let page = 0; page < 96; page++)
    await test.step("When reading " + page + " é".repeat(12000), async () => {});
  expect(2 + 3).toBe(5);
});
${Array.from({ length: 6 }, (_, i) => `test("@AC-${i + 2} Read page", async () => expect(${i + 2}).toBeGreaterThan(1));`).join("\n")}
test("@AC-8 Final result", async () => {
  await test.step("Then the final page is visible", async () => expect("last").toContain("last"));
});
`;

function capture(root, name = "required", text = source) {
  const project = join(root, "project");
  const dir = join(root, name);
  mkdirSync(join(project, folder), { recursive: true });
  mkdirSync(dir);
  symlinkSync(join(import.meta.dirname, "node_modules"), join(project, "node_modules"), "dir");
  writeFileSync(join(project, folder, "search.spec.mjs"), text);
  const invoke = (args, env = {}) =>
    execFileSync(process.execPath, [cli, "test", "--forbid-only", "--retries=0", ...args], {
      cwd: project,
      env: { PATH: process.env.PATH, ...env },
      maxBuffer: 32 * 1024 * 1024,
    });
  writeFileSync(join(dir, "list.json"), invoke(["--list", "--reporter=json"]));
  const run = () =>
    invoke(["--reporter=json,blob", "--trace=on"], {
      PLAYWRIGHT_BLOB_OUTPUT_DIR: join(dir, "blob"),
      PLAYWRIGHT_JSON_OUTPUT_FILE: join(dir, "results.json"),
    });
  if (name === "red") throws(run, { status: 1 });
  else run();
  writeFileSync(join(dir, "exit.txt"), name === "red" ? "1\n" : "0\n");
  return dir;
}

test("native RED binds the assertion to its product revision, test file and observed location", (t) => {
  const root = mkdtempSync(join(tmpdir(), "proof-"));
  const env = { ...process.env };
  t.after(() => {
    process.env = env;
    rmSync(root, { recursive: true, force: true });
  });
  const text = `import {test, expect} from "@playwright/test";
test("@AC-1 Export",async()=>{
  const data=await test.step("Given a collection",()=>["title"]);
  const columns=await test.step("When exporting",()=>data.join(","));
  await test.step("Then title is visible",()=>expect(columns).toContain("title"));
  await test.step("And new: author is visible",()=>expect(columns).toContain("author"));
});`;
  const dir = capture(root, "red", text);
  const key = "000/@AC-1/1/test";
  const file = `tests/acceptance/${folder}/search.spec.mjs`;
  const expected = new Map([[key, { slug: folder, criterion: "000/@AC-1" }]]);
  const base = "f".repeat(40);
  const head = "b".repeat(40);
  const ctx = {
    input: root,
    base,
    head,
    kind: "test",
    tip: new Set([file]),
    projects: ["test"],
    repo: {
      read(rev, path) {
        equal(rev, head);
        equal(path, file);
        return text;
      },
    },
  };
  function replay() {
    ctx.scratch = mkdtempSync(join(root, "review-"));
    suite(ctx, "red", expected);
  }
  process.env.PRODUCT_SHA = head;
  throws(replay, /wrong base/);
  process.env.PRODUCT_SHA = base;
  const log = t.mock.method(console, "log", () => {});
  replay();
  ok(log.mock.calls.some((c) => c.arguments.join(" ") === `${key} RED`));
  ctx.repair = { key, path: file, revision: head };
  throws(replay, /wrong base/);
  delete ctx.repair;
  const path = join(dir, "results.json");
  const data = json(path);
  const result = data.suites[0].specs[0].tests[0].results[0];
  result.error.location.column++;
  writeFileSync(path, JSON.stringify(data));
  throws(replay, /wrong first location/);
  result.error.message = "different observation";
  writeFileSync(path, JSON.stringify(data));
  throws(replay, /wrong first error/);
});

function reviewFixture(root) {
  const dir = join(root, "repo");
  mkdirSync(dir);
  const git = (...args) =>
    execFileSync(
      "git",
      ["-C", dir, "-c", "user.name=Local", "-c", "user.email=test@example.invalid", ...args],
      { encoding: "utf8" },
    ).trim();
  git("init", "-q", "-b", "main");
  const write = (path, data) => {
    mkdirSync(join(dir, path, ".."), { recursive: true });
    writeFileSync(join(dir, path), data);
  };
  const scenarios = Array.from(
    { length: 8 },
    (_, i) => `\`\`\`gherkin
@AC-${i + 1} @persona-developer
Scenario: Page ${i + 1}
  Given a collection
  When I open page ${i + 1}
  Then the page is displayed
\`\`\``,
  );
  write(
    "specs/000-boot/spec.md",
    `## Supersedes\n\nNone.\n\n## Scenarios\n\n${scenarios.join("\n\n")}\n`,
  );
  write("tests/acceptance/000-boot/search.spec.mjs", source);
  write("quality/roles.yaml", readFileSync(join(import.meta.dirname, "../../quality/roles.yaml")));
  write("docs/glossary.md", "@persona-developer");
  write("tests/acceptance/playwright.config.ts", "export default {};");
  git("add", ".");
  git("commit", "-qm", "chore: base");
  const base = git("rev-parse", "HEAD");
  write("README.md", "Read locally.");
  git("add", "README.md");
  git("commit", "-qm", "docs: help\n\nRole: maintainer");
  const head = git("rev-parse", "HEAD");
  return () =>
    spawnSync(process.execPath, ["review.mjs"], {
      cwd: import.meta.dirname,
      encoding: "utf8",
      env: {
        PATH: process.env.PATH,
        TMPDIR: tmpdir(),
        GRADE: join(import.meta.dirname, "../.."),
        INPUT: join(root, "input"),
        BASE: base,
        HEAD_SHA: head,
        REPO: dir,
      },
    });
}

test("native replay receives multi-megabyte steps and validates the complete final test", (t) => {
  const root = mkdtempSync(join(tmpdir(), "native-replay-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const input = join(root, "input");
  mkdirSync(input);
  const dir = capture(input);
  rmSync(join(input, "project"), { recursive: true, force: true });
  const path = join(dir, "results.json");
  const original = readFileSync(path);
  const run = json(path);
  const first = run.suites[0].specs[0];
  const last = run.suites[0].specs.at(-1);
  ok(JSON.stringify(first.tests[0].results[0].steps).length > 2 * 1024 * 1024);
  equal(last.title, "@AC-8 Final result");
  const expected = new Map(
    Array.from({ length: 8 }, (_, i) => [
      `000/@AC-${i + 1}/1/test`,
      { slug: folder, criterion: `000/@AC-${i + 1}` },
    ]),
  );
  const file = `tests/acceptance/${folder}/search.spec.mjs`;
  const reads = [];
  const ctx = {
    input,
    projects: ["test"],
    tip: new Set([file]),
    base: "base",
    repo: {
      read(rev, name) {
        reads.push([rev, name]);
        return source;
      },
    },
  };
  function replay() {
    ctx.scratch = mkdtempSync(join(root, "replay-"));
    return suite(ctx, "required", expected);
  }
  const blob = replay();
  deepEqual(
    reads,
    Array.from({ length: 8 }, () => ["base", file]),
  );
  const review = reviewFixture(root);
  const accepted = review();
  equal(accepted.status, 0, accepted.stdout + accepted.stderr);
  ok(accepted.stdout.includes("000/@AC-8/1/test passed"));
  ok(accepted.stdout.includes("maintenance"));
  last.tests[0].results[0].duration++;
  writeFileSync(path, JSON.stringify(run));
  const refused = review();
  equal(refused.status, 1);
  ok(refused.stdout.includes("000/@AC-8/1/test wrong run"), refused.stdout);
  writeFileSync(path, original.subarray(0, original.length - 12));
  throws(replay, SyntaxError);
  writeFileSync(path, original);
  ctx.repo.read = () => source + "\n";
  throws(replay, /wrong test bytes/);
  ctx.repo.read = () => source;
  execFileSync("python3", [
    "-I",
    "-S",
    "-c",
    `
import sys, zipfile
with zipfile.ZipFile(sys.argv[1]) as z:
    files = {path:z.read(path) for path in z.namelist()}
events = files['report.jsonl'].splitlines(keepends=True)
assert b'"method":"onEnd"' in events[-1]
files['report.jsonl'] = b''.join(events[:-1])
with zipfile.ZipFile(sys.argv[1], 'w') as z:
    for path, data in files.items():
        z.writestr(path, data)
`,
    blob,
  ]);
  const incomplete = review();
  equal(incomplete.status, 1);
  ok(incomplete.stdout.includes("refused"));
});

test("the reporter awaits its writer, preserves the last record and propagates I/O failure", async (t) => {
  const reporter = new Observations();
  equal(reporter.version(), "v2");
  equal(reporter.printsToStdio(), true);
  reporter.onBegin({ allTests: () => [{}] });
  reporter.onError({ message: "worker stopped" });
  const result = {
    errors: [],
    retry: 0,
    status: "passed",
    startTime: 1,
    duration: 3,
    attachments: [
      { name: "trace", path: "proof.zip" },
      { name: "log", path: "ignored" },
    ],
  };
  const testCase = {
    title: "last",
    id: "final",
    expectedStatus: "passed",
    parent: { project: () => ({ name: "ory" }) },
  };
  reporter.onTestBegin(testCase, result);
  const parent = { category: "test.step", title: "When reading" };
  const child = {
    parent,
    category: "expect",
    title: "Expect matching",
    params: { expected: "ready" },
    annotations: [{ type: "skip" }],
  };
  for (const step of [parent, child]) reporter.onStepBegin(testCase, result, step);
  for (const step of [child, parent]) reporter.onStepEnd(testCase, result, step);
  reporter.onTestEnd(testCase, result);
  let release, observed;
  const writer = t.mock.method(process.stdout, "write", (text, callback) => {
    observed = JSON.parse(text);
    release = callback;
    return false;
  });
  try {
    const done = reporter.onEnd({ status: "failed" });
    equal(observed.status, "failed");
    equal(observed.total, 1);
    deepEqual(observed.failures, ["worker stopped"]);
    const [last] = observed.records;
    equal(last.id, "final");
    equal(last.project, "ory");
    deepEqual(last.traces, ["proof.zip"]);
    deepEqual(last.steps[1], {
      category: "expect",
      title: "Expect matching",
      expected: "ready",
      parent: 0,
      start: 1,
      end: 2,
      skipped: true,
    });
    release(new Error("stdout write failed"));
    await rejects(done, /stdout write failed/);
  } finally {
    writer.mock.restore();
  }
});

function failure() {
  const location = { file: "check.ts", line: 7, column: 1 };
  const error = { message: "observed missing field", location };
  const steps = [
    "Given a document",
    "When exporting",
    "Then the first column exists",
    "And new: the second column exists",
  ].map((title, i) => ({ category: "test.step", title, start: i * 5, end: i * 5 + 4 }));
  steps.push({
    category: "expect",
    title: "Check first",
    expected: "subject",
    parent: 2,
    start: 11,
    end: 12,
  });
  steps.push({
    category: "expect",
    title: "Check second",
    parent: 3,
    start: 16,
    end: 17,
    location,
    error,
  });
  return { steps, errors: [error] };
}

test("RED shows passing controls and the first failed observation, in order", (t) => {
  const lines = [];
  t.mock.method(console, "log", (...values) => lines.push(values.join(" ").trim()));
  proof(failure());
  deepEqual(lines, [
    "passed Given a document",
    "passed When exporting",
    "passed Then the first column exists",
    "passed Check first subject",
    "failed And new: the second column exists observed missing field",
  ]);
});

for (const [reason, alter, detail] of [
  ["wrong first error", (d) => d.errors.unshift({ message: "other failure" })],
  [
    "wrong first error",
    (d) => (d.errors[0] = { message: d.errors[0].message, location: { line: 5 } }),
    "location",
  ],
  ["wrong assertion location", (d) => (d.steps[5].location = { line: 1 })],
  ["incomplete or skipped", (d) => (d.steps[4].skipped = true)],
  ["incomplete or skipped", (d) => delete d.steps[2].end, "missing end"],
  ["incomplete earlier", (d) => (d.steps[4].end = 16)],
  ["earlier step", (d) => (d.steps[4].error = d.errors[0])],
  ["overlapping steps", (d) => (d.steps[0].end = 5)],
  ["no assertion", (d) => (d.steps[5].end = d.steps[3].end)],
  ["non-assertion error", (d) => d.errors.push({ message: "later exception" })],
  [
    "setup or teardown",
    (d) => d.steps.push({ category: "hook", start: 20, end: 21, error: d.errors[0] }),
  ],
  ["invalid step", (d) => (d.steps[0].title = "Setup")],
  [
    "Then before When",
    (d) => {
      d.steps[1].title = "Then exported";
      d.steps[2].title = "When checking";
    },
  ],
]) {
  test(`RED rejects ${reason}${detail ? `: ${detail}` : ""}`, () => {
    const data = failure();
    alter(data);
    throws(() => proof(data), new RegExp(reason));
  });
}
