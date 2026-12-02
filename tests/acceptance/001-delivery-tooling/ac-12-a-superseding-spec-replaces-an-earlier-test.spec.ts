import { expect, test } from "@playwright/test";
import { and, given, then, when } from "../_harness/index.ts";
import { checkout, parsed } from "./checkout.ts";

test("@AC-12 a superseding spec replaces an earlier test", async () => {
  const repo = await given(
    'the fixture spec "superseder", which lists "good @AC-1" under "Supersedes"',
    () => {
      const created = checkout(["001-good", "011-superseder"]);
      expect(created.read("specs/011-superseder/spec.md")).toContain("good @AC-1");
      return created;
    },
  );

  await and(
    'it adds a replacement test and its lock records that the test for "good @AC-1" is retired',
    () => {
      const lock = parsed(repo.read("specs/011-superseder/acceptance.lock")) as {
        retires: { scenario: string; replacement: string }[];
      };
      expect(lock.retires.map((entry) => entry.scenario)).toEqual(["good @AC-1"]);
      expect(repo.exists(lock.retires[0]?.replacement ?? "")).toBe(true);
    },
  );

  const result = await when('the developer runs "aperture dev spec check superseder"', () =>
    repo.aperture("dev", "spec", "check", "superseder"),
  );

  await then("the command exits with status 0", () => {
    expect(result.status, result.output).toBe(0);
  });
});
