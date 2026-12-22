import { join } from "node:path";
import { expect, test } from "@playwright/test";
import { attempt } from "./actions.ts";
import {
  checkout,
  cleanup,
  commit,
  feature,
  git,
  listed,
  proposal,
  read,
  review,
  type Proposal,
} from "./fixture.ts";
import {
  boot,
  command,
  config,
  example,
  handoff,
  imports,
  next,
  old,
  oldTest,
  pending,
  program,
  repository,
  scenario,
  spec,
  support,
  verdict,
  verify,
  workflow,
} from "./history.ts";
import { capture, control } from "./native.ts";

test.afterEach(cleanup);

const author = feature("901", "implementer");
const paths = [oldTest, support, config, "quality/roles.yaml", workflow];

for (const [i, path] of paths.entries()) {
  test(`@AC-51 row=${i + 1} restored change to ${path}`, async () => {
    const first = await test.step("Given delivery 901 replacing a required test in 900", () => {
      const repo = pending();
      const a = commit(repo, { [command]: program("version 3") }, author);
      const b = verify(repo, a, next, [1]);
      expect(git(repo, "show", `main:specs/${next}/spec.md`)).toContain("`900 @AC-1`");
      expect(git(repo, "show", `main:specs/${old}/verification.md`)).toContain(`Required: ${old}`);
      return attempt(repo, b).pr;
    });
    const { second, x } = await test.step(`And X changes ${path} before restoration`, () => {
      const { repo } = first;
      checkout(repo);
      const prior = read(join(repo, path));
      const x = commit(repo, { [path]: `${prior}\n` }, author);
      const restored = commit(repo, { [path]: prior }, author);
      expect(git(repo, "show", "-s", "--format=%B", x)).toContain("Role: implementer");
      expect(git(repo, "diff", "--name-only", first.base, x)).toBe(path);
      expect(git(repo, "diff", first.base, restored)).toBe("");
      const a = commit(repo, { [command]: program("version 3") }, author);
      const b = verify(repo, a, next, [1]);
      expect(git(repo, "diff", "--name-only", first.head, b)).toBe(verdict);
      return { x, second: attempt(repo, b).pr };
    });
    const [a, b] = await test.step("When the developer reviews both", () =>
      [review(first), review(second)] as const);
    await test.step("Then new: the original accepts delivery 901", () => {
      expect.soft(a.stdout).toContain("delivery 901");
      expect.soft(a.status).toBe(0);
    });
    await test.step(`And the copy refuses implementer commit X for ${path}`, () => {
      expect.soft(b.decision).toContain(x);
      expect.soft(b.decision).toContain("implementer");
      expect.soft(b.decision).toContain(path);
      expect(b.status).toBe(1);
    });
  });
}

function maintenance(repo: string) {
  checkout(repo);
  const head = commit(repo, { "README.md": "Run the local command.\n" });
  expect(git(repo, "show", "-s", "--format=%B", head)).toContain("Role: maintainer");
  expect(git(repo, "show", "-s", "--format=%B", head)).not.toContain("Spec:");
  return proposal(repo, head);
}

function invalidRole(i: number): Proposal {
  if (i >= 4) {
    const repo = pending();
    const a = commit(repo, { [command]: program("version 3") }, author);
    const merged = git(repo, "log", "main", "--format=%B", "--", support);
    expect(merged).toContain("Role: test-author\nSession: 901-test-author");
    const session = i === 4 ? "901-test-author" : "901-verifier";
    const model = i === 5 ? "openai/gpt-6" : i === 6 ? "unmapped-1" : "claude-opus-4";
    const b = verify(repo, a, next, [1], feature("901", "verifier", session, model));
    const message = git(repo, "show", "-s", "--format=%B", b);
    expect(message).toContain(`Role: verifier\nSession: ${session}`);
    expect(message).toContain(`Model: ${model}`);
    return attempt(repo, b).pr;
  }
  const repo = repository();
  if (i === 0 || i === 1) handoff(repo, old, "spec-author", spec(old, scenario("version 2")));
  checkout(repo);
  if (i === 0) {
    const path = `specs/${old}/spec.md`;
    const text = read(join(repo, path)).replaceAll("version 2", "version 3");
    const head = commit(repo, { [path]: text });
    expect(git(repo, "diff", "main", head)).toContain("+Scenario: Show version 3");
    return control(proposal(repo, head));
  }
  if (i === 1) {
    const tests = commit(
      repo,
      { [oldTest]: imports + example("version 2") },
      feature("900", "test-author"),
    );
    const head = commit(repo, { [command]: program("version 2") }, feature("900", "implementer"));
    const pr = control(proposal(repo, head));
    const red = capture(pr, "red", pr.base, [old], tests, 1);
    expect(
      red.results.suites[0]?.specs[0]?.tests[0]?.results[0]?.steps?.at(-1)?.error?.message,
    ).toContain("version 2");
    expect(git(repo, "log", "--format=%B", `main..${head}`)).toMatch(
      /Role: implementer[\s\S]+Role: test-author/,
    );
    return pr;
  }
  if (i === 2) {
    commit(repo, spec(old, scenario("version 2")), feature("900", "spec-author"));
    const head = commit(repo, spec(next, scenario("build 7")), feature("901", "spec-author"));
    expect(git(repo, "log", "--format=%B", `main..${head}`)).toMatch(/Spec: 901[\s\S]+Spec: 900/);
    return control(proposal(repo, head));
  }
  const trailers = feature("900", "spec-author").replace("Role: spec-author\n", "");
  const head = commit(repo, spec(old, scenario("version 2")), trailers);
  expect(git(repo, "show", "-s", "--format=%B", head)).not.toContain("Role:");
  return control(proposal(repo, head));
}

