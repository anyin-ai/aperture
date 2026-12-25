import assert from "node:assert/strict";
import console from "node:console";
import process from "node:process";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readFileSync, readdirSync, mkdirSync } from "node:fs";
import { createRequire } from "node:module";
import { join, relative, extname } from "node:path";
import { proof } from "./reporter.mjs";
import { trace } from "./trace.mjs";

const require = createRequire(import.meta.url);
const runner = require.resolve("@playwright/test/cli");
const version = require("@playwright/test/package.json").version;
const options = { encoding: "utf8", maxBuffer: 128 * 1024 * 1024, env: { PATH: process.env.PATH } };
export const read = (file) => readFileSync(file, "utf8");
export const json = (file) => JSON.parse(read(file));
export const digest = (bytes) => createHash("sha256").update(bytes).digest("hex");
export const python = (code, input, ...args) =>
  execFileSync("python3", ["-I", "-S", "-c", code, ...args], {
    ...options,
    input,
    stdio: ["pipe", "pipe", "pipe"],
  }).trim();

const prepare = `
import hashlib, io, json, sys, zipfile
def archive(file):
    z = zipfile.ZipFile(file)
    assert len(set(z.namelist())) == len(z.namelist())
    return z
blob = archive(sys.argv[1])
events = blob.read('report.jsonl')
with zipfile.ZipFile(sys.argv[2], 'x') as out:
    out.writestr('report.jsonl', events)
sources = {}
for name in blob.namelist():
    if name.endswith('.zip'):
        trace = archive(io.BytesIO(blob.read(name)))
        sources[name] = {n:hashlib.sha256(trace.read(n)).hexdigest()
                         for n in trace.namelist() if n.startswith('src/')}
print(json.dumps(sources))
`;

function replay(scratch, dir) {
  const files = readdirSync(dir);
  assert(files.length === 1 && files[0].endsWith(".zip"), "missing or duplicate Playwright blob");
  mkdirSync(scratch);
  const archive = join(dir, files[0]);
  const sources = JSON.parse(python(prepare, "", archive, join(scratch, "report.zip")));
  const reporter = join(import.meta.dirname, "reporter.mjs");
  const data = execFileSync(
    process.execPath,
    [runner, "merge-reports", `--reporter=${reporter}`, scratch],
    options,
  );
  return { sources, ...JSON.parse(data), archive };
}

function match(ctx, key, entry, record, sources, scratch, root) {
  const { test, title, location } = entry;
  const [result] = test.results;
  const file = relative(root, record.location.file);
  assert(
    `${file}:${record.location.line}:${record.location.column}` === location &&
      record.title === title,
    `${key} wrong test location`,
  );
  assert(
    record.project === test.projectName && record.expected === "passed" && !record.retry,
    `${key} wrong project or retry`,
  );
  assert(
    result.status === record.status &&
      result.startTime === record.startTime &&
      result.duration === record.duration,
    `${key} wrong run`,
  );
  assert(record.traces.length === 1, `${key} missing native trace`);
  const traceFile = relative(scratch, record.traces[0]);
  const hash = createHash("sha1").update(record.location.file).digest("hex");
  const path = `tests/acceptance/${file}`;
  const revision = ctx.repair || ctx.kind === "test" ? ctx.head : ctx.base;
  const observed = sources[traceFile]?.[`src/${hash}${extname(file)}`];
  assert(
    ctx.tip.has(path) && observed === digest(ctx.repo.read(revision, path)),
    `${key} wrong test bytes ${path}`,
  );
  if (ctx.repair?.key === key) assert(path === ctx.repair.path, `${key} outside dispute`);
}

export function observedRunner(config, projects) {
  assert(config.forbidOnly === true && !config.shard, "focused or partial execution");
  const names = config.projects.map((p) => p.name || "test");
  assert.deepEqual(names, projects, "wrong project selection");
  for (const p of config.projects)
    assert(p.id === p.name && p.repeatEach === 1 && p.retries === 0, "retry or repeated project");
}

export function suite(ctx, name, expected) {
  const dir = join(ctx.input, name);
  const red = name === "red";
  const scratch = join(ctx.scratch, name);
  const list = json(join(dir, "list.json"));
  const run = json(join(dir, "results.json"));
  const root = run.config.rootDir;
  assert(
    root && list.config.rootDir === root && [list, run].every((r) => r.config.version === version),
    "wrong runner",
  );
  const cases = trace(expected, list, run, read(join(dir, "exit.txt")), red);
  observedRunner(run.config, ctx.projects);
  assert.deepEqual(
    list.config.projects.map((p) => p.id),
    run.config.projects.map((p) => p.id),
    "discovery projects changed",
  );
  const replayed = replay(scratch, join(dir, "blob"));
  const { records, total, failures, status, sources } = replayed;
  assert(!failures.length && status === (red ? "failed" : "passed"), `${name} incomplete blob`);
  assert(records.length === cases.size && total === cases.size, `${name} wrong blob count`);
  for (const [key, entry] of cases) {
    const [id, project] = JSON.parse(entry.identity);
    const record = records.find(
      (r) =>
        r.project === project &&
        r.title === entry.title &&
        relative(root, r.location.file) === entry.location.split(":")[0],
    );
    assert(
      record &&
        records.some(
          (r) =>
            r.id === id && r.title === record.title && r.location.file === record.location.file,
        ),
      `${key} missing native result`,
    );
    match(ctx, key, entry, record, sources, scratch, root);
    if (red) {
      const base = ctx.repair?.revision ?? ctx.base;
      assert(
        process.env.PRODUCT_SHA === base,
        `${key} wrong base; expected ${base} observed ${process.env.PRODUCT_SHA}`,
      );
      console.log(key, "base", base);
      const [result] = entry.test.results;
      assert(result.error?.message === record.errors[0]?.message, `${key} wrong first error`);
      assert.deepEqual(
        result.error.location,
        record.errors[0].location,
        `${key} wrong first location`,
      );
      try {
        proof(record);
      } catch (error) {
        throw new Error(`${key} ${error.message}`, { cause: error });
      }
    } else assert(!record.errors.length, `${key} unexpected errors`);
    console.log(key, red ? "RED" : "passed");
  }
  return replayed.archive;
}
