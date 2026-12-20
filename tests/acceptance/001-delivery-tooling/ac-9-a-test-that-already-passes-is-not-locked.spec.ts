import { expect, test } from "@playwright/test";
import { and, given, then, when } from "../_harness/index.ts";
import { checkout } from "./checkout.ts";

test("@AC-9 a test that already passes is not locked", async () => {
  const repo = await given('the fixture spec "already-green", where one test passes', () =>
    checkout(["008-already-green"]),
  );

  const result = await when('the developer runs "aperture dev spec lock already-green"', () =>
    repo.aperture("dev", "spec", "lock", "already-green"),
  );

  await then("the command exits with a non-zero status", () => {
    expect(result.status, result.output).not.toBe(0);
  });

  await and("the output names the passing test", () => {
    expect(result.output).toMatch(/frobnicate prints frobnicated.*passes/);
  });

  await and('no "acceptance.lock" is written', () => {
    expect(repo.exists("specs/008-already-green/acceptance.lock")).toBe(false);
  });
});
