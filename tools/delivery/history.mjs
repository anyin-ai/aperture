import assert from "node:assert/strict";
import process from "node:process";
import { execFileSync } from "node:child_process";
import { matchesGlob, join } from "node:path";
import { isDeepStrictEqual } from "node:util";

export const sha = /^[0-9a-f]{40}$/;

export function repository(dir, scratch) {
  const env = {
    PATH: process.env.PATH,
    GIT_CONFIG_NOSYSTEM: "1",
    GIT_CONFIG_GLOBAL: "/dev/null",
    GIT_NO_REPLACE_OBJECTS: "1",
  };
  const run = (cwd, ...args) =>
    execFileSync("git", ["-C", cwd, ...args], {
      env,
      encoding: "utf8",
      maxBuffer: 64 * 1024 * 1024,
    });
  const ref = (name) => run(dir, "rev-parse", "--verify", name).trim();
  const objects = run(dir, "rev-parse", "--path-format=absolute", "--git-path", "objects").trim();
  const bare = join(scratch, "review.git");
  run(scratch, "init", "--bare", "--quiet", bare);
  assert(!objects.includes(":") && !objects.includes("\n"), "ambiguous Git object directory");
  env.GIT_ALTERNATE_OBJECT_DIRECTORIES = objects;
  const git = (...args) => run(bare, ...args).trimEnd();
  const read = (rev, file) => run(bare, "cat-file", "blob", `${rev}:${file}`);
  const changed = (a, b) =>
    run(bare, "diff-tree", "-r", "--no-renames", "--name-only", "-z", a, b)
      .split("\0")
      .slice(0, -1);
  const trees = new Map();
  const tree = (rev) => {
    if (trees.has(rev)) return trees.get(rev);
    const files = new Map();
    for (const entry of run(bare, "ls-tree", "-rz", rev).split("\0").slice(0, -1)) {
      const [meta, file] = entry.split("\t");
      assert(
        entry === `${meta}\t${file}` && !/[\p{Cc}\uFFFD\\]/u.test(file),
        `${rev} ambiguous path`,
      );
      const [mode, , oid] = meta.split(" ");
      files.set(file, { mode, oid });
    }
    trees.set(rev, files);
    return files;
  };
  return { git, read, tree, changed, ref };
}

export function trailers(text) {
  const fields = {};
  for (const key of ["Role", "Spec", "Agent", "Session", "Model"]) {
    const matches = [...text.matchAll(new RegExp(`^${key}: *(.*)$`, "gim"))];
    if (fields.Role === "maintainer" && key === "Spec") {
      assert(!matches.length, "maintenance forbids Spec");
      continue;
    }
    if (fields.Role === "maintainer" && !matches.length) continue;
    const value = matches[0]?.[1].trim();
    assert(
      matches.length === 1 && value && matches[0][0].startsWith(`${key}:`),
      `invalid ${key} trailer`,
    );
    fields[key] = value;
  }
  return fields;
}

export function history(repo, base, head) {
  const { git, changed } = repo;
  assert(git("merge-base", "--all", base, head) === base, "base must be ancestor of head");
  const main = new Set(git("rev-list", "--first-parent", base).split("\n"));
  const commits = [];
  let tip;
  for (const row of git(
    "rev-list",
    "--reverse",
    "--topo-order",
    "--parents",
    `${base}..${head}`,
  ).split("\n")) {
    const [id, parent, sync, extra] = row.split(" ");
    assert(
      parent && !extra && (tip ? parent === tip : main.has(parent)),
      `${id} ambiguous history`,
    );
    if (sync) {
      assert(main.has(sync) && !main.has(parent), `${id} unexpected merge`);
      assert(
        git("merge-tree", "--write-tree", parent, sync) === git("rev-parse", `${id}^{tree}`),
        `${id} unreviewed merge changes`,
      );
    }
    commits.push({ id, parent, sync, paths: sync ? [] : changed(parent, id) });
    tip = id;
  }
  assert(tip === head && changed(base, head).length, "missing net changes");
  return commits;
}

