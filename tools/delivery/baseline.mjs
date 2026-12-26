import assert from "node:assert/strict";
import console from "node:console";
import process from "node:process";
import { scenarios, section } from "./trace.mjs";
import { sha } from "./history.mjs";

export function claims(rows, criteria) {
  const pairs = new Map();
  for (const [spec, text] of rows) {
    if (/^None\b/.test(text) && !text.includes("@AC-")) continue;
    for (const line of text.split("\n")) {
      const match = line.match(/^- `(\d{3}) (@AC-[1-9]\d*)`\..*Replaced by `(@AC-[1-9]\d*)`\.$/);
      assert(match && line.match(/@AC-/g).length === 2, `${spec} invalid Supersedes: ${line}`);
      const old = `${match[1]}/${match[2]}`;
      const next = `${spec}/${match[3]}`;
      assert(
        match[1] !== spec && criteria.has(old) && criteria.has(next),
        `invalid pair ${old} -> ${next}`,
      );
      assert(!pairs.has(old), `competing claims for ${old}`);
      for (let key = next; key; key = pairs.get(key)) assert(key !== old, `cycle at ${old}`);
      pairs.set(old, next);
    }
  }
  return pairs;
}

export function verdict(text, slug, change, criteria) {
  for (const [label, value] of Object.entries({
    Verdict: "PASS",
    Verified: change,
    Required: slug,
  })) {
    const lines = text.split(/\r?\n/).filter((line) => line.startsWith(`${label}:`));
    assert(
      lines.length === 1 && lines[0] === `${label}: ${value}`,
      `unverified ${change}: ${label}`,
    );
  }
  assert(sha.test(change), `unverified ${change}`);
  for (const id of criteria) {
    const tag = id.split("/")[1];
    const entries = text.split(/\r?\n/).filter((line) => line.startsWith(`${tag}:`));
    assert(
      entries.length === 1 && /^@AC-\d+: passed,\s+\S/.test(entries[0]),
      `missing passing evidence ${id}`,
    );
  }
}

export function relevant(path) {
  return !/^(?:docs\/|specs\/|README\.md$|tests\/(?:verifier\/|data\/|acceptance\/\d{3}-))/.test(
    path,
  );
}

export function modes(id, projects, delivery, live, nightly) {
  if (["002", "003", "004"].includes(id)) {
    if (delivery === "005" || (live && nightly)) return ["test", "ory"];
    if (live) return ["test"];
  }
  return projects;
}

function projects(config) {
  if (!/\bprojects\b/.test(config)) return ["test"];
  const body = config.match(/^\s*export default\s+(\{[\s\S]*\});?\s*$/);
  assert(body, "unsupported base Playwright project configuration");
  const names = JSON.parse(body[1]).projects.map((p) => p.name);
  assert(
    names.includes("test") &&
      new Set(names).size === names.length &&
      names.every((n) => ["test", "ory"].includes(n)),
    "unknown projects",
  );
  return names;
}

function handoff(ctx, path, role, id) {
  const { repo, base } = ctx;
  const merge = repo
    .git("log", "--first-parent", "--diff-filter=A", "--format=%H", base, "--", path)
    .split("\n")
    .at(-1);
  assert(sha.test(merge), `missing merged ${role} ${path}`);
  const [before, branch, extra] = repo.git("show", "-s", "--format=%P", merge).split(" ");
  assert(
    branch &&
      !extra &&
      repo.git("rev-parse", `${merge}^{tree}`) === repo.git("rev-parse", `${branch}^{tree}`),
    `unreviewed ${path}`,
  );
  const messages = repo.git(
    "log",
    "--no-merges",
    "--format=%x00%(trailers:only)",
    `${before}..${branch}`,
    "--",
    path,
  );
  assert(
    messages
      .split("\0")
      .some(
        (t) => t.split("\n").includes(`Role: ${role}`) && t.split("\n").includes(`Spec: ${id}`),
      ),
    `missing ${role} handoff ${path}`,
  );
  return { before, merge };
}

