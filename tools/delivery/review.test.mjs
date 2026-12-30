import { deepEqual, equal, throws } from "node:assert/strict";
import process from "node:process";
import { URL } from "node:url";
import { execFileSync, spawnSync } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { trailers, allowed, history, repository, roles } from "./history.mjs";
import { parse } from "yaml";
import { readFileSync, mkdirSync } from "node:fs";
import { claims, verdict, modes, relevant } from "./baseline.mjs";
import { proof } from "./reporter.mjs";
import { compare, junit, checkJob } from "./actions.mjs";
import { observedRunner } from "./evidence.mjs";

test("incomplete or focused selection is not evidence", () => {
  const project = { name: "test", id: "test", repeatEach: 1, retries: 0 };
  const config = { projects: [project], forbidOnly: true };
  observedRunner(config, ["test"]);
  throws(() => observedRunner(config, ["test", "ory"]));
  throws(() => observedRunner({ ...config, shard: { current: 1, total: 2 } }, ["test"]));
  throws(() => observedRunner({ ...config, projects: [{ ...project, retries: 1 }] }, ["test"]));
  throws(() => observedRunner({ ...config, forbidOnly: false }, ["test"]));
});

test("a changed product or harness needs new RED; unrelated documentation does not", () => {
  for (const path of [
    "apps/cli/run.rs",
    "tests/acceptance/_harness/runner.ts",
    "pnpm-lock.yaml",
    "seeds/data",
    "tests/acceptance/playwright.config.ts",
  ])
    equal(relevant(path), true);
  for (const path of [
    "README.md",
    "docs/glossary.md",
    "tests/data/status.txt",
    "tests/acceptance/018-roles/a.ts",
  ])
    equal(relevant(path), false);
});

test("a plain throw in the first new step has no assertion", () => {
  const data = events();
  const thrown = data.steps.pop();
  data.steps[2].error = thrown.error;
  throws(() => proof(data), /no assertion/);
});

test("a failed assertion without a preceding action is not RED", () => {
  const data = events();
  data.steps[1].title = "And a second input";
  throws(() => proof(data));
});

test("an unrecognized tag or failed verdict cannot be rescued by later text", () => {
  const sha = "a".repeat(40);
  const text = `Verdict: PASS\nRequired: 018-roles\nVerified: ${sha}\n@AC-1: failed, retry: passed, permission denied.`;
  throws(() => verdict(text, "018-roles", sha, new Set(["018/@AC-1"])));
});

test("review rejects missing invocation paths before access", () => {
  const result = spawnSync(process.execPath, ["review.mjs"], {
    cwd: import.meta.dirname,
    env: {},
  });
  equal(result.status, 2);
});

test("trailer cardinality and role are exact", () => {
  const valid = "Spec: 018\nRole: implementer\nSession: a\nAgent: cli\nModel: gpt-5";
  equal(trailers(valid).Spec, "018");
  for (const bad of [
    valid + "\nSpec: 018",
    "Role: maintainer\nSpec: 018",
    valid.replace("Session: a", "Session: "),
  ]) {
    throws(() => trailers(bad));
  }
});

test("policy protects hidden files and top-level manifests", () => {
  const patterns = ["quality/**", "**/.gitattributes", "AGENTS.md", "specs/*/spec.md"];
  for (const path of [
    "quality/.keep",
    "quality",
    ".gitattributes",
    "a/.b/.gitattributes",
    "AGENTS.md",
    "specs/115-a/spec.md",
  ]) {
    equal(allowed(patterns, path), true, path);
  }
  equal(allowed(patterns, "app/AGENTS.md"), false);
});

