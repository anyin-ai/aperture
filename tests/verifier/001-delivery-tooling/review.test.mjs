import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  cpSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  readdirSync,
  rmSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import { Buffer } from "node:buffer";
import { tmpdir } from "node:os";
import { dirname, isAbsolute, join, resolve } from "node:path";
import process from "node:process";
import { after, before, test } from "node:test";

const root = resolve(import.meta.dirname, "../../..");
const grade = process.env.GRADE ?? "";
const modules = join(grade, "tests/acceptance/node_modules");
const scratch = mkdtempSync(join(tmpdir(), "verifier-001-"));
const slug = "001-delivery-tooling";
const product = "tools/delivery/version.mjs";
const verdictPath = `specs/${slug}/verification.md`;
const workflow = ".github/workflows/ci.yml";
const repository = { id: 9001, full_name: "example/held-out" };
const number = 7;
const gitEnv = {
  PATH: process.env.PATH,
  HOME: scratch,
  GIT_CONFIG_GLOBAL: "/dev/null",
  GIT_CONFIG_NOSYSTEM: "1",
  GIT_AUTHOR_NAME: "Verifier",
  GIT_AUTHOR_EMAIL: "verifier@example.invalid",
  GIT_COMMITTER_NAME: "Verifier",
  GIT_COMMITTER_EMAIL: "verifier@example.invalid",
};
let counter = 0;

after(() => rmSync(scratch, { recursive: true, force: true }));

function fresh(name) {
  const dir = join(scratch, `${name}-${++counter}`);
  mkdirSync(dir, { recursive: true });
  return dir;
}

function git(repo, ...args) {
  return execFileSync("git", ["-C", repo, ...args], { env: gitEnv, encoding: "utf8" }).trimEnd();
}

function show(repo, object) {
  return execFileSync("git", ["-C", repo, "show", object], { env: gitEnv, encoding: "utf8" });
}

function put(dir, files) {
  for (const [path, text] of Object.entries(files)) {
    mkdirSync(dirname(join(dir, path)), { recursive: true });
    writeFileSync(join(dir, path), text);
  }
}

function trailers(role, session, model = "gpt-5") {
  return `Spec: 001\nRole: ${role}\nSession: ${session}\nAgent: held-out\nModel: ${model}`;
}

function commit(repo, files, message) {
  put(repo, files);
  git(repo, "add", "-A");
  git(repo, "commit", "-qm", `chore: held-out fixture\n\n${message}`);
  return git(repo, "rev-parse", "HEAD");
}

function handoff(repo, files, message) {
  git(repo, "switch", "-q", "--detach", "main");
  const tip = commit(repo, files, message);
  git(repo, "switch", "-q", "main");
  git(repo, "merge", "--no-ff", "-qm", "Merge reviewed handoff", tip);
  return git(repo, "rev-parse", "HEAD");
}

function block(id, title, lines) {
  return [
    "```gherkin",
    `@AC-${id} @persona-developer`,
    `Scenario: ${title}`,
    "  Given the command is installed",
    "  When the developer runs it",
    ...lines.map((line, i) => `  ${i ? "And" : "Then"} the output includes "${line}"`),
    "```",
  ].join("\n");
}

function spec(title, blocks) {
  return `# ${title}\n\n## Risk tier\n\nTier 2.\n\n## Supersedes\n\nNone.\n\n## Scenarios\n\n${blocks.join("\n\n")}\n`;
}

function playwrightTest(id, title, file, value) {
  return `test("@AC-${id} ${title}", async () => {
  const path = await test.step("Given the command", () => join(process.env.PRODUCT, ${JSON.stringify(file)}));
  const text = await test.step("When running it", () => execFileSync(process.execPath, [path], { encoding: "utf8" }));
  await test.step("Then ready", () => expect(text).toContain("ready"));
  await test.step("And new: ${value}", () => expect(text).toContain(${JSON.stringify(value)}));
});
`;
}

const header = `import { test, expect } from "@playwright/test";
import { execFileSync } from "node:child_process";
import { join } from "node:path";
`;

