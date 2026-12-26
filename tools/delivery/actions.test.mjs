import { throws } from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import process from "node:process";
import { test } from "node:test";
import { actions, checkJob } from "./actions.mjs";
import { digest } from "./evidence.mjs";

const base = "1".repeat(40);
const head = "2".repeat(40);
const merge = "3".repeat(40);
const tree = "4".repeat(40);
const workflow = ".github/workflows/ci.yml";
const repository = { id: 24, full_name: "local/project" };
const execution = { run_attempt: 4, run_id: 93, head_sha: base };
const success = { status: "completed", conclusion: "success" };
const job = (name) => ({
  ...execution,
  ...success,
  name,
  steps: ["checkout", name, "upload"].map((step, i) => ({ name: step, number: i + 1, ...success })),
});

test("the entire required job must finish in order, at the selected attempt", () => {
  const check = (overrides = {}, result = "success") =>
    checkJob({ ...job("checks"), ...overrides }, result, execution);
  check();
  for (const field of Object.keys(execution))
    throws(() => check({ [field]: null }), new RegExp(field));
  for (const conclusion of ["skipped", "cancelled", "failure", "neutral", null]) {
    throws(() => check({ conclusion }), /job/);
    throws(() => check({}, conclusion), /result/);
    for (let i = 0; i < 3; i++) {
      const { steps } = job("checks");
      steps[i].conclusion = conclusion;
      throws(() => check({ steps }), /conclusion/);
    }
  }
  for (const field of ["name", "number", "status"]) {
    const { steps } = job("checks");
    steps[1][field] = null;
    throws(() => check({ steps }));
  }
  throws(() => check({ status: "queued" }), /status/);
  throws(() => check({ steps: [] }), /missing required step/);
});

function attempt(t) {
  const input = mkdtempSync(join(tmpdir(), "actions-"));
  const env = { ...process.env };
  t.after(() => {
    process.env = env;
    rmSync(input, { recursive: true, force: true });
  });
  const producers = ["acceptance", "red", "unit"];
  Object.assign(process.env, {
    MERGE_SHA: merge,
    GITHUB_REPOSITORY: repository.full_name,
    GITHUB_RUN_ID: "93",
    GITHUB_RUN_ATTEMPT: "4",
    GITHUB_SHA: base,
    GITHUB_WORKFLOW_SHA: base,
    GITHUB_WORKFLOW_REF: `${repository.full_name}/${workflow}@refs/heads/main`,
    REQUIRED_PRODUCERS: producers.join(","),
  });
  const refs = { "refs/heads/main": base, "refs/pull/42/head": head, "refs/pull/42/merge": merge };
  const rules = Object.fromEntries(
    producers.map((name) => [name, { steps: [{ run: "run tests" }] }]),
  );
  const repo = {
    ref: (name) => refs[name],
    git: (cmd) => (cmd === "show" ? `${base} ${head}` : tree),
    read: () => JSON.stringify({ jobs: rules }),
  };
  const pr = {
    number: 42,
    state: "open",
    base: { ref: "main", sha: base, repo: repository },
    head: { sha: head },
    merge_commit_sha: merge,
  };
  const run = {
    ...success,
    id: 93,
    run_attempt: 4,
    head_sha: base,
    head_branch: "main",
    event: "workflow_dispatch",
    path: workflow,
    repository,
  };
  const jobs = { total_count: 3, jobs: [] };
  const artifacts = { total_count: 3, artifacts: [] };
  const needs = {};
  const archives = new Map();
  mkdirSync(join(input, "artifacts"));
  for (const [index, name] of producers.entries()) {
    const id = 57 + index;
    const file = join(input, "artifacts", `${id}.zip`);
    const scope = name === "red" ? "red" : "required";
    let paths;
    if (name === "unit") {
      writeFileSync(
        join(input, "junit.xml"),
        "<testsuite><testcase name='completed'/></testsuite>",
      );
      paths = ["junit.xml"];
    } else {
      mkdirSync(join(input, scope, "blob"), { recursive: true });
      paths = ["list.json", "results.json", "exit.txt", "blob/report.zip"].map(
        (p) => `${scope}/${p}`,
      );
      for (const path of paths) writeFileSync(join(input, path), path);
      archives.set(scope, join(input, paths.at(-1)));
    }
    execFileSync("zip", ["-q", file, ...paths], { cwd: input });
    const archive = readFileSync(file);
    const hash = `sha256:${digest(archive)}`;
    jobs.jobs.push({ ...job(name), id: 501 + index });
    artifacts.artifacts.push({
      id,
      digest: hash,
      size_in_bytes: archive.length,
      expired: false,
      workflow_run: { id: 93, repository_id: repository.id, head_sha: base, head_branch: "main" },
    });
    needs[name] = {
      result: "success",
      outputs: {
        artifact_id: String(id),
        digest: hash,
        producer: name,
        base,
        head,
        merge,
        run: "93",
        attempt: "4",
        product_sha: name === "red" ? base : merge,
        workflow: `${workflow}@${base}`,
      },
    };
  }
  const data = { pr, run, jobs, needs, artifacts };
  function check(edit = () => {}) {
    const observed = JSON.parse(JSON.stringify(data));
    edit(observed);
    for (const [name, value] of Object.entries(observed))
      writeFileSync(join(input, `${name}.json`), JSON.stringify(value));
    actions({ repo, base, head, input }, archives);
  }
  return { check, refs, rules, input };
}

