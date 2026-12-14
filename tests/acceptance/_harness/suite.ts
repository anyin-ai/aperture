import { createHash } from "node:crypto";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join, posix, relative, sep } from "node:path";
import ts from "typescript";

export type State = "approved" | "tested" | "delivered";

export interface SpecFolder {
  readonly name: string;
  readonly state: State;
}

export interface TerminalReplacement {
  readonly spec: string;
  readonly tag: string;
  readonly file: string;
}

export interface RetiredCase {
  readonly file: string;
  readonly tag: string;
  readonly titlePathChunks: readonly (readonly string[])[];
  readonly siblingPatterns: readonly string[];
  readonly terminalReplacement?: TerminalReplacement;
}

interface LockedTest {
  readonly file: string;
  readonly scenario: string;
  readonly sha256: string;
}

interface RetiredEntry {
  readonly scenario: string;
  readonly file: string;
  readonly sha256: string;
  readonly replacement?: string | null;
}

interface Lock {
  readonly tests: readonly LockedTest[];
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
  readonly targetFile: string;
  readonly replacementSpec: string;
  readonly replacementTag: string;
  readonly replacementFile: string;
  readonly relFile: string;
  readonly retiredAbs: string;
}

const SPEC_NAME = /^\d{3}-[a-z0-9-]+$/;
const SUPERSEDE = /^`?([A-Za-z0-9][\w-]*)\s+(@AC-\d+)`?(?![\p{L}\p{M}\p{N}_-])/u;
const REPLACED = /\breplaced by\s+`?(@AC-\d+)`?(?![\p{L}\p{M}\p{N}_-])/iu;
const AC_TAG = /^@AC-\d+$/;
const TEST_MODIFIERS = new Set(["only", "skip", "fixme", "fail"]);
const DESCRIBE_MODIFIERS = new Set(["only", "skip", "fixme", "serial", "parallel"]);