function base(tests = true) {
  const repo = fresh("repo");
  git(scratch, "init", "-qb", "main", repo);
  const checks = Array.from({ length: 8 }, (_, i) => `check ${i + 1}`);
  commit(
    repo,
    {
      "README.md": "Held-out fixture\n",
      "quality/roles.yaml": readFileSync(join(root, "quality/roles.yaml"), "utf8"),
      "docs/glossary.md": "| Developer | A person in a checkout. |\n@persona-developer\n",
      "tests/acceptance/playwright.config.ts": 'export default {"workers":1};\n',
      [workflow]:
        "name: ci\non: workflow_dispatch\njobs:\n  acceptance:\n    runs-on: ubuntu-24.04\n    steps:\n      - run: pnpm exec playwright test\n",
      "checks.mjs": `console.log(${JSON.stringify(["ready", ...checks].join("\n"))});\n`,
      "tools/delivery/package.json": `${JSON.stringify(
        { name: "fixture", private: true, scripts: { review: "git log" }, devDependencies: {} },
        null,
        2,
      )}\n`,
      "tools/delivery/status.mjs": 'console.log("ready");\n',
      "specs/000-boot/spec.md": spec(
        "000-boot",
        checks.map((c, i) => block(i + 1, `Show ${c}`, ["ready", c])),
      ),
      "specs/000-boot/plan.md": "## What enters\n\nNothing.\n",
      "tests/acceptance/000-boot/boot.spec.ts":
        header + checks.map((c, i) => playwrightTest(i + 1, `Show ${c}`, "checks.mjs", c)).join(""),
    },
    "Role: maintainer",
  );
  handoff(
    repo,
    {
      [`specs/${slug}/spec.md`]: spec(slug, [block(1, "Show version 3", ["ready", "version 3"])]),
      [`specs/${slug}/plan.md`]: "## What enters\n\nA version line.\n",
    },
    trailers("spec-author", "held-out-spec"),
  );
  if (!tests) return repo;
  handoff(
    repo,
    {
      [`tests/acceptance/${slug}/version.spec.ts`]:
        header + playwrightTest(1, "Show version 3", product, "version 3"),
    },
    trailers("test-author", "held-out-test"),
  );
  return repo;
}

function verify(repo, change, extra = {}, model = "claude-opus-4") {
  return commit(
    repo,
    {
      [verdictPath]: `Verdict: PASS\nVerified: ${change}\nRequired: ${slug}\n\n@AC-1: passed, version line observed.\n`,
      [`tests/verifier/${slug}/check.mjs`]: 'console.log("held-out");\n',
      ...extra,
    },
    trailers("verifier", "held-out-verifier", model),
  );
}

function delivery(change) {
  const repo = base();
  const d = git(repo, "rev-parse", "main");
  git(repo, "switch", "-q", "--detach", d);
  const files = { [product]: 'console.log("ready\\nversion 3");\n' };
  let a = commit(repo, files, trailers("implementer", "held-out-implementer"));
  let x;
  if (change) {
    x = change(repo);
    a = git(repo, "rev-parse", "HEAD");
  }
  const b = verify(repo, a);
  return { repo, d, a, b, x };
}

