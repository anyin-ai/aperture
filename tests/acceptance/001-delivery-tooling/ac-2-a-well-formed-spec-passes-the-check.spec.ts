import { expect, test } from "@playwright/test";
import { given, then, when } from "../_harness/index.ts";
import { checkout } from "./checkout.ts";

test("@AC-2 a well-formed spec passes the check", async () => {
  const repo = await given('the fixture spec "good"', () => checkout(["001-good"]));

  const result = await when('the developer runs "aperture dev spec check good"', () =>
    repo.aperture("dev", "spec", "check", "good"),
  );

  await then("the command exits with status 0", () => {
    expect(result.status, result.output).toBe(0);
  });
});
