import { expect, test } from "@playwright/test";
import { and, given, then, when } from "../_harness/index.ts";
import { checkout } from "./checkout.ts";

test("@AC-11 a changed locked test is reported", async () => {
  const repo = await given(
    'the fixture spec "tampered", where one test differs from its lock',
    () => checkout(["010-tampered"]),
  );

  const result = await when('the developer runs "aperture dev spec check tampered"', () =>
    repo.aperture("dev", "spec", "check", "tampered"),
  );

  await then("the command exits with a non-zero status", () => {
    expect(result.status, result.output).not.toBe(0);
  });

  await and("the output names the changed file", () => {
    expect(result.output).toMatch(
      /tests\/acceptance\/010-tampered\/ac-1-greeting-prints-hello\.spec\.ts differs from its hash/,
    );
  });
});
