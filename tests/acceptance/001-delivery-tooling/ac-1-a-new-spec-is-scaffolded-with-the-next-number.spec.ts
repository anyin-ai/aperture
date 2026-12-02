import { readdirSync } from "node:fs";
import { expect, test } from "@playwright/test";
import { and, given, then, when } from "../_harness/index.ts";
import { checkout, yamlList } from "./checkout.ts";

test("@AC-1 a new spec is scaffolded with the next number", async () => {
  const repo = await given("the highest spec number is 005", () => {
    const created = checkout([
      "001-good",
      "002-two-whens",
      "003-missing-tag",
      "004-banned-word",
      "005-untested",
    ]);
    expect(readdirSync(created.path("specs")).sort().at(-1)).toBe("005-untested");
    return created;
  });

  const result = await when('the developer runs "aperture dev spec new brand-catalog"', () =>
    repo.aperture("dev", "spec", "new", "brand-catalog"),
  );

  await then('the folder "specs/006-brand-catalog" exists', () => {
    expect(repo.exists("specs/006-brand-catalog"), result.output).toBe(true);
  });

  await and('it contains "spec.md" and "plan.md" with every required heading', () => {
    const rules = repo.read("quality/review-rules.yaml");
    for (const [file, key] of [
      ["spec.md", "spec_headings"],
      ["plan.md", "plan_headings"],
    ] as const) {
      const required = yamlList(rules, key);
      expect(required.length).toBeGreaterThan(0);
      const path = `specs/006-brand-catalog/${file}`;
      expect(repo.exists(path), path).toBe(true);
      const headings = repo
        .read(path)
        .split("\n")
        .filter((line) => line.startsWith("## "))
        .map((line) => line.slice(3).trim());
      expect(headings).toEqual(expect.arrayContaining(required));
    }
  });
});
