import { createRequire } from "node:module";
import path from "node:path";
import process from "node:process";

const requireFromTooling = createRequire(path.resolve(process.argv[1], "package.json"));
const ts = requireFromTooling("typescript");

const MODIFIERS = new Set(["only", "skip", "fixme", "fail"]);

function isTestCallee(expr) {
  if (ts.isIdentifier(expr)) {
    return expr.text === "test";
  }
  if (ts.isPropertyAccessExpression(expr) && ts.isIdentifier(expr.expression)) {
    return expr.expression.text === "test" && MODIFIERS.has(expr.name.text);
  }
  return false;
}

function extractTitle(arg, sourceFile, sourceText) {
  if (!arg) {
    return null;
  }
  const raw = sourceText.slice(arg.getStart(sourceFile), arg.getEnd());
  if (ts.isStringLiteral(arg) || ts.isNoSubstitutionTemplateLiteral(arg)) {
    if (raw.length < 2 || raw[0] !== raw[raw.length - 1]) {
      return null;
    }
    return arg.text;
  }
  if (ts.isTemplateExpression(arg)) {
    if (raw.length < 2 || raw[0] !== "`" || raw[raw.length - 1] !== "`") {
      return null;
    }
    return raw.slice(1, -1);
  }
  return null;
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
  function visit(node) {
    if (ts.isCallExpression(node) && isTestCallee(node.expression)) {
      const title = extractTitle(node.arguments[0], sourceFile, text);
      if (title !== null) {
        const line = sourceFile.getLineAndCharacterOfPosition(node.getStart(sourceFile)).line + 1;
        found.push({ file, title, line });
      }
    }
    ts.forEachChild(node, visit);
  }
  visit(sourceFile);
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
