import assert from "node:assert/strict";
import console from "node:console";
import process from "node:process";
import { readFileSync, readdirSync } from "node:fs";
import { join, relative } from "node:path";
import { parse } from "yaml";
import { digest, json, python } from "./evidence.mjs";
import { sha } from "./history.mjs";

export function compare(label, expected, observed) {
  for (const [field, value] of Object.entries(expected)) {
    const actual = observed?.[field];
    assert(value === actual, `${label} ${field} expected ${value} observed ${actual}`);
  }
}

function exact(label, expected, observed) {
  assert.deepEqual(
    [...observed].sort(),
    [...expected].sort(),
    `${label}: missing or unexpected output; expected ${expected} observed ${observed}`,
  );
}

export function checkJob(job, result, identity) {
  const { name, conclusion, steps } = job;
  compare(name, { ...identity, status: "completed" }, job);
  assert(
    conclusion === "success",
    `${name} ${conclusion === "failure" && result === "success" ? "advisory" : conclusion} job`,
  );
  assert(result === "success", `${name} ${result} result`);
  const required = ["checkout", name, "upload"];
  let next = 0;
  for (const [i, step] of steps.entries()) {
    compare(
      `${name} ${step.name}`,
      { number: i + 1, status: "completed", conclusion: "success" },
      step,
    );
    if (step.name === required[next]) next++;
  }
  assert(next === required.length, `${name} missing required step`);
}

export function junit(xml) {
  const result = python(
    `
import sys, xml.etree.ElementTree as ET
try:
    root = ET.fromstring(sys.stdin.buffer.read())
    cases = list(root.iter('testcase'))
    assert root.tag in ('testsuite', 'testsuites') and cases
    assert all(c.get('name') for c in cases)
    bad = any(e.tag in ('failure','error','skipped') or
              any(int(e.get(k,0)) for k in ('failures','errors','skipped')) for e in root.iter())
    print('failed result' if bad else 'passed')
except (ET.ParseError, AssertionError, ValueError):
    print('malformed report')
`,
    xml,
  );
  assert(result === "passed", result);
}

function native(producer, file, input, archives) {
  const members = JSON.parse(
    python(
      `
import hashlib, json, zipfile, sys
with zipfile.ZipFile(sys.argv[1]) as z:
    assert len(set(z.namelist())) == len(z.namelist())
    print(json.dumps({n: hashlib.sha256(z.read(n)).hexdigest()
                      for n in z.namelist() if not n.endswith('/')}))
`,
      "",
      file,
    ),
  );
  if (producer === "unit") {
    assert(members["junit.xml"], "missing report");
    exact(producer, ["junit.xml"], Object.keys(members));
    junit(
      python(
        "import zipfile,sys; sys.stdout.buffer.write(zipfile.ZipFile(sys.argv[1]).read('junit.xml'))",
        "",
        file,
      ),
    );
    return "JUnit";
  }
  assert(["acceptance", "red"].includes(producer), "unsupported native scope");
  const expected = {};
  for (const [name, blob] of archives) {
    if ((name === "red") !== (producer === "red")) continue;
    for (const path of ["list.json", "results.json", "exit.txt"]
      .map((f) => join(input, name, f))
      .concat(blob)) {
      expected[relative(input, path)] = digest(readFileSync(path));
    }
  }
  assert(Object.keys(expected).length, "missing report");
  exact(producer, Object.keys(expected), Object.keys(members));
  compare(producer, expected, members);
  return "Playwright results.json";
}

function advisory(value, attempt) {
  if (value === undefined || value === false) return false;
  const condition = String(value).match(/^\$\{\{\s*github\.run_attempt\s*==\s*'(\d+)'\s*\}\}$/);
  return !condition || condition[1] === attempt;
}

