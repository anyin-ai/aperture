import { createHash } from "node:crypto";
import {
  cpSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
  statSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, relative } from "node:path";
import { test } from "@playwright/test";
import { aperture, REPOSITORY, run, type Run } from "../_harness/index.ts";

const checkouts = new Set<string>();
let cleanupRegistered = false;

function cleanupCheckouts(): void {
  const dirs = [...checkouts];
  checkouts.clear();
  const errors: unknown[] = [];
  for (const dir of dirs) {
    try {
      rmSync(dir, { recursive: true, force: true });
    } catch (error) {
      errors.push(error);
    }
  }
  if (errors.length === 1) {
    throw errors[0];
  }
  if (errors.length > 1) {
    throw new AggregateError(errors, "failed to clean up fixture checkouts");
  }
}

if (process.env["TEST_WORKER_INDEX"] !== undefined && !cleanupRegistered) {
  cleanupRegistered = true;
  test.afterEach(cleanupCheckouts);
  process.once("exit", cleanupCheckouts);
}

const FIXTURES = join(import.meta.dirname, "fixtures");
const COMPUTED = "<computed>";

const COPIED = [
  "AGENTS.md",
  "docs/glossary.md",
  "quality/roles.yaml",
  "quality/review-rules.yaml",
  "quality/thresholds.yaml",
  "quality/dependencies.yaml",
  "tests/acceptance/_harness",
  "tests/acceptance/playwright.config.ts",
  "tests/acceptance/package.json",
];

export interface Commit {
  readonly sha: string;
  readonly short: string;
}

export interface Trailers {
  readonly [key: string]: string;
}

export class Checkout {
  readonly parent: string;
  readonly root: string;

  constructor(parent: string, root: string) {
    this.parent = parent;
    this.root = root;
  }

  path(file: string): string {
    return join(this.root, file);
  }

  read(file: string): string {
    return readFileSync(this.path(file), "utf8");
  }

  exists(file: string): boolean {
    return existsSync(this.path(file));
  }

  write(file: string, contents: string): void {
    mkdirSync(dirname(this.path(file)), { recursive: true });
    writeFileSync(this.path(file), contents);
  }

  git(...args: string[]): string {
    const result = run("git", ["-c", "commit.gpgsign=false", ...args], {
      cwd: this.root,
      env: {
        GIT_AUTHOR_NAME: "Fixture",
        GIT_AUTHOR_EMAIL: "fixture@localhost",
        GIT_COMMITTER_NAME: "Fixture",
        GIT_COMMITTER_EMAIL: "fixture@localhost",
      },
    });
    if (result.status !== 0) {
      throw new Error(`git ${args.join(" ")} failed: ${result.output}`);
    }
    return result.stdout.trim();
  }

  commit(subject: string, trailers: Trailers, changes: Readonly<Record<string, string>>): Commit {
    for (const [file, contents] of Object.entries(changes)) {
      this.write(file, contents);
    }
    const lines = Object.entries(trailers).map(([key, value]) => `${key}: ${value}`);
    const message = lines.length > 0 ? `${subject}\n\n${lines.join("\n")}` : subject;
    this.git("add", "--all");
    this.git("commit", "--quiet", "--no-verify", "-m", message);
    const sha = this.git("rev-parse", "HEAD");
    return { sha, short: sha.slice(0, 12) };
  }

  branch(name: string): void {
    this.git("checkout", "--quiet", "-b", name);
  }

  aperture(...args: string[]): Run {
    return aperture(args, { cwd: this.root });
  }
}

function sha256(path: string): string {
  return createHash("sha256").update(readFileSync(path)).digest("hex");
}

function files(dir: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    return statSync(path).isDirectory() ? files(path) : [path];
  });
}

interface LockTemplate {
  runner: string;
  harness: string | Record<string, string>;
  tests: { file: string; sha256: string }[];
  retires?: { file: string; sha256: string }[];
}

