import { deepEqual, throws } from "node:assert/strict";
import { test } from "node:test";
import { scenarios, section, trace } from "./trace.mjs";

const slug = "107-export";
const glossary = `@persona-each @persona-team-owner
Example: | Persona | \`other\` |
| Persona | \`alice@acme\`, \`read-only\` |`;
const outline = `## Scenarios

\`\`\`gherkin
@AC-12 @persona-each @mode-test
Scenario Outline: Export
  When <persona> exports the project
  Then the file has <format>

  Examples:
    | format | persona    |
    | PDF    | alice@acme |
    | CSV    | read-only  |
\`\`\``;
const parse = (text) => scenarios(slug, text, glossary, ["test", "ory"]);
const keys = ["107/@AC-12/1/test", "107/@AC-12/2/test"];

test("the persona column selects glossary entries, independent of order and line endings", () => {
  deepEqual([...parse(outline.replaceAll("\n", "\r\n")).keys()], keys);
  for (const actor of ["alice", "team-owner"]) {
    deepEqual([...parse(outline.replace("@persona-each", `@persona-${actor}`)).keys()], keys);
  }
  for (const invalid of ["other", "alice", "read-only@acme"]) {
    throws(() => parse(outline.replace("alice@acme", invalid)), /unknown persona/);
  }
  throws(() => parse(outline.replace("| persona", "| person")), /unknown persona/);
});

test("headings and fences delimit a single reviewable section", () => {
  const text = "## Scenarios\nSee ## Examples and ``` here.\n## Notes\nIgnored";
  deepEqual(section(text, "Scenarios"), "See ## Examples and ``` here.");
  throws(() => section(`${text}\n${text}`, "Scenarios"), /one Scenarios/);
  deepEqual([...parse(`${outline}\nSee also \`\`\` here.`).keys()], keys);
  for (const body of ["", "```text\nbody\n```", "```gherkin\n```\n", `${outline}\n\`\`\``]) {
    const doc = body.startsWith("##") ? body : `## Scenarios\n${body}`;
    throws(() => parse(doc), /fences|one scenario/);
  }
});

test("plain scenarios, outlines and persona expansion cannot silently exchange cardinality", () => {
  const plain = outline.slice(0, outline.indexOf("  Examples:")) + "```";
  const single = plain.replace("Scenario Outline", "Scenario");
  throws(() => parse(single), /outline with Examples/);
  throws(() => parse(plain.replace("each", "alice")), /outline with Examples/);
  throws(() => parse(outline.replace("Scenario Outline", "Scenario")), /outline with Examples/);
  deepEqual([...parse(single.replace("each", "alice")).keys()], keys.slice(0, 1));
  for (const tag of ["@AC-12a", "@AC-x@AC-12", "@AC-12 @mode-ory-extra", "@AC-12 @x@mode-ory"]) {
    throws(() => parse(outline.replace("@AC-12", tag).replace(" @mode-test", "")), /criterion|tag/);
  }
});

function report(list, red) {
  const specs = [1, 2].map((row) => ({
    id: `export-${row}`,
    title: `@AC-12 row=${row} Export @smoke`,
    tags: ["AC-12", "smoke"],
    file: `${slug}/export.spec.ts`,
    line: 12,
    column: 3,
    tests: [
      {
        projectId: "test",
        projectName: "test",
        annotations: [],
        expectedStatus: "passed",
        status: list ? "skipped" : red ? "unexpected" : "expected",
        results: list
          ? []
          : [
              {
                status: red ? "failed" : "passed",
                retry: 0,
                errors: red ? [{ message: "missing file" }] : [],
              },
            ],
      },
    ],
  }));
  return {
    config: { forbidOnly: true, projects: [{ name: "test" }] },
    stats: { skipped: 0, flaky: 0, expected: red ? 0 : 2, unexpected: red ? 2 : 0 },
    errors: [],
    suites: [{ specs }],
  };
}

function check(edit, red = false, exit = red ? "1" : "0") {
  const list = report(true, red);
  const run = report(false, red);
  edit(list.suites[0].specs, run.suites[0].specs, run);
  return trace(parse(outline), list, run, exit, red);
}

test("matching totals cannot hide invalid identities shared by discovery and execution", () => {
  deepEqual([...check(() => {}).keys()], keys);
  for (const [fields, reason] of [
    [{ title: "prefix@AC-12 row=1" }, /one criterion/],
    [{ title: "@AC-12x row=1" }, /one criterion/],
    [{ tags: ["AC-1"] }, /one criterion/],
    [{ tags: ["AC-12", "AC-12"] }, /one criterion/],
    [{ title: "@AC-12 Export" }, /missing row/],
    [{ title: "@AC-12 row=1 row=1" }, /invalid row/],
    [{ title: "@AC-12 row=1a" }, /invalid row/],
    [{ title: "@AC-12 row=01" }, /invalid row/],
    [{ id: "" }, /missing identity/],
    [{ line: 0 }, /missing identity/],
    [{ column: 0 }, /missing identity/],
    [{ tests: [] }, /missing identity/],
    [{ file: `${slug}/../export.spec.ts` }, /wrong folder/],
    [{ line: 25 }, /multiple logical tests/],
    [{ id: "export-2" }, /duplicate/],
  ]) {
    throws(
      () =>
        check((list, run) => {
          for (const rows of [list, run]) Object.assign(rows[0], fields);
        }),
      reason,
      JSON.stringify(fields),
    );
  }
});

test("execution binds location, name and project to discovery and rejects annotations", () => {
  for (const [change, reason] of [
    [(s) => (s.title += " changed"), /changed identity/],
    [(s) => (s.tests[0].projectId = "other"), /wrong project/],
    [(s) => (s.tests[0].expectedStatus = "skipped"), /skipped or focused/],
  ])
    throws(() => check((_, run) => change(run[0])), reason);
  throws(() => check((_, run) => run.forEach((s) => s.column++)), /changed location/);
  for (const type of ["skip", "fixme", "fail", "only"]) {
    throws(
      () => check((_, run) => run[1].tests[0].annotations.push({ type })),
      /execution .*@AC-12\/2\/test.*skipped/,
    );
  }
});

test("a case outcome must agree with its result, runner and totals on both paths", () => {
  for (const red of [true, false]) {
    deepEqual([...check(() => {}, red).keys()], keys);
    for (const field of ["skipped", "flaky", "expected", "unexpected"]) {
      throws(() => check((_, __, run) => run.stats[field]++, red), /incomplete totals/);
    }
    throws(() => check((_, __, run) => (run.config.forbidOnly = false), red), /focus/);
    throws(() => check(() => {}, red, "2"), /exit/);
    throws(
      () => check((_, __, run) => run.errors.push({ message: "worker lost" }), red),
      /runner errors/,
    );
    for (const edit of [
      (t) => (t.status = "flaky"),
      (t) => (t.results[0].status = "interrupted"),
    ]) {
      throws(() => check((_, rows) => edit(rows[0].tests[0]), red), /107\/@AC-12\/1\/test/);
    }
  }
  throws(
    () => check((_, rows) => rows[0].tests[0].results[0].errors.push({ message: "teardown" })),
    /regression/,
  );
});
