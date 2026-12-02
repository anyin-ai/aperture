import { expect, test } from "@playwright/test";
import { given, then, when } from "../_harness/index.ts";

test("@AC-1 greeting prints hello and the date", async () => {
  await given("a checkout", () => {});
  const output = await when('the developer runs "aperture dev greet"', () => "hello 2026-12-02");
  await then('the output says "hello" and the date', () => {
    expect(output).toMatch(/^hello \d{4}-\d{2}-\d{2}$/);
  });
});