export function allowed(patterns, path) {
  return patterns.some((pattern) => {
    if (pattern.endsWith("/**"))
      return path === pattern.slice(0, -3) || path.startsWith(pattern.slice(0, -2));
    if (pattern.startsWith("**/")) return path.split("/").at(-1) === pattern.slice(3);
    return matchesGlob(path, pattern);
  });
}

function packageOnly(oldText, text) {
  const before = JSON.parse(oldText);
  const after = JSON.parse(text);
  assert(
    typeof after.scripts.review === "string" && after.scripts.review.trim(),
    "missing scripts.review",
  );
  before.scripts.review = after.scripts.review;
  return isDeepStrictEqual(before, after);
}

function permit(ctx, commit, path) {
  const { repo, policy, slug, kind, files, repair } = ctx;
  const { Role: role, id, parent } = commit;
  const rules = policy.roles[role];
  const patterns = (list) => list.map((p) => p.replace("{spec}", slug));
  const before = repo.tree(parent).get(path);
  const after = repo.tree(id).get(path);
  if (after && !["100644", "100755"].includes(after.mode)) return false;
  if (kind === "repair") return path === repair.path && before?.mode === after?.mode && !!after;
  if (kind === "test")
    return !files.has(path) && !before && !!after && allowed(patterns(rules.writes), path);
  if (kind === "maintenance") {
    if (allowed(rules.never_writes, path)) {
      const grants = rules.may_also_write.flatMap((g) => [g.paths].flat());
      return allowed(grants, path) || /^specs\/\d{3}-[\w-]+\/disputes\.md$/.test(path);
    }
    return true;
  }
  if (role === "implementer") {
    const grant = rules.one_time_delivery;
    if (grant?.spec === slug) {
      const paths = grant.only_writes.map((p) => p.path);
      if (!allowed(paths, path) || !after) return false;
      if (path === "tools/delivery/package.json") {
        return (
          before?.mode === after.mode && packageOnly(repo.read(parent, path), repo.read(id, path))
        );
      }
      return !before && !files.has(path);
    }
    return !allowed([...rules.never_writes, ...policy.protected_paths], path);
  }
  return allowed(patterns(rules.writes), path);
}

