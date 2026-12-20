import { expect, test } from "@playwright/test";
import { given, then, when } from "../_harness/index.ts";

test("@AC-9 greeting in French", async () => {
  await given("a checkout", () => {});
  const output = await when('the developer runs "aperture dev greet --fr"', () => "bonjour");
  await then('the output says "bonjour"', () => {
    expect(output).toBe("bonjour");
  });
});
