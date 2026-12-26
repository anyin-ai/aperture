import { deepEqual, equal, match, throws } from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import {
  chmodSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import process from "node:process";
import { test } from "node:test";
import { parse } from "yaml";
import { baseline, claims, modes, relevant, verdict } from "./baseline.mjs";
import { history, repository, roles, trailers } from "./history.mjs";

const roleFile = "quality/roles.yaml";
const rules = readFileSync(join(import.meta.dirname, "../..", roleFile), "utf8");
const policy = parse(rules);
const slug = "105-export";
const spec = `specs/${slug}/spec.md`;
const file = `tests/acceptance/${slug}/export.spec.ts`;
const proof = `specs/${slug}/verification.md`;
const key = "105/@AC-12/1/test";
const config = "tests/acceptance/playwright.config.ts";
const glossary = "docs/glossary.md";
const boot = "specs/000-boot/spec.md";
const bootTest = "tests/acceptance/000-boot/start.spec.ts";
const pair = "- `104 @AC-11`. Export replaces download. Replaced by `@AC-12`.";

test("Supersedes identifies exactly one existing earlier criterion and one replacement", () => {
  const criteria = new Set(["104/@AC-11", "105/@AC-12", "105/@AC-11"]);
  const pairs = (text) => claims([["105", text]], criteria);
  deepEqual([...pairs(pair)], [["104/@AC-11", "105/@AC-12"]]);
  equal(pairs("None. No changes.").size, 0);
  for (const text of [
    "Not None.",
    "None. @AC-12",
    `Note: ${pair}`,
    `${pair} More.`,
    pair.replace("Export", "@AC-1"),
    pair.replace("104", "105"),
    pair.replace("12", "13"),
  ]) {
    throws(() => pairs(text), /invalid Supersedes|invalid pair/, text);
  }
  throws(
    () =>
      claims(
        [
          ["105", pair],
          ["106", pair],
        ],
        new Set([...criteria, "106/@AC-12"]),
      ),
    /competing/,
  );
  throws(
    () =>
      claims(
        [
          ["105", pair],
          ["104", "- `105 @AC-12`. Replaced by `@AC-11`."],
        ],
        criteria,
      ),
    /cycle/,
  );
});

function evidence(sha) {
  return `Verdict: PASS\nRequired: ${slug}\nVerified: ${sha}\n@AC-12: passed,  file downloaded`;
}

test("verification binds the whole revision and one passing observation per criterion", () => {
  const sha = "af12".repeat(10);
  const check = (rev, text = evidence(rev)) => verdict(text, slug, rev, ["105/@AC-12"]);
  check(sha);
  for (const rev of [`x${sha}`, `${sha}0`, sha.slice(1), sha.toUpperCase()])
    throws(() => check(rev), /unverified/);
  throws(() => check(sha, evidence(sha) + "\nVerified: " + sha), /unverified/);
  throws(
    () => check(sha, evidence(sha) + "\n@AC-12: passed, other file"),
    /missing passing evidence/,
  );
});

test("project expansion is confined to the scheduled migration and affected features", () => {
  const both = ["test", "ory"];
  for (const id of ["002", "003", "004"]) {
    deepEqual(modes(id, ["test"], "005", false, false), both);
    deepEqual(modes(id, both, "006", true, false), ["test"]);
    deepEqual(modes(id, both, "001", false, false), both);
  }
  deepEqual(modes("006", ["test"], "005", false, false), ["test"]);
  for (const name of ["apps/docs/page.ts", "README.md.ts"]) equal(relevant(name), true);
});

function feature(
  role,
  session = role,
  model = role === "verifier" ? "claude-test" : "gpt-test",
  id = "105",
) {
  return `Role: ${role}\nSpec: ${id}\nAgent: local\nSession: ${session}\nModel: ${model}`;
}

function scenarios(count = 1, actor = "developer", supersedes = "None.") {
  const blocks = Array.from(
    { length: count },
    (_, i) => `\`\`\`gherkin
@AC-${count === 1 ? 12 : i + 1} @persona-${actor}
Scenario: Export ${i + 1}
  When I export
  Then I see a file
\`\`\``,
  );
  return `## Risk tier\n\nTier 2.\n\n## Supersedes\n\n${supersedes}\n\n## Scenarios\n\n${blocks.join("\n\n")}`;
}

function project(t, initial = {}) {
  const root = mkdtempSync(join(tmpdir(), "handoff-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const dir = join(root, "repo");
  mkdirSync(dir);
  const git = (...args) =>
    execFileSync(
      "git",
      ["-C", dir, "-c", "user.name=Local", "-c", "user.email=test@example.invalid", ...args],
      {
        encoding: "utf8",
        env: { PATH: process.env.PATH, GIT_CONFIG_GLOBAL: "/dev/null", GIT_CONFIG_NOSYSTEM: "1" },
      },
    ).trim();
  git("init", "-qb", "main");
  const repo = repository(dir, root);
  function commit(parent, files, metadata = "Role: maintainer") {
    if (parent) git("switch", "-q", "--detach", parent);
    for (const [path, content] of Object.entries(files)) {
      const target = join(dir, path);
      mkdirSync(dirname(target), { recursive: true });
      if (content === null) rmSync(target);
      else if (typeof content === "function") content(target);
      else writeFileSync(target, content);
    }
    git("add", "-A");
    git("commit", "-qm", `chore: example\n\n${metadata}`);
    return git("rev-parse", "HEAD");
  }
  const base = commit(null, {
    [boot]: scenarios(8),
    [bootTest]: "boot",
    [glossary]: "@persona-developer",
    [spec]: scenarios(),
    [config]: "export default {};",
    ...initial,
  });
  const merge = (tree, ...parents) =>
    git(
      "commit-tree",
      `${tree}^{tree}`,
      ...parents.flatMap((p) => ["-p", p]),
      "-m",
      "Reviewed merge",
    );
  function land(parent, files, metadata) {
    const tip = commit(parent, files, metadata);
    return merge(tip, parent, tip);
  }
  const context = (base, head = base) => ({
    repo,
    base,
    head,
    files: repo.tree(base),
    tip: repo.tree(head),
    policy,
  });
  function review(base, head) {
    const ctx = context(base, head);
    roles(ctx);
    return ctx;
  }
  const scope = (base, extra = {}) =>
    baseline({ ...context(base, extra.head), kind: "maintenance", ...extra });
  return { root, dir, git, repo, base, commit, merge, land, context, review, scope };
}

test("protected Git reads reject ambiguous names and ignore worktree replacements", (t) => {
  const { base, commit, git, repo, root } = project(t);
  const other = commit(base, { [spec]: "substitution" });
  git("replace", base, other);
  equal(repo.read(base, spec), scenarios());
  for (const name of ["file\\alias", "name\npart", "a\tb"]) {
    const head = commit(base, { [name]: "ambiguous" });
    throws(() => repo.tree(head), /ambiguous path/);
  }
  const dir = join(root, "repo:other");
  git("init", "-q", dir);
  throws(() => repository(dir, mkdtempSync(join(root, "scratch-"))), /ambiguous Git object/);
});

test("review separates setup errors from refused evidence and removes its scratch repository", (t) => {
  const { root, dir, base, commit, git } = project(t, { [roleFile]: rules });
  const head = commit(base, { "README.md": "changed" });
  const scratch = mkdtempSync(join(root, "temp-"));
  const input = mkdtempSync(join(root, "input-"));
  function run(override, code, reason) {
    const result = spawnSync(process.execPath, [join(import.meta.dirname, "review.mjs")], {
      cwd: root,
      encoding: "utf8",
      env: {
        PATH: process.env.PATH,
        TMPDIR: scratch,
        INPUT: input,
        GRADE: root,
        REPO: dir,
        BASE: base,
        HEAD_SHA: head,
        ...override,
      },
    });
    equal(result.status, code, result.stdout + result.stderr);
    match(result.stdout, reason);
    deepEqual(readdirSync(scratch), []);
  }
  for (const field of ["INPUT", "GRADE", "REPO"]) {
    run({ [field]: "repo" }, 2, /setup .*absolute/);
    run({ [field]: join(dir, "README.md") }, 2, /setup .*absolute/);
  }
  run({ BASE: base.slice(0, 8) }, 2, /setup .*full BASE/);
  run({ HEAD_SHA: `${head}0` }, 2, /setup .*HEAD_SHA/);
  run({ HEAD_SHA: git("rev-parse", "HEAD^{tree}") }, 2, /setup .*unreadable commit/);
  const nested = join(input, "required", "blob");
  mkdirSync(nested, { recursive: true });
  symlinkSync(join(dir, "README.md"), join(nested, "report.zip"));
  run({}, 1, /refused .*input link/);
});

test("side branches, unrelated merge parents and empty net proposals are refused", (t) => {
  const { base, commit, merge, repo } = project(t);
  const a = commit(base, { a: "one" });
  const b = commit(base, { b: "two" });
  const c = commit(a, { b: "two" });
  const reverted = commit(a, { a: null });
  throws(() => history(repo, base, reverted), /missing net changes/);
  throws(() => history(repo, base, merge(c, a, b)), /ambiguous history/);
  const upstream = merge(b, base, b);
  throws(() => history(repo, upstream, merge(c, a, b, upstream)), /ambiguous history/);
  throws(() => history(repo, upstream, merge(c, a, b)), /ancestor/);
  const sync = merge(c, a, upstream);
  deepEqual(
    history(repo, upstream, sync).map((c) => c.paths),
    [["a"], []],
  );
  throws(() => history(repo, upstream, merge(c, sync, b)), /unexpected merge/);
});

test("maintenance grants cover shared setup and exact dispute paths only", (t) => {
  const { base, commit, review } = project(t);
  const dispute = `specs/${slug}/disputes.md`;
  equal(trailers("Role: maintainer  ").Role, "maintainer");
  throws(() => trailers("Role: maintainer\nSpec: 105"), /maintenance forbids Spec/);
  const proposal = (files) => review(base, commit(base, files));
  equal(
    proposal({
      [dispute]: "decision",
      [config]: "update",
      "bin/check": (path) => {
        writeFileSync(path, "run");
        chmodSync(path, 0o755);
      },
    }).kind,
    "maintenance",
  );
  for (const path of [`${dispute}.bak`, `specs/901-other/${dispute}`]) {
    throws(() => proposal({ [path]: "private" }), /maintainer forbidden/);
  }
  throws(() => proposal({ link: (path) => symlinkSync("docs", path) }), /maintainer forbidden/);
});

test("test author additions must remain new and inside the approved suite", (t) => {
  const { base, commit, review } = project(t);
  const propose = (parent, path, value) =>
    commit(parent, { [path]: value }, feature("test-author"));
  const first = propose(base, file, "first");
  equal(review(base, first).kind, "test");
  throws(() => review(base, propose(first, file, "edited")), /test-author forbidden/);
  const rename = commit(first, { [file]: null, [`${file}.bak`]: "first" }, feature("test-author"));
  throws(() => review(base, rename), /test-author forbidden/);
  throws(
    () => review(base, propose(base, "tests/acceptance/105-exported/a.ts", "other")),
    /test-author forbidden/,
  );
  throws(() => review(base, propose(base, "README.md", "other")), /test-author forbidden/);
  throws(
    () => review(first, commit(first, { [spec]: "change" }, feature("spec-author"))),
    /frozen scenarios/,
  );
});

test("role identity, pending tests, verifier order and family bind every delivery commit", (t) => {
  const { base, commit, review } = project(t);
  const change = (parent) => commit(parent, { "apps/demo": parent }, feature("implementer"));
  const verify = (parent, session, model) =>
    commit(parent, { [proof]: evidence(parent) }, feature("verifier", session, model));
  const pending = commit(base, { [file]: "frozen" }, feature("test-author"));
  const work = change(pending);
  const checked = verify(work);
  equal(review(pending, checked).change, work);
  throws(() => review(base, verify(change(base))), /missing pending suite/);
  throws(() => review(pending, verify(pending)), /missing pending suite/);
  throws(() => review(pending, change(checked)), /unverified/);
  throws(() => review(pending, verify(work, "implementer")), /Session shared/);
  throws(() => review(pending, verify(checked, "another")), /multiple verifiers/);
  throws(() => review(pending, verify(checked, "verifier", "gemini-test")), /multiple verifiers/);
  for (const id of ["1050", "0105", "x105"]) {
    throws(
      () =>
        review(
          base,
          commit(base, { [file]: "test" }, feature("test-author", "session", "gpt-test", id)),
        ),
      /invalid Spec/,
    );
  }
  throws(
    () => review(base, commit(base, { "README.md": "text" }, feature("unknown"))),
    /unknown Role/,
  );
  const noSpec = commit(base, { [spec]: null, [`specs/${slug}/plan.md`]: "plan" });
  throws(
    () => review(noSpec, commit(noSpec, { [file]: "test" }, feature("test-author"))),
    /unknown Spec/,
  );
});

test("only declarative, distinct supported runner projects including test are selected", (t) => {
  const { base, commit, scope } = project(t);
  const run = (text) => scope(commit(base, { [config]: text }));
  const configFor = (names) =>
    `  export default  ${JSON.stringify({ projects: names.map((name) => ({ name })) }, null, 2)}\n`;
  const valid = configFor(["test", "ory"]);
  equal(run(valid).required.size, 16);
  for (const names of [["ory"], ["test", "test"], ["test", "other"]]) {
    throws(() => run(configFor(names)), /unknown projects/);
  }
  for (const text of [`run();${valid}`, `${valid}run();`])
    throws(() => run(text), /unsupported base/);
});

test("catalog requires unique canonical folders, boot and the correct spec revision", (t) => {
  const { base, commit, scope, context } = project(t, { "docs/specs/notes/readme": "example" });
  equal(scope(base).required.size, 8);
  for (const other of ["105-another", "x105-extra", "106-upperCase"]) {
    throws(
      () => scope(commit(base, { [`specs/${other}/spec.md`]: scenarios() })),
      /duplicate or invalid Spec/,
    );
  }
  for (const [path, value, reason] of [
    [boot, null, /missing boot criteria/],
    [boot, scenarios(7), /missing boot criteria/],
    [bootTest, null, /missing bootstrap/],
    [proof, "unmerged", /unreviewed verdict/],
  ])
    throws(() => scope(commit(base, { [path]: value })), reason);
  const proposal = { kind: "spec", spec: "105", slug };
  const head = commit(base, {
    [spec]: scenarios(1, "owner"),
    [glossary]: "@persona-owner @persona-developer",
  });
  throws(() => baseline({ ...context(base, head), ...proposal }), /missing plan/);
  const complete = commit(head, { [`specs/${slug}/plan.md`]: "plan" });
  equal(baseline({ ...context(base, complete), ...proposal }).required.size, 8);
  const wrong = commit(base, { [spec]: scenarios(1, "unknown") });
  equal(baseline({ ...context(base, wrong), kind: "test", spec: "105", slug }).red.has(key), true);
  throws(() => scope(base, { kind: "delivery", spec: "105", slug }), /delivery requires pending/);
});

test("only a reviewed handoff freezes tests and a matching merged verdict promotes them", (t) => {
  const { base, commit, merge, land, scope } = project(t);
  const tests = commit(base, { [file]: "original" }, feature("test-author"));
  const edited = commit(tests, { [file]: "edited" });
  throws(() => scope(tests), /unreviewed/);
  throws(() => scope(merge(edited, base, tests)), /unreviewed/);
  throws(() => scope(merge(tests, base, tests, edited)), /unreviewed/);
  for (const metadata of [
    feature("implementer"),
    feature("test-author", "other", "gpt-test", "106"),
  ]) {
    throws(() => scope(land(base, { [file]: "tests" }, metadata)), /missing test-author handoff/);
  }
  const pending = merge(tests, base, tests);
  throws(() => scope(pending, { kind: "test", spec: "105", slug }), /tests require approved/);
  const deliver = (text) => land(pending, { [proof]: text }, feature("verifier"));
  const good = evidence(pending);
  for (const invalid of [good.replace("PASS", "FAIL"), good.replace(slug, "other")]) {
    throws(() => scope(deliver(invalid)), /missing Required/);
  }
  const promoted = deliver(good);
  equal(scope(promoted).required.has(key), true);
  throws(() => scope(commit(promoted, { [proof]: "rewritten" })), /changed verdict/);
  const ready = { kind: "delivery", spec: "105", slug, change: pending };
  throws(
    () => scope(pending, { ...ready, head: commit(pending, { [proof]: good.split("@AC")[0] }) }),
    /missing passing evidence/,
  );
  const repair = { key: "105/@AC-1/1/test", revision: base };
  throws(() => scope(pending, { kind: "repair", spec: "105", slug, repair }), /invalid dispute/);
});

test("a replacement cannot retire an unapproved predecessor", (t) => {
  const { base, land, commit, scope } = project(t, {
    [spec]: scenarios(1, "developer", pair),
    "specs/104-download/spec.md": scenarios().replace("@AC-12", "@AC-11"),
  });
  const pending = land(base, { [file]: "export" }, feature("test-author"));
  const head = commit(pending, { [proof]: evidence(pending) });
  throws(
    () => scope(pending, { kind: "delivery", spec: "105", slug, change: pending, head }),
    /inactive predecessor/,
  );
});

test("a reviewed repair stays on the changed blob, inside its suite, with the original mode", (t) => {
  const { base, commit, land, merge, review, git } = project(t);
  const pending = land(base, { [file]: "old" }, feature("test-author"));
  const decision = `specs/${slug}/disputes.md`;
  const consent = (path) =>
    `Status: accepted\nCase: ${key}\nPath: ${path}\nOld blob: ${git("rev-parse", `${pending}:${path}`)}\nPre-feature: ${base}\n`;
  const repair = (parent, files) =>
    review(parent, commit(parent, files, feature("test-author", "repair")));
  const edit = { [file]: "corrected" };
  const accepted = { [decision]: consent(file) };
  const valid = land(pending, accepted);
  equal(repair(valid, edit).repair.key, key);
  for (const files of [
    { [file]: null },
    {
      [file]: (p) => {
        writeFileSync(p, "updated");
        chmodSync(p, 0o755);
      },
    },
  ]) {
    throws(() => repair(valid, files), /outside dispute/);
  }
  throws(() => repair(valid, { [`${file}.new`]: "unrelated" }), /no consent/);
  for (const text of ["Status: accepted", `Status: accepted\nCase: ${key}`]) {
    const parent = land(pending, { [decision]: text });
    throws(() => repair(parent, edit), /no consent/);
  }
  const outside = land(pending, { [decision]: consent(bootTest) });
  throws(() => repair(outside, { [bootTest]: "wrong suite" }), /no consent/);
  const direct = commit(pending, accepted);
  const other = commit(direct, { "README.md": "changed" });
  for (const parent of [
    direct,
    merge(other, pending, direct),
    land(pending, accepted, feature("implementer")),
  ]) {
    throws(() => repair(parent, edit), /no consent/);
  }
  const replaced = land(valid, { [file]: "new" }, feature("test-author", "first-repair"));
  const restored = land(replaced, { [file]: "old" }, feature("test-author", "second-repair"));
  throws(() => repair(restored, edit), { code: "ERR_ASSERTION" });
});

test("scheduled checks expand migrated cases only after the mode rollout lands", (t) => {
  const { base, land, scope } = project(t, {
    [config]: 'export default {"projects":[{"name":"test"},{"name":"ory"}]};',
    "specs/002-login/spec.md": scenarios(),
    "specs/005-modes/spec.md": scenarios(),
  });
  const old = process.env.GITHUB_EVENT_NAME;
  t.after(() => {
    if (old === undefined) delete process.env.GITHUB_EVENT_NAME;
    else process.env.GITHUB_EVENT_NAME = old;
  });
  function promote(parent, name) {
    const id = name.slice(0, 3);
    const pending = land(
      parent,
      { [`tests/acceptance/${name}/test.ts`]: "case" },
      feature("test-author", `${id}-author`, "gpt-test", id),
    );
    return land(
      pending,
      { [`specs/${name}/verification.md`]: `Verdict: PASS\nRequired: ${name}` },
      feature("verifier", `${id}-review`, "claude-test", id),
    );
  }
  const login = promote(base, "002-login");
  const live = promote(login, "005-modes");
  const ory = "002/@AC-12/1/ory";
  process.env.GITHUB_EVENT_NAME = "pull_request";
  equal(scope(login).required.has(ory), true);
  equal(scope(live).required.has(ory), false);
  process.env.GITHUB_EVENT_NAME = "schedule";
  equal(scope(live).required.has(ory), true);
});