export function actions(ctx, archives) {
  const { repo, base, head, input } = ctx;
  const {
    MERGE_SHA: merge,
    GITHUB_REPOSITORY: repository,
    GITHUB_RUN_ID: run,
    GITHUB_RUN_ATTEMPT: attempt,
    REQUIRED_PRODUCERS,
  } = process.env;
  const workflow = ".github/workflows/ci.yml";
  const load = (name) => json(join(input, `${name}.json`));
  const pr = load("pr");
  const observed = load("run");
  const needs = load("needs");
  const jobs = load("jobs");
  const artifacts = load("artifacts");
  const producers = REQUIRED_PRODUCERS.split(",");
  const positive = (v) => Number.isSafeInteger(Number(v)) && /^[1-9]\d*$/.test(v);
  assert(
    sha.test(merge) && [run, attempt, pr.number, pr.base.repo.id].every(positive) && repository,
    "missing CI identity",
  );
  console.log(
    "head",
    head,
    "base",
    base,
    "merge",
    merge,
    `${workflow}@${base}`,
    "run",
    run,
    "attempt",
    attempt,
  );
  compare(
    "workflow",
    {
      GITHUB_SHA: base,
      GITHUB_WORKFLOW_SHA: base,
      GITHUB_WORKFLOW_REF: `${repository}/${workflow}@refs/heads/main`,
    },
    process.env,
  );
  compare("PR", { state: "open", merge_commit_sha: merge }, pr);
  compare("PR base", { ref: "main", sha: base }, pr.base);
  compare("PR head", { sha: head }, pr.head);
  compare("repository", { full_name: repository }, pr.base.repo);
  const live = () => {
    const prefix = `refs/pull/${pr.number}/`;
    compare(
      "live refs",
      { head, base, merge },
      {
        head: repo.ref(prefix + "head"),
        base: repo.ref("refs/heads/main"),
        merge: repo.ref(prefix + "merge"),
      },
    );
  };
  live();
  assert(repo.git("show", "-s", "--format=%P", merge) === `${base} ${head}`, "wrong merge parents");
  assert(
    repo.git("rev-parse", `${merge}^{tree}`) === repo.git("rev-parse", `${head}^{tree}`),
    "wrong merge tree",
  );
  const identity = { run_id: Number(run), run_attempt: Number(attempt), head_sha: base };
  compare(
    "run",
    {
      id: Number(run),
      run_attempt: Number(attempt),
      path: workflow,
      head_sha: base,
      head_branch: "main",
      status: "completed",
      event: "workflow_dispatch",
    },
    observed,
  );
  compare("run repository", { id: pr.base.repo.id, full_name: repository }, observed.repository);
  assert(
    producers.includes("acceptance") && new Set(producers).size === producers.length,
    "invalid producers",
  );
  if (archives.has("red")) assert(producers.includes("red"), "missing RED producer");
  exact("needs", producers, Object.keys(needs));
  exact(
    "jobs",
    producers,
    jobs.jobs.map((j) => j.name),
  );
  assert(
    jobs.total_count === jobs.jobs.length && artifacts.total_count === artifacts.artifacts.length,
    "incomplete observations",
  );
  const ids = new Set();
  const jobIds = new Set();
  const policy = parse(repo.read(base, workflow), { maxAliasCount: 1000 });
  for (const producer of producers) {
    try {
      const { result, outputs } = needs[producer];
      const job = jobs.jobs.find((j) => j.name === producer);
      checkJob(job, result, identity);
      assert(positive(job.id) && !jobIds.has(job.id), "duplicate job");
      jobIds.add(job.id);
      const rule = policy.jobs[producer];
      assert(
        rule && ![rule, ...rule.steps].some((s) => advisory(s["continue-on-error"], attempt)),
        "advisory job",
      );
      const id = outputs.artifact_id;
      assert(positive(id) && !ids.has(id), "invalid artifact ID");
      ids.add(id);
      const artifact = artifacts.artifacts.find((a) => a.id === Number(id));
      const file = join(input, "artifacts", `${id}.zip`);
      const bytes = readFileSync(file);
      const hash = `sha256:${digest(bytes)}`;
      const product_sha = producer === "red" ? (ctx.repair?.revision ?? base) : merge;
      const expected = {
        base,
        head,
        merge,
        workflow: `${workflow}@${base}`,
        run,
        attempt,
        producer,
        product_sha,
        artifact_id: String(artifact?.id),
        digest: hash,
      };
      compare(producer, expected, outputs);
      exact(producer, Object.keys(expected), Object.keys(outputs));
      compare(producer, { expired: false, digest: hash, size_in_bytes: bytes.length }, artifact);
      compare(
        producer,
        { id: Number(run), repository_id: pr.base.repo.id, head_sha: base, head_branch: "main" },
        artifact.workflow_run,
      );
      console.log(
        producer,
        "run",
        run,
        "success",
        native(producer, file, input, archives),
        id,
        hash,
      );
    } catch (error) {
      throw new Error(`${producer} attempt ${attempt}: ${error.message}`, { cause: error });
    }
  }
  exact(
    "artifacts",
    [...ids],
    artifacts.artifacts.map((a) => String(a.id)),
  );
  exact(
    "downloads",
    [...ids].map((id) => `${id}.zip`),
    readdirSync(join(input, "artifacts")),
  );
  compare("run", { conclusion: "success" }, observed);
  live();
}
