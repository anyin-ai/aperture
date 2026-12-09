import { expect, test } from "@playwright/test";
import { and, given, then, when } from "../_harness/index.ts";
import { checkout } from "./checkout.ts";

test("@AC-4 a scenario without a tag is refused", async () => {
  const repo = await given('the fixture spec "missing-tag"', () => checkout(["003-missing-tag"]));

  const result = await when('the developer runs "aperture dev spec check missing-tag"', () =>
    repo.aperture("dev", "spec", "check", "missing-tag"),
  );

  await then("the command exits with a non-zero status", () => {
    expect(result.status, result.output).not.toBe(0);
  });

  await and("the output names the scenario title and the missing tag", () => {
    expect(result.output).toContain("Greeting without a tag");
    expect(result.output).toContain("@AC-n");
  });
});
