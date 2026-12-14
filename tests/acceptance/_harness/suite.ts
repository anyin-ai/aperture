import { createHash } from "node:crypto";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join, posix, relative, sep } from "node:path";
import ts from "typescript";

export type State = "approved" | "tested" | "delivered";

export interface SpecFolder {
  readonly name: string;
  readonly state: State;
}

export interface RetiredCase {
  readonly file: string;
  readonly tag: string;
  readonly titlePathChunks: readonly (readonly string[])[];
  readonly siblingPatterns: readonly string[];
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

interface CandidateRetirement {
  readonly targetSpec: string;
  readonly targetTag: string;
  readonly replacementSpec: string;
  readonly replacementTag: string;
  readonly relFile: string;
  readonly retiredAbs: string;
}

const SPEC_NAME = /^\d{3}-[a-z0-9-]+$/;
const SUPERSEDE = /^-\s+`?([A-Za-z0-9][\w-]*)\s+(@AC-\d+)`?/;
const REPLACED = /replaced by `?(@AC-\d+)/i;
const AC_TAG = /^@AC-\d+$/;
const TEST_MODIFIERS = new Set(["only", "skip", "fixme", "fail"]);
const DESCRIBE_MODIFIERS = new Set(["only", "skip", "fixme", "serial", "parallel"]);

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

function unwrapParens(expr: ts.Expression): ts.Expression {
  let current = expr;
  while (ts.isParenthesizedExpression(current)) {
    current = current.expression;
  }
  return current;
}

function isTestCallee(expr: ts.Expression): boolean {
  const target = unwrapParens(expr);
  if (ts.isIdentifier(target)) {
    return target.text === "test";
  }
  if (ts.isPropertyAccessExpression(target)) {
    const base = unwrapParens(target.expression);
    return ts.isIdentifier(base) && base.text === "test" && TEST_MODIFIERS.has(target.name.text);
  }
  return false;
}

function isDescribeCallee(expr: ts.Expression): boolean {
  const target = unwrapParens(expr);
  if (ts.isIdentifier(target)) {
    return target.text === "describe";
  }
  if (ts.isPropertyAccessExpression(target)) {
    const base = unwrapParens(target.expression);
    if (ts.isIdentifier(base) && base.text === "test" && target.name.text === "describe") {
      return true;
    }
    if (
      ts.isPropertyAccessExpression(base) &&
      ts.isIdentifier(unwrapParens(base.expression)) &&
      (unwrapParens(base.expression) as ts.Identifier).text === "test" &&
      base.name.text === "describe" &&
      DESCRIBE_MODIFIERS.has(target.name.text)
    ) {
      return true;
    }
  }
  return false;
}

function titleChunks(node: ts.Expression | undefined): string[] | null {
  if (!node) {
    return null;
  }
  const unwrapped = unwrapParens(node);
  if (ts.isStringLiteral(unwrapped) || ts.isNoSubstitutionTemplateLiteral(unwrapped)) {
    return [unwrapped.text];
  }
  if (ts.isTemplateExpression(unwrapped)) {
    return [unwrapped.head.text, ...unwrapped.templateSpans.map((span) => span.literal.text)];
  }
  return null;
}

interface FileTestCase {
  readonly titlePathChunks: readonly (readonly string[])[] | null;
  readonly ownTitleChunks: readonly string[] | null;
}

function extractFileTests(fileAbs: string): FileTestCase[] {
  let text: string;
  try {
    text = readFileSync(fileAbs, "utf8");
  } catch {
    return [];
  }
  const source = ts.createSourceFile(fileAbs, text, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
  const results: FileTestCase[] = [];

  function visit(node: ts.Node, describeStack: readonly (readonly string[] | null)[]): void {
    if (ts.isCallExpression(node)) {
      if (isDescribeCallee(node.expression)) {
        if (node.arguments.length >= 2) {
          const chunks = titleChunks(node.arguments[0]);
          const nextStack =
            chunks === null
              ? [...describeStack, null]
              : chunks.some((chunk) => chunk.length > 0)
                ? [...describeStack, chunks]
                : describeStack;
          for (const arg of node.arguments.slice(1)) {
            visit(arg, nextStack);
          }
          return;
        }
      } else if (isTestCallee(node.expression)) {
        const ownTitleChunks = titleChunks(node.arguments[0]);
        if (ownTitleChunks === null || describeStack.some((entry) => entry === null)) {
          results.push({ titlePathChunks: null, ownTitleChunks });
        } else {
          results.push({
            titlePathChunks: [...(describeStack as readonly (readonly string[])[]), ownTitleChunks],
            ownTitleChunks,
          });
        }
      }
    }
    ts.forEachChild(node, (child) => visit(child, describeStack));
  }

  visit(source, []);
  return results;
}

function sampleTitlePath(titlePathChunks: readonly (readonly string[])[]): string {
  return titlePathChunks.map((chunks) => chunks.join("__sample__")).join(" ");
}

function extractSafeRetiredCases(fileAbs: string, relFile: string, tag: string): RetiredCase[] {
  const allTests = extractFileTests(fileAbs);
  const tagPattern = new RegExp(`(?<![A-Za-z0-9_@-])${escapeRegExp(tag)}(?![A-Za-z0-9_-])`);
  const matching: FileTestCase[] = [];
  const siblings: FileTestCase[] = [];
  for (const item of allTests) {
    if (item.ownTitleChunks?.some((chunk) => tagPattern.test(chunk))) {
      matching.push(item);
    } else {
      siblings.push(item);
    }
  }
  if (matching.length === 0) {
    return [];
  }
  const hasOpaqueSibling = siblings.some((sib) => sib.titlePathChunks === null);
  const siblingPatterns = siblings
    .filter(
      (sib): sib is FileTestCase & { titlePathChunks: readonly (readonly string[])[] } =>
        sib.titlePathChunks !== null,
    )
    .map((sib) => sib.titlePathChunks.map(chunksPattern).join(" "));

  const safe: RetiredCase[] = [];
  for (const item of matching) {
    if (item.titlePathChunks === null) {
      return [];
    }
    const hasWildcard = item.titlePathChunks.some((chunks) => chunks.length > 1);
    if (hasWildcard && hasOpaqueSibling) {
      return [];
    }
    const sample = sampleTitlePath(item.titlePathChunks);
    for (const sibPattern of siblingPatterns) {
      if (new RegExp(`^${sibPattern}(?: @\\S+)*$`).test(sample)) {
        return [];
      }
    }
    safe.push({
      file: relFile,
      tag,
      titlePathChunks: item.titlePathChunks,
      siblingPatterns,
    });
  }
  return safe;
}

function hasActiveTestForTag(fileAbs: string, tag: string): boolean {
  const tagPattern = new RegExp(`(?<![A-Za-z0-9_@-])${escapeRegExp(tag)}(?![A-Za-z0-9_-])`);
  return extractFileTests(fileAbs).some(
    (item) => item.ownTitleChunks?.some((chunk) => tagPattern.test(chunk)) ?? false,
  );
}

function resolvesToActiveReplacement(
  startKey: string,
  graph: ReadonlyMap<string, readonly CandidateRetirement[]>,
): boolean {
  const startEdges = graph.get(startKey);
  if (!startEdges || startEdges.length === 0) {
    return false;
  }
  const stack: { key: string; visited: ReadonlySet<string> }[] = startEdges.map((edge) => ({
    key: `${edge.replacementSpec} ${edge.replacementTag}`,
    visited: new Set([startKey, `${edge.replacementSpec} ${edge.replacementTag}`]),
  }));
  while (stack.length > 0) {
    const current = stack.pop();
    if (!current) {
      continue;
    }
    const nextEdges = graph.get(current.key);
    if (!nextEdges || nextEdges.length === 0) {
      continue;
    }
    for (const edge of nextEdges) {
      const nextKey = `${edge.replacementSpec} ${edge.replacementTag}`;
      if (current.visited.has(nextKey)) {
        return false;
      }
      const nextVisited = new Set(current.visited);
      nextVisited.add(nextKey);
      stack.push({ key: nextKey, visited: nextVisited });
    }
  }
  return true;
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
  const candidates: CandidateRetirement[] = [];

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
      if (!target || target.name === spec.name || replacement === file) {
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
      if (!hasActiveTestForTag(replacementAbs, declared.replacedBy)) {
        continue;
      }
      const relFile = relative(acceptance, retiredAbs).split(sep).join("/");
      candidates.push({
        targetSpec: target.name,
        targetTag,
        replacementSpec: spec.name,
        replacementTag: declared.replacedBy,
        relFile,
        retiredAbs,
      });
    }
  }

  const graph = new Map<string, CandidateRetirement[]>();
  for (const candidate of candidates) {
    const key = `${candidate.targetSpec} ${candidate.targetTag}`;
    const list = graph.get(key) ?? [];
    list.push(candidate);
    graph.set(key, list);
  }

  const cases: RetiredCase[] = [];
  for (const candidate of candidates) {
    const key = `${candidate.targetSpec} ${candidate.targetTag}`;
    if (!resolvesToActiveReplacement(key, graph)) {
      continue;
    }
    cases.push(
      ...extractSafeRetiredCases(candidate.retiredAbs, candidate.relFile, candidate.targetTag),
    );
  }
  return cases;
}

export function retired(repository: string): string[] {
  return [...new Set(retiredCases(repository).map((item) => item.file))];
}

function chunksPattern(chunks: readonly string[]): string {
  return chunks.map(escapeRegExp).join(".*?");
}

function retiredInvert(projectName: string, cases: readonly RetiredCase[]): RegExp[] {
  return cases.map((item) => {
    const filePattern = escapeRegExp(item.file).replaceAll("/", "[\\\\/]");
    const tagNumber = item.tag.replace(/^@AC-/, "");
    const otherAcGuard = `(?!.*(?<![A-Za-z0-9_@-])@AC-(?!${escapeRegExp(tagNumber)}(?![0-9]))\\d+(?![A-Za-z0-9_-]))`;
    const siblingGuards = item.siblingPatterns.map((pat) => `(?!${pat}(?: @\\S+)*$)`).join("");
    const casePattern = item.titlePathChunks.map(chunksPattern).join(" ");
    return new RegExp(
      `^${escapeRegExp(projectName)} ${filePattern} ${siblingGuards}${otherAcGuard}${casePattern}(?: @\\S+)*$`,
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
