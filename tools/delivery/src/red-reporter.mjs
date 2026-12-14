import crypto from "node:crypto";
import fs from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import process from "node:process";

const ts = (() => {
  try {
    return createRequire(path.resolve(process.cwd(), "package.json"))("typescript");
  } catch {
    return null;
  }
})();

const TEST_MODIFIERS = new Set(["only", "skip", "fixme", "fail"]);

function unwrapExpr(expr) {
  let current = expr;
  while (
    current &&
    (ts.isParenthesizedExpression(current) ||
      ts.isAsExpression(current) ||
      ts.isSatisfiesExpression(current) ||
      ts.isTypeAssertionExpression(current) ||
      ts.isNonNullExpression(current))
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
    return ts.isIdentifier(base) && base.text === "test" && TEST_MODIFIERS.has(target.name.text);
  }
  return false;
}

function isExpectCall(node) {
  if (!ts.isCallExpression(node)) {
    return false;
  }
  const callee = unwrapExpr(node.expression);
  if (ts.isIdentifier(callee)) {
    return callee.text === "expect";
  }
  if (ts.isPropertyAccessExpression(callee)) {
    const base = unwrapExpr(callee.expression);
    return ts.isIdentifier(base) && base.text === "expect" && callee.name.text === "soft";
  }
  return false;
}

function extractExpectCall(node) {
  if (isExpectCall(node)) {
    return node;
  }
  if (!ts.isCallExpression(node)) {
    return null;
  }
  let current = unwrapExpr(node.expression);
  while (ts.isPropertyAccessExpression(current)) {
    current = unwrapExpr(current.expression);
    if (isExpectCall(current)) {
      return current;
    }
  }
  return null;
}

function findTestCallback(sourceFile, testLine) {
  const matches = [];
  function visit(node) {
    if (
      ts.isCallExpression(node) &&
      isTestCallee(node.expression) &&
      sourceFile.getLineAndCharacterOfPosition(node.getStart(sourceFile)).line + 1 === testLine
    ) {
      matches.push(node);
    }
    ts.forEachChild(node, visit);
  }
  visit(sourceFile);
  if (matches.length !== 1) {
    return null;
  }
  const args = matches[0].arguments;
  const last = args.length > 0 ? unwrapExpr(args[args.length - 1]) : null;
  if (last && (ts.isArrowFunction(last) || ts.isFunctionExpression(last))) {
    return last;
  }
  return null;
}

function findExpectCall(sourceFile, testCallback, expectLocation) {
  if (!expectLocation || typeof expectLocation.line !== "number") {
    return null;
  }
  let pos;
  try {
    const line = expectLocation.line - 1;
    const character = Math.max(0, (expectLocation.column ?? 1) - 1);
    pos = sourceFile.getPositionOfLineAndCharacter(line, character);
  } catch {
    return null;
  }
  let deepest = null;
  function visit(node) {
    if (node.getStart(sourceFile) <= pos && pos <= node.getEnd()) {
      deepest = node;
      ts.forEachChild(node, visit);
    }
  }
  visit(testCallback);
  let current = deepest;
  while (current && current !== testCallback) {
    const found = extractExpectCall(current);
    if (found) {
      return found;
    }
    current = current.parent;
  }
  return null;
}

function isStaticElementAccess(node) {
  if (!ts.isElementAccessExpression(node) || !node.argumentExpression) {
    return false;
  }
  const arg = unwrapExpr(node.argumentExpression);
  return (
    ts.isStringLiteral(arg) || ts.isNoSubstitutionTemplateLiteral(arg) || ts.isNumericLiteral(arg)
  );
}

function extractRootIdentifier(expr) {
  let current = unwrapExpr(expr);
  while (current) {
    if (ts.isPropertyAccessExpression(current) || isStaticElementAccess(current)) {
      current = unwrapExpr(current.expression);
      continue;
    }
    if (ts.isCallExpression(current)) {
      const callee = unwrapExpr(current.expression);
      if (callee && (ts.isPropertyAccessExpression(callee) || isStaticElementAccess(callee))) {
        current = unwrapExpr(callee.expression);
        continue;
      }
    }
    break;
  }
  return current && ts.isIdentifier(current) ? current.text : null;
}

function isSimpleObjectDestructuringMatch(nameNode, targetName) {
  if (!ts.isObjectBindingPattern(nameNode)) {
    return false;
  }
  let matched = false;
  for (const element of nameNode.elements) {
    if (!ts.isBindingElement(element) || !bindingDeclaresName(element.name, targetName)) {
      continue;
    }
    if (
      matched ||
      element.dotDotDotToken ||
      element.initializer ||
      !ts.isIdentifier(element.name)
    ) {
      return false;
    }
    if (
      element.propertyName &&
      !ts.isIdentifier(element.propertyName) &&
      !ts.isStringLiteral(element.propertyName) &&
      !ts.isNumericLiteral(element.propertyName)
    ) {
      return false;
    }
    matched = true;
  }
  return matched;
}

