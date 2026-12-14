import { expect, test } from "@playwright/test";
import { and, given, then, when } from "../_harness/index.ts";
import { checkout } from "./checkout.ts";

test("@AC-29 a repair without an accepted dispute is refused", async () => {
  const file = "tests/acceptance/010-tampered/ac-1-greeting-prints-hello.spec.ts";
  const repo = await given('the fixture spec "tampered", where one locked test changed', () =>
    checkout(["010-tampered"]),
  );

  await and('"disputes.md" has an entry for that test that is not marked accepted', () => {
    const disputes = repo.read("specs/010-tampered/disputes.md");
    expect(disputes).toContain(file);
    expect(disputes).not.toContain("Status: accepted");
  });

  const result = await when('the developer runs "aperture dev spec check tampered"', () =>
    repo.aperture("dev", "spec", "check", "tampered"),
  );

  await then("the command exits with a non-zero status", () => {
    expect(result.status, result.output).not.toBe(0);
  });

  await and("the output names the changed file and the missing acceptance", () => {
    expect(result.output).toContain(`${file} differs from its hash`);
    expect(result.output).toContain("is not marked accepted");
  });
});
