import assert from "node:assert/strict";
import console from "node:console";
import process from "node:process";
import { mkdtempSync, rmSync, statSync, readdirSync } from "node:fs";
import { isAbsolute, join } from "node:path";
import { tmpdir } from "node:os";
import { parse } from "yaml";
import { repository, roles, sha } from "./history.mjs";
import { baseline } from "./baseline.mjs";
import { suite } from "./evidence.mjs";
import { actions } from "./actions.mjs";

function review(ctx) {
  const { input, base, head, repo } = ctx;
  ctx.files = repo.tree(base);
  ctx.tip = repo.tree(head);
  ctx.policy = parse(repo.read(base, "quality/roles.yaml"));
  roles(ctx);
  const scopes = baseline(ctx);
  const archives = new Map();
  for (const item of readdirSync(input, { recursive: true, withFileTypes: true })) {
    assert(item.isDirectory() || item.isFile(), "unexpected input link");
  }
  for (const name of ["required", "red", "replacement"]) {
    if (!scopes[name].size) {
      assert(!readdirSync(input).includes(name), `unexpected scope ${name}`);
      continue;
    }
    archives.set(name, suite(ctx, name, scopes[name]));
  }
  if (ctx.kind === "delivery" || process.env.REQUIRED_PRODUCERS || process.env.MERGE_SHA)
    actions(ctx, archives);
  if (ctx.kind === "delivery") console.log("verified", ctx.change);
  for (const key of scopes.retire) console.log(key, "retire on merge");
  const outcome = {
    spec: "approved on merge",
    test: "pending on merge",
    repair: "repair on merge",
    delivery: "required on merge",
  };
  console.log(ctx.kind, ctx.spec ?? "", outcome[ctx.kind] ?? "accepted", "base", base);
}

const { BASE: base, HEAD_SHA: head, INPUT: input, GRADE, REPO } = process.env;
let scratch;
let code = 2;
try {
  assert(
    [input, GRADE, REPO].every((p) => p && isAbsolute(p) && statSync(p).isDirectory()),
    "expected absolute INPUT, GRADE and REPO",
  );
  assert(sha.test(base) && sha.test(head), "expected full BASE and HEAD_SHA");
  scratch = mkdtempSync(join(tmpdir(), "review-"));
  const repo = repository(REPO, scratch);
  for (const id of [base, head])
    assert(repo.git("cat-file", "-t", id) === "commit", `unreadable commit ${id}`);
  code = 1;
  review({ base, head, input, repo, scratch });
} catch (error) {
  console.log(code === 2 ? "setup" : "refused", error.message);
  process.exitCode = code;
} finally {
  if (scratch) rmSync(scratch, { recursive: true, force: true });
}