const reasons = ["spec.md", "mixed", "Spec", "Role", "Session", "family", "unknown"];
for (const [i, reason] of reasons.entries()) {
  test(`@AC-52 row=${i + 1} PR boundaries: ${reason}`, async () => {
    const first = await test.step("Given README-only maintenance without a Spec trailer", () =>
      control(maintenance(repository())));
    const second = await test.step(`And another PR violating ${reason}`, () => invalidRole(i));
    const [a, b] = await test.step("When the developer reviews both", () =>
      [review(first), review(second)] as const);
    await test.step("Then new: the first is accepted as maintenance", () => {
      expect.soft(a.stdout).toMatch(/\bmaintenance\b/);
      expect.soft(a.status).toBe(0);
    });
    await test.step(`And the second names the offending commit and ${reason}`, () => {
      expect.soft(b.decision).toContain(second.head);
      expect.soft(b.decision).toContain(reason);
      expect(b.status).toBe(1);
    });
  });
}

test("@AC-55 replacements take effect together", async () => {
  const first = await test.step("Given two required cases and two pending replacements", () => {
    const repo = pending(true);
    const pr = maintenance(repo);
    const { results } = capture(pr, "required", pr.base, [boot, old]);
    expect(results.stats.expected).toBe(10);
    const pairs = git(repo, "show", `main:specs/${next}/spec.md`);
    for (const id of [1, 2]) {
      expect(pairs).toContain(`\`900 @AC-${id}\`. Replaced by \`@AC-${id}\``);
    }
    expect(git(repo, "ls-tree", "main", verdict)).toBe("");
    expect(git(repo, "show", `main:specs/${old}/verification.md`)).toContain(`Required: ${old}`);
    return pr;
  });
  const [failed, passing] = await test.step("And only one fails the second replacement", () => {
    const { repo } = first;
    function delivery(build: string) {
      checkout(repo);
      const a = commit(repo, { [command]: program("version 3", build) }, author);
      return attempt(repo, verify(repo, a, next, [1, 2]), "", 2, build === "build 7").pr;
    }
    return [delivery("build 7"), delivery("build 8")] as const;
  });
  const [a, b, c] = await test.step("When the developer reviews all three PRs", () =>
    [review(first), review(failed), review(passing)] as const);
  const previous = ["900/@AC-1/1/test", "900/@AC-2/1/test"];
  const replacements = ["901/@AC-1/1/test", "901/@AC-2/1/test"];
  await test.step("Then new: maintenance lists both required and both pending", () => {
    for (const id of previous) expect.soft(a.stdout).toMatch(listed(id, "required"));
    for (const id of replacements) expect.soft(a.stdout).toMatch(listed(id, "pending"));
    expect.soft(a.status).toBe(0);
  });
  await test.step("And the failure leaves both old cases required on main", () => {
    expect.soft(b.stdout).toMatch(listed("901/@AC-2/1/test", "fail\\w*"));
    for (const id of previous) expect.soft(b.stdout).toMatch(listed(id, "required"));
    expect(git(first.repo, "rev-parse", "main")).toBe(first.base);
    expect.soft(b.status).toBe(1);
  });
  await test.step("And both new passes and both retirements on merge are listed", () => {
    for (const id of replacements) expect.soft(c.stdout).toMatch(listed(id, "passed"));
    for (const id of previous) {
      expect.soft(c.stdout).toMatch(listed(id, "retir\\w*"));
      expect.soft(c.stdout).toMatch(listed(id, "on merge"));
    }
    expect(c.status).toBe(0);
  });
});
