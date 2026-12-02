import { expect, test } from "@playwright/test";
import { and, given, then, when } from "../_harness/index.ts";
import { checkout } from "./checkout.ts";

test("@AC-6 a scenario with no test is reported", async () => {
  const repo = await given(
    'the fixture spec "untested", where "@AC-2" has no acceptance test',
    () => checkout(["005-untested"]),
  );

  const result = await when('the developer runs "aperture dev spec check untested"', () =>
    repo.aperture("dev", "spec", "check", "untested"),
  );

  await then("the command exits with a non-zero status", () => {
    expect(result.status, result.output).not.toBe(0);
  });

  await and('the output names "@AC-2" as having no test', () => {
    expect(result.output).toMatch(/@AC-2\b.*has no acceptance test/);
  });
});