test("history sees restored changes, executable bits and both rename paths", (t) => {
  const dir = mkdtempSync(join(tmpdir(), "history-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const git = (...args) =>
    execFileSync(
      "git",
      ["-C", dir, "-c", "user.name=Test", "-c", "user.email=test@example.invalid", ...args],
      { encoding: "utf8" },
    ).trim();
  git("init", "-q", "-b", "main");
  const save = () => {
    git("commit", "-qm", "chore: update\n\nRole: maintainer");
    return git("rev-parse", "HEAD");
  };
  writeFileSync(join(dir, "a"), "sample");
  git("add", "a");
  const base = save();
  git("mv", "a", "b");
  save();
  git("mv", "b", "a");
  git("update-index", "--chmod=+x", "a");
  const head = save();
  const repo = repository(dir, dir);
  const commits = history(repo, base, head);
  deepEqual(
    commits.map((c) => c.paths),
    [
      ["a", "b"],
      ["a", "b"],
    ],
  );
  deepEqual(repo.changed(base, head), ["a"]);
});

test("the historical one-use grant permits only additions at each commit and against D", (t) => {
  const dir = mkdtempSync(join(tmpdir(), "grant-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const git = (...args) =>
    execFileSync(
      "git",
      ["-C", dir, "-c", "user.name=Test", "-c", "user.email=test@example.invalid", ...args],
      { encoding: "utf8" },
    ).trim();
  git("init", "-q", "-b", "main");
  const slug = "001-delivery-tooling";
  const fixture = new URL(
    "../../tests/acceptance/001-delivery-tooling/roles.yaml",
    import.meta.url,
  );
  const policy = parse(readFileSync(fixture, "utf8"));
  function save(path, text, role) {
    mkdirSync(join(dir, path, ".."), { recursive: true });
    writeFileSync(join(dir, path), text);
    git("add", path);
    git(
      "commit",
      "-qm",
      `feat: change\n\nRole: ${role}\nSpec: 001\nAgent: cli\nSession: ${role}\nModel: ${role === "verifier" ? "claude-large" : "gpt-5"}`,
    );
    return git("rev-parse", "HEAD");
  }
  save(`specs/${slug}/spec.md`, "## Risk tier\n\nTier 2.", "spec-author");
  const base = save(`tests/acceptance/${slug}/example.ts`, "frozen", "test-author");
  const path = "tools/delivery/added.mjs";
  save(path, "export const a=1;", "implementer");
  let head = save(`specs/${slug}/verification.md`, "verdict", "verifier");
  const repo = repository(dir, dir);
  const ctx = () => ({ repo, base, head, files: repo.tree(base), tip: repo.tree(head), policy });
  roles(ctx());
  const invalid = ctx();
  invalid.files.set(path, { mode: "100644" });
  throws(() => roles(invalid), /forbidden/);
  head = save(path, "export const a=2;", "implementer");
  throws(() => roles(ctx()), /forbidden/);
});

test("claims require explicit active IDs and reject competing claims and cycles", () => {
  const pair = (spec) => `- \`${spec} @AC-1\`. Replaced by \`@AC-1\`.`;
  const all = new Set(["008/@AC-1", "009/@AC-1", "010/@AC-1"]);
  const rows = new Map([["009", pair("008")]]);
  deepEqual(claims(rows, all), new Map([["008/@AC-1", "009/@AC-1"]]));
  for (const [id, old] of [
    ["010", "008"],
    ["008", "009"],
    ["010", "113"],
  ]) {
    throws(() => claims(new Map([...rows, [id, pair(old)]]), all));
  }
});

test("verdict requires exact SHA, slug and passed evidence per criterion", () => {
  const sha = "a".repeat(40);
  const slug = "008-roles";
  const text = `Verdict: PASS\nRequired: ${slug}\nVerified: ${sha}\n@AC-1: passed, permission denied.`;
  const check = (s) => verdict(s, slug, sha, new Set(["008/@AC-1"]));
  check(text);
  for (const bad of [
    text + `\nVerified: ${sha}`,
    text.replace(sha, sha.slice(0, 8)),
    text.replace("AC-1", "AC-10"),
    text.replace("passed", "failed"),
  ])
    throws(() => check(bad));
});

test("005 delivery and nightly expand earlier untagged cases", () => {
  const both = ["test", "ory"];
  deepEqual(modes("003", both, "005", false, false), both);
  deepEqual(modes("003", both, "006", true, false), ["test"]);
  deepEqual(modes("003", both, "006", true, true), both);
});

function events() {
  const location = { file: "a", line: 4, column: 2 };
  const error = { message: "observed", location };
  const steps = ["Given data", "When reading", "Then new: correct"].map((title, i) => ({
    category: "test.step",
    title,
    start: i * 3,
    end: i * 3 + 2,
  }));
  steps.push({ category: "expect", parent: 2, start: 7, end: 7, location, error });
  return { steps, errors: [error] };
}

test("first error must be an assertion in the first new step", () => {
  proof(events());
  for (const mutate of [
    ({ steps }) => (steps[1].error = steps[3].error),
    ({ steps }) => (steps[3].parent = 1),
    ({ steps }) => (steps[3].category = "test.step"),
    ({ steps }) => (steps[3].location = { file: "a", line: 2, column: 3 }),
    ({ steps }) => (steps[1].title = "When new: reading"),
    ({ steps }) =>
      steps.push({ category: "hook", error: { message: "teardown" }, start: 9, end: 10 }),
  ]) {
    const data = events();
    mutate(data);
    throws(() => proof(data));
  }
});

test("a producer output mismatch names both revisions", () => {
  throws(
    () => compare("lint", { head: "abc" }, { head: "def" }),
    /lint.*head.*expected abc.*observed def/,
  );
});

test("a cancelled step or stale attempt blocks an otherwise successful job", () => {
  const complete = { status: "completed", conclusion: "success" };
  const job = {
    ...complete,
    name: "lint",
    run_attempt: 2,
    run_id: 3,
    head_sha: "base",
    steps: ["checkout", "lint", "upload"].map((name, i) => ({ ...complete, name, number: i + 1 })),
  };
  const check = () => checkJob(job, "success", { run_attempt: 2, run_id: 3, head_sha: "base" });
  check();
  job.run_attempt = 1;
  throws(check);
  job.run_attempt = 2;
  job.steps[1].conclusion = "cancelled";
  throws(check);
});

test("JUnit requires actual successful cases in well-formed XML", () => {
  junit("<testsuites><testcase name='ok'/></testsuites>");
  for (const bad of [
    "<testsuites>",
    "<testsuites/>",
    "<testsuites><testcase name='x'><failure/></testcase></testsuites>",
  ])
    throws(() => junit(bad));
});
