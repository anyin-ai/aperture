import { expect, test } from "@playwright/test";
import { and, given, then, when } from "../_harness/index.ts";
import { checkout } from "./checkout.ts";

test("@AC-5 a word outside the glossary is refused", async () => {
  const repo = await given(
    'the fixture spec "banned-word", which says "tenant" for a workspace',
    () => {
      const created = checkout(["004-banned-word"]);
      expect(created.read("specs/004-banned-word/spec.md")).toContain("tenant");
      return created;
    },
  );

  const result = await when('the developer runs "aperture dev spec check banned-word"', () =>
    repo.aperture("dev", "spec", "check", "banned-word"),
  );

  await then("the command exits with a non-zero status", () => {
    expect(result.status, result.output).toBe(1);
  });

  await and("the output names the word and the glossary word to use", () => {
    expect(result.output).toContain('"tenant"');
    const glossaryLines = result.output
      .split(/\r?\n/)
      .filter((line) => line.includes("error[glossary]") && line.includes('"tenant"'));
    expect(glossaryLines.length, result.output).toBeGreaterThan(0);
    for (const line of glossaryLines) {
      expect(line).toMatch(/use "Workspace" for the unit of data and permissions/i);
      expect(line).not.toMatch(/;\s*use "Organization"\s*\(docs\/glossary\.md\)/);
      if (line.includes('"Organization"')) {
        expect(line).toMatch(/"Organization" for the account that owns workspaces/i);
      }
    }
  });
});
