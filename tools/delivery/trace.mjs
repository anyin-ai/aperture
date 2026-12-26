import assert from "node:assert/strict";
import { AstBuilder, GherkinClassicTokenMatcher, Parser } from "@cucumber/gherkin";
import { IdGenerator } from "@cucumber/messages";

export function section(text, title) {
  const parts = text.replaceAll("\r\n", "\n").split(new RegExp(`^## ${title}\\n`, "m"));
  assert(parts.length === 2, `expected one ${title} section`);
  return parts[1].split(/^## /m)[0].trim();
}

function rowCount({ examples, keyword, name }, each, personas) {
  if (keyword === "Scenario" && !each && !examples.length) return 1;
  assert(
    keyword === "Scenario Outline" && examples.length,
    `${name}: expected outline with Examples`,
  );
  let count = 0;
  for (const { tags, tableHeader, tableBody } of examples) {
    assert(!tags.length && tableBody.length, `${name}: invalid Examples`);
    const column = tableHeader.cells.findIndex((cell) => cell.value === "persona");
    for (const row of tableBody) {
      if (each) {
        const actor = row.cells[column]?.value;
        assert(personas.includes(actor), `${name}: unknown persona ${actor}`);
      }
      count++;
    }
  }
  return count;
}

export function scenarios(slug, text, glossary, projects) {
  const parser = new Parser(
    new AstBuilder(IdGenerator.incrementing()),
    new GherkinClassicTokenMatcher(),
  );
  const cases = new Map();
  const seen = new Set();
  const line = glossary.match(/^\| Persona \|.*$/m)?.[0] ?? "";
  const personas = [...line.matchAll(/`([\w-]+(?:@[\w-]+)?)`/g)].map((m) => m[1]);
  const known = new Set(glossary.match(/@persona-[a-z]+(?:-[a-z]+)*/g));
  for (const actor of personas) known.add(`@persona-${actor.split("@")[0]}`);
  const body = section(text, "Scenarios");
  const blocks = [...body.matchAll(/^```gherkin\n([\s\S]*?)^```$/gm)];
  assert(
    blocks.length && body.match(/^```/gm).length === 2 * blocks.length,
    `${slug}: invalid fences`,
  );
  for (const [, block] of blocks) {
    const { children } = parser.parse(`Feature: ${slug}\n${block}`).feature;
    const scenario = children[0]?.scenario;
    assert(children.length === 1 && scenario, `${slug}: expected one scenario per block`);
    const { name, steps } = scenario;
    const tags = scenario.tags.map((tag) => tag.name);
    const ids = tags.filter((t) => t.startsWith("@AC"));
    const [id] = ids;
    assert(id, `${name}: missing @AC`);
    assert(ids.length === 1 && /^@AC-[1-9]\d*$/.test(id), `${name}: one canonical criterion`);
    assert(!seen.has(id), `${name}: duplicate ${id}`);
    seen.add(id);
    const people = tags.filter((t) => t.startsWith("@persona-"));
    assert(
      people.length === 1 && known.has(people[0]),
      `${name}: expected one persona from the glossary`,
    );
    const modes = tags.filter((t) => /^@mode-(test|ory)$/.test(t));
    assert(modes.length <= 1, `${name}: conflicting mode tags`);
    const allowed = new Set([id, people[0], ...modes, "@changes-seed"]);
    assert(
      tags.every((t) => allowed.delete(t)),
      `${name}: unknown or repeated tag`,
    );
    const keywords = steps.map((step) => step.keyword.trim());
    assert(keywords.filter((k) => k === "When").length === 1, `${name}: exactly one When`);
    assert(keywords.indexOf("Then") > keywords.indexOf("When"), `${name}: missing Then after When`);
    const count = rowCount(scenario, people[0] === "@persona-each", personas);
    for (let row = 1; row <= count; row++) {
      for (const project of modes.length ? [modes[0].slice(6)] : projects) {
        const criterion = `${slug.slice(0, 3)}/${id}`;
        cases.set(`${criterion}/${row}/${project}`, {
          slug,
          criterion,
          outline: !!scenario.examples.length,
        });
      }
    }
  }
  return cases;
}

function* entries(suites) {
  for (const suite of suites) {
    yield* suite.specs;
    yield* entries(suite.suites ?? []);
  }
}

function index(expected, data, phase) {
  const cases = new Map();
  const locations = new Map();
  const identities = new Set();
  const unexpected = [];
  assert(!data.errors.length, `${phase}: runner errors`);
  for (const spec of entries(data.suites)) {
    const { file, line, column, title, tags, id } = spec;
    const [slug] = file.split("/");
    const [tag] = title.split(/\s+/);
    const rows = title.split(/\s+/).filter((t) => t.startsWith("row="));
    assert(
      /^@AC-[1-9]\d*$/.test(tag) &&
        title.match(/@AC/g).length === 1 &&
        tags.filter((t) => t.startsWith("AC-")).join() === tag.slice(1),
      `${phase}: ${title} needs one criterion`,
    );
    const row = rows[0]?.slice(4) ?? "1";
    assert(rows.length <= 1 && /^[1-9]\d*$/.test(row), `${phase}: invalid row ${title}`);
    assert(
      id && line > 0 && column > 0 && spec.tests.length,
      `${phase}: missing identity ${title}`,
    );
    const location = `${file}:${line}:${column}`;
    for (const test of spec.tests) {
      const project = test.projectName === "" ? "test" : test.projectName;
      const key = `${slug.slice(0, 3)}/${tag}/${row}/${project}`;
      const label = `${phase} ${key}`;
      const wanted = expected.get(key);
      if (!wanted) {
        unexpected.push(key);
        continue;
      }
      assert(
        slug === wanted.slug && !file.split("/").includes(".."),
        `${label}: wrong folder ${file}`,
      );
      assert(!wanted.outline || rows.length, `${label}: missing row`);
      const prior = locations.get(wanted.criterion);
      assert(!prior || prior === location, `${label}: multiple logical tests or changed location`);
      locations.set(wanted.criterion, location);
      const identity = JSON.stringify([id, test.projectId]);
      if (cases.has(key) || identities.has(identity)) {
        unexpected.push(`duplicate ${key}`);
        continue;
      }
      identities.add(identity);
      const configured = data.config.projects.filter((p) => p.name === test.projectName);
      assert(
        configured.length === 1 && test.projectId === test.projectName,
        `${label}: wrong project`,
      );
      assert(test.expectedStatus !== "failed", `${label}: expected failure`);
      assert(
        test.expectedStatus === "passed" &&
          !test.annotations.some((a) => ["skip", "fixme", "fail", "only"].includes(a.type)),
        `${label}: skipped or focused`,
      );
      cases.set(key, { identity, location, title, test });
    }
  }
  for (const key of expected.keys()) {
    if (!cases.has(key)) unexpected.push(`${key} missing or wrong project`);
  }
  assert(!unexpected.length, `${phase}: ${unexpected.join(", ")}`);
  return cases;
}

export function trace(expected, list, run, exit, red = false) {
  const discovered = index(expected, list, "discovery");
  const executed = index(expected, run, "execution");
  for (const [key, { identity, location, title, test }] of executed) {
    const found = discovered.get(key);
    assert(location === found.location, `${key}: changed location`);
    assert(identity === found.identity && title === found.title, `${key}: changed identity`);
    assert(test.results.length, `${key}: missing execution`);
    assert(test.results.length === 1, `${key}: duplicate execution`);
    const [result] = test.results;
    assert(result.retry === 0, `${key}: retry`);
    assert(result.status !== "timedOut", `${key}: timed out`);
    if (red) {
      assert(
        result.status === "failed" && test.status === "unexpected",
        `${key}: already passed or ${result.status}`,
      );
    } else {
      assert(
        result.status === "passed" && !result.errors.length && test.status === "expected",
        `${key}: regression ${result.status}`,
      );
    }
  }
  const { skipped, flaky, expected: passed, unexpected } = run.stats;
  assert(
    run.config.forbidOnly && exit.trim() === (red ? "1" : "0"),
    "execution: focus or wrong exit",
  );
  assert(
    skipped === 0 &&
      flaky === 0 &&
      passed === (red ? 0 : expected.size) &&
      unexpected === (red ? expected.size : 0),
    "execution: incomplete totals",
  );
  return executed;
}
