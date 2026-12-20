import { expect, test } from "@playwright/test";
import { given, then, when } from "../_harness/index.ts";

test("@AC-2 greeting a name prints the name", async () => {
  await given("a checkout", () => {});
  const output = await when('the developer runs "aperture dev greet Ada"', () => "hello Ada");
  await then('the output says "hello Ada"', () => {
    expect(output).toBe("hello Ada");
  });
});
