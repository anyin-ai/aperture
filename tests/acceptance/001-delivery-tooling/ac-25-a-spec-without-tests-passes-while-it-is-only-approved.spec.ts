import { expect, test } from "@playwright/test";
import { and, given, then, when } from "../_harness/index.ts";
import { checkout } from "./checkout.ts";

test("@AC-25 a spec without tests passes while it is only approved", async () => {
  const repo = await given(
    'the fixture spec "approved-only", which has scenarios, no tests and no lock',
    () => {
      const created = checkout(["013-approved-only"]);
      expect(created.exists("tests/acceptance/013-approved-only")).toBe(false);
      expect(created.exists("specs/013-approved-only/acceptance.lock")).toBe(false);
      return created;
    },
  );

  const result = await when('the developer runs "aperture dev spec check approved-only"', () =>
    repo.aperture("dev", "spec", "check", "approved-only"),
  );

  await then("the command exits with status 0", () => {
    expect(result.status, result.output).toBe(0);
  });

  await and('the output shows the state "approved"', () => {
    expect(result.output).toMatch(/specs\/013-approved-only: state approved/);
  });
});
