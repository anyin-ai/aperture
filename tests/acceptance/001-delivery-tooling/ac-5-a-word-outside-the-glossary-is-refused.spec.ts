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
    expect(result.status, result.output).not.toBe(0);
  });

  await and("the output names the word and the glossary word to use", () => {
    expect(result.output).toContain('"tenant"');
    expect(result.output).toMatch(/use "Organization"/);
  });
});