function bindingDeclaresName(nameNode, targetName) {
  if (ts.isIdentifier(nameNode)) {
    return nameNode.text === targetName;
  }
  if (ts.isObjectBindingPattern(nameNode) || ts.isArrayBindingPattern(nameNode)) {
    return nameNode.elements.some(
      (element) => ts.isBindingElement(element) && bindingDeclaresName(element.name, targetName),
    );
  }
  return false;
}

function unwrapWhenCall(expr) {
  let current = unwrapExpr(expr);
  if (current && ts.isAwaitExpression(current)) {
    current = unwrapExpr(current.expression);
  }
  if (current && ts.isCallExpression(current)) {
    const callee = unwrapExpr(current.expression);
    if (ts.isIdentifier(callee) && callee.text === "when") {
      return current;
    }
  }
  return null;
}

function extractAliasRootIdentifier(expr) {
  let current = unwrapExpr(expr);
  while (current && (ts.isPropertyAccessExpression(current) || isStaticElementAccess(current))) {
    current = unwrapExpr(current.expression);
  }
  return current && ts.isIdentifier(current) ? current.text : null;
}

function resolveWhenBinding(
  sourceFile,
  testCallback,
  anchorNode,
  rootName,
  visitedDecls = new Set(),
) {
  const anchorStart = anchorNode.getStart(sourceFile);
  let current = anchorNode;
  while (current) {
    if (ts.isFunctionLike(current)) {
      for (const param of current.parameters ?? []) {
        if (bindingDeclaresName(param.name, rootName)) {
          return null;
        }
      }
    }
    if (
      ts.isCatchClause(current) &&
      current.variableDeclaration &&
      bindingDeclaresName(current.variableDeclaration.name, rootName)
    ) {
      return null;
    }
    if (ts.isBlock(current)) {
      let matchedDecl = null;
      let matchedIsConst = false;
      for (let i = current.statements.length - 1; i >= 0; i -= 1) {
        const stmt = current.statements[i];
        if (stmt.getStart(sourceFile) > anchorStart) {
          if (ts.isVariableStatement(stmt)) {
            const isBlockScoped =
              (stmt.declarationList.flags & (ts.NodeFlags.Const | ts.NodeFlags.Let)) !== 0;
            if (
              isBlockScoped &&
              stmt.declarationList.declarations.some((decl) =>
                bindingDeclaresName(decl.name, rootName),
              )
            ) {
              return null;
            }
          } else if (
            (ts.isFunctionDeclaration(stmt) || ts.isClassDeclaration(stmt)) &&
            stmt.name?.text === rootName
          ) {
            return null;
          }
          continue;
        }
        if (ts.isVariableStatement(stmt)) {
          const isConst = (stmt.declarationList.flags & ts.NodeFlags.Const) !== 0;
          for (let j = stmt.declarationList.declarations.length - 1; j >= 0; j -= 1) {
            const decl = stmt.declarationList.declarations[j];
            if (bindingDeclaresName(decl.name, rootName)) {
              if (decl.getEnd() > anchorStart) {
                return null;
              }
              matchedDecl = decl;
              matchedIsConst = isConst;
              break;
            }
          }
          if (matchedDecl) {
            break;
          }
        } else if (
          (ts.isFunctionDeclaration(stmt) || ts.isClassDeclaration(stmt)) &&
          stmt.name?.text === rootName
        ) {
          return null;
        }
      }
      if (matchedDecl) {
        if (!matchedIsConst || !matchedDecl.initializer || visitedDecls.has(matchedDecl)) {
          return null;
        }
        if (
          !ts.isIdentifier(matchedDecl.name) &&
          !isSimpleObjectDestructuringMatch(matchedDecl.name, rootName)
        ) {
          return null;
        }
        const directWhen = unwrapWhenCall(matchedDecl.initializer);
        if (directWhen) {
          return directWhen;
        }
        const aliasRoot = extractAliasRootIdentifier(matchedDecl.initializer);
        if (!aliasRoot) {
          return null;
        }
        visitedDecls.add(matchedDecl);
        return resolveWhenBinding(
          sourceFile,
          testCallback,
          matchedDecl.initializer,
          aliasRoot,
          visitedDecls,
        );
      }
    }
    if (current === testCallback) {
      break;
    }
    current = current.parent;
  }
  return null;
}

function findNearestWhenBefore(sourceFile, testCallback, expectCall) {
  const expectStart = expectCall.getStart(sourceFile);
  let nearest = null;
  let nearestStart = -1;
  function visit(node) {
    if (node !== testCallback && ts.isCallExpression(node) && isTestCallee(node.expression)) {
      return;
    }
    if (ts.isCallExpression(node)) {
      const callee = unwrapExpr(node.expression);
      if (ts.isIdentifier(callee) && callee.text === "when" && node.getEnd() <= expectStart) {
        const start = node.getStart(sourceFile);
        if (start > nearestStart) {
          nearestStart = start;
          nearest = node;
        }
      }
    }
    ts.forEachChild(node, visit);
  }
  visit(testCallback);
  return nearest;
}