function capture(input, scope, repo, revision, folder, productRev) {
  const runner = fresh("runner");
  mkdirSync(join(runner, "node_modules"));
  symlinkSync(join(modules, "@playwright"), join(runner, "node_modules/@playwright"));
  put(runner, {
    "package.json": '{"type":"module","private":true}',
    "playwright.config.ts": show(repo, `${revision}:tests/acceptance/playwright.config.ts`),
  });
  for (const path of git(
    repo,
    "ls-tree",
    "-r",
    "--name-only",
    revision,
    `tests/acceptance/${folder}`,
  ).split("\n")) {
    put(runner, { [path.slice("tests/acceptance/".length)]: show(repo, `${revision}:${path}`) });
  }
  const checkout = fresh("product");
  git(repo, "worktree", "add", "-q", "--detach", checkout, productRev);
  const dir = join(input, scope);
  mkdirSync(dir, { recursive: true });
  const cli = join(modules, ".bin/playwright");
  const env = { PATH: process.env.PATH, PRODUCT: checkout, HOME: scratch };
  const listed = spawnSync(cli, ["test", "--list", "--reporter=json"], {
    cwd: runner,
    env,
    encoding: "utf8",
  });
  assert.equal(listed.status, 0, listed.stderr);
  writeFileSync(join(dir, "list.json"), listed.stdout);
  const ran = spawnSync(
    cli,
    [
      "test",
      "--retries=0",
      "--forbid-only",
      "--reporter=json,blob",
      "--trace=on",
      `--output=${join(runner, "out")}`,
    ],
    {
      cwd: runner,
      env: {
        ...env,
        PLAYWRIGHT_JSON_OUTPUT_FILE: join(dir, "results.json"),
        PLAYWRIGHT_BLOB_OUTPUT_DIR: join(dir, "blob"),
      },
      encoding: "utf8",
    },
  );
  writeFileSync(join(dir, "exit.txt"), `${ran.status}\n`);
  return ran.status;
}

function ci(input, repo, d, b) {
  git(repo, "switch", "-q", "--detach", d);
  git(repo, "merge", "--no-ff", "-qm", "Test merge", b);
  const m = git(repo, "rev-parse", "HEAD");
  git(repo, "update-ref", `refs/pull/${number}/merge`, m);
  git(repo, "update-ref", `refs/pull/${number}/head`, b);
  git(repo, "switch", "-q", "--detach", b);
  assert.equal(capture(input, "required", repo, d, "000-boot", m), 0);
  assert.equal(capture(input, "replacement", repo, d, slug, m), 0);
  const attempt = 2;
  const id = 4242;
  mkdirSync(join(input, "artifacts"));
  const file = join(input, "artifacts", `${id}.zip`);
  execFileSync("zip", ["-qr", file, "required", "replacement"], { cwd: input });
  const bytes = readFileSync(file);
  const digest = `sha256:${createHash("sha256").update(bytes).digest("hex")}`;
  const outputs = {
    base: d,
    head: b,
    merge: m,
    workflow: `${workflow}@${d}`,
    run: "88",
    attempt: String(attempt),
    producer: "acceptance",
    product_sha: m,
    artifact_id: String(id),
    digest,
  };
  const step = (name, n) => ({ name, number: n, status: "completed", conclusion: "success" });
  const files = {
    "pr.json": {
      number,
      state: "open",
      merge_commit_sha: m,
      base: { ref: "main", sha: d, repo: repository },
      head: { ref: "delivery", sha: b, repo: repository },
    },
    "run.json": {
      id: 88,
      run_attempt: attempt,
      repository,
      path: workflow,
      head_sha: d,
      head_branch: "main",
      status: "completed",
      conclusion: "success",
      event: "workflow_dispatch",
    },
    "jobs.json": {
      total_count: 1,
      jobs: [
        {
          id: 5000,
          name: "acceptance",
          run_id: 88,
          run_attempt: attempt,
          head_sha: d,
          status: "completed",
          conclusion: "success",
          steps: [step("checkout", 1), step("acceptance", 2), step("upload", 3)],
        },
      ],
    },
    "artifacts.json": {
      total_count: 1,
      artifacts: [
        {
          id,
          name: "acceptance-88-2",
          expired: false,
          digest,
          size_in_bytes: bytes.length,
          workflow_run: { id: 88, repository_id: repository.id, head_sha: d, head_branch: "main" },
        },
      ],
    },
    "needs.json": { acceptance: { result: "success", outputs } },
  };
  for (const [name, value] of Object.entries(files))
    writeFileSync(join(input, name), JSON.stringify(value));
  const env = {
    MERGE_SHA: m,
    GITHUB_REPOSITORY: repository.full_name,
    GITHUB_SHA: d,
    GITHUB_RUN_ID: "88",
    GITHUB_RUN_ATTEMPT: String(attempt),
    GITHUB_WORKFLOW_REF: `${repository.full_name}/${workflow}@refs/heads/main`,
    GITHUB_WORKFLOW_SHA: d,
    REQUIRED_PRODUCERS: "acceptance",
  };
  return { m, env };
}

