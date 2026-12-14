import { createRequire } from "node:module";
import path from "node:path";
import process from "node:process";

const requireFromTooling = createRequire(path.resolve(process.argv[1], "package.json"));
const ts = requireFromTooling("typescript");

const MODIFIERS = new Set(["only", "skip", "fixme", "fail"]);

function unwrapExpr(expr) {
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

function isTestCallee(expr) {
  const target = unwrapExpr(expr);
  if (ts.isIdentifier(target)) {
    return target.text === "test";
  }
  if (ts.isPropertyAccessExpression(target)) {
    const base = unwrapExpr(target.expression);
    return ts.isIdentifier(base) && base.text === "test" && MODIFIERS.has(target.name.text);
  }
  return false;
}

function isTestRegistration(node) {
  if (!ts.isCallExpression(node) || !isTestCallee(node.expression)) {
    return false;
  }
  if (node.arguments.length < 2 || node.arguments.length > 3) {
    return false;
  }
  if (node.arguments.length === 2) {
    const second = unwrapExpr(node.arguments[1]);
    if (
      ts.isStringLiteralLike(second) ||
      ts.isTemplateExpression(second) ||
      ts.isNumericLiteral(second) ||
      second.kind === ts.SyntaxKind.TrueKeyword ||
      second.kind === ts.SyntaxKind.FalseKeyword
    ) {
      return false;
    }
  }
  return true;
}

function evalStaticBool(expr, scope, sourceFile, sourceText) {
  const node = unwrapExpr(expr);
  if (node.kind === ts.SyntaxKind.TrueKeyword) {
    return { ok: true, value: true };
  }
  if (node.kind === ts.SyntaxKind.FalseKeyword || node.kind === ts.SyntaxKind.NullKeyword) {
    return { ok: true, value: false };
  }
  if (ts.isPrefixUnaryExpression(node) && node.operator === ts.SyntaxKind.ExclamationToken) {
    const inner = evalStaticBool(node.operand, scope, sourceFile, sourceText);
    return inner.ok ? { ok: true, value: !inner.value } : { ok: false };
  }
  const str = evalStaticString(node, scope, sourceFile, sourceText);
  if (str.ok) {
    return { ok: true, value: str.value.length > 0 };
  }
  return { ok: false };
}

function evalStaticString(expr, scope, sourceFile, sourceText) {
  const node = unwrapExpr(expr);
  const raw = sourceText.slice(node.getStart(sourceFile), node.getEnd());
  if (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node)) {
    if (raw.length < 2 || raw[0] !== raw[raw.length - 1]) {
      return { ok: false, malformed: true };
    }
    return { ok: true, value: node.text };
  }
  if (ts.isIdentifier(node)) {
    const value = scope.get(node.text);
    return typeof value === "string" ? { ok: true, value } : { ok: false };
  }
  if (ts.isTemplateExpression(node)) {
    if (raw.length < 2 || raw[0] !== "`" || raw[raw.length - 1] !== "`") {
      return { ok: false, malformed: true };
    }
    let out = node.head.text;
    for (const span of node.templateSpans) {
      const resolved = evalStaticString(span.expression, scope, sourceFile, sourceText);
      if (!resolved.ok) {
        return resolved.malformed ? { ok: false, malformed: true } : { ok: false };
      }
      out += resolved.value + span.literal.text;
    }
    return { ok: true, value: out };
  }
  if (ts.isBinaryExpression(node) && node.operatorToken.kind === ts.SyntaxKind.PlusToken) {
    const left = evalStaticString(node.left, scope, sourceFile, sourceText);
    if (!left.ok) {
      return left.malformed ? { ok: false, malformed: true } : { ok: false };
    }
    const right = evalStaticString(node.right, scope, sourceFile, sourceText);
    if (!right.ok) {
      return right.malformed ? { ok: false, malformed: true } : { ok: false };
    }
    return { ok: true, value: left.value + right.value };
  }
  if (ts.isConditionalExpression(node)) {
    const cond = evalStaticBool(node.condition, scope, sourceFile, sourceText);
    if (!cond.ok) {
      return { ok: false };
    }
    return evalStaticString(
      cond.value ? node.whenTrue : node.whenFalse,
      scope,
      sourceFile,
      sourceText,
    );
  }
  return { ok: false };
}

function collectLiteralChunks(expr, scope, sourceFile, sourceText) {
  const node = unwrapExpr(expr);
  const resolved = evalStaticString(node, scope, sourceFile, sourceText);
  if (resolved.ok) {
    return [resolved.value];
  }
  if (resolved.malformed) {
    return null;
  }
  if (ts.isTemplateExpression(node)) {
    const chunks = [node.head.text];
    for (const span of node.templateSpans) {
      const spanVal = evalStaticString(span.expression, scope, sourceFile, sourceText);
      if (spanVal.ok) {
        chunks[chunks.length - 1] += spanVal.value + span.literal.text;
      } else {
        chunks.push(span.literal.text);
      }
    }
    return chunks;
  }
  if (ts.isBinaryExpression(node) && node.operatorToken.kind === ts.SyntaxKind.PlusToken) {
    const left = collectLiteralChunks(node.left, scope, sourceFile, sourceText);
    const right = collectLiteralChunks(node.right, scope, sourceFile, sourceText);
    if (left === null || right === null) {
      return null;
    }
    return [...left.slice(0, -1), left[left.length - 1] + right[0], ...right.slice(1)];
  }
  return ["", ""];
}