function observesNearestWhen(sourceFile, testLocation, expectLocation) {
  if (!ts || !sourceFile || !testLocation?.file || !expectLocation?.file) {
    return false;
  }
  if (path.resolve(testLocation.file) !== path.resolve(expectLocation.file)) {
    return false;
  }
  const testCallback = findTestCallback(sourceFile, testLocation.line);
  if (!testCallback) {
    return false;
  }
  const expectCall = findExpectCall(sourceFile, testCallback, expectLocation);
  if (!expectCall || expectCall.arguments.length === 0) {
    return false;
  }
  const rootName = extractRootIdentifier(expectCall.arguments[0]);
  if (!rootName) {
    return false;
  }
  const resolvedWhen = resolveWhenBinding(sourceFile, testCallback, expectCall, rootName);
  if (!resolvedWhen) {
    return false;
  }
  const nearestWhen = findNearestWhenBefore(sourceFile, testCallback, expectCall);
  return nearestWhen === resolvedWhen;
}

function sha256File(filePath) {
  try {
    return crypto.createHash("sha256").update(fs.readFileSync(filePath)).digest("hex");
  } catch {
    return null;
  }
}

function stripErrorPrefix(message) {
  return message.replace(/^Error:[ \t]*/, "").trimStart();
}

function causalTitles(step, outerMessage, out) {
  const outerBody = stripErrorPrefix(outerMessage);
  for (const child of step.steps ?? []) {
    if (child.category === "expect" && child.error) {
      const childBody = stripErrorPrefix(child.error.message ?? "");
      if (childBody && outerBody.includes(childBody)) {
        if (child.title) {
          out.push(child.title);
        }
        causalTitles(child, outerMessage, out);
      }
    } else {
      causalTitles(child, outerMessage, out);
    }
  }
}

function collectExpectErrors(step, out, sourceFile, testLocation) {
  for (const child of step.steps ?? []) {
    if (child.category === "expect" && child.error) {
      const message = child.error.message ?? "";
      const titles = [];
      if (child.title) {
        titles.push(child.title);
      }
      causalTitles(child, message, titles);
      out.push({
        title: child.title ?? "",
        titles,
        message,
        stack: child.error.stack ?? "",
        observesNearestWhen: observesNearestWhen(sourceFile, testLocation, child.location),
      });
    } else {
      collectExpectErrors(child, out, sourceFile, testLocation);
    }
  }
}

export default class RedReporter {
  constructor() {
    this.rootDir = process.cwd();
    this.errors = [];
    this.specs = [];
    this.beginHashes = new Map();
    this.sourceFiles = new Map();
  }

  getSourceFile(filePath) {
    if (!ts || !filePath) {
      return null;
    }
    const resolved = path.resolve(filePath);
    if (this.sourceFiles.has(resolved)) {
      return this.sourceFiles.get(resolved);
    }
    try {
      const text = fs.readFileSync(resolved, "utf8");
      const sf = ts.createSourceFile(resolved, text, ts.ScriptTarget.Latest, true);
      this.sourceFiles.set(resolved, sf);
      return sf;
    } catch {
      this.sourceFiles.set(resolved, null);
      return null;
    }
  }

  onBegin(config) {
    if (config?.rootDir) {
      this.rootDir = config.rootDir;
    }
  }

  onError(error) {
    this.errors.push({ message: error?.message ?? String(error) });
  }

  onTestBegin(test) {
    this.beginHashes.set(test.id, sha256File(test.location.file));
  }

  onTestEnd(test, result) {
    const file = path.relative(this.rootDir, test.location.file).split(path.sep).join("/");
    const sourceFile = this.getSourceFile(test.location.file);
    const steps = (result.steps ?? []).map((step) => {
      const expectSteps = [];
      collectExpectErrors(step, expectSteps, sourceFile, test.location);
      return {
        title: step.title ?? "",
        error: step.error
          ? {
              message: step.error.message ?? "",
              stack: step.error.stack ?? "",
            }
          : null,
        expectSteps,
      };
    });
    const errors = (result.errors ?? []).map((error) => ({
      message: error?.message ?? "",
      stack: error?.stack ?? "",
    }));
    this.specs.push({
      file,
      line: test.location.line,
      title: test.title,
      fileSha256Begin: this.beginHashes.get(test.id) ?? null,
      fileSha256End: sha256File(test.location.file),
      tests: [{ results: [{ status: result.status, errors, steps }] }],
    });
  }

  onEnd(result) {
    const output = process.env.APERTURE_RED_REPORT;
    if (!output) {
      return;
    }
    const payload = {
      status: result?.status ?? null,
      errors: this.errors,
      suites: [{ specs: this.specs }],
    };
    fs.writeFileSync(output, JSON.stringify(payload));
  }
}