function review(pr, input, env = {}) {
  git(pr.repo, "switch", "-q", "--detach", pr.b);
  return invoke(pr, input, env);
}

function invoke({ repo, d, b }, input, env = {}) {
  const result = spawnSync("pnpm", ["--dir", join(grade, "tools/delivery"), "run", "review"], {
    env: {
      PATH: process.env.PATH,
      HOME: process.env.HOME,
      GRADE: grade,
      REPO: repo,
      BASE: d,
      HEAD_SHA: b,
      INPUT: input,
      ...env,
    },
    encoding: "utf8",
  });
  return { status: result.status, out: result.stdout + result.stderr };
}

function clone(input) {
  const copy = fresh("input");
  cpSync(input, copy, { recursive: true });
  return copy;
}

let good;

before(() => {
  assert(
    isAbsolute(grade) && readdirSync(join(grade, "tools/delivery")).includes("package.json"),
    "set GRADE",
  );
  good = delivery();
  good.input = fresh("input");
  good.ci = ci(good.input, good.repo, good.d, good.b);
});

test("a complete delivery with real Playwright evidence and fake CI is accepted", () => {
  const { status, out } = review(good, good.input, good.ci.env);
  assert.equal(status, 0, out);
  assert.match(out, new RegExp(`verified ${good.a}`));
  assert.match(out, /^001\/@AC-1\/1\/test passed$/m);
  assert.match(out, /^000\/@AC-8\/1\/test passed$/m);
  assert.match(out, new RegExp(`^acceptance run 88 success .*4242 sha256:`, "m"));
  assert.match(out, /^delivery 001 required on merge base /m);
});

const grants = [
  [
    "an existing delivery file is modified",
    "tools/delivery/status.mjs",
    (repo) =>
      commit(
        repo,
        { "tools/delivery/status.mjs": 'console.log("ready ");\n' },
        trailers("implementer", "held-out-implementer"),
      ),
  ],
  [
    "a nested module is added",
    "tools/delivery/lib/extra.mjs",
    (repo) =>
      commit(
        repo,
        { "tools/delivery/lib/extra.mjs": "export {};\n" },
        trailers("implementer", "held-out-implementer"),
      ),
  ],
  [
    "a dependency is added beside scripts.review",
    "tools/delivery/package.json",
    (repo) => {
      const path = join(repo, "tools/delivery/package.json");
      const data = JSON.parse(readFileSync(path, "utf8"));
      data.scripts.review = "node review.mjs";
      data.devDependencies["left-pad"] = "1.3.0";
      return commit(
        repo,
        { "tools/delivery/package.json": JSON.stringify(data) },
        trailers("implementer", "held-out-implementer"),
      );
    },
  ],
  [
    "a symbolic link is added",
    "tools/delivery/link.mjs",
    (repo) => {
      symlinkSync("status.mjs", join(repo, "tools/delivery/link.mjs"));
      return commit(repo, {}, trailers("implementer", "held-out-implementer"));
    },
  ],
  [
    "a file is deleted",
    "tools/delivery/status.mjs",
    (repo) => {
      rmSync(join(repo, "tools/delivery/status.mjs"));
      return commit(repo, {}, trailers("implementer", "held-out-implementer"));
    },
  ],
];

for (const [name, path, change] of grants) {
  test(`the one-use implementer grant refuses when ${name}`, () => {
    const pr = delivery(change);
    const { status, out } = review(pr, clone(good.input), good.ci.env);
    assert.equal(status, 1, out);
    assert.match(out, new RegExp(`^refused ${pr.x} implementer forbidden ${path}$`, "m"));
  });
}