function state(ctx, id, slug) {
  const { repo, base, files, policy } = ctx;
  const folder = `tests/acceptance/${slug}`;
  const suite = [...files.keys()].filter((p) => p.startsWith(`${folder}/`));
  const file = `specs/${slug}/verification.md`;
  if (policy.baseline.required_at_bootstrap.includes(slug)) {
    assert(suite.length, `missing bootstrap ${slug}`);
    return "required";
  }
  if (!suite.length) {
    assert(!files.has(file), `unreviewed verdict ${slug}`);
    return "approved";
  }
  const { before, merge } = handoff(ctx, folder, "test-author", id);
  if (ctx.kind === "delivery" && ctx.spec === id) {
    ctx.reprove = repo.changed(merge, base).some(relevant);
  }
  assert(
    repo.git("rev-parse", `${before}:specs/${slug}/spec.md`) ===
      files.get(`specs/${slug}/spec.md`).oid,
    `frozen scenario ${slug}`,
  );
  if (ctx.repair && ctx.spec === id)
    assert(ctx.repair.revision === before, `${ctx.repair.key} wrong pre-feature revision`);
  if (!files.has(file)) return "pending";
  const { before: delivery, merge: promotion } = handoff(ctx, file, "verifier", id);
  assert(repo.git("merge-base", merge, delivery) === merge, `invalid delivery history ${slug}`);
  assert(
    repo.git("rev-parse", `${promotion}:${file}`) === files.get(file).oid,
    `changed verdict ${slug}`,
  );
  const text = repo.read(base, file);
  assert(
    text.split("\n").includes(`Required: ${slug}`) && text.split("\n").includes("Verdict: PASS"),
    `missing Required verdict ${slug}`,
  );
  return "required";
}

export function baseline(ctx) {
  const { repo, base, head, files, tip, kind, spec, slug, repair } = ctx;
  const folders = new Map();
  for (const path of (kind === "spec" ? tip : files).keys()) {
    const folder = path.match(/^specs\/([^/]+)\//)?.[1];
    if (!folder) continue;
    const id = folder.slice(0, 3);
    assert(
      /^\d{3}-[a-z0-9-]+$/.test(folder) && (!folders.has(id) || folders.get(id) === folder),
      `duplicate or invalid Spec ${folder}`,
    );
    folders.set(id, folder);
  }
  const config = "tests/acceptance/playwright.config.ts";
  const available = projects(repo.read(base, config));
  ctx.projects = available;
  const glossary = repo.read(kind === "spec" ? head : base, "docs/glossary.md");
  const states = new Map();
  for (const [id, folder] of folders) states.set(id, state(ctx, id, folder));
  const delivery = kind === "delivery" ? spec : undefined;
  const live = states.get("005") === "required";
  const criteria = new Set();
  const rows = new Map();
  const all = new Map();
  for (const [id, folder] of folders) {
    const revision = kind === "spec" && spec === id ? head : base;
    const text = repo.read(revision, `specs/${folder}/spec.md`);
    const selected = modes(
      id,
      available,
      delivery,
      live,
      process.env.GITHUB_EVENT_NAME === "schedule",
    );
    const cases = scenarios(folder, text, glossary, selected);
    for (const [key, value] of cases) {
      all.set(key, value);
      criteria.add(value.criterion);
    }
    rows.set(id, section(text, "Supersedes"));
  }
  assert(
    states.get("000") === "required" &&
      [...criteria].filter((k) => k.startsWith("000/")).length === 8,
    "missing boot criteria",
  );
  if (delivery) assert(states.get(spec) === "pending", `delivery requires pending ${slug}`);
  if (kind === "test") assert(states.get(spec) === "approved", `tests require approved ${slug}`);
  if (kind === "spec") assert(tip.has(`specs/${slug}/plan.md`), `missing plan ${slug}`);
  const pairs = claims(rows, criteria);
  const scope = { required: new Map(), replacement: new Map(), red: new Map(), retire: [] };
  for (const [key, value] of all) {
    const [id, , , mode] = key.split("/");
    const status = states.get(id);
    const next = pairs.get(value.criterion)?.slice(0, 3);
    if (next && states.get(next) === "required") continue;
    if (status !== "approved") console.log(key, status, "on main");
    if (status === "required") {
      if (next && next === delivery) scope.retire.push(key);
      else scope.required.set(key, value);
    }
    if (id === delivery) scope.replacement.set(key, value);
    if (id === spec && (kind === "test" || ctx.reprove || (repair && repair.key === key)))
      scope.red.set(key, value);
    if (scope.required.has(key) || scope.red.has(key) || scope.replacement.has(key))
      assert(available.includes(mode), `${key} unavailable mode`);
  }
  for (const [old, next] of pairs) {
    if (next.slice(0, 3) === delivery)
      assert(
        scope.retire.some((k) => k.startsWith(`${old}/`)),
        `${old} inactive predecessor`,
      );
  }
  if (repair) assert(scope.red.has(repair.key), `${repair.key} invalid dispute`);
  if (delivery) {
    const required = new Set([...scope.replacement.values()].map((v) => v.criterion));
    verdict(repo.read(head, `specs/${slug}/verification.md`), slug, ctx.change, required);
  }
  return scope;
}
