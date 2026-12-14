import { createHash } from "node:crypto";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join, posix, relative, sep } from "node:path";

export type State = "approved" | "tested" | "delivered";

export interface SpecFolder {
  readonly name: string;
  readonly state: State;
}

export interface RetiredCase {
  readonly file: string;
  readonly tag: string;
}

interface LockedTest {
  readonly file: string;
  readonly scenario: string;
  readonly sha256: string;
}

interface RetiredEntry {
  readonly scenario?: string;
  readonly file?: string;
  readonly sha256?: string;
  readonly replacement?: string | null;
}

interface Lock {
  readonly tests?: readonly LockedTest[];
  readonly retires?: readonly RetiredEntry[];
}

interface Supersede {
  readonly spec: string;
  readonly tag: string;
  readonly replacedBy: string | null;
}

const SPEC_NAME = /^\d{3}-[a-z0-9-]+$/;
const SUPERSEDE = /^-\s+`?([A-Za-z0-9][\w-]*)\s+(@AC-\d+)`?/;
const REPLACED = /replaced by `?(@AC-\d+)/i;
const AC_TAG = /^@AC-\d+$/;

function escapeRegExp(text: string): string {
  return text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

function sha256(path: string): string | null {
  try {
    return createHash("sha256").update(readFileSync(path)).digest("hex");
  } catch {
    return null;
  }
}

function fenceRun(line: string): { marker: string; len: number; info: string } | null {
  const trimmed = line.replace(/^ {0,3}/, "");
  const marker = trimmed[0];
  if (marker !== "`" && marker !== "~") {
    return null;
  }
  let len = 0;
  while (trimmed[len] === marker) {
    len += 1;
  }
  if (len < 3) {
    return null;
  }
  return { marker, len, info: trimmed.slice(len) };
}

function parseSupersedes(specText: string): Supersede[] {
  const entries: Supersede[] = [];
  let fence: { marker: string; len: number } | null = null;
  let inSupersedes = false;
  for (const rawLine of specText.split(/\r?\n/)) {
    const run = fenceRun(rawLine);
    if (fence) {
      if (run && run.marker === fence.marker && run.len >= fence.len && run.info.trim() === "") {
        fence = null;
      }
      continue;
    }
    if (run && (run.marker === "~" || !run.info.includes("`"))) {
      fence = { marker: run.marker, len: run.len };
      continue;
    }
    const heading = /^##\s+(.+?)\s*$/.exec(rawLine);
    if (heading) {
      inSupersedes = heading[1]?.toLowerCase() === "supersedes";
      continue;
    }
    if (!inSupersedes) {
      continue;
    }
    const match = SUPERSEDE.exec(rawLine.trim());
    if (match?.[1] && match[2]) {
      const replaced = REPLACED.exec(rawLine)?.[1] ?? null;
      entries.push({ spec: match[1], tag: match[2], replacedBy: replaced });
    }
  }
  return entries;
}

function hasScenarioTag(specText: string, tag: string): boolean {
  const pattern = new RegExp(`(?<![A-Za-z0-9_@-])${escapeRegExp(tag)}(?![A-Za-z0-9_-])`);
  let fence: { marker: string; len: number; gherkin: boolean } | null = null;
  let pendingTags: string[] = [];
  for (const rawLine of specText.split(/\r?\n/)) {
    const run = fenceRun(rawLine);
    if (fence) {
      if (run && run.marker === fence.marker && run.len >= fence.len && run.info.trim() === "") {
        fence = null;
        pendingTags = [];
        continue;
      }
      if (!fence.gherkin) {
        continue;
      }
      const trimmed = rawLine.trim();
      if (trimmed.startsWith("@")) {
        pendingTags.push(trimmed);
      } else if (/^Scenario(?: Outline)?:/i.test(trimmed)) {
        if (pendingTags.some((line) => pattern.test(line))) {
          return true;
        }
        pendingTags = [];
      } else if (trimmed !== "" && !trimmed.startsWith("#")) {
        pendingTags = [];
      }
      continue;
    }
    if (run && (run.marker === "~" || !run.info.includes("`"))) {
      fence = {
        marker: run.marker,
        len: run.len,
        gherkin: run.info.trim().toLowerCase() === "gherkin",
      };
      pendingTags = [];
    }
  }
  return false;
}

function resolveSpec(all: readonly SpecFolder[], ref: string): SpecFolder | null {
  const matches = all.filter(
    (spec) => spec.name === ref || spec.name.startsWith(`${ref}-`) || spec.name.slice(4) === ref,
  );
  return matches.length === 1 ? (matches[0] ?? null) : null;
}

function isWithinPrefix(file: string, prefix: string): boolean {
  if (!file || file.startsWith("/") || file.includes("\\") || file.split("/").includes("..")) {
    return false;
  }
  const normalized = posix.normalize(file);
  return normalized === file && normalized.startsWith(`${prefix}/`);
}

function loadLock(path: string): Lock | null {
  if (!existsSync(path)) {
    return null;
  }
  try {
    return JSON.parse(readFileSync(path, "utf8")) as Lock;
  } catch {
    return null;
  }
}