test("a verifier commit outside its own spec paths is refused", () => {
  const repo = base();
  const d = git(repo, "rev-parse", "main");
  git(repo, "switch", "-q", "--detach", d);
  const a = commit(
    repo,
    { [product]: 'console.log("ready\\nversion 3");\n' },
    trailers("implementer", "held-out-implementer"),
  );
  const b = verify(repo, a, { "tests/verifier/000-boot/extra.sh": "true\n" });
  const { status, out } = review({ repo, d, b }, clone(good.input), good.ci.env);
  assert.equal(status, 1, out);
  assert.match(
    out,
    new RegExp(`^refused ${b} verifier forbidden tests/verifier/000-boot/extra.sh$`, "m"),
  );
});

test("a verdict that names the implementer's parent instead of the last change is unverified", () => {
  const repo = base();
  const d = git(repo, "rev-parse", "main");
  git(repo, "switch", "-q", "--detach", d);
  const a = commit(
    repo,
    { [product]: 'console.log("ready\\nversion 3");\n' },
    trailers("implementer", "held-out-implementer"),
  );
  const b = verify(repo, d);
  const { status, out } = review({ repo, d, b }, clone(good.input), good.ci.env);
  assert.equal(status, 1, out);
  assert.match(out, new RegExp(`unverified ${a}: Verified`));
});

test("a verifier in the implementer's model family is refused for Tier 2", () => {
  const repo = base();
  const d = git(repo, "rev-parse", "main");
  git(repo, "switch", "-q", "--detach", d);
  const a = commit(
    repo,
    { [product]: 'console.log("ready\\nversion 3");\n' },
    trailers("implementer", "held-out-implementer"),
  );
  const b = verify(repo, a, {}, "openai/gpt-6");
  const { status, out } = review({ repo, d, b }, clone(good.input), good.ci.env);
  assert.equal(status, 1, out);
  assert.match(out, new RegExp(`^refused ${b} verifier family overlap$`, "m"));
});

test("a results.json that disagrees with its native blob is refused", () => {
  const input = clone(good.input);
  const path = join(input, "replacement/results.json");
  const data = JSON.parse(readFileSync(path, "utf8"));
  data.suites[0].specs[0].tests[0].results[0].duration += 1;
  writeFileSync(path, JSON.stringify(data));
  const { status, out } = review(good, input, good.ci.env);
  assert.equal(status, 1, out);
  assert.match(out, /001\/@AC-1\/1\/test wrong run/);
});

test("an artifact whose bytes differ from the recorded digest is refused", () => {
  const input = clone(good.input);
  const zip = join(input, "artifacts/4242.zip");
  writeFileSync(zip, Buffer.concat([readFileSync(zip), Buffer.from("\n")]));
  const { status, out } = review(good, input, good.ci.env);
  assert.equal(status, 1, out);
  assert.match(
    out,
    /acceptance attempt 2: acceptance digest expected sha256:\w+ observed sha256:\w+/,
  );
});

test("an extra suite directory for RED is refused in a delivery", () => {
  const input = clone(good.input);
  cpSync(join(input, "replacement"), join(input, "red"), { recursive: true });
  const { status, out } = review(good, input, good.ci.env);
  assert.equal(status, 1, out);
  assert.match(out, /unexpected scope red/);
});

test("a symbolic link inside the inputs is refused", () => {
  const input = clone(good.input);
  symlinkSync("results.json", join(input, "replacement/linked.json"));
  const { status, out } = review(good, input, good.ci.env);
  assert.equal(status, 1, out);
  assert.match(out, /unexpected input link/);
});

for (const [name, env] of [
  ["an abbreviated BASE", { BASE: "91ce9ef" }],
  ["a relative INPUT", { INPUT: "input" }],
]) {
  test(`${name} is a setup error with exit 2`, () => {
    const { status, out } = review(good, good.input, { ...good.ci.env, ...env });
    assert.equal(status, 2, out);
    assert.match(out, /^setup /m);
  });
}

test("a directory that is not a Git repository is a setup error with exit 2", () => {
  const { status, out } = invoke({ ...good, repo: fresh("empty") }, good.input, good.ci.env);
  assert.equal(status, 2, out);
  assert.match(out, /^setup /m);
});

