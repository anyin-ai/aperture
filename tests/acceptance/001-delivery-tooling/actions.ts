import { execFileSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { expect } from "@playwright/test";
import { checkout, git, proposal, temporary, write, type Proposal } from "./fixture.ts";
import { boot, heldOut, next, workflow } from "./history.ts";
import { capture } from "./native.ts";

const repository = { id: 501, full_name: "example/local" };
const number = 23;
const ref = `refs/pull/${number}/merge`;

function merge(pr: Proposal) {
  const { repo, head, base } = pr;
  checkout(repo, base);
  git(repo, "merge", "--no-ff", "-qm", "Test merge", head);
  git(repo, "update-ref", ref, "HEAD");
  const sha = git(repo, "rev-parse", ref);
  expect(git(repo, "show", "-s", "--format=%P", sha)).toBe(`${base} ${head}`);
  return sha;
}

function unit(repo: string, issue: string) {
  const dir = temporary();
  const failure = issue === "failed result";
  const file = join(temporary(), "unit.test.mjs");
  write(
    file,
    `import { test } from "node:test";
import { strictEqual } from "node:assert";
import { execFileSync } from "node:child_process";
test("ready", () => strictEqual(execFileSync(process.execPath, ["status.mjs"], { encoding: "utf8" }).split("\\n")[0], "${failure ? "waiting" : "ready"}"));
`,
  );
  const run = spawnSync(process.execPath, ["--test", "--test-reporter=junit", file], {
    cwd: repo,
    encoding: "utf8",
  });
  expect(run.status, run.stderr).toBe(failure ? 1 : 0);
  expect(run.stdout).toContain("<testcase");
  expect(run.stdout.includes("<failure")).toBe(failure);
  if (issue === "missing report") write(join(dir, "stdout.txt"), "finished\n");
  else write(join(dir, "junit.xml"), issue === "malformed report" ? "<testsuites>" : run.stdout);
  return dir;
}

function archive(input: string, id: number, root: string, paths: string[]) {
  const file = join(input, "artifacts", `${id}.zip`);
  execFileSync("zip", ["-qr", file, ...paths], { cwd: root });
  const bytes = readFileSync(file);
  const digest = `sha256:${createHash("sha256").update(bytes).digest("hex")}`;
  const names = execFileSync("unzip", ["-Z1", file], { encoding: "utf8" });
  return { file, names, digest, size_in_bytes: bytes.length };
}

export function attempt(
  repo: string,
  head: string,
  issue = "",
  count = 1,
  failed = false,
  tip?: string,
) {
  const pr = proposal(repo, head);
  const { base } = pr;
  const m = tip ?? merge(pr);
  const n = issue ? 3 : 2;
  expect(git(repo, "rev-parse", ref)).toBe(m);
  const regression = capture(pr, "required", m, [boot]);
  expect(regression.results.stats.expected).toBe(8);
  const replacement = capture(pr, "replacement", m, [next], base, failed ? 1 : 0);
  expect(replacement.results.stats.expected).toBe(count - Number(failed));
  if (failed) {
    const second = replacement.results.suites[0]?.specs[1];
    expect(second?.title).toContain("@AC-2");
    expect(second?.tests[0]?.results[0]?.error?.message).toContain("build 8");
  }
  expect(git(repo, "rev-parse", "HEAD")).toBe(m);
  execFileSync(process.execPath, ["--test", heldOut], { cwd: repo });
  const unitDir = unit(repo, issue);
  expect(git(repo, "rev-parse", "HEAD")).toBe(m);
  expect(git(repo, "status", "--porcelain")).toBe("");
  return actions(pr, m, n, issue, failed, unitDir);
}

function actions(
  pr: Proposal,
  m: string,
  n: number,
  issue: string,
  failed: boolean,
  unitDir: string,
) {
  const { base, head, input } = pr;
  const w = `${workflow}@${base}`;
  pr.env = {
    MERGE_SHA: m,
    GITHUB_REPOSITORY: repository.full_name,
    GITHUB_SHA: base,
    GITHUB_RUN_ID: "71",
    GITHUB_RUN_ATTEMPT: String(n),
    GITHUB_WORKFLOW_REF: `${repository.full_name}/${workflow}@refs/heads/main`,
    GITHUB_WORKFLOW_SHA: base,
    REQUIRED_PRODUCERS: "acceptance,unit",
  };
  const pull = {
    number,
    state: "open",
    merge_commit_sha: m,
    base: { ref: "main", sha: base, repo: repository },
    head: { ref: "change", sha: head, repo: repository },
  };
  const run = {
    id: 71,
    run_attempt: n,
    repository,
    path: workflow,
    head_sha: base,
    head_branch: "main",
    status: "completed",
    event: "workflow_dispatch",
    pull_requests: [],
    conclusion: failed ? "failure" : issue === "cancelled job" ? "cancelled" : "success",
  };
  mkdirSync(join(input, "artifacts"));
  const jobs = [];
  const artifacts = [];
  const needs: Record<string, { result: string; outputs: Record<string, string> }> = {};
  for (const [index, producer] of ["acceptance", "unit"].entries()) {
    const acceptance = producer === "acceptance";
    const id = 100 * n + index;
    const problem = acceptance ? "" : issue;
    const stopped = problem === "skipped job" || problem === "cancelled job";
    const advisory = problem === "advisory job";
    const conclusion = stopped
      ? problem.replace(" job", "")
      : advisory || (acceptance && failed)
        ? "failure"
        : "success";
    const outputs: Record<string, string> = {};
    jobs.push({
      id: id + 1000,
      name: producer,
      run_id: 71,
      run_attempt: n,
      head_sha: base,
      status: "completed",
      conclusion,
      steps: stopped
        ? []
        : [
            { name: "checkout", status: "completed", conclusion: "success", number: 1 },
            { name: producer, status: "completed", conclusion, number: 2 },
            { name: "upload", status: "completed", conclusion: "success", number: 3 },
          ],
    });
    needs[producer] = { result: advisory ? "success" : conclusion, outputs };
    if (stopped) continue;
    const zip = acceptance
      ? archive(input, id, input, ["required", "replacement"])
      : archive(input, id, unitDir, ["."]);
    if (acceptance) {
      expect(zip.names).toContain("replacement/results.json");
      expect(zip.names).toContain("required/results.json");
    } else if (issue === "missing report") {
      expect(zip.names).not.toContain("junit.xml");
    } else {
      const xml = execFileSync("unzip", ["-p", zip.file, "junit.xml"], { encoding: "utf8" });
      if (issue === "malformed report") expect(xml).toBe("<testsuites>");
      else expect(xml.includes("<failure")).toBe(issue === "failed result");
    }
    artifacts.push({
      id,
      name: `${producer}-${n}`,
      expired: false,
      digest: zip.digest,
      size_in_bytes: zip.size_in_bytes,
      workflow_run: { id: 71, repository_id: repository.id, head_sha: base, head_branch: "main" },
    });
    Object.assign(outputs, {
      base,
      head,
      merge: m,
      workflow: w,
      run: "71",
      attempt: String(n),
      producer,
      product_sha: m,
      artifact_id: String(id),
      digest: zip.digest,
    });
  }
  write(join(input, "pr.json"), JSON.stringify(pull));
  write(join(input, "run.json"), JSON.stringify(run));
  write(join(input, "jobs.json"), JSON.stringify({ total_count: jobs.length, jobs }));
  write(
    join(input, "artifacts.json"),
    JSON.stringify({ total_count: artifacts.length, artifacts }),
  );
  write(join(input, "needs.json"), JSON.stringify(needs));
  return { pr, m, w, jobs, needs, artifacts };
}
