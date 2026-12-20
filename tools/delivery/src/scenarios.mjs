import { createRequire } from "node:module";
import path from "node:path";
import process from "node:process";
import { pathToFileURL } from "node:url";

const resolve = createRequire(path.resolve(process.argv[1], "package.json")).resolve;
const load = (name) => import(pathToFileURL(resolve(name)).href);

function children(feature) {
  const out = [];
  for (const child of feature?.children ?? []) {
    if (child.scenario) out.push({ scenario: child.scenario });
    if (child.background) out.push({ other: "Background", line: child.background.location.line });
    if (child.rule) {
      out.push({ other: "Rule", line: child.rule.location.line });
      for (const inner of child.rule.children ?? []) {
        if (inner.scenario) out.push({ scenario: inner.scenario });
      }
    }
  }
  return out;
}

let input = "";
process.stdin.setEncoding("utf8");
process.stdin.on("data", (chunk) => (input += chunk));
process.stdin.on("end", async () => {
  const gherkin = await load("@cucumber/gherkin");
  const messages = await load("@cucumber/messages");
  const parser = new gherkin.Parser(
    new gherkin.AstBuilder(messages.IdGenerator.incrementing()),
    new gherkin.GherkinClassicTokenMatcher(),
  );
  parser.stopAtFirstError = false;
  let document;
  try {
    document = parser.parse(input);
  } catch (error) {
    const errors = (error.errors ?? [error]).map((each) => ({
      line: each.location?.line ?? 0,
      message: String(each.message).replace(/^\(\d+:\d+\): /, ""),
    }));
    process.stdout.write(JSON.stringify({ errors, scenarios: [], other: [] }));
    return;
  }
  const scenarios = [];
  const other = [];
  for (const child of children(document.feature)) {
    if (child.other) {
      other.push({ kind: child.other, line: child.line });
      continue;
    }
    const scenario = child.scenario;
    scenarios.push({
      keyword: scenario.keyword,
      name: scenario.name,
      line: scenario.location.line,
      tags: scenario.tags.map((tag) => ({ name: tag.name, line: tag.location.line })),
      steps: scenario.steps.map((step) => ({
        keyword: step.keyword.trim(),
        type: step.keywordType ?? "Unknown",
        text: step.text,
        line: step.location.line,
      })),
      examples: scenario.examples.reduce((rows, table) => rows + (table.tableBody?.length ?? 0), 0),
    });
  }
  process.stdout.write(JSON.stringify({ errors: [], scenarios, other }));
});
