import { throws } from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import process from "node:process";
import { test } from "node:test";
import { actions, checkJob, compare } from "./actions.mjs";
import { digest } from "./evidence.mjs";

test("an advisory failure is distinct from a failed run or a cancelled job", () => {
  const check = (conclusion, result) =>
    checkJob({ name: "lint", status: "completed", conclusion }, result, {});
  throws(() => check("failure", "success"), /lint advisory job/);
  throws(() => check("failure", "failure"), /lint failure job/);
  throws(() => check("cancelled", "success"), /lint cancelled job/);
  throws(
    () => compare("artifact", { id: 12 }, undefined),
    /artifact id expected 12 observed undefined/,
  );
});

function dispatch(t) {
  const input = mkdtempSync(join(tmpdir(), "dispatch-"));
  const base = "a".repeat(40);
  const head = "b".repeat(40);
  const merge = "c".repeat(40);
  const workflow = ".github/workflows/ci.yml";
  const repository = { id: 128, full_name: "local/demo" };
  const environment = {
    MERGE_SHA: merge,
    GITHUB_REPOSITORY: repository.full_name,
    GITHUB_SHA: base,
    GITHUB_WORKFLOW_REF: `${repository.full_name}/${workflow}@refs/heads/main`,
    GITHUB_WORKFLOW_SHA: base,
    GITHUB_RUN_ID: "35",
    GITHUB_RUN_ATTEMPT: "12",
    REQUIRED_PRODUCERS: "acceptance",
  };
  const prior = Object.keys(environment).map((name) => [name, process.env[name]]);
  t.after(() => {
    for (const [name, value] of prior) {
      if (value === undefined) Reflect.deleteProperty(process.env, name);
      else process.env[name] = value;
    }
    rmSync(input, { recursive: true, force: true });
  });
  const success = { status: "completed", conclusion: "success" };
  const identity = { id: 35, head_sha: base, head_branch: "main" };
  const run = {
    ...identity,
    ...success,
    repository,
    path: workflow,
    run_attempt: 12,
    event: "workflow_dispatch",
  };
  const job = {
    ...success,
    id: 63,
    name: "acceptance",
    head_sha: base,
    run_id: 35,
    run_attempt: 12,
    steps: ["checkout", "acceptance", "upload"].map((name, i) => ({
      ...success,
      name,
      number: i + 1,
    })),
  };
  const pr = {
    number: 31,
    state: "open",
    base: { ref: "main", sha: base, repo: repository },
    head: { sha: head },
    merge_commit_sha: merge,
  };
  const path = join(input, "artifacts/9.zip");
  mkdirSync(join(input, "artifacts"));
  mkdirSync(join(input, "required/blob"), { recursive: true });
  for (const name of ["exit.txt", "list.json", "results.json", "blob/report.zip"])
    writeFileSync(join(input, "required", name), name);
  const reports = new Map([["required", join(input, "required/blob/report.zip")]]);
  function check({
    env = {},
    parents = `${base} ${head}`,
    tree = head,
    condition = false,
    moveAt,
    edit = () => {},
  } = {}) {
    Object.assign(process.env, environment, env);
    execFileSync("zip", ["-qr", path, "required"], { cwd: input });
    const bytes = readFileSync(path);
    const hash = `sha256:${digest(bytes)}`;
    const artifact = {
      id: 9,
      digest: hash,
      size_in_bytes: bytes.length,
      expired: false,
      workflow_run: { ...identity, repository_id: 128 },
    };
    const outputs = {
      base,
      head,
      merge,
      workflow: `${workflow}@${base}`,
      run: "35",
      attempt: "12",
      producer: "acceptance",
      product_sha: merge,
      artifact_id: "9",
      digest: hash,
    };
    const data = globalThis.structuredClone({
      pr,
      run,
      jobs: { total_count: 1, jobs: [job] },
      artifacts: { total_count: 1, artifacts: [artifact] },
      needs: { acceptance: { result: "success", outputs } },
    });
    edit(data);
    for (const [name, value] of Object.entries(data))
      writeFileSync(join(input, `${name}.json`), JSON.stringify(value));
    let reads = 0;
    const repo = {
      ref(name) {
        if (name === "refs/heads/main") return ++reads === moveAt ? "moved" : base;
        return name === "refs/pull/31/head" ? head : merge;
      },
      git: (command, ...args) =>
        command === "show" ? parents : args[0] === `${merge}^{tree}` ? tree : head,
      read: () =>
        JSON.stringify({ jobs: { acceptance: { steps: [{ "continue-on-error": condition }] } } }),
    };
    actions({ repo, base, head, input }, reports);
  }
  return { check, input };
}

test("advisory expressions match a complete attempt, and unrecognized expressions fail closed", (t) => {
  const { check } = dispatch(t);
  const other = "${{github.run_attempt=='13'}}";
  check({ condition: other });
  check({ condition: "${{  github.run_attempt  ==  '13'  }}" });
  for (const condition of ["${{github.run_attempt=='12'}}", `prefix ${other}`, `${other} suffix`]) {
    throws(() => check({ condition }), /advisory job/);
  }
});

test("dispatch authenticates canonical IDs, merge provenance and live refs at both boundaries", (t) => {
  const { check, input } = dispatch(t);
  check();
  for (const env of [
    { GITHUB_RUN_ID: "035" },
    { GITHUB_RUN_ATTEMPT: "12.0" },
    { GITHUB_RUN_ID: "9007199254740993" },
    { MERGE_SHA: "abbreviated" },
    { GITHUB_REPOSITORY: "" },
  ]) {
    throws(() => check({ env }), /missing CI identity/);
  }
  for (const producers of ["unit", "acceptance,acceptance"]) {
    throws(() => check({ env: { REQUIRED_PRODUCERS: producers } }), /invalid producers/);
  }
  for (const moveAt of [1, 2]) throws(() => check({ moveAt }), /live refs/);
  throws(() => check({ parents: "unrelated" }), /wrong merge parents/);
  throws(() => check({ tree: "edited" }), /wrong merge tree/);
  for (const [edit, reason] of [
    [(d) => (d.pr.base.repo.full_name = "other/repo"), /repository full_name/],
    [(d) => d.jobs.jobs[0].run_attempt--, /acceptance .*run_attempt/],
    [(d) => (d.jobs.jobs[0].steps[2].status = "queued"), /acceptance upload status/],
    [(d) => d.artifacts.total_count++, /incomplete observations/],
    [(d) => d.artifacts.artifacts[0].id++, /artifact_id/],
    [
      (d) => {
        d.artifacts.artifacts.push({ id: 11 });
        d.artifacts.total_count++;
      },
      /artifacts: missing or unexpected/,
    ],
  ])
    throws(() => check({ edit }), reason);
  const extra = join(input, "artifacts/11.zip");
  writeFileSync(extra, "orphan");
  throws(() => check(), /downloads: missing or unexpected/);
  rmSync(extra);
  writeFileSync(join(input, "required/unlisted.json"), "{}");
  throws(() => check(), /acceptance: missing or unexpected/);
});