function extractTitle(arg, scope, sourceFile, sourceText) {
  if (!arg) {
    return null;
  }
  const resolved = evalStaticString(arg, scope, sourceFile, sourceText);
  if (resolved.malformed) {
    return null;
  }
  if (resolved.ok) {
    return { title: resolved.value, literal_chunks: [resolved.value] };
  }
  const node = unwrapExpr(arg);
  const raw = sourceText.slice(node.getStart(sourceFile), node.getEnd());
  if (ts.isTemplateExpression(node)) {
    if (raw.length < 2 || raw[0] !== "`" || raw[raw.length - 1] !== "`") {
      return null;
    }
    const chunks = collectLiteralChunks(node, scope, sourceFile, sourceText);
    if (chunks === null) {
      return null;
    }
    return { title: raw.slice(1, -1), literal_chunks: chunks };
  }
  const chunks = collectLiteralChunks(node, scope, sourceFile, sourceText);
  if (chunks === null) {
    return null;
  }
  return { title: chunks.join("${}"), literal_chunks: chunks };
}

function bindPatternShadow(name, scope) {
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

function recordDeclarationList(list, scope, sourceFile, sourceText) {
  const isConst = (list.flags & ts.NodeFlags.Const) !== 0;
  for (const decl of list.declarations) {
    if (isConst && ts.isIdentifier(decl.name) && decl.initializer) {
      const resolved = evalStaticString(decl.initializer, scope, sourceFile, sourceText);
      scope.set(decl.name.text, resolved.ok ? resolved.value : null);
    } else {
      bindPatternShadow(decl.name, scope);
    }
  }
}

function extractCases(file, text) {
  const sourceFile = ts.createSourceFile(
    file,
    text,
    ts.ScriptTarget.Latest,
    true,
    ts.ScriptKind.TS,
  );
  const found = [];
  function visit(node, env) {
    if (isTestRegistration(node)) {
      const extracted = extractTitle(node.arguments[0], env, sourceFile, text);
      if (extracted !== null) {
        const line = sourceFile.getLineAndCharacterOfPosition(node.getStart(sourceFile)).line + 1;
        found.push({
          file,
          title: extracted.title,
          line,
          literal_chunks: extracted.literal_chunks,
        });
      }
    }
    if (ts.isSourceFile(node) || ts.isBlock(node) || ts.isModuleBlock(node)) {
      const scope = new Map(env);
      for (const stmt of node.statements) {
        if (ts.isVariableStatement(stmt)) {
          recordDeclarationList(stmt.declarationList, scope, sourceFile, text);
        }
        visit(stmt, scope);
      }
      return;
    }
    if (ts.isFunctionLike(node)) {
      const scope = new Map(env);
      for (const param of node.parameters) {
        bindPatternShadow(param.name, scope);
      }
      ts.forEachChild(node, (child) => visit(child, scope));
      return;
    }
    if (ts.isForStatement(node)) {
      const scope = new Map(env);
      if (node.initializer && ts.isVariableDeclarationList(node.initializer)) {
        recordDeclarationList(node.initializer, scope, sourceFile, text);
      }
      ts.forEachChild(node, (child) => visit(child, scope));
      return;
    }
    if (ts.isForOfStatement(node) || ts.isForInStatement(node)) {
      const scope = new Map(env);
      if (ts.isVariableDeclarationList(node.initializer)) {
        for (const decl of node.initializer.declarations) {
          bindPatternShadow(decl.name, scope);
        }
      }
      ts.forEachChild(node, (child) => visit(child, scope));
      return;
    }
    if (ts.isCatchClause(node)) {
      const scope = new Map(env);
      if (node.variableDeclaration) {
        bindPatternShadow(node.variableDeclaration.name, scope);
      }
      ts.forEachChild(node, (child) => visit(child, scope));
      return;
    }
    if (ts.isCaseClause(node) || ts.isDefaultClause(node)) {
      if (ts.isCaseClause(node)) {
        visit(node.expression, env);
      }
      const scope = new Map(env);
      for (const stmt of node.statements) {
        if (ts.isVariableStatement(stmt)) {
          recordDeclarationList(stmt.declarationList, scope, sourceFile, text);
        }
        visit(stmt, scope);
      }
      return;
    }
    ts.forEachChild(node, (child) => visit(child, env));
  }
  visit(sourceFile, new Map());
  return found;
}

let input = "";
process.stdin.setEncoding("utf8");
process.stdin.on("data", (chunk) => {
  input += chunk;
});
process.stdin.on("end", () => {
  const payload = JSON.parse(input);
  const cases = [];
  for (const entry of payload.files ?? []) {
    cases.push(...extractCases(entry.file, entry.text));
  }
  process.stdout.write(JSON.stringify({ cases }));
});
