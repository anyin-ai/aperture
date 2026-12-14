import { expect, test } from "@playwright/test";
import { and, given, then, when } from "../_harness/index.ts";
import { checkout } from "./checkout.ts";

test("@AC-3 a scenario with two Whens is refused", async () => {
  const repo = await given('the fixture spec "two-whens"', () => checkout(["002-two-whens"]));

  const result = await when('the developer runs "aperture dev spec check two-whens"', () =>
    repo.aperture("dev", "spec", "check", "two-whens"),
  );

  await then("the command exits with a non-zero status", () => {
    expect(result.status, result.output).not.toBe(0);
  });

  await and('the output names the scenario tag and "exactly one When"', () => {
    expect(result.output).toContain("@AC-1");
    expect(result.output).toContain("exactly one When");
  });
});
