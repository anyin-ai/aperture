import { expect, test } from "@playwright/test";
import { and, given, then, when } from "../_harness/index.ts";
import { checkout, parsed } from "./checkout.ts";

interface Entry {
  readonly check: string;
  readonly status: string;
  readonly route: string;
}

test("@AC-19 a metric below its threshold fails the scorecard", async () => {
  const repo = await given(
    'the fixture spec "low-mutation", whose mutation score is below the threshold for its tier',
    () => checkout(["015-low-mutation"]),
  );

  const result = await when(
    'the developer runs "aperture dev verify spec low-mutation --json"',
    () => repo.aperture("dev", "verify", "spec", "low-mutation", "--json"),
  );

  await then("the command exits with a non-zero status", () => {
    expect(result.status, result.output).not.toBe(0);
  });

  await and('the failing entry is routed to "IMPL"', () => {
    const scorecard = parsed(result.stdout) as { entries: Entry[] } | undefined;
    const failing = (scorecard?.entries ?? []).filter((entry) => entry.status === "fail");
    expect(
      failing.map((entry) => [entry.check, entry.route]),
      result.output,
    ).toEqual([["mutation", "IMPL"]]);
  });
});
