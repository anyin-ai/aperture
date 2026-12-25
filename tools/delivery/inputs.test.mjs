import { equal, throws } from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import {
  mkdirSync,
  mkdtempSync,
  readdirSync,
  renameSync,
  rmSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join } from "node:path";
import process from "node:process";
import { test } from "node:test";
import { json, python, suite } from "./evidence.mjs";

test("the archive reader isolates the caller environment and returns complete UTF-8 data", (t) => {
  const marker = "DELIVERY_PARENT_MARKER";
  const previous = process.env[marker];
  t.after(() => {
    if (previous === undefined) delete process.env.DELIVERY_PARENT_MARKER;
    else process.env[marker] = previous;
  });
  process.env[marker] = "parent";
  equal(python(`import os; print(os.getenv('${marker}', 'absent'))`, ""), "absent");
  equal(python("import os; print(os.environ['PATH'])", ""), process.env.PATH);
  const data = "測試".repeat(400000) + " final record";
  equal(python("import sys; print(sys.stdin.read())", data), data);
});

function reports(t) {
  const root = mkdtempSync(join(tmpdir(), "native-input-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const dir = join(root, "required");
  const cwd = join(root, "project");
  mkdirSync(dir);
  mkdirSync(cwd);
  symlinkSync(join(import.meta.dirname, "node_modules"), join(cwd, "node_modules"), "dir");
  const source = `import {test, expect} from "@playwright/test";
test("@AC-1 Export",()=>expect(["name"]).toContain("name"));`;
  const expected = new Map();
  const tip = new Set();
  for (const slug of ["107-people", "108-groups"]) {
    mkdirSync(join(cwd, slug));
    writeFileSync(join(cwd, slug, "export.spec.mjs"), source);
    tip.add(`tests/acceptance/${slug}/export.spec.mjs`);
    const criterion = `${slug.slice(0, 3)}/@AC-1`;
    expected.set(`${criterion}/1/test`, { slug, criterion });
  }
  const cli = createRequire(import.meta.url).resolve("@playwright/test/cli");
  const invoke = (args, env = {}) => {
    const result = spawnSync(
      process.execPath,
      [cli, "test", "--workers=1", "--forbid-only", "--output", join(root, "results"), ...args],
      { cwd, env: { PATH: process.env.PATH, ...env }, encoding: "utf8" },
    );
    equal(result.status, 0, result.stdout + result.stderr);
    return result.stdout;
  };
  const listPath = join(dir, "list.json");
  const runPath = join(dir, "results.json");
  writeFileSync(listPath, invoke(["--list", "--reporter=json"]));
  invoke(["--reporter=list,blob,json", "--trace=on"], {
    PLAYWRIGHT_JSON_OUTPUT_FILE: runPath,
    PLAYWRIGHT_BLOB_OUTPUT_DIR: join(dir, "blob"),
  });
  writeFileSync(join(dir, "exit.txt"), "0\n");
  const list = json(listPath);
  const run = json(runPath);
  const blob = join(dir, "blob", readdirSync(join(dir, "blob"))[0]);
  const events = execFileSync("unzip", ["-p", blob, "report.jsonl"], { encoding: "utf8" })
    .trim()
    .split("\n")
    .map((line) => JSON.parse(line));
  function replay(edit = () => {}) {
    const data = globalThis.structuredClone({ list, run, events });
    const event = (method) => data.events.find((row) => row.method === method).params;
    const ctx = {
      input: root,
      tip,
      projects: ["test"],
      repo: { read: () => source },
      scratch: mkdtempSync(join(root, "review-")),
    };
    edit(data, event, ctx);
    writeFileSync(listPath, JSON.stringify(data.list));
    writeFileSync(runPath, JSON.stringify(data.run));
    writeFileSync(
      join(root, "report.jsonl"),
      data.events.map((row) => JSON.stringify(row)).join("\n") + "\n",
    );
    execFileSync("zip", ["-q", blob, "report.jsonl"], { cwd: root });
    return suite(ctx, "required", expected);
  }
  return { root, blob, replay, expected };
}

test("each native record must match its own project, ID, location, run and source trace", (t) => {
  const { root, blob, replay, expected } = reports(t);
  equal(replay(), blob);
  for (const [edit, reason] of [
    [(d) => (d.list.config.version = "old"), /wrong runner/],
    [(d) => (d.run.config.rootDir += "/other"), /wrong runner/],
    [(d) => (d.list.config.projects[0].id = "other"), /discovery projects changed/],
    [(d) => (d.run.config.projects[0].repeatEach = 2), /retry or repeated project/],
    [(d) => (d.run.config.projects[0].id = "other"), /retry or repeated project/],
    [(d) => (d.run.config.projects[0].retries = 1), /retry or repeated project/],
    [(d) => (d.run.config.shard = { current: 1, total: 2 }), /partial execution/],
    [
      (d) => {
        for (const r of [d.list, d.run]) {
          const [a, b] = r.suites.map((s) => s.specs[0]);
          [a.id, b.id] = [b.id, a.id];
        }
      },
      /missing native result/,
    ],
    [
      (d) => {
        for (const r of [d.list, d.run]) r.suites[0].specs[0].id = "absent";
      },
      /missing native result/,
    ],
    [
      (d) => {
        for (const r of [d.list, d.run]) r.suites[0].specs[0].column++;
      },
      /wrong test location/,
    ],
    [
      (d) => (d.run.suites[0].specs[0].tests[0].results[0].startTime = "2000-01-01T00:00:00.000Z"),
      /wrong run/,
    ],
    [(_, event) => (event("onTestBegin").result.retry = 1), /wrong project or retry/],
    [(_, event) => (event("onTestEnd").test.expectedStatus = "failed"), /wrong project or retry/],
    [(_, event) => (event("onTestEnd").result.status = "failed"), /wrong run/],
    [
      (_, event) => event("onTestEnd").result.errors.push({ message: "worker stopped" }),
      /unexpected errors/,
    ],
    [
      (_, event) => (event("onAttach").attachments[0].path = "resources/absent.zip"),
      /wrong test bytes/,
    ],
    [
      (_, event) => event("onAttach").attachments.push({ ...event("onAttach").attachments[0] }),
      /missing native trace/,
    ],
    [(_, event) => (event("onEnd").result.status = "interrupted"), /incomplete blob/],
    [
      (_, event) => {
        const entries = event("onProject").project.suites[0].entries;
        entries.push({ ...entries[0], testId: "extra", title: "@AC-2 Another export" });
      },
      /wrong blob count/,
    ],
    [
      (d, event) => {
        const id = event("onTestBegin").testId;
        d.events = d.events.filter(
          ({ params }) => params?.testId !== id && params?.test?.testId !== id,
        );
      },
      /wrong blob count/,
    ],
    [
      (d) =>
        d.events.splice(-1, 0, {
          method: "onError",
          params: { error: { message: "worker failed" } },
        }),
      /incomplete blob/,
    ],
    [
      (_, __, ctx) => (ctx.repair = { key: "107/@AC-1/1/test", path: "other.spec.ts" }),
      /outside dispute/,
    ],
  ])
    throws(() => replay(edit), reason);
  equal(replay(), blob);
  renameSync(blob, `${blob}.old`);
  const ctx = { input: root, projects: ["test"], scratch: mkdtempSync(join(root, "review-")) };
  throws(() => suite(ctx, "required", expected), /missing or duplicate Playwright blob/);
});
