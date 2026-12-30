import { deepEqual, equal, throws } from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { parse } from "yaml";
import { baseline } from "./baseline.mjs";
import { history, repository, roles, trailers } from "./history.mjs";

const policy = parse(readFileSync(join(import.meta.dirname, "../../quality/roles.yaml"), "utf8"));
const slug = "112-export";
const spec = `specs/${slug}/spec.md`;
const file = `tests/acceptance/${slug}/export.spec.ts`;
const key = "112/@AC-1/1/test";
const alias = "tools/delivery/package.json";

function description(count = 1, mode = "") {
  const scenarios = Array.from(
    { length: count },
    (_, i) => `\`\`\`gherkin
@AC-${i + 1} @persona-developer${mode}
Scenario: Export format ${i + 1}
  Given a project
  When I export
  Then I see a file
\`\`\``,
  );
  return `## Risk tier\n\nTier 2.\n\n## Supersedes\n\nNone.\n\n## Scenarios\n\n${scenarios.join("\n\n")}\n`;
}

function example(t, additions = {}, basePolicy = policy) {
  const dir = mkdtempSync(join(tmpdir(), "policy-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const git = (...args) =>
    execFileSync(
      "git",
      ["-C", dir, "-c", "user.name=Local", "-c", "user.email=test@example.invalid", ...args],
      { encoding: "utf8" },
    ).trim();
  git("init", "-q", "-b", "main");
  function commit(
    files,
    role = "maintainer",
    session = role,
    model = role === "verifier" ? "claude-test" : "gpt-small",
    id = "112",
  ) {
    for (const [name, text] of Object.entries(files)) {
      const path = join(dir, name);
      mkdirSync(dirname(path), { recursive: true });
      writeFileSync(path, text);
      git("add", name);
    }
    const meta =
      role === "maintainer"
        ? ""
        : `\nSpec: ${id}\nSession: ${session}\nAgent: local\nModel: ${model}`;
    git("commit", "-qm", `chore: update\n\nRole: ${role}${meta}`);
    return git("rev-parse", "HEAD");
  }
  function start(rev) {
    git("switch", "-q", "--detach", rev);
  }
  function land(parent, ...args) {
    start(parent);
    const branch = commit(...args);
    git("switch", "-q", "main");
    git("merge", "-q", "--no-ff", "-m", "Reviewed change", branch);
    return git("rev-parse", "HEAD");
  }
  const approved = commit(
    {
      "specs/000-boot/spec.md": description(8),
      "tests/acceptance/000-boot/boot.spec.ts": "original",
      "tests/acceptance/playwright.config.ts": "export default {};",
      "docs/glossary.md": "@persona-developer",
      [spec]: description(),
      ...additions,
    },
    "spec-author",
  );
  const repo = repository(dir, mkdtempSync(join(dir, "objects-")));
  function context(base, head) {
    return { repo, policy: basePolicy, base, head, files: repo.tree(base), tip: repo.tree(head) };
  }
  function review(base, head) {
    const ctx = context(base, head);
    roles(ctx);
    return ctx;
  }
  return { git, commit, approved, start, land, context, review };
}

const pkg = (review) => JSON.stringify({ scripts: { review }, private: true });

function graderProposal(t, basePolicy) {
  const target = "001-delivery-tooling";
  const { approved, start, commit, review } = example(
    t,
    {
      [alias]: pkg("git log"),
      [`specs/${target}/spec.md`]: description(),
      [`tests/acceptance/${target}/sample.ts`]: "pending",
    },
    basePolicy,
  );
  return (text, path = alias) => {
    start(approved);
    const change = commit({ [path]: text }, "implementer", "build", "gpt-4", "001");
    const tip = commit(
      { [`specs/${target}/verification.md`]: change },
      "verifier",
      "check",
      "gemini-3",
      "001",
    );
    return review(approved, tip);
  };
}

test("the live policy refuses both expired 001 implementer permissions", (t) => {
  const proposal = graderProposal(t, policy);
  equal(policy.roles.implementer.one_time_delivery, undefined);
  throws(
    () => proposal(pkg("node review.mjs")),
    /implementer forbidden tools\/delivery\/package\.json$/,
  );
  throws(
    () => proposal("export {};", "tools/delivery/added.mjs"),
    /implementer forbidden tools\/delivery\/added\.mjs$/,
  );
});

test("the historical grader grant changes only the review command, once per approved tool", (t) => {
  const fixture = "../../tests/acceptance/001-delivery-tooling/roles.yaml";
  const proposal = graderProposal(
    t,
    parse(readFileSync(join(import.meta.dirname, fixture), "utf8")),
  );
  equal(proposal(pkg("node review.mjs")).kind, "delivery");
  for (const text of [pkg("  "), pkg(false), pkg("new").replace("true", "false")]) {
    throws(() => proposal(text), /missing scripts.review|forbidden/);
  }
  for (const path of [
    "tools/delivery/other/config.mjs",
    "tools/delivery/helper.cjs",
    "apps/foo",
    "quality/roles.yaml",
  ]) {
    throws(() => proposal("change", path), /implementer forbidden/);
  }
});

test("a consent applies to exactly one merged blob and its original ancestor", (t) => {
  const { approved, commit, start, land, git, review } = example(t);
  start(approved);
  const sibling = commit({ other: "unrelated" });
  const pending = land(approved, { [file]: "old" }, "test-author");
  const blob = git("rev-parse", `${pending}:${file}`);
  const decision = `specs/${slug}/disputes.md`;
  let base = pending;
  function authorize(revision, old = blob) {
    base = land(base, {
      [decision]: `Status: accepted\nCase: ${key}\nPath: ${file}\nOld blob: ${old}\nPre-feature: ${revision}\n`,
    });
  }
  function repair(session = "independent", extra = {}) {
    start(base);
    const head = commit({ [file]: "corrected", ...extra }, "test-author", session);
    return review(base, head);
  }
  throws(() => repair(), /no consent/);
  authorize(sibling);
  throws(() => repair(), /no consent/);
  authorize(approved.slice(0, 7));
  throws(() => repair(), /no consent/);
  authorize(approved, "b".repeat(40));
  throws(() => repair(), /no consent/);
  authorize(pending);
  throws(() => baseline(repair()), /wrong pre-feature revision/);
  authorize(approved);
  throws(() => repair("test-author"), /independent repair Session/);
  throws(() => repair("independent", { extra: "new" }), /outside dispute/);
  const ctx = repair();
  deepEqual(ctx.repair, { key, path: file, revision: approved });
  const scope = baseline(ctx);
  deepEqual([...scope.red.keys()], [key]);
  equal(scope.required.size, 8);
  equal(scope.required.has(key), false);
  base = land(base, { [file]: "another correction" }, "test-author", "new");
  throws(() => repair(), /no consent/);
});

test("new evidence is required after product changes and frozen scenarios stay fixed", (t) => {
  const { approved, commit, start, land, review } = example(t);
  const pending = land(approved, { [file]: "pending" }, "test-author");
  function deliver(base, model = "claude-large", session = "verify") {
    start(base);
    const change = commit({ "apps/export": "done" }, "implementer");
    const verdict = `Verdict: PASS\nRequired: ${slug}\nVerified: ${change}\n@AC-1: passed, read exported file.`;
    const head = commit({ [`specs/${slug}/verification.md`]: verdict }, "verifier", session, model);
    const ctx = review(base, head);
    equal(ctx.change, change);
    return baseline(ctx);
  }
  throws(() => deliver(pending, "gpt-small"), /family overlap/);
  throws(() => deliver(pending, "unknown"), /unknown model family/);
  throws(() => deliver(pending, "gemini-2", "test-author"), /Session shared/);
  const original = deliver(pending);
  deepEqual([...original.replacement.keys()], [key]);
  equal(original.red.size, 0);
  const docs = land(pending, { "docs/help": "text" });
  equal(deliver(docs).red.size, 0);
  const product = land(docs, { "apps/other": "revision" });
  deepEqual([...deliver(product).red.keys()], [key]);
  const invalid = land(product, { [spec]: description(2) });
  throws(() => deliver(invalid), /frozen scenario/);
});

test("test author cannot omit a required unavailable mode, edit setup or change frozen data", (t) => {
  const { approved, start, commit, review } = example(t, { [spec]: description(1, " @mode-ory") });
  const propose = (path) => {
    start(approved);
    return review(approved, commit({ [path]: "tests" }, "test-author"));
  };
  throws(() => baseline(propose(file)), /112\/@AC-1\/1\/ory unavailable mode/);
  for (const path of [
    "tests/acceptance/playwright.config.ts",
    "tests/acceptance/000-boot/boot.spec.ts",
    "specs/112-export/spec.md",
  ]) {
    throws(() => propose(path), /test-author forbidden/);
  }
});

test("clean authenticated sync is a new revision; a hand-edited tree is not a sync", (t) => {
  const { git, approved, start, commit, land, context, review } = example(t);
  start(approved);
  const work = commit({ "README.md": "changed" });
  const current = land(approved, { "docs/other": "base" });
  start(work);
  const { repo } = context(current, work);
  throws(() => history(repo, current, work), /base must be ancestor/);
  git("merge", "--no-ff", "-qm", "sync", current);
  const sync = git("rev-parse", "HEAD");
  equal(review(current, sync).change, sync);
  const wrong = git("commit-tree", `${work}^{tree}`, "-p", work, "-p", current, "-m", "wrong tree");
  throws(() => history(repo, current, wrong), /unreviewed merge changes/);
});

test("pending replacements only retire an active predecessor on the reviewed merge", (t) => {
  const replacement = description().replace("None.", "- `000 @AC-7`. Replaced by `@AC-1`.");
  const { approved, start, land, commit, review, git } = example(t, { [spec]: replacement });
  const pending = land(approved, { [file]: "new cases" }, "test-author");
  function maintenance(base) {
    start(base);
    return baseline(review(base, commit({ "README.md": "instructions" })));
  }
  const old = "000/@AC-7/1/test";
  const original = maintenance(pending);
  equal(original.required.has(old), true);
  equal(original.required.has(key), false);
  start(pending);
  const change = commit({ "apps/feature": "new" }, "implementer");
  const evidence = `Verdict: PASS\nRequired: ${slug}\nVerified: ${change}\n@AC-1: passed, read exported file.`;
  const tip = commit({ [`specs/${slug}/verification.md`]: evidence }, "verifier");
  const proposal = baseline(review(pending, tip));
  deepEqual(proposal.retire, [old]);
  equal(proposal.required.size, 7);
  equal(proposal.replacement.has(key), true);
  git("switch", "-q", "main");
  git("merge", "-q", "--no-ff", "-m", "Reviewed delivery", tip);
  const current = maintenance(git("rev-parse", "HEAD"));
  equal(current.required.size, 8);
  equal(current.required.has(old), false);
  equal(current.required.has(key), true);
});

test("feature metadata does not permit missing, empty, repeated or case-folded fields", () => {
  const lines = [
    "Role: spec-author",
    "Spec: 113",
    "Session: x",
    "Agent: agent",
    "Model: claude-large",
  ];
  for (const line of lines) {
    const key = line.split(":")[0];
    for (const replacement of ["", `${key}:  `, `${line}\n${line}`, line.toLowerCase()]) {
      throws(() => trailers(lines.join("\n").replace(line, replacement)), new RegExp(key));
    }
  }
});