function fillLocks(root: string): void {
  const specs = join(root, "specs");
  const version = (
    JSON.parse(
      readFileSync(
        join(REPOSITORY, "tests/acceptance/node_modules/@playwright/test/package.json"),
        "utf8",
      ),
    ) as { version: string }
  ).version;
  const harness = Object.fromEntries(
    files(join(root, "tests/acceptance/_harness"))
      .map((path) => [relative(root, path), sha256(path)] as const)
      .sort(([a], [b]) => a.localeCompare(b)),
  );
  for (const spec of readdirSync(specs)) {
    const path = join(specs, spec, "acceptance.lock");
    if (!existsSync(path)) {
      continue;
    }
    const lock = JSON.parse(readFileSync(path, "utf8")) as LockTemplate;
    if (lock.runner === COMPUTED) {
      lock.runner = `@playwright/test ${version}`;
    }
    if (lock.harness === COMPUTED) {
      lock.harness = harness;
    }
    for (const entry of [...lock.tests, ...(lock.retires ?? [])]) {
      if (entry.sha256 === COMPUTED) {
        entry.sha256 = sha256(join(root, entry.file));
      }
    }
    writeFileSync(path, `${JSON.stringify(lock, null, 2)}\n`);
  }
}

export function checkout(fixtures: readonly string[]): Checkout {
  const parent = mkdtempSync(join(tmpdir(), "aperture-001-"));
  try {
    const root = join(parent, "aperture");
    mkdirSync(root);
    for (const file of COPIED) {
      cpSync(join(REPOSITORY, file), join(root, file), { recursive: true });
    }
    symlinkSync(
      join(REPOSITORY, "tests/acceptance/node_modules"),
      join(root, "tests/acceptance/node_modules"),
    );
    writeFileSync(join(root, "MODULE.bazel"), 'module(name = "fixture")\n');
    writeFileSync(
      join(root, ".gitignore"),
      "node_modules\nreports/\ntest-results/\nverification.json\n",
    );
    mkdirSync(join(root, "services/greeter/src/domain"), { recursive: true });
    writeFileSync(
      join(root, "services/greeter/src/domain/greeting.rs"),
      'pub fn greeting(name: &str) -> String {\n    format!("hello {name}")\n}\n',
    );
    mkdirSync(join(root, "apps/greeter"), { recursive: true });
    writeFileSync(join(root, "apps/greeter/README.md"), "# greeter\n");
    mkdirSync(join(root, "specs"), { recursive: true });
    for (const fixture of fixtures) {
      cpSync(join(FIXTURES, fixture), root, { recursive: true });
    }
    fillLocks(root);
    const created = new Checkout(parent, root);
    created.git("init", "--quiet", "--initial-branch=main");
    created.commit("chore: fixture checkout", {}, {});
    if (cleanupRegistered) {
      checkouts.add(parent);
    }
    return created;
  } catch (error) {
    rmSync(parent, { recursive: true, force: true });
    throw error;
  }
}

export function parsed(text: string): unknown {
  try {
    return JSON.parse(text) as unknown;
  } catch {
    return undefined;
  }
}

export function yamlList(text: string, key: string): string[] {
  const lines = text.split("\n");
  const start = lines.findIndex((line) => line.trim() === `${key}:`);
  if (start < 0) {
    return [];
  }
  const items: string[] = [];
  for (const line of lines.slice(start + 1)) {
    const item = /^\s+-\s+(.+)$/.exec(line);
    if (!item?.[1]) {
      break;
    }
    items.push(item[1].trim());
  }
  return items;
}

export function packetSections(agents: string): string[] {
  const lines = agents.split("\n");
  for (const [start, line] of lines.entries()) {
    if (!line.toLowerCase().includes("review packet")) {
      continue;
    }
    const sections: string[] = [];
    for (const next of lines.slice(start + 1)) {
      const item = /^\s*(\d+)\.\s+([^:]+):/.exec(next);
      if (item?.[2] && Number(item[1]) === sections.length + 1) {
        sections.push(item[2].trim());
      } else if (sections.length > 0 || next.trim() !== "") {
        break;
      }
    }
    if (sections.length > 0) {
      return sections;
    }
  }
  return [];
}

export const TRAILERS = {
  Session: "fixture-session",
  Agent: "Fixture",
  Model: "fixture-model",
};
