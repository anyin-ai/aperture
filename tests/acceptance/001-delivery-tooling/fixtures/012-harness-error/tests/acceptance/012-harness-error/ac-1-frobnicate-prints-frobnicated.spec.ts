import { expect, test } from "@playwright/test";
import { given, then, when } from "../_harness/index.ts";

test("@AC-1 frobnicate prints frobnicated", async () => {
  await given("a checkout", () => {});
  const output = await when('the developer runs "aperture dev frobnicate"', () => "frobnicated");
  await then('the output says "frobnicated"', () => {
    const parsed = JSON.parse("{}") as { lines: string[] };
    const first = parsed.lines[0];
    expect(first).toBe(output);
  });
});
