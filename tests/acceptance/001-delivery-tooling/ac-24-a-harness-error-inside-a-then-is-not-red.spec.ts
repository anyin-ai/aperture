import { expect, test } from "@playwright/test";
import { and, given, then, when } from "../_harness/index.ts";
import { checkout } from "./checkout.ts";

test("@AC-24 a harness error inside a Then is not RED", async () => {
  const repo = await given(
    'the fixture spec "harness-error", where one test throws inside a Then step before any assertion runs',
    () => checkout(["012-harness-error"]),
  );

  const result = await when('the developer runs "aperture dev spec lock harness-error"', () =>
    repo.aperture("dev", "spec", "lock", "harness-error"),
  );

  await then("the command exits with a non-zero status", () => {
    expect(result.status, result.output).not.toBe(0);
  });

  await and("the output names the test and says the failure is not an assertion", () => {
    expect(result.output).toMatch(/frobnicate prints frobnicated.*which is not an assertion/);
  });
});