function escapeRegExp(text: string): string {
  return text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

function readText(path: string): string | null {
  try {
    return readFileSync(path, "utf8");
  } catch {
    return null;
  }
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

function atxH2Title(line: string): string | null {
  const match = /^ {0,3}##(?:[ \t]+(.*)|[ \t]*)$/.exec(line);
  if (!match) {
    return null;
  }
  let title = (match[1] ?? "").trim();
  title = title.replace(/(?:^|[ \t]+)#+[ \t]*$/, "").trim();
  return title;
}

function fenceLanguage(info: string): string {
  const trimmed = info.trim();
  if (!trimmed) {
    return "";
  }
  return (trimmed.split(/\s+/)[0] ?? "").toLowerCase();
}

function stripBlockquotePrefix(line: string): { depth: number; line: string } {
  let current = line;
  let depth = 0;
  while (true) {
    const next = current.replace(/^ {0,3}> ?/, "");
    if (next === current) {
      return { depth, line: current };
    }
    current = next;
    depth += 1;
  }
}

function stripInlineComments(
  text: string,
  inComment: boolean,
): { text: string; inComment: boolean } {
  let out = "";
  let cursor = 0;
  let active = inComment;
  while (cursor < text.length) {
    if (active) {
      const end = text.indexOf("-->", cursor);
      if (end === -1) {
        return { text: out, inComment: true };
      }
      cursor = end + 3;
      active = false;
    } else {
      const start = text.indexOf("<!--", cursor);
      if (start === -1) {
        out += text.slice(cursor);
        return { text: out, inComment: false };
      }
      out += text.slice(cursor, start);
      cursor = start + 4;
      active = true;
    }
  }
  return { text: out, inComment: active };
}

function parseSupersedes(specText: string): Supersede[] {
  const entries: Supersede[] = [];
  const lines = specText.split(/\r?\n/);
  let fence: { marker: string; len: number } | null = null;
  let inHtmlComment = false;
  let inItemComment = false;
  let inSupersedes = false;
  let paragraphLines: string[] = [];
  let activeItem: string | null = null;

  const flushItem = () => {
    inItemComment = false;
    if (activeItem === null) {
      return;
    }
    const text = activeItem.trim();
    activeItem = null;
    const match = SUPERSEDE.exec(text);
    if (match?.[1] && match[2]) {
      const replaced = REPLACED.exec(text)?.[1] ?? null;
      entries.push({ spec: match[1], tag: match[2], replacedBy: replaced });
    }
  };

  for (const rawLine of lines) {
    if (inHtmlComment) {
      if (rawLine.includes("-->")) {
        inHtmlComment = false;
      }
      continue;
    }
    if (inItemComment) {
      if (rawLine.trim() === "") {
        flushItem();
        paragraphLines = [];
        continue;
      }
      const stripped = stripInlineComments(rawLine, true);
      inItemComment = stripped.inComment;
      if (activeItem !== null && stripped.text.trim() !== "") {
        activeItem = `${activeItem} ${stripped.text.trim()}`;
      }
      continue;
    }
    const run = fenceRun(rawLine);
    if (fence) {
      if (run && run.marker === fence.marker && run.len >= fence.len && run.info.trim() === "") {
        fence = null;
      }
      continue;
    }
    if (/^ {0,3}<!--/.test(rawLine)) {
      flushItem();
      paragraphLines = [];
      if (!rawLine.includes("-->")) {
        inHtmlComment = true;
      }
      continue;
    }
    if (run && (run.marker === "~" || !run.info.includes("`"))) {
      flushItem();
      paragraphLines = [];
      fence = { marker: run.marker, len: run.len };
      continue;
    }
    if (paragraphLines.length > 0 && /^ {0,3}-+[ \t]*$/.test(rawLine)) {
      flushItem();
      const setextTitle = paragraphLines.join(" ").trim();
      paragraphLines = [];
      inSupersedes = setextTitle.toLowerCase() === "supersedes";
      continue;
    }
    if (/^ {0,3}>/.test(rawLine)) {
      flushItem();
      paragraphLines = [];
      continue;
    }
    const h2 = atxH2Title(rawLine);
    if (h2 !== null) {
      flushItem();
      paragraphLines = [];
      inSupersedes = h2.toLowerCase() === "supersedes";
      continue;
    }
    if (/^ {0,3}#(?:[ \t]|$)/.test(rawLine) || /^ {0,3}#{3,}(?:[ \t]|$)/.test(rawLine)) {
      flushItem();
      paragraphLines = [];
      continue;
    }
    const isIndentedCode = /^(?: {4}|\t)/.test(rawLine);
    if (rawLine.trim() === "") {
      flushItem();
      paragraphLines = [];
      continue;
    }
    if (isIndentedCode && activeItem === null && paragraphLines.length === 0) {
      continue;
    }
    const listMatch = /^ {0,3}[-*+][ \t]+(.*)$/.exec(rawLine);
    if (listMatch) {
      flushItem();
      paragraphLines = [];
      if (inSupersedes) {
        const stripped = stripInlineComments(listMatch[1] ?? "", false);
        activeItem = stripped.text;
        inItemComment = stripped.inComment;
      }
      continue;
    }
    if (inSupersedes && activeItem !== null) {
      const stripped = stripInlineComments(rawLine.trim(), inItemComment);
      inItemComment = stripped.inComment;
      if (stripped.text.trim() !== "") {
        activeItem = `${activeItem} ${stripped.text.trim()}`;
      }
      continue;
    }
    paragraphLines.push(rawLine.trim());
  }
  flushItem();
  return entries;
}

function hasScenarioTag(specText: string, tag: string): boolean {
  const pattern = new RegExp(`(?<![A-Za-z0-9_@-])${escapeRegExp(tag)}(?![A-Za-z0-9_-])`);
  let fence: { marker: string; len: number; gherkin: boolean; quoteDepth: number } | null = null;
  let inHtmlComment = false;
  let pendingTags: string[] = [];
  for (const rawLine of specText.split(/\r?\n/)) {
    const { depth, line } = stripBlockquotePrefix(rawLine);
    if (fence && depth < fence.quoteDepth) {
      fence = null;
      pendingTags = [];
    }
    if (inHtmlComment) {
      if (line.includes("-->")) {
        inHtmlComment = false;
      }
      continue;
    }
    const run = fenceRun(line);
    if (fence) {
      if (run && run.marker === fence.marker && run.len >= fence.len && run.info.trim() === "") {
        fence = null;
        pendingTags = [];
        continue;
      }
      if (!fence.gherkin) {
        continue;
      }
      const trimmed = line.trim();
      if (trimmed.startsWith("@")) {
        pendingTags.push(trimmed);
      } else if (/^Scenario(?: Outline)?:/i.test(trimmed)) {
        if (pendingTags.some((tagLine) => pattern.test(tagLine))) {
          return true;
        }
        pendingTags = [];
      } else if (trimmed !== "" && !trimmed.startsWith("#")) {
        pendingTags = [];
      }
      continue;
    }
    if (/^ {0,3}<!--/.test(line)) {
      if (!line.includes("-->")) {
        inHtmlComment = true;
      }
      continue;
    }
    if (run && (run.marker === "~" || !run.info.includes("`"))) {
      fence = {
        marker: run.marker,
        len: run.len,
        gherkin: fenceLanguage(run.info) === "gherkin",
        quoteDepth: depth,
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

function isDiscoverableSpecFile(file: string, specName: string): boolean {
  const prefix = `tests/acceptance/${specName}`;
  if (!isWithinPrefix(file, prefix) || !file.endsWith(".spec.ts")) {
    return false;
  }
  const relativeSegments = file.slice(prefix.length + 1).split("/");
  return !relativeSegments
    .slice(0, -1)
    .some((segment) => segment === "fixtures" || segment === "node_modules");
}

function isPlainObject(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function isLockedTest(value: unknown): value is LockedTest {
  return (
    isPlainObject(value) &&
    typeof value["file"] === "string" &&
    typeof value["scenario"] === "string" &&
    typeof value["sha256"] === "string"
  );
}

function isRetiredEntry(value: unknown): value is RetiredEntry {
  if (
    !isPlainObject(value) ||
    typeof value["scenario"] !== "string" ||
    typeof value["file"] !== "string" ||
    typeof value["sha256"] !== "string"
  ) {
    return false;
  }
  const replacement = value["replacement"];
  return replacement === undefined || replacement === null || typeof replacement === "string";
}

function loadLock(path: string): Lock | null {
  if (!existsSync(path)) {
    return null;
  }
  try {
    const raw: unknown = JSON.parse(readFileSync(path, "utf8"));
    if (!isPlainObject(raw)) {
      return null;
    }
    const testsRaw = raw["tests"];
    if (!Array.isArray(testsRaw) || !testsRaw.every(isLockedTest)) {
      return null;
    }
    const retiresRaw = raw["retires"];
    if (retiresRaw !== undefined) {
      if (!Array.isArray(retiresRaw) || !retiresRaw.every(isRetiredEntry)) {
        return null;
      }
      return { tests: testsRaw, retires: retiresRaw };
    }
    return { tests: testsRaw };
  } catch {
    return null;
  }
}

function unwrapExpr(expr: ts.Expression): ts.Expression {
  let current = expr;
  while (
    ts.isParenthesizedExpression(current) ||
    ts.isAsExpression(current) ||
    ts.isSatisfiesExpression(current) ||
    ts.isTypeAssertionExpression(current) ||
    ts.isNonNullExpression(current)
  ) {
    current = current.expression;
  }
  return current;
}

type TestRegistrationStatus = "active" | "skip" | "fixme";

function modifierStatus(modifier: string): TestRegistrationStatus {
  if (modifier === "skip") {
    return "skip";
  }
  if (modifier === "fixme") {
    return "fixme";
  }
  return "active";
}

function combineStatus(
  parent: TestRegistrationStatus,
  own: TestRegistrationStatus,
): TestRegistrationStatus {
  return parent === "active" ? own : parent;
}

function testCalleeStatus(expr: ts.Expression): TestRegistrationStatus | null {
  const target = unwrapExpr(expr);
  if (ts.isIdentifier(target)) {
    return target.text === "test" ? "active" : null;
  }
  if (ts.isPropertyAccessExpression(target)) {
    const base = unwrapExpr(target.expression);
    if (ts.isIdentifier(base) && base.text === "test" && TEST_MODIFIERS.has(target.name.text)) {
      return modifierStatus(target.name.text);
    }
  }
  return null;
}

function describeCalleeStatus(expr: ts.Expression): TestRegistrationStatus | null {
  const target = unwrapExpr(expr);
  if (ts.isIdentifier(target)) {
    return target.text === "describe" ? "active" : null;
  }
  if (ts.isPropertyAccessExpression(target)) {
    const base = unwrapExpr(target.expression);
    if (ts.isIdentifier(base) && base.text === "test" && target.name.text === "describe") {
      return "active";
    }
    if (
      ts.isIdentifier(base) &&
      base.text === "describe" &&
      DESCRIBE_MODIFIERS.has(target.name.text)
    ) {
      return modifierStatus(target.name.text);
    }
    if (ts.isPropertyAccessExpression(base)) {
      const root = unwrapExpr(base.expression);
      if (
        ts.isIdentifier(root) &&
        root.text === "test" &&
        base.name.text === "describe" &&
        DESCRIBE_MODIFIERS.has(target.name.text)
      ) {
        return modifierStatus(target.name.text);
      }
    }
  }
  return null;
}

function evalStaticBool(
  expr: ts.Expression,
  scope: ReadonlyMap<string, string | null>,
): boolean | null {
  const unwrapped = unwrapExpr(expr);
  if (unwrapped.kind === ts.SyntaxKind.TrueKeyword) {
    return true;
  }
  if (
    unwrapped.kind === ts.SyntaxKind.FalseKeyword ||
    unwrapped.kind === ts.SyntaxKind.NullKeyword
  ) {
    return false;
  }
  if (
    ts.isPrefixUnaryExpression(unwrapped) &&
    unwrapped.operator === ts.SyntaxKind.ExclamationToken
  ) {
    const inner = evalStaticBool(unwrapped.operand, scope);
    return inner === null ? null : !inner;
  }
  const str = evalStaticString(unwrapped, scope);
  return str === null ? null : str.length > 0;
}

function evalStaticString(
  expr: ts.Expression,
  scope: ReadonlyMap<string, string | null>,
): string | null {
  const unwrapped = unwrapExpr(expr);
  if (ts.isStringLiteral(unwrapped) || ts.isNoSubstitutionTemplateLiteral(unwrapped)) {
    return unwrapped.text;
  }
  if (ts.isIdentifier(unwrapped)) {
    const value = scope.get(unwrapped.text);
    return typeof value === "string" ? value : null;
  }
  if (ts.isTemplateExpression(unwrapped)) {
    let out = unwrapped.head.text;
    for (const span of unwrapped.templateSpans) {
      const part = evalStaticString(span.expression, scope);
      if (part === null) {
        return null;
      }
      out += part + span.literal.text;
    }
    return out;
  }
  if (
    ts.isBinaryExpression(unwrapped) &&
    unwrapped.operatorToken.kind === ts.SyntaxKind.PlusToken
  ) {
    const left = evalStaticString(unwrapped.left, scope);
    if (left === null) {
      return null;
    }
    const right = evalStaticString(unwrapped.right, scope);
    if (right === null) {
      return null;
    }
    return left + right;
  }
  if (ts.isConditionalExpression(unwrapped)) {
    const cond = evalStaticBool(unwrapped.condition, scope);
    if (cond === null) {
      return null;
    }
    return evalStaticString(cond ? unwrapped.whenTrue : unwrapped.whenFalse, scope);
  }
  return null;
}

function collectConcatChunks(
  node: ts.Expression,
  scope: ReadonlyMap<string, string | null>,
): string[] {
  return titleChunks(node, scope) ?? ["", ""];
}

function titleChunks(
  node: ts.Expression | undefined,
  scope: ReadonlyMap<string, string | null>,
): string[] | null {
  if (!node) {
    return null;
  }
  const resolved = evalStaticString(node, scope);
  if (resolved !== null) {
    return [resolved];
  }
  const unwrapped = unwrapExpr(node);
  if (ts.isTemplateExpression(unwrapped)) {
    const chunks = [unwrapped.head.text];
    for (const span of unwrapped.templateSpans) {
      const part = evalStaticString(span.expression, scope);
      if (part !== null) {
        chunks[chunks.length - 1] += part + span.literal.text;
      } else {
        chunks.push(span.literal.text);
      }
    }
    return chunks;
  }
  if (
    ts.isBinaryExpression(unwrapped) &&
    unwrapped.operatorToken.kind === ts.SyntaxKind.PlusToken
  ) {
    const left = collectConcatChunks(unwrapped.left, scope);
    const right = collectConcatChunks(unwrapped.right, scope);
    const combined = [
      ...left.slice(0, -1),
      (left[left.length - 1] ?? "") + (right[0] ?? ""),
      ...right.slice(1),
    ];
    return combined.some((chunk) => chunk.length > 0) ? combined : null;
  }
  return null;
}

function bindPatternShadow(name: ts.BindingName, scope: Map<string, string | null>): void {
  if (ts.isIdentifier(name)) {
    scope.set(name.text, null);
  } else if (ts.isObjectBindingPattern(name) || ts.isArrayBindingPattern(name)) {
    for (const elem of name.elements) {
      if (ts.isBindingElement(elem)) {
        bindPatternShadow(elem.name, scope);
      }
    }
  }
}

function recordDeclarationList(
  list: ts.VariableDeclarationList,
  scope: Map<string, string | null>,
): void {
  const isConst = (list.flags & ts.NodeFlags.Const) !== 0;
  for (const decl of list.declarations) {
    if (isConst && ts.isIdentifier(decl.name) && decl.initializer) {
      scope.set(decl.name.text, evalStaticString(decl.initializer, scope));
    } else {
      bindPatternShadow(decl.name, scope);
    }
  }
}

interface FileTestCase {
  readonly titlePathChunks: readonly (readonly string[])[] | null;
  readonly ownTitleChunks: readonly string[] | null;
  readonly status: TestRegistrationStatus;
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

  function visit(
    node: ts.Node,
    describeStack: readonly (readonly string[] | null)[],
    env: ReadonlyMap<string, string | null>,
    inheritedStatus: TestRegistrationStatus,
  ): void {
    if (ts.isCallExpression(node)) {
      const describeStatus = describeCalleeStatus(node.expression);
      if (describeStatus !== null) {
        const nextStatus = combineStatus(inheritedStatus, describeStatus);
        if (node.arguments.length >= 2) {
          const chunks = titleChunks(node.arguments[0], env);
          const nextStack =
            chunks === null
              ? [...describeStack, null]
              : chunks.some((chunk) => chunk.length > 0)
                ? [...describeStack, chunks]
                : describeStack;
          for (const arg of node.arguments.slice(1)) {
            visit(arg, nextStack, env, nextStatus);
          }
          return;
        }
        const onlyArg = node.arguments[0];
        if (onlyArg) {
          visit(onlyArg, describeStack, env, nextStatus);
          return;
        }
      } else {
        const testStatus = testCalleeStatus(node.expression);
        if (testStatus !== null) {
          const ownTitleChunks = titleChunks(node.arguments[0], env);
          const status = combineStatus(inheritedStatus, testStatus);
          if (ownTitleChunks === null || describeStack.some((entry) => entry === null)) {
            results.push({ titlePathChunks: null, ownTitleChunks, status });
          } else {
            results.push({
              titlePathChunks: [
                ...(describeStack as readonly (readonly string[])[]),
                ownTitleChunks,
              ],
              ownTitleChunks,
              status,
            });
          }
        }
      }
    }
    if (ts.isSourceFile(node) || ts.isBlock(node) || ts.isModuleBlock(node)) {
      const scope = new Map(env);
      for (const stmt of node.statements) {
        if (ts.isVariableStatement(stmt)) {
          recordDeclarationList(stmt.declarationList, scope);
        }
        visit(stmt, describeStack, scope, inheritedStatus);
      }
      return;
    }
    if (ts.isFunctionLike(node)) {
      const scope = new Map(env);
      for (const param of node.parameters) {
        bindPatternShadow(param.name, scope);
      }
      ts.forEachChild(node, (child) => visit(child, describeStack, scope, inheritedStatus));
      return;
    }
    if (ts.isForStatement(node)) {
      const scope = new Map(env);
      if (node.initializer && ts.isVariableDeclarationList(node.initializer)) {
        recordDeclarationList(node.initializer, scope);
      }
      ts.forEachChild(node, (child) => visit(child, describeStack, scope, inheritedStatus));
      return;
    }
    if (ts.isForOfStatement(node) || ts.isForInStatement(node)) {
      const scope = new Map(env);
      if (ts.isVariableDeclarationList(node.initializer)) {
        for (const decl of node.initializer.declarations) {
          bindPatternShadow(decl.name, scope);
        }
      }
      ts.forEachChild(node, (child) => visit(child, describeStack, scope, inheritedStatus));
      return;
    }
    if (ts.isCatchClause(node)) {
      const scope = new Map(env);
      if (node.variableDeclaration) {
        bindPatternShadow(node.variableDeclaration.name, scope);
      }
      ts.forEachChild(node, (child) => visit(child, describeStack, scope, inheritedStatus));
      return;
    }
    if (ts.isCaseClause(node) || ts.isDefaultClause(node)) {
      if (ts.isCaseClause(node)) {
        visit(node.expression, describeStack, env, inheritedStatus);
      }
      const scope = new Map(env);
      for (const stmt of node.statements) {
        if (ts.isVariableStatement(stmt)) {
          recordDeclarationList(stmt.declarationList, scope);
        }
        visit(stmt, describeStack, scope, inheritedStatus);
      }
      return;
    }
    ts.forEachChild(node, (child) => visit(child, describeStack, env, inheritedStatus));
  }

  visit(source, [], new Map(), "active");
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
    if (item.ownTitleChunks !== null && tagPattern.test(item.ownTitleChunks.join("x"))) {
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
    (item) =>
      item.status === "active" &&
      item.ownTitleChunks !== null &&
      tagPattern.test(item.ownTitleChunks.join("x")),
  );
}

function resolveRetiredScenarioKey(all: readonly SpecFolder[], scenario: string): string | null {
  const space = scenario.lastIndexOf(" ");
  if (space <= 0) {
    return null;
  }
  const targetRef = scenario.slice(0, space);
  const targetTag = scenario.slice(space + 1);
  if (!AC_TAG.test(targetTag)) {
    return null;
  }
  const target = resolveSpec(all, targetRef);
  return target ? `${target.name} ${targetTag}` : null;
}

function validateRetirementEntry(
  repository: string,
  acceptance: string,
  all: readonly SpecFolder[],
  spec: SpecFolder,
  lock: Lock,
  specText: string,
  supersedes: readonly Supersede[],
  entry: RetiredEntry,
): CandidateRetirement | null {
  const { scenario, file, sha256: expectedSha, replacement } = entry;
  if (
    typeof scenario !== "string" ||
    typeof file !== "string" ||
    typeof expectedSha !== "string" ||
    typeof replacement !== "string" ||
    replacement.length === 0
  ) {
    return null;
  }
  const space = scenario.lastIndexOf(" ");
  if (space <= 0) {
    return null;
  }
  const targetRef = scenario.slice(0, space);
  const targetTag = scenario.slice(space + 1);
  if (!AC_TAG.test(targetTag)) {
    return null;
  }
  const target = resolveSpec(all, targetRef);
  if (!target || target.name === spec.name || replacement === file) {
    return null;
  }
  const declared = supersedes.find(
    (sup) => resolveSpec(all, sup.spec)?.name === target.name && sup.tag === targetTag,
  );
  if (!declared?.replacedBy) {
    return null;
  }
  const targetSpecPath = join(repository, "specs", target.name, "spec.md");
  const targetSpecText = readText(targetSpecPath);
  if (targetSpecText === null) {
    return null;
  }
  if (!hasScenarioTag(targetSpecText, targetTag)) {
    return null;
  }
  if (!isWithinPrefix(file, `tests/acceptance/${target.name}`)) {
    return null;
  }
  const retiredAbs = join(repository, file);
  if (!existsSync(retiredAbs) || sha256(retiredAbs) !== expectedSha) {
    return null;
  }
  const targetLock = loadLock(join(repository, "specs", target.name, "acceptance.lock"));
  if (!targetLock && target.name !== "000-boot") {
    return null;
  }
  if (
    targetLock &&
    !(targetLock.tests ?? []).some(
      (locked) =>
        locked.file === file && locked.scenario === targetTag && locked.sha256 === expectedSha,
    )
  ) {
    return null;
  }
  if (
    !hasScenarioTag(specText, declared.replacedBy) ||
    !isDiscoverableSpecFile(replacement, spec.name)
  ) {
    return null;
  }
  const replacementLocked = (lock.tests ?? []).find(
    (locked) => locked.file === replacement && locked.scenario === declared.replacedBy,
  );
  if (!replacementLocked) {
    return null;
  }
  const replacementAbs = join(repository, replacementLocked.file);
  if (!existsSync(replacementAbs) || sha256(replacementAbs) !== replacementLocked.sha256) {
    return null;
  }
  if (!hasActiveTestForTag(replacementAbs, declared.replacedBy)) {
    return null;
  }
  const relFile = relative(acceptance, retiredAbs).split(sep).join("/");
  return {
    targetSpec: target.name,
    targetTag,
    targetFile: file,
    replacementSpec: spec.name,
    replacementTag: declared.replacedBy,
    replacementFile: replacementLocked.file,
    relFile,
    retiredAbs,
  };
}

function resolveTerminalReplacement(
  start: CandidateRetirement,
  graph: ReadonlyMap<string, readonly CandidateRetirement[]>,
  invalidContinuations: ReadonlySet<string>,
): TerminalReplacement | null {
  const startKey = `${start.targetSpec} ${start.targetTag}`;
  if (invalidContinuations.has(startKey)) {
    return null;
  }
  const startEdges = graph.get(startKey);
  if (!startEdges || startEdges.length !== 1) {
    return null;
  }
  const visited = new Set<string>([startKey]);
  let current: TerminalReplacement = {
    spec: start.replacementSpec,
    tag: start.replacementTag,
    file: start.replacementFile,
  };
  while (true) {
    const currentKey = `${current.spec} ${current.tag}`;
    if (visited.has(currentKey) || invalidContinuations.has(currentKey)) {
      return null;
    }
    visited.add(currentKey);
    const nextEdges = graph.get(currentKey);
    if (!nextEdges || nextEdges.length === 0) {
      return current;
    }
    if (nextEdges.length !== 1) {
      return null;
    }
    const next = nextEdges[0];
    if (!next || next.targetFile !== current.file) {
      return null;
    }
    current = {
      spec: next.replacementSpec,
      tag: next.replacementTag,
      file: next.replacementFile,
    };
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
  const candidates: CandidateRetirement[] = [];
  const invalidContinuations = new Set<string>();

  for (const spec of all.filter((item) => item.state === "delivered")) {
    const lock = loadLock(join(repository, "specs", spec.name, "acceptance.lock"));
    const specPath = join(repository, "specs", spec.name, "spec.md");
    const specText = readText(specPath);
    if (specText === null) {
      if (lock) {
        for (const entry of lock.retires ?? []) {
          const targetKey = resolveRetiredScenarioKey(all, entry.scenario);
          if (targetKey) {
            invalidContinuations.add(targetKey);
          }
        }
      }
      continue;
    }
    const supersedes = parseSupersedes(specText);
    const validTargetsForSpec = new Set<string>();

    if (lock) {
      for (const entry of lock.retires ?? []) {
        const targetKey = resolveRetiredScenarioKey(all, entry.scenario);
        const candidate = validateRetirementEntry(
          repository,
          acceptance,
          all,
          spec,
          lock,
          specText,
          supersedes,
          entry,
        );
        if (candidate) {
          candidates.push(candidate);
          validTargetsForSpec.add(`${candidate.targetSpec} ${candidate.targetTag}`);
        } else if (targetKey) {
          invalidContinuations.add(targetKey);
        }
      }
    }

    for (const sup of supersedes) {
      const target = resolveSpec(all, sup.spec);
      if (!target) {
        continue;
      }
      const key = `${target.name} ${sup.tag}`;
      if (!validTargetsForSpec.has(key)) {
        invalidContinuations.add(key);
      }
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
    const terminalReplacement = resolveTerminalReplacement(candidate, graph, invalidContinuations);
    if (!terminalReplacement) {
      continue;
    }
    cases.push(
      ...extractSafeRetiredCases(candidate.retiredAbs, candidate.relFile, candidate.targetTag).map(
        (item) => ({ ...item, terminalReplacement }),
      ),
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
    const describeChunks = item.titlePathChunks.slice(0, -1);
    const ownChunks = item.titlePathChunks[item.titlePathChunks.length - 1] ?? [];
    const describePrefix =
      describeChunks.length > 0 ? `${describeChunks.map(chunksPattern).join(" ")} ` : "";
    const ownPattern = chunksPattern(ownChunks);
    return new RegExp(
      `^${escapeRegExp(projectName)} ${filePattern} ${siblingGuards}${describePrefix}${otherAcGuard}${ownPattern}(?: @\\S+)*$`,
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