export function roles(ctx) {
  const { repo, base, head, policy } = ctx;
  const commits = history(repo, base, head);
  const sessions = new Map();
  const prior = repo.git("log", "--no-merges", "--format=%x00%(trailers:only,unfold)", base);
  for (const text of prior.split("\0")) {
    const session = text.match(/^Session: (.+)$/m)?.[1];
    if (session) sessions.set(session, text.match(/^Role: (.+)$/m)?.[1]);
  }
  const merged = new Set(sessions.keys());
  const implementers = new Set();
  let verifier;
  for (const c of commits) {
    try {
      if (c.sync) {
        ctx.change = c.id;
        continue;
      }
      Object.assign(c, trailers(repo.git("show", "-s", "--format=%(trailers:only,unfold)", c.id)));
      const { Role: role, Session: session, Spec: spec, Model: model } = c;
      const kind = Object.keys(policy.pull_requests).find((k) =>
        policy.pull_requests[k].roles.includes(role),
      );
      assert(kind, `unknown Role ${role}`);
      ctx.kind ??= kind;
      assert(kind === ctx.kind, "mixed PR kinds");
      if (kind !== "maintenance") {
        assert(/^\d{3}$/.test(spec), "invalid Spec");
        ctx.spec ??= spec;
        assert(ctx.spec === spec, "mixed Spec");
        assert(
          !sessions.has(session) || sessions.get(session) === role,
          "Session shared across roles",
        );
        sessions.set(session, role);
        const families = Object.entries(policy.model_families).filter(([, patterns]) =>
          patterns.some((p) => matchesGlob(model, p)),
        );
        assert(families.length === 1 && !/\s/.test(model), `unknown model family ${model}`);
        const family = families[0][0];
        if (role === "verifier") {
          assert(
            !verifier || (verifier.Session === session && verifier.family === family),
            "multiple verifiers",
          );
          verifier = { ...c, family };
        }
        if (role === "implementer") implementers.add(family);
      }
      if (role !== "verifier") ctx.change = c.id;
    } catch (error) {
      throw new Error(`${c.id} ${error.message}`, { cause: error });
    }
  }
  const { spec, kind } = ctx;
  const folders = kind === "spec" ? ctx.tip : ctx.files;
  if (spec) {
    ctx.slug = [...folders.keys()]
      .find((p) => p.startsWith(`specs/${spec}-`) && p.endsWith("/spec.md"))
      ?.split("/")[1];
    assert(ctx.slug && /^\d{3}-[a-z0-9-]+$/.test(ctx.slug), `${head} unknown Spec ${spec}`);
  }
  const { slug } = ctx;
  const pending = [...ctx.files.keys()].some((p) => p.startsWith(`tests/acceptance/${slug}/`));
  if (kind === "spec") assert(!pending, `${head} frozen scenarios ${slug}`);
  if (kind === "test" && pending) {
    ctx.kind = "repair";
    ctx.repair = consent(ctx);
    for (const c of commits)
      assert(!merged.has(c.Session), `${c.id} independent repair Session required`);
  }
  const reviewed = new Set();
  for (const c of commits) {
    if (c.sync) continue;
    for (const path of c.paths) {
      const reason = ctx.repair ? `${ctx.repair.key} outside dispute` : "forbidden";
      assert(permit(ctx, c, path), `${c.id} ${c.Role} ${reason} ${path}`);
      reviewed.add(path);
    }
  }
  for (const path of repo.changed(base, head))
    assert(reviewed.has(path), `${head} unreviewed ${path}`);
  if (kind === "delivery") {
    assert(pending && implementers.size, `${head} missing pending suite or implementation`);
    assert(verifier && verifier.id === head, `unverified ${ctx.change}`);
    const tier = repo.read(base, `specs/${slug}/spec.md`).match(/^## Risk tier\s+Tier ([12])\b/m);
    assert(tier, `${slug} unknown tier`);
    assert(
      tier[1] !== "2" || !implementers.has(verifier.family),
      `${verifier.id} verifier family overlap`,
    );
  }
}

function consent({ repo, files, tip, base, slug, head }) {
  const decision = `specs/${slug}/disputes.md`;
  assert(files.has(decision) || tip.has(decision), `${head} ${slug} no consent`);
  const text = repo.read(files.has(decision) ? base : head, decision);
  const key = text.match(/^Case: (.+)$/m)?.[1];
  const problem = `${head} ${key} no consent`;
  assert(files.has(decision), problem);
  const lines = text.trim().split(/\r?\n/);
  const path = lines[2]?.slice(6);
  const revision = lines[4]?.slice(13);
  const old = files.get(path)?.oid;
  assert(
    old && path.startsWith(`tests/acceptance/${slug}/`) && tip.get(path)?.oid !== old,
    problem,
  );
  assert.deepEqual(
    lines,
    [
      "Status: accepted",
      `Case: ${key}`,
      `Path: ${path}`,
      `Old blob: ${old}`,
      `Pre-feature: ${revision}`,
    ],
    problem,
  );
  assert(sha.test(revision) && repo.git("merge-base", revision, base) === revision, problem);
  const last = repo.git("log", "-1", "--first-parent", "--format=%H", base, "--", decision, path);
  const [main, branch, extra] = repo.git("show", "-s", "--format=%P", last).split(" ");
  assert(
    branch &&
      !extra &&
      repo.git("rev-parse", `${branch}^{tree}`) === repo.git("rev-parse", `${last}^{tree}`),
    problem,
  );
  const author = repo.git(
    "log",
    "-1",
    "--format=%(trailers:only)",
    `${main}..${branch}`,
    "--",
    decision,
  );
  assert(trailers(author).Role === "maintainer", problem);
  assert(
    repo.changed(`${last}^`, last).includes(decision) &&
      !repo.changed(`${last}^`, last).includes(path),
    problem,
  );
  return { key, path, revision };
}
