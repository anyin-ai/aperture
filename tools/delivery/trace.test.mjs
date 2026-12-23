import { deepStrictEqual, throws } from "node:assert/strict";
import { test } from "node:test";
import { scenarios, trace } from "./trace.mjs";

const glossary = "@persona-developer\n| Persona | `ada@acme`, `guest` |\n| Role | `member` |";
const slug = "120-search";
const source = `## Scenarios

\`\`\`gherkin
@AC-2 @persona-developer
Scenario Outline: Search
  When I ask for <name>
  Then I see a result

  Examples:
    | name |
    | ada  |

  Examples:
    | name |
    | ben  |
\`\`\``;
const parse = (text) => scenarios(slug, text, glossary, ["test", "ory"]);
const cases = ["120/@AC-2/1/test", "120/@AC-2/1/ory", "120/@AC-2/2/test", "120/@AC-2/2/ory"];

test("number rows across Examples tables in the Scenarios section only", () => {
  const outside = source.replace("Scenarios", "Outside");
  deepStrictEqual([...parse(`${outside}\n${source}\n${outside}`).keys()], cases);
  const limited = source.replace("@AC-2", "@AC-2 @mode-ory @changes-seed");
  deepStrictEqual([...parse(limited).keys()], [cases[1], cases[3]]);
});

for (const [from, to, reason] of [
  ["When", "Given", /exactly one When/],
  ["Then", "And", /Then/],
  ["@AC-2", "", /missing @AC/],
  ["@AC-2", "@AC-02", /criterion/],
  ["@AC-2", "@AC-2 @AC-3", /criterion/],
  ["@persona-developer", "@persona-nobody", /persona/],
  ["@persona-developer", "", /one persona/],
  ["@persona-developer", "@persona-member", /persona/],
  ["@AC-2", "@AC-2 @persona-guest", /one persona/],
  ["@AC-2", "@AC-2 @mode-test @mode-ory", /mode/],
  ["@AC-2", "@AC-2 @change-seed", /tag/],
  ["| ben  |", "", /Examples/],
  ["```gherkin", "```gherkin\nScenario: Extra", /one scenario/],
]) {
  test(`reject ${from} changed to ${to}`, () => {
    throws(() => parse(source.replace(from, to)), reason);
  });
}

test("duplicate criteria cannot split across mode tags", () => {
  const block = source.slice(source.indexOf("```"));
  throws(() => parse(`${source}\n${block.replace("@AC-2", "@AC-2 @mode-test")}`), /duplicate/);
});

function report(list) {
  const specs = [1, 2].map((row) => ({
    file: `${slug}/search.spec.ts`,
    title: `@AC-2 row=${row} Search`,
    line: 4,
    column: 3,
    tags: ["AC-2"],
    id: `test-${row}`,
    tests: ["test", "ory"].map((projectName) => ({
      projectName,
      projectId: projectName,
      expectedStatus: "passed",
      annotations: [],
      status: list ? "skipped" : "expected",
      results: list ? [] : [{ status: "passed", retry: 0, errors: [] }],
    })),
  }));
  return {
    config: { forbidOnly: true, projects: [{ name: "test" }, { name: "ory" }] },
    errors: [],
    stats: { expected: list ? 0 : 4, skipped: list ? 4 : 0, unexpected: 0, flaky: 0 },
    suites: [{ specs: [], suites: [{ specs }] }],
  };
}

test("one logical test spans projects and rows, including nested suites", () => {
  const actual = trace(parse(source), report(true), report(false), "0");
  deepStrictEqual([...actual.keys()], cases);
});

for (const [field, value, reason] of [
  ["file", "120-wrong/search.spec.ts", /120-wrong/],
  ["title", "@AC-2 row=2 Search @AC-3", /one criterion/],
  ["title", "@AC-2 row=1 Search", /duplicate/],
  ["line", 8, /location/],
  ["id", "unlisted", /identity/],
]) {
  test(`reject changed execution ${field}: ${value}`, () => {
    const data = report(false);
    data.suites[0].suites[0].specs[1][field] = value;
    throws(() => trace(parse(source), report(true), data, "0"), reason);
  });
}

test("a missing project is visible even if a different project ran twice", () => {
  const data = report(false);
  const tests = data.suites[0].suites[0].specs[1].tests;
  tests[1] = tests[0];
  throws(() => trace(parse(source), report(true), data, "0"), /120\/@AC-2\/2\/ory.*wrong project/);
});

test("a passing retry cannot replace a first attempt", () => {
  const data = report(false);
  data.suites[0].suites[0].specs[1].tests[1].results[0].retry = 1;
  throws(() => trace(parse(source), report(true), data, "0"), /retry/);
});

test("the project list must match the test entries", () => {
  const data = report(false);
  data.config.projects.pop();
  throws(() => trace(parse(source), report(true), data, "0"), /wrong project/);
});