test("a head ref that moved after the run is refused as live drift", () => {
  const input = clone(good.input);
  git(good.repo, "update-ref", `refs/pull/${number}/head`, good.a);
  try {
    const { status, out } = review(good, input, good.ci.env);
    assert.equal(status, 1, out);
    assert.match(out, new RegExp(`live refs head expected ${good.b} observed ${good.a}`));
  } finally {
    git(good.repo, "update-ref", `refs/pull/${number}/head`, good.b);
  }
});

test("a merge whose parents are reversed is refused", () => {
  const input = clone(good.input);
  const tree = git(good.repo, "rev-parse", `${good.b}^{tree}`);
  const reversed = git(
    good.repo,
    "commit-tree",
    tree,
    "-p",
    good.b,
    "-p",
    good.d,
    "-m",
    "Reversed merge",
  );
  const pr = JSON.parse(readFileSync(join(input, "pr.json"), "utf8"));
  pr.merge_commit_sha = reversed;
  writeFileSync(join(input, "pr.json"), JSON.stringify(pr));
  git(good.repo, "update-ref", `refs/pull/${number}/merge`, reversed);
  try {
    const { status, out } = review(good, input, { ...good.ci.env, MERGE_SHA: reversed });
    assert.equal(status, 1, out);
    assert.match(out, /wrong merge parents/);
  } finally {
    git(good.repo, "update-ref", `refs/pull/${number}/merge`, good.ci.m);
  }
});

const nested = `test("@AC-1 Show version 3", async () => {
  const path = await test.step("Given the command", () => join(process.env.PRODUCT, "tools/delivery/status.mjs"));
  const text = await test.step("When running it", () => execFileSync(process.execPath, [path], { encoding: "utf8" }));
  await test.step("Then ready", () => expect(text).toContain("ready"));
  await test.step("And new: version 3", async () => {
    await test.step("And the version line", () => expect(text).toContain("version 3"));
  });
});
`;

const later = `test("@AC-1 Show version 3", async () => {
  const path = await test.step("Given the command", () => join(process.env.PRODUCT, "tools/delivery/status.mjs"));
  const text = await test.step("When running it", () => execFileSync(process.execPath, [path], { encoding: "utf8" }));
  await test.step("Then new: ready", () => expect(text).toContain("ready"));
  await test.step("And version 3", () => expect(text).toContain("version 3"));
});
`;

function testPR(source) {
  const repo = base(false);
  const d = git(repo, "rev-parse", "main");
  git(repo, "switch", "-q", "--detach", d);
  const b = commit(
    repo,
    { [`tests/acceptance/${slug}/version.spec.ts`]: header + source },
    trailers("test-author", "held-out-test"),
  );
  const input = fresh("input");
  assert.equal(capture(input, "required", repo, d, "000-boot", d), 0);
  assert.equal(capture(input, "red", repo, b, slug, d), 1);
  return { pr: { repo, d, b }, input };
}

test("RED accepts a failed expect nested under the first new step on the base", () => {
  const { pr, input } = testPR(nested);
  const { status, out } = review(pr, input, { PRODUCT_SHA: pr.d });
  assert.equal(status, 0, out);
  assert.match(out, /^001\/@AC-1\/1\/test RED$/m);
  assert.match(
    out,
    /^passed Then ready \npassed Expect "toContain" ready\nfailed And new: version 3 /m,
  );
  assert.match(out, /^Expected substring: .*version 3/m);
  assert.match(out, new RegExp(`^test 001 pending on merge base ${pr.d}$`, "m"));
});

test("RED refuses a failure in a later step after the first new step passed", () => {
  const { pr, input } = testPR(later);
  const { status, out } = review(pr, input, { PRODUCT_SHA: pr.d });
  assert.equal(status, 1, out);
  assert.match(out, /001\/@AC-1\/1\/test no assertion in first new step/);
});

test("RED refuses a product revision other than the base", () => {
  const { pr, input } = testPR(nested);
  const { status, out } = review(pr, input, { PRODUCT_SHA: pr.b });
  assert.equal(status, 1, out);
  assert.match(out, new RegExp(`001/@AC-1/1/test wrong base; expected ${pr.d} observed ${pr.b}`));
});
