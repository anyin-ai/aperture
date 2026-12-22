import { execFileSync, spawnSync } from "node:child_process";
import {
  chmodSync,
  cpSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { expect } from "@playwright/test";

export const grade = process.env.GRADE ?? resolve(import.meta.dirname, "../../..");
const roots: string[] = [];

export function temporary() {
  const dir = mkdtempSync(join(tmpdir(), "review-"));
  roots.push(dir);
  return dir;
}

function permissions(dir: string, seal: boolean) {
  chmodSync(dir, seal ? 0o555 : 0o700);
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) permissions(path, seal);
    if (entry.isFile() && seal) chmodSync(path, 0o444);
  }
}

export function cleanup() {
  for (const dir of roots.splice(0)) {
    permissions(dir, false);
    rmSync(dir, { recursive: true });
  }
}

export function write(path: string, text: string) {
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, text);
}

export function read(path: string) {
  return readFileSync(path, "utf8");
}

export function git(repo: string, ...args: string[]) {
  return execFileSync("git", ["-C", repo, ...args], { encoding: "utf8" }).trimEnd();
}

export function run(cwd: string, args: string[], env: Record<string, string>) {
  const inherited = Object.fromEntries(
    Object.entries(process.env).filter(
      ([key]) =>
        !/^(PLAYWRIGHT_|PW_|GITHUB_)/.test(key) &&
        !["MERGE_SHA", "PRODUCT_SHA", "REQUIRED_PRODUCERS"].includes(key),
    ),
  );
  const result = spawnSync("pnpm", args, {
    cwd,
    env: { ...inherited, ...env },
    encoding: "utf8",
    maxBuffer: 16 * 1024 * 1024,
  });
  if (result.error) throw result.error;
  expect([0, 1], result.stderr + result.stdout).toContain(result.status);
  return { status: result.status, stdout: result.stdout, stderr: result.stderr };
}

export type Files = Record<string, string>;

export function commit(repo: string, files: Files, trailers = "Role: maintainer") {
  for (const [file, text] of Object.entries(files)) write(join(repo, file), text);
  git(repo, "add", ".");
  git(repo, "commit", "-qm", `chore: update example\n\n${trailers}`);
  const sha = git(repo, "rev-parse", "HEAD");
  expect(git(repo, "show", "--format=", "--name-only", sha).split("\n")).toEqual(
    Object.keys(files).sort(),
  );
  return sha;
}

export function feature(
  id: string,
  role: string,
  session = `${id}-${role}`,
  model = role === "verifier" ? "claude-opus-4" : "gpt-5",
) {
  return `Spec: ${id}\nRole: ${role}\nSession: ${session}\nAgent: opencode\nModel: ${model}`;
}

export function land(repo: string, tip: string) {
  git(repo, "switch", "-q", "main");
  git(repo, "merge", "--no-ff", "-qm", "Merge reviewed change", tip);
  return git(repo, "rev-parse", "HEAD");
}

export function checkout(repo: string, ref = "main") {
  git(repo, "switch", "-q", "--detach", ref);
  return git(repo, "rev-parse", "HEAD");
}

export function proposal(repo: string, head: string, base = git(repo, "rev-parse", "main")) {
  expect(git(repo, "merge-base", base, head)).toBe(base);
  expect(git(repo, "diff", "--name-only", base, head)).not.toBe("");
  return { repo, base, head, input: temporary(), env: {} as Record<string, string> };
}

export type Proposal = ReturnType<typeof proposal>;

export function copy(pr: Proposal) {
  const input = temporary();
  cpSync(pr.input, input, { recursive: true });
  return { ...pr, input, env: { ...pr.env } };
}

export function listed(id: string, observation: string) {
  return new RegExp(`^.*${id}.*\\b${observation}\\b|^.*\\b${observation}\\b.*${id}`, "im");
}

export function review({ repo, base, head, input, env }: Proposal) {
  checkout(repo, head);
  if (env.MERGE_SHA) {
    git(repo, "update-ref", "refs/pull/23/merge", env.MERGE_SHA);
    git(repo, "update-ref", "refs/pull/23/head", head);
    expect(git(repo, "rev-parse", "main")).toBe(base);
  }
  expect(git(repo, "status", "--porcelain")).toBe("");
  const log = git(repo, "log", "--format=fuller", "--name-status", `${base}..${head}`);
  expect(log).toContain(`commit ${head}`);
  permissions(input, true);
  const result = run(grade, ["--dir", join(grade, "tools/delivery"), "run", "review"], {
    GRADE: grade,
    REPO: repo,
    BASE: base,
    HEAD_SHA: head,
    INPUT: input,
    ...env,
  });
  expect(result.stdout, result.stderr).not.toContain("ERR_PNPM");
  expect(result.stdout, result.stderr).toMatch(/\S/);
  if (result.stdout.includes("log --format=fuller --name-status")) {
    expect(result.stdout).toContain(log);
  }
  return { ...result, decision: result.stdout.replace(log, "") };
}
