import { expect, test } from "@playwright/test";
import { given, then, when } from "../_harness/index.ts";

test("@AC-1 frobnicate prints frobnicated", async () => {
  await given("a checkout", () => {
    throw new Error("the fixture checkout could not be prepared");
  });
  const output = await when('the developer runs "aperture dev frobnicate"', () => "frobnicated");
  await then('the output says "frobnicated"', () => {
    expect(output).toBe("frobnicated");
  });
});
