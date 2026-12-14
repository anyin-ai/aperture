import { expect, test } from "@playwright/test";
import { and, given, then, when } from "../_harness/index.ts";
import { checkout, parsed } from "./checkout.ts";

interface Entry {
  readonly check: string;
  readonly retired?: readonly {
    readonly scenario: string;
    readonly retired_by: string;
    readonly replacement: string;
    readonly run: boolean;
  }[];
}

test("@AC-27 a retired test stops running when its replacement is delivered", async () => {
  const repo = await given(
    'the fixture spec "superseder" is delivered and retires the test for "good @AC-1"',
    () => {
      const created = checkout(["001-good", "011-superseder"]);
      expect(created.exists("specs/011-superseder/verification.md")).toBe(true);
      return created;
    },
  );

  const result = await when('the developer runs "aperture dev verify spec good --json"', () =>
    repo.aperture("dev", "verify", "spec", "good", "--json"),
  );

  const scorecard = parsed(result.stdout) as { entries: Entry[] } | undefined;
  const acceptance = scorecard?.entries.find((entry) => entry.check === "acceptance");
  await then(
    'the entry for the acceptance tests lists "good @AC-1" as retired by "superseder"',
    () => {
      expect(
        acceptance?.retired?.map((item) => [item.scenario, item.retired_by]),
        result.output,
      ).toEqual([["good @AC-1", "superseder"]]);
    },
  );

  await and("the replacement test is listed as run", () => {
    expect(acceptance?.retired?.[0]).toMatchObject({
      replacement:
        "tests/acceptance/011-superseder/ac-1-greeting-prints-hello-and-the-date.spec.ts",
      run: true,
    });
  });
});
