import { expect, test } from "@playwright/test";
import { and, given, then, when } from "../_harness/index.ts";
import { checkout } from "./checkout.ts";

test("@AC-10 a test that fails before reaching the spec's own behavior is not locked", async () => {
  const repo = await given(
    'the fixture spec "setup-error", where one test fails at a step that needs nothing the spec adds',
    () => checkout(["009-setup-error"]),
  );

  const result = await when('the developer runs "aperture dev spec lock setup-error"', () =>
    repo.aperture("dev", "spec", "lock", "setup-error"),
  );

  await then("the command exits with a non-zero status", () => {
    expect(result.status, result.output).not.toBe(0);
  });

  await and("the output names the test and the step that failed", () => {
    expect(result.output).toMatch(/frobnicate prints frobnicated.*Given a checkout/);
  });
});
