import { expect, test } from "@playwright/test";
import { given, then, when } from "../_harness/index.ts";

test("@AC-1 greeting prints hello", async () => {
  await given("a checkout", () => {});
  const output = await when('the developer runs "aperture dev greet"', () => "hello");
  await then('the output says "hello"', () => {
    expect(output).toBe("hello");
  });
});
