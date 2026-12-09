import { expect, test } from "@playwright/test";
import { and, given, then, when } from "../_harness/index.ts";
import { checkout } from "./checkout.ts";

test("@AC-7 a test with no scenario is reported", async () => {
  const repo = await given(
    'the fixture spec "orphan-test", where one test cites "@AC-9" and no such scenario exists',
    () => checkout(["006-orphan-test"]),
  );

  const result = await when('the developer runs "aperture dev spec check orphan-test"', () =>
    repo.aperture("dev", "spec", "check", "orphan-test"),
  );

  await then("the command exits with a non-zero status", () => {
    expect(result.status, result.output).not.toBe(0);
  });

  await and('the output names the test file and "@AC-9"', () => {
    expect(result.output).toContain(
      "tests/acceptance/006-orphan-test/ac-9-greeting-in-french.spec.ts",
    );
    expect(result.output).toContain("@AC-9");
  });
});