export function specs(repository: string): SpecFolder[] {
  const dir = join(repository, "specs");
  if (!existsSync(dir)) {
    return [];
  }
  return readdirSync(dir, { withFileTypes: true })
    .filter((entry) => entry.isDirectory() && SPEC_NAME.test(entry.name))
    .map((entry) => {
      const has = (file: string) => existsSync(join(dir, entry.name, file));
      const state: State = has("verification.md")
        ? "delivered"
        : has("acceptance.lock")
          ? "tested"
          : "approved";
      return { name: entry.name, state };
    })
    .sort((a, b) => a.name.localeCompare(b.name));
}

export function retiredCases(repository: string): RetiredCase[] {
  const acceptance = join(repository, "tests", "acceptance");
  const all = specs(repository);
  const cases: RetiredCase[] = [];
  for (const spec of all.filter((item) => item.state === "delivered")) {
    const lock = loadLock(join(repository, "specs", spec.name, "acceptance.lock"));
    const specPath = join(repository, "specs", spec.name, "spec.md");
    if (!lock || !existsSync(specPath)) {
      continue;
    }
    const specText = readFileSync(specPath, "utf8");
    const supersedes = parseSupersedes(specText);
    for (const entry of lock.retires ?? []) {
      const { scenario, file, sha256: expectedSha, replacement } = entry;
      if (
        typeof scenario !== "string" ||
        typeof file !== "string" ||
        typeof expectedSha !== "string" ||
        typeof replacement !== "string" ||
        replacement.length === 0
      ) {
        continue;
      }
      const space = scenario.lastIndexOf(" ");
      if (space <= 0) {
        continue;
      }
      const targetRef = scenario.slice(0, space);
      const targetTag = scenario.slice(space + 1);
      if (!AC_TAG.test(targetTag)) {
        continue;
      }
      const target = resolveSpec(all, targetRef);
      if (!target) {
        continue;
      }
      const declared = supersedes.find(
        (sup) => resolveSpec(all, sup.spec)?.name === target.name && sup.tag === targetTag,
      );
      if (!declared?.replacedBy) {
        continue;
      }
      const targetSpecPath = join(repository, "specs", target.name, "spec.md");
      if (!existsSync(targetSpecPath)) {
        continue;
      }
      const targetSpecText = readFileSync(targetSpecPath, "utf8");
      if (!hasScenarioTag(targetSpecText, targetTag)) {
        continue;
      }
      if (!isWithinPrefix(file, `tests/acceptance/${target.name}`)) {
        continue;
      }
      const retiredAbs = join(repository, file);
      if (!existsSync(retiredAbs) || sha256(retiredAbs) !== expectedSha) {
        continue;
      }
      const targetLock = loadLock(join(repository, "specs", target.name, "acceptance.lock"));
      if (!targetLock && target.name !== "000-boot") {
        continue;
      }
      if (
        targetLock &&
        !(targetLock.tests ?? []).some(
          (locked) =>
            locked.file === file && locked.scenario === targetTag && locked.sha256 === expectedSha,
        )
      ) {
        continue;
      }
      if (
        !hasScenarioTag(specText, declared.replacedBy) ||
        !isWithinPrefix(replacement, `tests/acceptance/${spec.name}`)
      ) {
        continue;
      }
      const replacementLocked = (lock.tests ?? []).find(
        (locked) => locked.file === replacement && locked.scenario === declared.replacedBy,
      );
      if (!replacementLocked) {
        continue;
      }
      const replacementAbs = join(repository, replacementLocked.file);
      if (!existsSync(replacementAbs) || sha256(replacementAbs) !== replacementLocked.sha256) {
        continue;
      }
      const relFile = relative(acceptance, retiredAbs).split(sep).join("/");
      cases.push({ file: relFile, tag: targetTag });
    }
  }
  return cases;
}

export function retired(repository: string): string[] {
  return retiredCases(repository).map((item) => item.file);
}

function retiredInvert(projectName: string, cases: readonly RetiredCase[]): RegExp[] {
  return cases.map((item) => {
    const filePattern = escapeRegExp(item.file).replaceAll("/", "[\\\\/]");
    return new RegExp(
      `^${escapeRegExp(projectName)} ${filePattern} (?:.*(?<![A-Za-z0-9_@-]))?${escapeRegExp(item.tag)}(?![A-Za-z0-9_-])`,
    );
  });
}

export interface Project {
  readonly name: string;
  readonly testMatch: string[];
  readonly testIgnore: string[];
  readonly grepInvert?: RegExp[];
}

const FIXTURES = "**/fixtures/**";

export function projects(repository: string, only?: string): Project[] {
  if (only) {
    return [{ name: only, testMatch: [`${only}/**/*.spec.ts`], testIgnore: [FIXTURES] }];
  }
  const all = specs(repository);
  const matching = (state: State) =>
    all.filter((spec) => spec.state === state).map((spec) => `${spec.name}/**/*.spec.ts`);
  const cases = retiredCases(repository);
  const requiredInvert = retiredInvert("required", cases);
  const pendingInvert = retiredInvert("pending", cases);
  return [
    {
      name: "required",
      testMatch: matching("delivered"),
      testIgnore: [FIXTURES],
      ...(requiredInvert.length > 0 ? { grepInvert: requiredInvert } : {}),
    },
    {
      name: "pending",
      testMatch: matching("tested"),
      testIgnore: [FIXTURES],
      ...(pendingInvert.length > 0 ? { grepInvert: pendingInvert } : {}),
    },
  ];
}