test("all dispatch identities and native bytes bind independently, including RED", (t) => {
  const { check, refs, rules, input } = attempt(t);
  check();
  process.env.REQUIRED_PRODUCERS = "acceptance,unit";
  throws(() => check(), /missing RED producer/);
  process.env.REQUIRED_PRODUCERS = "acceptance,red,unit";
  for (const name of ["GITHUB_WORKFLOW_SHA", "GITHUB_WORKFLOW_REF", "GITHUB_SHA"]) {
    const saved = process.env[name];
    process.env[name] = "changed";
    throws(() => check(), new RegExp(name));
    process.env[name] = saved;
  }
  for (const ref of Object.keys(refs)) {
    const before = refs[ref];
    refs[ref] = "moved";
    throws(() => check(), /live refs/);
    refs[ref] = before;
  }
  rules.acceptance["continue-on-error"] = "${{ github.run_attempt == '4' }}";
  throws(() => check(), /advisory job/);
  rules.acceptance["continue-on-error"] = false;
  rules.acceptance.steps[0]["continue-on-error"] = true;
  throws(() => check(), /advisory job/);
  rules.acceptance.steps[0]["continue-on-error"] = false;
  for (const field of [
    "base",
    "head",
    "merge",
    "digest",
    "workflow",
    "producer",
    "attempt",
    "run",
    "product_sha",
  ]) {
    throws(
      () => check(({ needs }) => (needs.acceptance.outputs[field] = "wrong")),
      new RegExp(`acceptance ${field} expected .* observed wrong`),
    );
  }
  for (const [mutate, reason] of [
    [(d) => (d.pr.state = "closed"), /PR state/],
    [(d) => (d.pr.base.ref = "branch"), /PR base ref/],
    [(d) => (d.pr.head.sha = base), /PR head sha/],
    [(d) => (d.run.path = "untrusted.yml"), /run path/],
    [(d) => d.run.repository.id++, /run repository id/],
    [(d) => d.run.run_attempt--, /run run_attempt/],
    [(d) => (d.run.event = "push"), /run event/],
    [(d) => (d.run.conclusion = "cancelled"), /run conclusion/],
    [(d) => d.jobs.jobs.pop(), /jobs: missing/],
    [(d) => d.jobs.total_count++, /incomplete observations/],
    [(d) => (d.jobs.jobs[1].id = d.jobs.jobs[0].id), /duplicate job/],
    [(d) => d.artifacts.artifacts[0].workflow_run.repository_id++, /repository_id/],
    [(d) => (d.artifacts.artifacts[0].workflow_run.head_sha = head), /head_sha/],
    [(d) => (d.artifacts.artifacts[0].expired = true), /expired/],
    [(d) => d.artifacts.artifacts[0].size_in_bytes++, /size_in_bytes/],
    [(d) => (d.artifacts.artifacts[0].digest = "old"), /digest/],
    [(d) => (d.needs.red.outputs.product_sha = merge), /red product_sha/],
    [(d) => (d.needs.red.outputs.artifact_id = "57"), /invalid artifact ID/],
    [(d) => (d.needs.acceptance.outputs.extra = true), /unexpected output/],
    [(d) => delete d.needs.unit, /needs: missing/],
  ])
    throws(() => check(mutate), reason);
  const results = join(input, "required/results.json");
  writeFileSync(results, "changed");
  throws(() => check(), /required\/results.json expected/);
  writeFileSync(results, "required/results.json");
  writeFileSync(join(input, "artifacts/57.zip"), "different bytes");
  throws(() => check(), /digest expected/);
});
